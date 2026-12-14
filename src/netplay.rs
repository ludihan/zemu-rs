use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

const HANDSHAKE: &[u8; 5] = b"ZEMU1";
const MAX_STATE_BYTES: usize = 32 * 1024 * 1024; // 32 MiB sanity cap

enum Role {
    Idle,
    Hosting {
        listener: TcpListener,
        port: u16,
    },
    ConnectedHost {
        stream: TcpStream,
        peer: String,
    },
    ConnectedClient {
        stream: TcpStream,
        peer: String,
    },
}

pub struct NetplaySession {
    role: Role,
    pub last_error: Option<String>,
}

impl NetplaySession {
    pub fn new() -> Self {
        Self {
            role: Role::Idle,
            last_error: None,
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.role, Role::ConnectedHost { .. } | Role::ConnectedClient { .. })
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.role, Role::Idle)
    }

    pub fn status_label(&self) -> String {
        match &self.role {
            Role::Idle => "IDLE".into(),
            Role::Hosting { port, .. } => format!("HOSTING :{}", port),
            Role::ConnectedHost { peer, .. } => format!("HOST <-> {}", peer),
            Role::ConnectedClient { peer, .. } => format!("CLIENT <-> {}", peer),
        }
    }

    pub fn host(&mut self, port: u16) -> Result<String, String> {
        self.disconnect();
        let bind_addr = format!("0.0.0.0:{}", port);
        let listener = TcpListener::bind(&bind_addr)
            .map_err(|e| format!("NETPLAY BIND FAILED: {}", e))?;
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("NETPLAY NONBLOCK FAILED: {}", e))?;
        self.role = Role::Hosting {
            listener,
            port: actual_port,
        };
        self.last_error = None;
        Ok(format!("NETPLAY HOSTING ON :{}", actual_port))
    }

    pub fn join(&mut self, addr: &str) -> Result<(String, Option<Vec<u8>>), String> {
        self.disconnect();
        let target = addr.trim();
        if target.is_empty() {
            return Err("ENTER HOST:PORT FIRST.".into());
        }
        let mut stream = TcpStream::connect(target)
            .map_err(|e| format!("NETPLAY CONNECT FAILED: {}", e))?;
        configure_stream(&stream)?;

        // Exchange handshake
        stream
            .write_all(HANDSHAKE)
            .map_err(|e| format!("HANDSHAKE SEND FAILED: {}", e))?;
        let mut magic = [0u8; 5];
        stream
            .read_exact(&mut magic)
            .map_err(|e| format!("HANDSHAKE READ FAILED: {}", e))?;
        if &magic != HANDSHAKE {
            return Err("INVALID NETPLAY PEER.".into());
        }

        // Receive optional initial serialized state from host
        let mut len_buf = [0u8; 4];
        stream
            .read_exact(&mut len_buf)
            .map_err(|e| format!("STATE HEADER FAILED: {}", e))?;
        let state_len = u32::from_be_bytes(len_buf) as usize;
        if state_len > MAX_STATE_BYTES {
            return Err("STATE TOO LARGE.".into());
        }
        let state = if state_len > 0 {
            let mut buf = vec![0u8; state_len];
            stream
                .read_exact(&mut buf)
                .map_err(|e| format!("STATE SYNC FAILED: {}", e))?;
            Some(buf)
        } else {
            None
        };

        let peer = stream
            .peer_addr()
            .map(|a| a.to_string())
            .unwrap_or_else(|_| target.to_string());
        self.role = Role::ConnectedClient {
            stream,
            peer: peer.clone(),
        };
        self.last_error = None;
        Ok((format!("NETPLAY JOINED {}", peer), state))
    }

    pub fn disconnect(&mut self) {
        self.role = Role::Idle;
    }

    /// Poll for an incoming client while hosting. Returns an OSD message when a peer connects.
    pub fn poll_incoming(&mut self, initial_state: Option<&[u8]>) -> Option<String> {
        let accepted = match &self.role {
            Role::Hosting { listener, .. } => match listener.accept() {
                Ok((stream, addr)) => Some((stream, addr.to_string())),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => None,
                Err(e) => {
                    let msg = format!("NETPLAY ACCEPT ERR: {}", e);
                    self.last_error = Some(msg.clone());
                    self.role = Role::Idle;
                    return Some(msg);
                }
            },
            _ => return None,
        };

        let (mut stream, peer) = accepted?;
        if let Err(e) = configure_stream(&stream) {
            self.last_error = Some(e.clone());
            return Some(e);
        }

        // Verify client handshake & reply with ours
        let mut magic = [0u8; 5];
        if stream.read_exact(&mut magic).is_err() || &magic != HANDSHAKE {
            return Some("REJECTED INVALID NETPLAY PEER.".into());
        }
        if stream.write_all(HANDSHAKE).is_err() {
            return Some("NETPLAY HANDSHAKE WRITE FAILED.".into());
        }

        // Send initial serialized state (0 length if none)
        let bytes = initial_state.unwrap_or(&[]);
        let len = (bytes.len().min(MAX_STATE_BYTES)) as u32;
        if stream.write_all(&len.to_be_bytes()).is_err()
            || (len > 0 && stream.write_all(&bytes[..len as usize]).is_err())
        {
            return Some("NETPLAY STATE SEND FAILED.".into());
        }

        self.role = Role::ConnectedHost {
            stream,
            peer: peer.clone(),
        };
        self.last_error = None;
        Some(format!("NETPLAY PEER CONNECTED: {}", peer))
    }

    /// Lockstep 2-player input exchange. Returns `(p1_mask, p2_mask)`.
    /// Host owns P1, Client owns P2.
    pub fn sync_inputs(&mut self, local_mask: u16) -> Result<(u16, u16), String> {
        let res = match &mut self.role {
            Role::ConnectedHost { stream, .. } => {
                let mut remote_buf = [0u8; 2];
                stream
                    .write_all(&local_mask.to_be_bytes())
                    .and_then(|_| stream.read_exact(&mut remote_buf))
                    .map(|_| (local_mask, u16::from_be_bytes(remote_buf)))
            }
            Role::ConnectedClient { stream, .. } => {
                let mut remote_buf = [0u8; 2];
                stream
                    .write_all(&local_mask.to_be_bytes())
                    .and_then(|_| stream.read_exact(&mut remote_buf))
                    .map(|_| (u16::from_be_bytes(remote_buf), local_mask))
            }
            _ => return Ok((local_mask, 0)),
        };

        match res {
            Ok(pair) => Ok(pair),
            Err(e) => {
                let msg = format!("NETPLAY DISCONNECTED: {}", e);
                self.last_error = Some(msg.clone());
                self.role = Role::Idle;
                Err(msg)
            }
        }
    }
}

