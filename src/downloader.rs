use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone)]
pub struct RemoteCore {
    pub archive_name: String,
    pub lib_name: String,
    pub display_name: String,
    pub installed: bool,
}

#[derive(Debug, Clone)]
pub enum DownloadStatus {
    Idle,
    FetchingIndex,
    IndexReady,
    Downloading {
        core_name: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Extracting {
        core_name: String,
    },
    Completed {
        core_name: String,
        path: PathBuf,
    },
    Error(String),
}

struct SharedDownloadState {
    status: DownloadStatus,
    cores: Vec<RemoteCore>,
}

pub struct CoreDownloader {
    state: Arc<Mutex<SharedDownloadState>>,
    buildbot_url: String,
    core_dir: PathBuf,
}

pub fn platform_subpath() -> &'static str {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux/x86_64/latest"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "linux/aarch64/latest"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86"))]
    {
        "linux/x86/latest"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "apple/osx/arm64/latest"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "apple/osx/x86_64/latest"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows/x86_64/latest"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86"))]
    {
        "windows/x86/latest"
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86"),
    )))]
    {
        "linux/x86_64/latest"
    }
}

pub fn core_extension() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "dll"
    }
    #[cfg(target_os = "macos")]
    {
        "dylib"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "so"
    }
}

fn format_display_name(lib_name: &str) -> String {
    let base = lib_name
        .strip_suffix(".so")
        .or_else(|| lib_name.strip_suffix(".dll"))
        .or_else(|| lib_name.strip_suffix(".dylib"))
        .unwrap_or(lib_name);
    let base = base.strip_suffix("_libretro").unwrap_or(base);
    base.replace('_', " ").to_uppercase()
}

pub fn parse_index(text: &str, core_dir: &Path) -> Vec<RemoteCore> {
    let mut cores = Vec::new();
    let expected_suffix = format!(".{}.zip", core_extension());

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // .index-extended has "<date> <crc> <filename>", .index has "<filename>"
        let filename = trimmed.split_whitespace().last().unwrap_or("");
        if !filename.ends_with(&expected_suffix) {
            continue;
        }
        let lib_name = filename.strip_suffix(".zip").unwrap_or(filename).to_string();
        let display_name = format_display_name(&lib_name);
        let installed = core_dir.join(&lib_name).exists();
        cores.push(RemoteCore {
            archive_name: filename.to_string(),
            lib_name,
            display_name,
            installed,
        });
    }
    cores.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    cores
}

impl CoreDownloader {
    pub fn new(buildbot_url: String, core_dir: PathBuf) -> Self {
        Self {
            state: Arc::new(Mutex::new(SharedDownloadState {
                status: DownloadStatus::Idle,
                cores: Vec::new(),
            })),
            buildbot_url,
            core_dir,
        }
    }

    pub fn update_paths(&mut self, buildbot_url: String, core_dir: PathBuf) {
        self.buildbot_url = buildbot_url;
        self.core_dir = core_dir;
        self.refresh_installed_flags();
    }

    pub fn status(&self) -> DownloadStatus {
        self.state
            .lock()
            .map(|s| s.status.clone())
            .unwrap_or(DownloadStatus::Idle)
    }

