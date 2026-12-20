//! Shared CEF external message pump scheduler (`Settings { external_message_pump: 1 }`).
//!
//! `BrowserProcessHandler::on_schedule_message_pump_work` may fire from any CEF
//! thread and can even re-enter synchronously while `cef::do_message_loop_work()`
//! is executing on the UI/main thread. This state machine coalesces concurrent
//! and overlapping requests into deterministic native scheduling actions.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// Upper bound matching Chromium/CEF's `kMaxTimerDelay` so timers never wait
/// indefinitely when Chromium asks for a long idle pause.
pub const MAX_DELAY_MS: u64 = 1000 / 30;

/// What the platform host loop should do after recording a pump event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpAction {
    /// No new dispatch or timer change is required.
    Noop,
    /// Schedule immediate work on the main/UI thread (`delay_ms <= 0`).
    DispatchImmediate,
    /// Schedule (or reschedule) a main/UI-thread timer for `Duration`.
    ScheduleTimer(Duration),
    /// Cancel any outstanding timer because pumping stopped.
    CancelAll,
}

#[derive(Debug, Default)]
struct PumpState {
    active: bool,
    in_work: bool,
    immediate_queued: bool,
    timer_deadline: Option<Instant>,
    deferred_delay_ms: Option<i64>,
}

/// Thread-safe external message pump coordinator shared by macOS and Windows hosts.
pub struct ExternalMessagePump {
    state: Mutex<PumpState>,
}

impl Default for ExternalMessagePump {
    fn default() -> Self {
        Self::new()
    }
}

