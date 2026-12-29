use crate::core::wayland::protocol::server::wp::presentation_time::server::{
    wp_presentation, wp_presentation_feedback,
};
use wayland_server::{Dispatch, DisplayHandle, GlobalDispatch, Resource};

use crate::core::state::CompositorState;

/// Presentation time global
pub struct PresentationTimeGlobal;

/// Presentation feedback callback
#[derive(Debug)]
pub struct PresentationFeedback {
    pub surface_id: u32,
    pub callback: wp_presentation_feedback::WpPresentationFeedback,
    pub committed: bool,
    /// Buffer id of the commit that latched this feedback. Not a queue index.
    pub content_seq: u64,
    /// From `wp_tearing_control_v1` at commit: prefer async over vsync.
    pub allow_tearing: bool,
}

#[derive(Debug)]
pub struct PresentationState {
    pub feedbacks: Vec<PresentationFeedback>,
    pub next_seq: u64,
    /// Content updates. Independent of `wl_buffer` ids, which clients reuse.
    pub next_content: u64,
}

impl PresentationState {
    /// One new content id per commit. Already-committed feedback keeps its id.
    pub fn mark_committed(&mut self, surface_id: u32, allow_tearing: bool) -> u64 {
        self.next_content = self.next_content.saturating_add(1);
        let content_seq = self.next_content;
        latch_uncommitted(&mut self.feedbacks, surface_id, content_seq, allow_tearing);
        content_seq
    }

    /// Terminal state for one content update. Does not touch any other update.
    pub fn discard_content(&mut self, surface_id: u32, content_seq: u64) -> u32 {
        if content_seq == 0 {
            return 0;
        }
        let mut removed = 0u32;
        let mut index = 0;
        while index < self.feedbacks.len() {
            let feedback = &self.feedbacks[index];
            if feedback.surface_id == surface_id && feedback.content_seq == content_seq {
                let feedback = self.feedbacks.remove(index);
                if feedback.callback.is_alive() {
                    feedback.callback.discarded();
                }
                removed = removed.saturating_add(1);
            } else {
                index += 1;
            }
        }
        removed
    }

    pub fn latest_content(&self, surface_id: u32) -> u64 {
        self.feedbacks
            .iter()
            .rev()
            .find(|f| f.surface_id == surface_id && f.committed && f.content_seq != 0)
            .map(|f| f.content_seq)
            .unwrap_or(0)
    }

    /// Display evidence for one surface. Does not invent a refresh interval.
    /// `refresh_ns == 0` means the host does not know the refresh, so the
    /// event does not claim vsync.
    pub fn present_displayed(
        &mut self,
        surface_id: u32,
        content_seq: u64,
        timestamp_ns: u64,
        refresh_ns: u64,
        seq: u64,
    ) -> bool {
        if timestamp_ns == 0 || content_seq == 0 {
            return false;
        }
        let chosen = content_committed_index(
            &self
                .feedbacks
                .iter()
                .map(|f| (f.surface_id, f.content_seq, f.committed))
                .collect::<Vec<_>>(),
            surface_id,
            content_seq,
        );
        let Some(index) = chosen else {
            return false;
        };
        let feedback = self.feedbacks.remove(index);
        let tv_sec = timestamp_ns / 1_000_000_000;
        let tv_nsec = (timestamp_ns % 1_000_000_000) as u32;
        let kind = if refresh_ns == 0 || feedback.allow_tearing {
            wp_presentation_feedback::Kind::empty()
        } else {
            wp_presentation_feedback::Kind::Vsync
        };
        feedback.callback.presented(
            (tv_sec >> 32) as u32,
            (tv_sec & 0xFFFF_FFFF) as u32,
            tv_nsec,
            refresh_ns as u32,
            (seq >> 32) as u32,
            (seq & 0xFFFFFFFF) as u32,
            kind,
        );
        true
    }

