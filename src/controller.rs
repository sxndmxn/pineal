use crate::config::validate_temperature;
use crate::hyprctl::DisplayDriver;
use crate::protocol::ControlRequest;
use crate::scheduler::{DisplayState, Scheduler};
use crate::status::{OverrideMode, Status};
use chrono::{DateTime, Local};
use std::fmt;

pub struct Controller<D> {
    scheduler: Scheduler,
    driver: D,
    override_mode: OverrideMode,
    override_state: Option<DisplayState>,
    applied: Option<DisplayState>,
    last_error: Option<String>,
}

impl<D: DisplayDriver> Controller<D> {
    #[must_use]
    pub const fn new(scheduler: Scheduler, driver: D) -> Self {
        Self {
            scheduler,
            driver,
            override_mode: OverrideMode::Automatic,
            override_state: None,
            applied: None,
            last_error: None,
        }
    }

    /// Recompute and, when needed, apply the state for `now`.
    ///
    /// # Errors
    ///
    /// Returns an error when the schedule cannot be evaluated.
    pub fn evaluate(&mut self, now: DateTime<Local>) -> Result<Status, ControllerError> {
        let snapshot = self
            .scheduler
            .snapshot(now)
            .map_err(|error| ControllerError::new(error.to_string()))?;
        let desired = self.override_state.unwrap_or(snapshot.desired);
        if self.applied != Some(desired) || self.last_error.is_some() {
            match self.driver.apply(desired) {
                Ok(()) => {
                    self.applied = Some(desired);
                    self.last_error = None;
                }
                Err(error) => self.last_error = Some(error.to_string()),
            }
        }
        Ok(self.make_status(now, &snapshot, desired))
    }

    /// Return current controller status without changing the display.
    ///
    /// # Errors
    ///
    /// Returns an error when the schedule cannot be evaluated.
    pub fn status(&self, now: DateTime<Local>) -> Result<Status, ControllerError> {
        let snapshot = self
            .scheduler
            .snapshot(now)
            .map_err(|error| ControllerError::new(error.to_string()))?;
        let desired = self.override_state.unwrap_or(snapshot.desired);
        Ok(self.make_status(now, &snapshot, desired))
    }

    /// Apply a control request and return the resulting status.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid input or an unevaluable schedule.
    pub fn handle(
        &mut self,
        request: ControlRequest,
        now: DateTime<Local>,
    ) -> Result<Status, ControllerError> {
        match request {
            ControlRequest::Status => self.status(now),
            ControlRequest::Pause => {
                let current = self.evaluate(now)?;
                self.override_mode = OverrideMode::Paused;
                self.override_state = current.applied.or(Some(current.desired));
                self.evaluate(now)
            }
            ControlRequest::Resume => {
                self.override_mode = OverrideMode::Automatic;
                self.override_state = None;
                self.evaluate(now)
            }
            ControlRequest::Identity => {
                self.override_mode = OverrideMode::Manual;
                self.override_state = Some(DisplayState::Identity);
                self.evaluate(now)
            }
            ControlRequest::SetTemperature(kelvin) => {
                validate_temperature("temperature", kelvin)
                    .map_err(|error| ControllerError::new(error.to_string()))?;
                self.override_mode = OverrideMode::Manual;
                self.override_state = Some(DisplayState::Temperature { kelvin });
                self.evaluate(now)
            }
        }
    }

    fn make_status(
        &self,
        now: DateTime<Local>,
        snapshot: &crate::scheduler::ScheduleSnapshot,
        desired: DisplayState,
    ) -> Status {
        let target = if self.override_state.is_some() {
            desired
        } else {
            snapshot.target
        };
        Status {
            schema_version: 1,
            updated_at: now,
            mode: self.scheduler.config().mode,
            phase: snapshot.phase,
            desired,
            target,
            applied: self.applied,
            progress: snapshot.progress,
            override_mode: self.override_mode,
            sunrise: snapshot.sunrise,
            sunset: snapshot.sunset,
            wakeup: snapshot.wakeup,
            bedtime: snapshot.bedtime,
            transition_start: snapshot.transition_start,
            transition_end: snapshot.transition_end,
            next_transition: snapshot.next_transition,
            last_error: self.last_error.clone(),
        }
    }
}

#[derive(Debug)]
pub struct ControllerError(String);

impl ControllerError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ControllerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ControllerError {}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::field_reassign_with_default,
        reason = "tests use fixed fixtures and isolated state mutation"
    )]

    use super::*;
    use crate::config::{Config, Mode};
    use crate::hyprctl::DriverError;
    use chrono::TimeZone;

    #[derive(Default)]
    struct MockDriver {
        attempts: Vec<DisplayState>,
        fail_next: bool,
    }

    impl DisplayDriver for MockDriver {
        fn apply(&mut self, state: DisplayState) -> Result<(), DriverError> {
            self.attempts.push(state);
            if self.fail_next {
                self.fail_next = false;
                Err(DriverError::new("socket unavailable"))
            } else {
                Ok(())
            }
        }
    }

    fn controller(driver: MockDriver) -> Controller<MockDriver> {
        let mut config = Config::default();
        config.mode = Mode::Fixed;
        Controller::new(Scheduler::new(config).expect("valid scheduler"), driver)
    }

    fn noon() -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 8, 1, 12, 0, 0)
            .single()
            .expect("valid local fixture")
    }

    #[test]
    fn stable_day_applies_identity() {
        let mut controller = controller(MockDriver::default());
        let status = controller.evaluate(noon()).expect("evaluation succeeds");
        assert_eq!(status.applied, Some(DisplayState::Identity));
    }

    #[test]
    fn failed_apply_is_retried_on_next_evaluation() {
        let driver = MockDriver {
            fail_next: true,
            ..MockDriver::default()
        };
        let mut controller = controller(driver);
        let first = controller.evaluate(noon()).expect("evaluation succeeds");
        assert!(first.last_error.is_some());
        assert_eq!(first.applied, None);
        let second = controller.evaluate(noon()).expect("retry succeeds");
        assert_eq!(second.applied, Some(DisplayState::Identity));
        assert!(second.last_error.is_none());
    }

    #[test]
    fn manual_state_persists_until_resume() {
        let mut controller = controller(MockDriver::default());
        let manual = controller
            .handle(ControlRequest::SetTemperature(3000), noon())
            .expect("manual command succeeds");
        assert_eq!(manual.override_mode, OverrideMode::Manual);
        assert_eq!(
            manual.applied,
            Some(DisplayState::Temperature { kelvin: 3000 })
        );
        let still_manual = controller.evaluate(noon()).expect("evaluation succeeds");
        assert_eq!(
            still_manual.applied,
            Some(DisplayState::Temperature { kelvin: 3000 })
        );
        let resumed = controller
            .handle(ControlRequest::Resume, noon())
            .expect("resume succeeds");
        assert_eq!(resumed.applied, Some(DisplayState::Identity));
    }

    #[test]
    fn pause_holds_current_state() {
        let mut controller = controller(MockDriver::default());
        controller.evaluate(noon()).expect("evaluation succeeds");
        let paused = controller
            .handle(ControlRequest::Pause, noon())
            .expect("pause succeeds");
        assert_eq!(paused.override_mode, OverrideMode::Paused);
        assert_eq!(paused.applied, Some(DisplayState::Identity));
    }
}
