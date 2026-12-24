//! Host pointer and keyboard events, queued from the DWM window thread
//! for the Wayland display thread.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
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
        surface: u64,
        key: u32,
        pressed: bool,
    },
    Wheel {
        surface: u64,
        delta: i32,
        horizontal: bool,
    },
    Modifiers {
        surface: u64,
        depressed: u32,
    },
    Focus {
        surface: u64,
        focused: bool,
    },
    Leave {
        surface: u64,
    },
    Close {
        surface: u64,
    },
    Resize {
        surface: u64,
        width: u32,
        height: u32,
    },
    Text {
        surface: u64,
        generation: u64,
        text: String,
        preedit: bool,
        cancel: bool,
        cursor_begin: i32,
        cursor_end: i32,
    },
    DragEnter {
        surface: u64,
        x: i32,
        y: i32,
        mimes: String,
        copy: bool,
    },
    DragMotion {
        surface: u64,
        x: i32,
        y: i32,
    },
    DragLeave {
        surface: u64,
    },
    DragDrop {
        surface: u64,
        x: i32,
        y: i32,
        data: String,
    },
}

impl HostInput {
    pub fn surface(&self) -> u64 {
        match self {
            HostInput::Motion { surface, .. }
            | HostInput::Button { surface, .. }
            | HostInput::Key { surface, .. }
            | HostInput::Wheel { surface, .. }
            | HostInput::Modifiers { surface, .. }
            | HostInput::Focus { surface, .. }
            | HostInput::Leave { surface }
            | HostInput::Close { surface }
            | HostInput::Resize { surface, .. }
            | HostInput::Text { surface, .. }
            | HostInput::DragEnter { surface, .. }
            | HostInput::DragMotion { surface, .. }
            | HostInput::DragLeave { surface }
            | HostInput::DragDrop { surface, .. } => *surface,
        }
    }
}

pub type InputQueue = Arc<Mutex<VecDeque<HostInput>>>;

pub fn queue() -> InputQueue {
    Arc::new(Mutex::new(VecDeque::new()))
}

const MAX_QUEUED_INPUT: usize = 256;

pub fn push(queue: &InputQueue, event: HostInput) -> bool {
    let Ok(mut pending) = queue.lock() else {
        return false;
    };
    if pending.len() >= MAX_QUEUED_INPUT {
        return false;
    }
    pending.push_back(event);
    true
}

pub fn take_all(queue: &InputQueue) -> Vec<HostInput> {
    take_matching(queue, |_| true)
}

pub fn take_matching(
    queue: &InputQueue,
    mut keep: impl FnMut(&HostInput) -> bool,
) -> Vec<HostInput> {
    let Ok(mut pending) = queue.lock() else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    let mut rest = VecDeque::new();
    while let Some(event) = pending.pop_front() {
        if keep(&event) {
            taken.push(event);
        } else {
            rest.push_back(event);
        }
    }
    *pending = rest;
    taken
}