    /// Drop feedback for content that will not be shown. `keep_oldest` means
    /// the oldest committed feedback is already submitted and must survive.
    pub fn discard_unshown(&mut self, surface_id: u32, keep_oldest: bool) -> bool {
        let slots: Vec<(u32, bool)> = self
            .feedbacks
            .iter()
            .map(|f| (f.surface_id, f.committed))
            .collect();
        let Some(index) = unshown_discard_index(&slots, surface_id, keep_oldest) else {
            return false;
        };
        let feedback = self.feedbacks.remove(index);
        if feedback.callback.is_alive() {
            feedback.callback.discarded();
        }
        true
    }

    pub fn send_presented_events(&mut self, timestamp_ns: u64, refresh_ns: u64, seq: u64) {
        let tv_sec = timestamp_ns / 1_000_000_000;
        let tv_nsec = (timestamp_ns % 1_000_000_000) as u32;
        let tv_sec_hi = (tv_sec >> 32) as u32;
        let tv_sec_lo = (tv_sec & 0xFFFF_FFFF) as u32;

        let mut i = 0;
        while i < self.feedbacks.len() {
            if self.feedbacks[i].committed {
                let feedback = self.feedbacks.remove(i);
                // VSync is the default. Clients that opted into tearing get
                // presented without the Vsync bit so they can schedule async.
                let kind = if feedback.allow_tearing {
                    wp_presentation_feedback::Kind::empty()
                } else {
                    wp_presentation_feedback::Kind::Vsync
                };
                feedback.callback.presented(
                    tv_sec_hi,
                    tv_sec_lo,
                    tv_nsec,
                    refresh_ns as u32,
                    (seq >> 32) as u32,
                    (seq & 0xFFFFFFFF) as u32,
                    kind,
                );
            } else {
                i += 1;
            }
        }
    }

    /// Discard outstanding feedback that never reached a presented commit
    /// (surface destroyed, client gone, or frame dropped).
    pub fn discard_pending(&mut self) {
        for feedback in self.feedbacks.drain(..) {
            if feedback.callback.is_alive() {
                feedback.callback.discarded();
            }
        }
    }

    /// Discard feedback queued for a single surface.
    pub fn discard_for_surface(&mut self, surface_id: u32) {
        let mut i = 0;
        while i < self.feedbacks.len() {
            if self.feedbacks[i].surface_id == surface_id {
                let feedback = self.feedbacks.remove(i);
                if feedback.callback.is_alive() {
                    feedback.callback.discarded();
                }
            } else {
                i += 1;
            }
        }
    }
}

fn latch_uncommitted(
    feedbacks: &mut [PresentationFeedback],
    surface_id: u32,
    content_seq: u64,
    allow_tearing: bool,
) {
    for feedback in feedbacks {
        if feedback.surface_id == surface_id && !feedback.committed {
            feedback.committed = true;
            feedback.allow_tearing = allow_tearing;
            feedback.content_seq = content_seq;
        }
    }
}

/// Same rule as `latch_uncommitted`, without Wayland resources.
pub fn latch_content_ids(slots: &mut [(u32, u64, bool)], surface: u32, content: u64) {
    for slot in slots.iter_mut() {
        if slot.0 == surface && !slot.2 {
            slot.1 = content;
            slot.2 = true;
        }
    }
}

pub fn committed_indexes(slots: &[(u32, bool)], surface: u32) -> Vec<usize> {
    slots
        .iter()
        .enumerate()
        .filter(|(_, (id, committed))| *id == surface && *committed)
        .map(|(i, _)| i)
        .collect()
}

/// Feedback for this surface and this content update. Queue order is not identity.
pub fn content_committed_index(
    slots: &[(u32, u64, bool)],
    surface: u32,
    content: u64,
) -> Option<usize> {
    if content == 0 {
        return None;
    }
    slots
        .iter()
        .enumerate()
        .find_map(|(index, (id, seq, committed))| {
            (*id == surface && *committed && *seq == content).then_some(index)
        })
}

