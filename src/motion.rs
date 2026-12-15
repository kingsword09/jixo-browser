//! Per-window intent while AppKit owns the animation and reports completion.
#[derive(Default)]
pub struct Motion {
    minimize_id: u64,
    minimizing: bool,
    fullscreen: Option<Transition>,
}

struct Transition {
    destination: bool,
    requested: bool,
}

impl Motion {
    pub fn begin_minimize(&mut self) -> Option<u64> {
        if self.minimizing || self.fullscreen.is_some() {
            return None;
        }
        self.minimize_id = self.minimize_id.wrapping_add(1);
        self.minimizing = true;
        Some(self.minimize_id)
    }

    pub fn restore(&mut self) -> bool {
        std::mem::take(&mut self.minimizing)
    }

    pub fn pending_minimize(&self, id: u64) -> bool {
        self.minimizing && self.minimize_id == id
    }

    pub fn finish_minimize(&mut self, id: u64) -> bool {
        self.minimize_id == id && std::mem::take(&mut self.minimizing)
    }

    pub fn transitioning(&self) -> bool {
        self.fullscreen.is_some()
    }

    // A style mask can change before the animation finishes. While busy,
    // toggle the last intent, regardless of the current mask.
    pub fn toggle(&mut self, current: bool) -> Option<bool> {
        if let Some(state) = &mut self.fullscreen {
            state.requested = !state.requested;
            return None;
        }
        if self.minimizing {
            return None;
        }
        self.native_start(!current);
        Some(!current)
    }

    pub fn native_start(&mut self, destination: bool) {
        self.fullscreen.get_or_insert(Transition {
            destination,
            requested: destination,
        });
    }

    pub fn native_end(&mut self, current: bool) -> Option<bool> {
        let state = self.fullscreen.take()?;
        // Do not fight the OS if a Space change was rejected or cancelled.
        if current == state.destination && current != state.requested {
            return self.toggle(current);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_minimize_cannot_retire_a_new_request() {
        let mut window = Motion::default();
        let first = window.begin_minimize().unwrap();
        assert_eq!(window.begin_minimize(), None);
        assert!(window.restore());
        assert!(!window.pending_minimize(first));
        let second = window.begin_minimize().unwrap();
        assert!(!window.finish_minimize(first));
        assert!(window.finish_minimize(second));
        assert!(!window.finish_minimize(second));
    }

    #[test]
    fn toggles_are_serialized_through_completion() {
        for start in [false, true] {
            for count in 1..=8 {
                let mut window = Motion::default();
                assert_eq!(window.toggle(start), Some(!start));
                window.native_start(!start);
                for index in 1..count {
                    assert_eq!(window.toggle(index % 2 == 0), None);
                }
                assert_eq!(window.begin_minimize(), None);
                let reverse = window.native_end(!start);
                assert_eq!(reverse, (count % 2 == 0).then_some(start));
                assert_eq!(window.native_end(start), None);
                assert!(!window.transitioning());
            }
        }
    }

    #[test]
    fn native_green_button_and_cancel_are_local_to_one_window() {
        let mut first = Motion::default();
        let mut second = Motion::default();
        first.native_start(true);
        assert_eq!(first.toggle(true), None);
        assert_eq!(second.toggle(false), Some(true));
        assert_eq!(first.native_end(false), None);
        assert!(!first.transitioning());
        assert!(second.transitioning());
    }
}