    pub fn cores(&self) -> Vec<RemoteCore> {
        self.state
            .lock()
            .map(|s| s.cores.clone())
            .unwrap_or_default()
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.status(),
            DownloadStatus::FetchingIndex
                | DownloadStatus::Downloading { .. }
                | DownloadStatus::Extracting { .. }
        )
    }

    pub fn refresh_installed_flags(&self) {
        if let Ok(mut st) = self.state.lock() {
            for core in &mut st.cores {
                core.installed = self.core_dir.join(&core.lib_name).exists();
            }
        }
    }

    pub fn fetch_index(&self) {
        if self.is_busy() {
            return;
        }
        if let Ok(mut st) = self.state.lock() {
            st.status = DownloadStatus::FetchingIndex;
        }

        let state = Arc::clone(&self.state);
        let base_url = self.buildbot_url.trim_end_matches('/').to_string();
        let core_dir = self.core_dir.clone();

        thread::spawn(move || {
            let sub = platform_subpath();
            let url_ext = format!("{}/{}/.index-extended", base_url, sub);
            let url_plain = format!("{}/{}/.index", base_url, sub);

            let body = match ureq::get(&url_ext).call() {
                Ok(resp) => resp.into_string().map_err(|e| format!("READ ERR: {}", e)),
                Err(_) => match ureq::get(&url_plain).call() {
                    Ok(resp) => resp.into_string().map_err(|e| format!("READ ERR: {}", e)),
                    Err(e) => Err(format!("FETCH FAILED: {}", e)),
                },
            };

            match body {
                Ok(text) => {
                    let cores = parse_index(&text, &core_dir);
                    if let Ok(mut st) = state.lock() {
                        st.cores = cores;
                        st.status = DownloadStatus::IndexReady;
                    }
                }
                Err(err) => {
                    if let Ok(mut st) = state.lock() {
                        st.status = DownloadStatus::Error(err.to_uppercase());
                    }
                }
            }
        });
    }

    pub fn download_core(&self, core: RemoteCore) {
        if self.is_busy() {
            return;
        }
        if let Ok(mut st) = self.state.lock() {
            st.status = DownloadStatus::Downloading {
                core_name: core.display_name.clone(),
                downloaded: 0,
                total: None,
            };
        }

        let state = Arc::clone(&self.state);
        let base_url = self.buildbot_url.trim_end_matches('/').to_string();
        let core_dir = self.core_dir.clone();

        thread::spawn(move || {
            let sub = platform_subpath();
            let url = format!("{}/{}/{}", base_url, sub, core.archive_name);

            let resp = match ureq::get(&url).call() {
                Ok(r) => r,
                Err(e) => {
                    if let Ok(mut st) = state.lock() {
                        st.status =
                            DownloadStatus::Error(format!("DOWNLOAD ERR: {}", e).to_uppercase());
                    }
                    return;
                }
            };

            let total = resp
                .header("Content-Length")
                .and_then(|v| v.parse::<u64>().ok());

            let mut reader = resp.into_reader();
            let mut zip_bytes = Vec::with_capacity(total.unwrap_or(512 * 1024) as usize);
            let mut chunk = [0u8; 16384];
            let mut downloaded: u64 = 0;

            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        zip_bytes.extend_from_slice(&chunk[..n]);
                        downloaded += n as u64;
                        if let Ok(mut st) = state.lock() {
                            st.status = DownloadStatus::Downloading {
                                core_name: core.display_name.clone(),
                                downloaded,
                                total,
                            };
                        }
                    }
                    Err(e) => {
                        if let Ok(mut st) = state.lock() {
                            st.status =
                                DownloadStatus::Error(format!("READ ERR: {}", e).to_uppercase());
                        }
                        return;
                    }
                }
            }

            if let Ok(mut st) = state.lock() {
                st.status = DownloadStatus::Extracting {
                    core_name: core.display_name.clone(),
                };
            }

            if let Err(e) = fs::create_dir_all(&core_dir) {
                if let Ok(mut st) = state.lock() {
                    st.status = DownloadStatus::Error(format!("MKDIR ERR: {}", e).to_uppercase());
                }
                return;
            }

            let cursor = Cursor::new(zip_bytes);
            let mut archive = match zip::ZipArchive::new(cursor) {
                Ok(a) => a,
                Err(e) => {
                    if let Ok(mut st) = state.lock() {
                        st.status =
                            DownloadStatus::Error(format!("ZIP ERR: {}", e).to_uppercase());
                    }
                    return;
                }
            };

            let mut extracted_path: Option<PathBuf> = None;
            for i in 0..archive.len() {
                if let Ok(mut file) = archive.by_index(i) {
                    let name = file.name().to_string();
                    if name.ends_with(".so") || name.ends_with(".dll") || name.ends_with(".dylib") {
                        let out_name = Path::new(&name)
                            .file_name()
                            .map(|s| s.to_os_string())
                            .unwrap_or_else(|| core.lib_name.clone().into());
                        let out_path = core_dir.join(out_name);
                        let mut out_bytes = Vec::new();
                        if let Err(e) = file.read_to_end(&mut out_bytes) {
                            if let Ok(mut st) = state.lock() {
                                st.status = DownloadStatus::Error(
                                    format!("EXTRACT ERR: {}", e).to_uppercase(),
                                );
                            }
                            return;
                        }
                        if let Err(e) = fs::write(&out_path, &out_bytes) {
                            if let Ok(mut st) = state.lock() {
                                st.status = DownloadStatus::Error(
                                    format!("WRITE ERR: {}", e).to_uppercase(),
                                );
                            }
                            return;
                        }
                        extracted_path = Some(out_path);
                        break;
                    }
                }
            }

            match extracted_path {
                Some(path) => {
                    if let Ok(mut st) = state.lock() {
                        for c in &mut st.cores {
                            if c.archive_name == core.archive_name {
                                c.installed = true;
                            }
                        }
                        st.status = DownloadStatus::Completed {
                            core_name: core.display_name,
                            path,
                        };
                    }
                }
                None => {
                    if let Ok(mut st) = state.lock() {
                        st.status = DownloadStatus::Error("NO CORE BINARY IN ZIP".into());
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_index_extended() {
        let sample = "\
2026-12-01 aabbccdd snes9x_libretro.so.zip
2026-12-01 11223344 bsnes_libretro.so.zip
2026-12-01 55667788 readme.txt
";
        let cores = parse_index(sample, Path::new("/nonexistent_zemu_dir"));
        if core_extension() == "so" {
            assert_eq!(cores.len(), 2);
            assert_eq!(cores[0].display_name, "BSNES");
            assert_eq!(cores[1].display_name, "SNES9X");
        }
    }
}