pub fn oldest_committed_index(slots: &[(u32, bool)], surface: u32) -> Option<usize> {
    committed_indexes(slots, surface).into_iter().next()
}

/// Index to discard, or `None` when the content may still be presented.
/// `keep_oldest` protects a frame already submitted to the GPU.
pub fn unshown_discard_index(
    slots: &[(u32, bool)],
    surface: u32,
    keep_oldest: bool,
) -> Option<usize> {
    let committed = committed_indexes(slots, surface);
    if keep_oldest {
        if committed.len() >= 3 {
            Some(committed[1])
        } else {
            None
        }
    } else if committed.len() >= 2 {
        Some(committed[0])
    } else {
        None
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::{
        content_committed_index, latch_content_ids, oldest_committed_index, unshown_discard_index,
    };

    #[test]
    fn present_selects_named_content_not_oldest() {
        let slots = vec![(1u32, 10u64, true), (1, 20, true), (1, 30, true)];
        let oldest = oldest_committed_index(&[(1, true), (1, true), (1, true)], 1);
        assert_eq!(oldest, Some(0));
        assert_eq!(content_committed_index(&slots, 1, 10), Some(0));
        assert_eq!(content_committed_index(&slots, 1, 20), Some(1));
        assert_ne!(content_committed_index(&slots, 1, 20), oldest);
        assert_eq!(content_committed_index(&slots, 1, 30), Some(2));
        assert_eq!(content_committed_index(&slots, 1, 99), None);
        assert_eq!(content_committed_index(&slots, 2, 10), None);
        assert_eq!(content_committed_index(&slots, 1, 0), None);
    }

    #[test]
    fn repeated_buffer_gets_a_new_content_id() {
        let mut slots = vec![(1u32, 0u64, false), (1, 0, false)];
        latch_content_ids(&mut slots, 1, 7);
        assert_eq!(slots, vec![(1, 7, true), (1, 7, true)]);
        slots.push((1, 0, false));
        latch_content_ids(&mut slots, 1, 8);
        assert_eq!(slots[0].1, 7);
        assert_eq!(slots[2], (1, 8, true));
    }

    /// Slots are `(surface, committed)`. Display always targets the oldest
    /// committed slot. A new commit never removes a submitted slot.
    fn run(seed: u64) -> Result<(), String> {
        let mut slots: Vec<(u32, bool, bool)> = Vec::new();
        let mut x = seed;
        for _ in 0..48 {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            let mut op = (x >> 33) % 4;
            if slots.len() >= 4 {
                op = 3;
            }
            let surface = 1u32;
            match op {
                0 => slots.push((surface, true, false)),
                1 => {
                    let view: Vec<(u32, bool)> = slots.iter().map(|(s, c, _)| (*s, *c)).collect();
                    let busy = slots.iter().any(|s| s.2);
                    if let Some(index) = unshown_discard_index(&view, surface, busy) {
                        if slots.get(index).is_some_and(|s| s.2) {
                            return Err(format!("discarded submitted index {index}"));
                        }
                        slots.remove(index);
                    }
                }
                2 => {
                    if !slots.iter().any(|slot| slot.2) {
                        if let Some(i) = slots.iter().position(|slot| slot.1 && !slot.2) {
                            slots[i].2 = true;
                        }
                    }
                }
                _ => {
                    let view: Vec<(u32, bool)> = slots.iter().map(|(s, c, _)| (*s, *c)).collect();
                    if let Some(index) = oldest_committed_index(&view, surface) {
                        if !slots[index].2 && slots.iter().any(|s| s.2) {
                            return Err(
                                "displayed a newer slot while an older submit was live".into()
                            );
                        }
                        slots.remove(index);
                    }
                }
            }
            if slots.len() > 8 {
                return Err(format!("unbounded feedback {}", slots.len()));
            }
        }
        Ok(())
    }

    #[test]
    fn submitted_frame_is_not_discarded_when_newer_commit_arrives() {
        let slots = [(7, true), (7, true)];
        assert_eq!(unshown_discard_index(&slots, 7, true), None);
        assert_eq!(oldest_committed_index(&slots, 7), Some(0));
        assert_eq!(unshown_discard_index(&slots, 7, false), Some(0));
    }

    #[test]
    fn ten_thousand_sequences_use_production_index_rules() {
        for seed in 0..10_000 {
            run(seed).unwrap_or_else(|err| panic!("seed {seed}: {err}"));
        }
    }

    /// AA.05 regression fixture: presentation targets committed content only.
    #[test]
    fn aa05_present_never_selects_uncommitted_feedback() {
        let pending = vec![(7u32, 0u64, false), (7, 0, false)];
        assert_eq!(content_committed_index(&pending, 7, 1), None);
        let mut latched = pending;
        latch_content_ids(&mut latched, 7, 1);
        assert_eq!(content_committed_index(&latched, 7, 1), Some(0));
        assert_eq!(
            latched
                .iter()
                .filter(|(id, seq, committed)| *id == 7 && *seq == 1 && *committed)
                .count(),
            2,
            "mark_committed latches every pending feedback on the surface"
        );
    }

    #[test]
    fn aa05_superseded_content_keeps_distinct_slots() {
        let mut latched = vec![(1u32, 0u64, false), (1, 0, false)];
        latch_content_ids(&mut latched, 1, 10);
        latched.push((1, 0, false));
        latch_content_ids(&mut latched, 1, 20);
        assert_eq!(content_committed_index(&latched, 1, 10), Some(0));
        assert_eq!(content_committed_index(&latched, 1, 20), Some(2));
        assert_eq!(content_committed_index(&latched, 1, 99), None);
    }
}

impl Default for PresentationState {
    fn default() -> Self {
        Self {
            feedbacks: Vec::new(),
            next_seq: 1,
            next_content: 0,
        }
    }
}

impl GlobalDispatch<wp_presentation::WpPresentation, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<wp_presentation::WpPresentation>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        let presentation = data_init.init(resource, ());
        // CLOCK_MONOTONIC = 1 on Linux/Darwin.  The protocol requires
        // clock_id to be sent before any presented event so clients
        // (notably waypipe) know which clock domain timestamps use.
        presentation.clock_id(1);
    }
}