fn configure_stream(stream: &TcpStream) -> Result<(), String> {
    stream
        .set_nonblocking(false)
        .map_err(|e| format!("NETPLAY STREAM ERR: {}", e))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2000)));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_netplay_loopback_handshake_and_lockstep() {
        let mut host = NetplaySession::new();
        host.host(0).expect("host bind failed");
        let port = match &host.role {
            Role::Hosting { port, .. } => *port,
            _ => panic!("expected hosting state"),
        };

        let addr = format!("127.0.0.1:{}", port);
        let client_handle = std::thread::spawn(move || {
            let mut client = NetplaySession::new();
            let (_msg, state) = client.join(&addr).expect("client join failed");
            assert_eq!(state, Some(vec![0xDE, 0xAD, 0xBE, 0xEF]));
            let f1 = client.sync_inputs(0x00F0).expect("client f1");
            let f2 = client.sync_inputs(0x1234).expect("client f2");
            (f1, f2)
        });

        let mut connected = false;
        for _ in 0..100 {
            if host.poll_incoming(Some(&[0xDE, 0xAD, 0xBE, 0xEF])).is_some() {
                connected = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(connected, "host never accepted client");

        let hf1 = host.sync_inputs(0x000F).expect("host f1");
        let hf2 = host.sync_inputs(0xABCD).expect("host f2");
        let (cf1, cf2) = client_handle.join().expect("client thread panicked");

        assert_eq!(hf1, (0x000F, 0x00F0));
        assert_eq!(cf1, (0x000F, 0x00F0));
        assert_eq!(hf2, (0xABCD, 0x1234));
        assert_eq!(cf2, (0xABCD, 0x1234));
    }
}