impl ExternalMessagePump {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(PumpState {
                active: true,
                ..Default::default()
            }),
        }
    }

    /// Record a request from `BrowserProcessHandler::on_schedule_message_pump_work`.
    pub fn schedule(&self, delay_ms: i64) -> PumpAction {
        self.schedule_at(delay_ms, Instant::now())
    }

    pub fn schedule_at(&self, delay_ms: i64, now: Instant) -> PumpAction {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.active {
            return PumpAction::Noop;
        }
        if state.in_work {
            // Defer rescheduling until the current `do_message_loop_work` returns
            // so we never re-enter CEF synchronously or spin tightly.
            state.deferred_delay_ms = Some(match state.deferred_delay_ms {
                Some(prev) => prev.min(delay_ms),
                None => delay_ms,
            });
            return PumpAction::Noop;
        }
        Self::plan_locked(&mut state, delay_ms, now)
    }

    /// Enter a main-thread work turn triggered by either immediate dispatch or timer.
    /// Returns `false` if pumping is inactive or already executing (`in_work`).
    pub fn begin_work(&self, from_timer: bool) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.active || state.in_work {
            return false;
        }
        let _ = from_timer;
        state.timer_deadline = None;
        state.immediate_queued = false;
        state.in_work = true;
        true
    }

    /// Finish a main-thread work turn after `cef::do_message_loop_work()` returns
    /// and compute the next scheduling action (if any).
    pub fn end_work(&self) -> PumpAction {
        self.end_work_at(Instant::now())
    }

    pub fn end_work_at(&self, now: Instant) -> PumpAction {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.in_work = false;
        if !state.active {
            state.immediate_queued = false;
            state.timer_deadline = None;
            state.deferred_delay_ms = None;
            return PumpAction::CancelAll;
        }
        if let Some(delay_ms) = state.deferred_delay_ms.take() {
            return Self::plan_locked(&mut state, delay_ms, now);
        }
        PumpAction::Noop
    }

    /// Disable future pump scheduling prior to `cef::shutdown()`.
    pub fn stop(&self) -> PumpAction {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.active = false;
        state.immediate_queued = false;
        state.timer_deadline = None;
        state.deferred_delay_ms = None;
        PumpAction::CancelAll
    }

    pub fn is_active(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).active
    }

    pub fn schedule_heartbeat(&self) -> PumpAction {
        self.schedule(MAX_DELAY_MS as i64)
    }

    fn plan_locked(state: &mut PumpState, delay_ms: i64, now: Instant) -> PumpAction {
        if delay_ms <= 0 {
            if state.immediate_queued {
                return PumpAction::Noop;
            }
            state.immediate_queued = true;
            // Clear any slower timer since immediate work will supersede it.
            state.timer_deadline = None;
            return PumpAction::DispatchImmediate;
        }
        if state.immediate_queued {
            // An immediate dispatch is already pending, which is strictly earlier.
            return PumpAction::Noop;
        }
        let clamped = (delay_ms as u64).clamp(1, MAX_DELAY_MS);
        let duration = Duration::from_millis(clamped);
        let target = now + duration;
        match state.timer_deadline {
            Some(existing) if existing <= target => PumpAction::Noop,
            _ => {
                state.timer_deadline = Some(target);
                PumpAction::ScheduleTimer(duration)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_immediate_requests_and_blocks_reentrancy() {
        let pump = ExternalMessagePump::new();
        let t0 = Instant::now();

        assert_eq!(pump.schedule_at(0, t0), PumpAction::DispatchImmediate);
        assert_eq!(pump.schedule_at(0, t0), PumpAction::Noop);
        assert_eq!(pump.schedule_at(16, t0), PumpAction::Noop);

        assert!(pump.begin_work(false));
        assert!(!pump.begin_work(false));
        // Re-entrant requests during work are deferred and folded to minimum delay.
        assert_eq!(pump.schedule_at(25, t0), PumpAction::Noop);
        assert_eq!(pump.schedule_at(0, t0), PumpAction::Noop);
        assert_eq!(pump.end_work_at(t0), PumpAction::DispatchImmediate);
    }

    #[test]
    fn tightens_delayed_timer_and_clamps_long_delays() {
        let pump = ExternalMessagePump::new();
        let t0 = Instant::now();

        assert_eq!(
            pump.schedule_at(500, t0),
            PumpAction::ScheduleTimer(Duration::from_millis(MAX_DELAY_MS))
        );
        // Slower timer is ignored.
        assert_eq!(pump.schedule_at(100, t0), PumpAction::Noop);
        // Earlier timer tightens deadline.
        assert_eq!(
            pump.schedule_at(8, t0),
            PumpAction::ScheduleTimer(Duration::from_millis(8))
        );
        // Immediate request overrides pending timer.
        assert_eq!(pump.schedule_at(0, t0), PumpAction::DispatchImmediate);

        assert!(pump.begin_work(false));
        assert_eq!(pump.schedule_at(12, t0), PumpAction::Noop);
        assert_eq!(
            pump.end_work_at(t0),
            PumpAction::ScheduleTimer(Duration::from_millis(12))
        );
    }

    #[test]
    fn stop_cancels_pending_and_ignores_future_schedules() {
        let pump = ExternalMessagePump::new();
        let t0 = Instant::now();
        assert_eq!(
            pump.schedule_at(10, t0),
            PumpAction::ScheduleTimer(Duration::from_millis(10))
        );
        assert_eq!(pump.stop(), PumpAction::CancelAll);
        assert!(!pump.is_active());
        assert_eq!(pump.schedule_at(0, t0), PumpAction::Noop);
        assert!(!pump.begin_work(false));
    }

    #[test]
    fn idle_work_can_schedule_a_heartbeat() {
        let pump = ExternalMessagePump::new();
        let t0 = Instant::now();

        assert_eq!(pump.schedule_at(0, t0), PumpAction::DispatchImmediate);
        assert!(pump.begin_work(false));
        assert_eq!(pump.end_work_at(t0), PumpAction::Noop);
        assert_eq!(
            pump.schedule_heartbeat(),
            PumpAction::ScheduleTimer(Duration::from_millis(MAX_DELAY_MS))
        );
        assert!(pump.begin_work(true));
        assert_eq!(pump.end_work_at(t0), PumpAction::Noop);
        assert_eq!(
            pump.schedule_heartbeat(),
            PumpAction::ScheduleTimer(Duration::from_millis(MAX_DELAY_MS))
        );
    }

    #[test]
    fn heartbeat_preserves_earlier_work_and_stays_stopped() {
        let pump = ExternalMessagePump::new();
        let now = Instant::now();

        assert_eq!(
            pump.schedule_at(4, now),
            PumpAction::ScheduleTimer(Duration::from_millis(4))
        );
        assert_eq!(pump.schedule_heartbeat(), PumpAction::Noop);
        assert_eq!(pump.schedule_at(0, now), PumpAction::DispatchImmediate);
        assert_eq!(pump.schedule_heartbeat(), PumpAction::Noop);
        assert!(pump.begin_work(false));
        assert_eq!(pump.stop(), PumpAction::CancelAll);
        assert_eq!(pump.end_work_at(now), PumpAction::CancelAll);
        assert_eq!(pump.schedule_heartbeat(), PumpAction::Noop);
    }
}
