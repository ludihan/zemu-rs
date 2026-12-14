use std::collections::VecDeque;

const MAX_REWIND_STATES: usize = 240;
const MAX_STATE_BYTES: usize = 4 * 1024 * 1024; // Cap per-snapshot size at 4MB

/// Safe rolling ring-buffer of serialized libretro states for real-time rewind.
pub struct RewindBuffer {
    states: VecDeque<Vec<u8>>,
    frame_counter: u32,
}

impl RewindBuffer {
    pub fn new() -> Self {
        Self {
            states: VecDeque::with_capacity(MAX_REWIND_STATES),
            frame_counter: 0,
        }
    }

    pub fn clear(&mut self) {
        self.states.clear();
        self.frame_counter = 0;
    }

    /// Returns true every 2nd frame so we capture ~30 snapshots/sec (~8 seconds of rewind).
    pub fn should_capture(&mut self) -> bool {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        (self.frame_counter & 1) == 0
    }

    pub fn push(&mut self, state: Vec<u8>) {
        if state.is_empty() || state.len() > MAX_STATE_BYTES {
            return;
        }
        if self.states.len() >= MAX_REWIND_STATES {
            self.states.pop_front();
        }
        self.states.push_back(state);
    }

    pub fn pop(&mut self) -> Option<Vec<u8>> {
        self.states.pop_back()
    }
}
