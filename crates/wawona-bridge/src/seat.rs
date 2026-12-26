//! Bounded, exclusive pointer lease for a single producer and surface.
//! Authentication is performed by the WebSocket hub before reaching this
//! queue. No global input, raw keys, client window selection or keyboard is
//! accepted here.
use crate::{SeatAction, SeatEvent};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const MAX_PENDING: usize = 32;
const MAX_EVENTS_PER_SECOND: u16 = 240;
const IDLE_LEASE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatScope {
    pub generation: u64,
    pub surface_id: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatLease {
    pub id: u64,
    pub scope: SeatScope,
}

#[derive(Default)]
pub struct SeatQueue {
    scope: Option<SeatScope>,
    invalid_scope: bool,
    owner: Option<(u64, SeatLease)>,
    next_lease: u64,
    sequence: u64,
    pressed: bool,
    pending: VecDeque<SeatEvent>,
    last_activity: Option<Instant>,
    rate_window: Option<(Instant, u16)>,
}

impl SeatQueue {
    pub fn set_scope(&mut self, scope: SeatScope) {
        if self
            .scope
            .is_some_and(|old| old.generation != scope.generation)
        {
            // An old producer is already gone. Never replay its reset or
            // pending events into the replacement generation.
            self.clear();
        }
        if self.invalid_scope {
            return;
        }
        if self
            .scope
            .is_some_and(|old| old.surface_id != scope.surface_id)
        {
            // A single-surface producer may resize but may never switch to
            // another target under the same generation. Keep old scope for
            // its reset; no new lease until a fresh producer.
            self.revoke();
            self.invalid_scope = true;
            return;
        }
        if self.scope != Some(scope) {
            self.revoke();
            self.scope = Some(scope);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn claim(&mut self, controller: u64) -> Option<SeatLease> {
        if self.invalid_scope || self.owner.is_some() || !self.pending.is_empty() {
            return None;
        }
        let scope = self.scope?;
        if scope.generation == 0 || scope.surface_id == 0 || scope.width == 0 || scope.height == 0 {
            return None;
        }
        self.next_lease = self.next_lease.checked_add(1)?;
        self.sequence = 0;
        self.pressed = false;
        let lease = SeatLease {
            id: self.next_lease,
            scope,
        };
        self.owner = Some((controller, lease));
        let now = Instant::now();
        self.last_activity = Some(now);
        self.rate_window = Some((now, 0));
        Some(lease)
    }

    fn event(&mut self, lease: SeatLease, action: SeatAction) -> Option<SeatEvent> {
        self.sequence = self.sequence.checked_add(1)?;
        Some(SeatEvent {
            generation: lease.scope.generation,
            lease: lease.id,
            sequence: self.sequence,
            surface_id: lease.scope.surface_id,
            width: lease.scope.width,
            height: lease.scope.height,
            action,
        })
    }

    pub fn enqueue(&mut self, controller: u64, lease_id: u64, action: SeatAction) -> bool {
        let Some((owner, lease)) = self.owner else {
            return false;
        };
        if owner != controller || lease.id != lease_id || self.scope != Some(lease.scope) {
            return false;
        }
        let (x, y) = match action {
            SeatAction::Move { x, y } => (x, y),
            SeatAction::Button { x, y, pressed } if pressed != self.pressed => (x, y),
            SeatAction::Axis {
                x,
                y,
                horizontal,
                vertical,
            } if (horizontal != 0 || vertical != 0)
                && horizontal.unsigned_abs() <= 256
                && vertical.unsigned_abs() <= 256 =>
            {
                (x, y)
            }
            _ => return false,
        };
        if x >= lease.scope.width || y >= lease.scope.height {
            return false;
        }
        let now = Instant::now();
        let (start, count) = self.rate_window.unwrap_or((now, 0));
        let count = if now.duration_since(start) >= Duration::from_secs(1) {
            self.rate_window = Some((now, 1));
            1
        } else {
            let count = count.saturating_add(1);
            self.rate_window = Some((start, count));
            count
        };
        if count > MAX_EVENTS_PER_SECOND {
            self.revoke();
            return false;
        }
        self.last_activity = Some(now);
        // Coalesce only adjacent movement. Never discard a button transition.
        if matches!(action, SeatAction::Move { .. })
            && self
                .pending
                .back()
                .is_some_and(|e| matches!(e.action, SeatAction::Move { .. }))
        {
            self.pending.pop_back();
        }
        if self.pending.len() >= MAX_PENDING {
            self.revoke(); // overflow fails closed; guest observes explicit reset
            return false;
        }
        let Some(event) = self.event(lease, action) else {
            self.revoke();
            return false;
        };
        if let SeatAction::Button { pressed, .. } = action {
            self.pressed = pressed;
        }
        self.pending.push_back(event);
        true
    }

    pub fn release(&mut self, controller: u64) {
        if self.owner.is_some_and(|(owner, _)| owner == controller) {
            self.revoke();
        }
    }

    pub fn revoke(&mut self) {
        if let Some((_, lease)) = self.owner.take() {
            self.pending.clear();
            if let Some(event) = self.event(lease, SeatAction::Reset) {
                self.pending.push_back(event);
            }
            self.pressed = false;
            self.last_activity = None;
            self.rate_window = None;
        }
    }

    pub fn poll(&mut self, generation: u64) -> Option<SeatEvent> {
        if self.scope?.generation != generation {
            return None;
        }
        if self
            .last_activity
            .is_some_and(|t| t.elapsed() >= IDLE_LEASE)
        {
            self.revoke();
        }
        self.pending.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scope() -> SeatScope {
        SeatScope {
            generation: 1,
            surface_id: 5,
            width: 100,
            height: 80,
        }
    }
    #[test]
    fn exclusive_generation_scoped_pointer_lease() {
        let mut q = SeatQueue::default();
        assert!(q.claim(10).is_none());
        q.set_scope(scope());
        let l = q.claim(10).unwrap();
        assert!(q.claim(20).is_none());
        let press = SeatAction::Button {
            x: 1,
            y: 2,
            pressed: true,
        };
        assert!(!q.enqueue(20, l.id, press));
        assert!(!q.enqueue(10, l.id + 1, press));
        assert!(!q.enqueue(10, l.id, SeatAction::Move { x: 100, y: 80 }));
        assert!(q.enqueue(10, l.id, press));
        assert!(!q.enqueue(10, l.id, press));
        assert!(q.poll(2).is_none());
        assert_eq!(q.poll(1).unwrap().action, press);
        q.release(20);
        assert!(q.poll(1).is_none());
        q.release(10);
        assert!(q.claim(20).is_none());
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Reset);
        let next = q.claim(20).unwrap();
        assert!(next.id > l.id);
        assert!(!q.enqueue(10, l.id, press));
    }
    #[test]
    fn move_coalescing_and_button_overflow_revoke() {
        let mut q = SeatQueue::default();
        q.set_scope(scope());
        let l = q.claim(1).unwrap();
        for x in 0..100 {
            assert!(q.enqueue(1, l.id, SeatAction::Move { x, y: 0 }));
        }
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Move { x: 99, y: 0 });
        for i in 0..MAX_PENDING {
            assert!(q.enqueue(
                1,
                l.id,
                SeatAction::Button {
                    x: 1,
                    y: 1,
                    pressed: i % 2 == 0
                }
            ));
        }
        assert!(!q.enqueue(
            1,
            l.id,
            SeatAction::Button {
                x: 1,
                y: 1,
                pressed: true
            }
        ));
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Reset);
        assert!(q.poll(1).is_none());
    }
    #[test]
    fn producer_replacement_drops_all_old_events() {
        let mut q = SeatQueue::default();
        q.set_scope(scope());
        let l = q.claim(1).unwrap();
        assert!(q.enqueue(
            1,
            l.id,
            SeatAction::Button {
                x: 1,
                y: 1,
                pressed: true
            }
        ));
        q.set_scope(SeatScope {
            generation: 2,
            ..scope()
        });
        assert!(q.poll(1).is_none());
        assert!(q.poll(2).is_none());
        assert_eq!(q.claim(2).unwrap().scope.generation, 2);
    }
    #[test]
    fn surface_switch_within_generation_revokes_permanently() {
        let mut q = SeatQueue::default();
        q.set_scope(scope());
        let l = q.claim(1).unwrap();
        assert!(q.enqueue(
            1,
            l.id,
            SeatAction::Button {
                x: 1,
                y: 1,
                pressed: true
            }
        ));
        q.set_scope(SeatScope {
            surface_id: 9,
            ..scope()
        });
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Reset);
        q.set_scope(scope());
        assert!(q.claim(1).is_none());
        q.set_scope(SeatScope {
            generation: 2,
            surface_id: 9,
            ..scope()
        });
        assert!(q.claim(2).is_some());
    }

    #[test]
    fn scroll_coordinates_deltas_and_controller_are_bounded() {
        let mut q = SeatQueue::default();
        q.set_scope(scope());
        let l = q.claim(1).unwrap();
        let axis = |horizontal, vertical| SeatAction::Axis {
            x: 1,
            y: 1,
            horizontal,
            vertical,
        };
        assert!(!q.enqueue(2, l.id, axis(0, 1)));
        assert!(!q.enqueue(1, l.id, axis(0, 0)));
        assert!(!q.enqueue(1, l.id, axis(i16::MIN, 0)));
        assert!(!q.enqueue(1, l.id, axis(0, 257)));
        assert!(!q.enqueue(
            1,
            l.id,
            SeatAction::Axis {
                x: 100,
                y: 1,
                horizontal: 1,
                vertical: 0
            }
        ));
        assert!(q.enqueue(1, l.id, axis(12, -40)));
        assert_eq!(q.poll(1).unwrap().action, axis(12, -40));
        q.release(1);
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Reset);
        assert!(!q.enqueue(1, l.id, axis(1, 1)));
    }

    #[test]
    fn idle_and_rate_limit_release_the_pointer() {
        let mut q = SeatQueue::default();
        q.set_scope(scope());
        let l = q.claim(1).unwrap();
        for _ in 0..MAX_EVENTS_PER_SECOND {
            assert!(q.enqueue(1, l.id, SeatAction::Move { x: 1, y: 1 }));
        }
        assert!(!q.enqueue(1, l.id, SeatAction::Move { x: 1, y: 1 }));
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Reset);
        let l = q.claim(1).unwrap();
        assert!(q.enqueue(
            1,
            l.id,
            SeatAction::Button {
                x: 1,
                y: 1,
                pressed: true
            }
        ));
        q.last_activity = Some(Instant::now() - IDLE_LEASE);
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Reset);
    }

    #[test]
    fn geometry_change_resets_before_new_controller() {
        let mut q = SeatQueue::default();
        q.set_scope(scope());
        let old = q.claim(1).unwrap();
        q.set_scope(SeatScope {
            width: 200,
            ..scope()
        });
        assert!(q.claim(1).is_none());
        assert!(!q.enqueue(1, old.id, SeatAction::Move { x: 1, y: 1 }));
        assert_eq!(q.poll(1).unwrap().action, SeatAction::Reset);
        assert_eq!(q.claim(2).unwrap().scope.width, 200);
    }
}
