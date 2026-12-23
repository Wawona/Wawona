//! Host pointer and keyboard events, queued from the DWM window thread
//! for the Wayland display thread.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug)]
pub enum HostInput {
    Motion {
        surface: u64,
        x: i32,
        y: i32,
    },
    Button {
        surface: u64,
        button: u32,
        pressed: bool,
    },
    Key {
        key: u32,
        pressed: bool,
    },
    Close {
        surface: u64,
    },
    Resize {
        surface: u64,
        width: u32,
        height: u32,
    },
}

pub type InputQueue = Arc<Mutex<VecDeque<HostInput>>>;

pub fn queue() -> InputQueue {
    Arc::new(Mutex::new(VecDeque::new()))
}

pub fn push(queue: &InputQueue, event: HostInput) {
    if let Ok(mut pending) = queue.lock() {
        pending.push_back(event);
    }
}

pub fn drain(queue: &InputQueue) -> Vec<HostInput> {
    let Ok(mut pending) = queue.lock() else {
        return Vec::new();
    };
    pending.drain(..).collect()
}
