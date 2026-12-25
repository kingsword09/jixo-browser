use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

pub const MAX_DELAY_MS: u64 = 1000 / 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpAction {
    Noop,
    DispatchImmediate,
    ScheduleTimer(Duration),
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

    pub fn schedule(&self, delay_ms: i64) -> PumpAction {
        self.schedule_at(delay_ms, Instant::now())
    }

    pub fn schedule_at(&self, delay_ms: i64, now: Instant) -> PumpAction {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.active {
            return PumpAction::Noop;
        }
        if state.in_work {
            state.deferred_delay_ms = Some(match state.deferred_delay_ms {
                Some(prev) => prev.min(delay_ms),
                None => delay_ms,
            });
            return PumpAction::Noop;
        }
        Self::plan_locked(&mut state, delay_ms, now)
    }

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
            state.timer_deadline = None;
            return PumpAction::DispatchImmediate;
        }
        if state.immediate_queued {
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
        assert_eq!(pump.schedule_at(100, t0), PumpAction::Noop);
        assert_eq!(
            pump.schedule_at(8, t0),
            PumpAction::ScheduleTimer(Duration::from_millis(8))
        );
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