impl Dispatch<wp_presentation::WpPresentation, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &wp_presentation::WpPresentation,
        request: wp_presentation::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wp_presentation::Request::Feedback { surface, callback } => {
                let protocol_id = surface.id().protocol_id();
                let surface_id = surface
                    .client()
                    .and_then(|client| {
                        state
                            .protocol_to_internal_surface
                            .get(&(client.id(), protocol_id))
                            .copied()
                    })
                    .or_else(|| surface.data::<u32>().copied())
                    .unwrap_or(protocol_id);

                let feedback_resource: wp_presentation_feedback::WpPresentationFeedback =
                    data_init.init(callback, ());

                state.ext.presentation.feedbacks.push(PresentationFeedback {
                    surface_id,
                    callback: feedback_resource,
                    committed: false, // Will be marked true on surface commit
                    content_seq: 0,
                    allow_tearing: false,
                });
            }
            wp_presentation::Request::Destroy => {
                let client_id = _client.id();
                state.ext.presentation.feedbacks.retain(|f| {
                    f.callback
                        .client()
                        .map(|c| c.id() != client_id)
                        .unwrap_or(false)
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<wp_presentation_feedback::WpPresentationFeedback, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &wp_presentation_feedback::WpPresentationFeedback,
        _request: wp_presentation_feedback::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
    }
}

/// Register wp_presentation global
pub fn register_presentation_time(display: &DisplayHandle) -> wayland_server::backend::GlobalId {
    display.create_global::<CompositorState, wp_presentation::WpPresentation, ()>(1, ())
}
