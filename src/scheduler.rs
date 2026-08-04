use crate::config::{Anchor, Config, LightLevels, Mode};
use crate::transition;
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::fmt;
use sunrise::{Coordinates, SolarDay, SolarEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
/// Complete monitor state managed and applied by Circadian+.
pub struct DisplayState {
    /// VCP brightness (`10`) value.
    pub brightness: u16,
    /// VCP green gain (`18`) value.
    pub green: u16,
    /// VCP blue gain (`1A`) value.
    pub blue: u16,
}

impl From<LightLevels> for DisplayState {
    fn from(levels: LightLevels) -> Self {
        Self {
            brightness: levels.brightness,
            green: levels.green,
            blue: levels.blue,
        }
    }
}

impl fmt::Display for DisplayState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "brightness={} green={} blue={}",
            self.brightness, self.green, self.blue
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Current stable or transitioning schedule phase.
pub enum Phase {
    /// Stable configured daylight state.
    Day,
    /// Evening transition toward the configured nighttime state.
    TransitioningToNight,
    /// Stable configured nighttime state.
    Night,
    /// Morning transition toward the configured daylight state.
    TransitioningToDay,
}

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Day => "day",
            Self::TransitioningToNight => "transitioning_to_night",
            Self::Night => "night",
            Self::TransitioningToDay => "transitioning_to_day",
        })
    }
}

#[derive(Debug, Clone, Serialize)]
/// Complete automatic schedule calculation for one wall-clock instant.
pub struct ScheduleSnapshot {
    /// Stable or transitioning phase.
    pub phase: Phase,
    /// Display state desired at the sampled instant.
    pub desired: DisplayState,
    /// Stable endpoint of the active phase or transition.
    pub target: DisplayState,
    /// Normalized active-transition progress, or `1.0` in a stable phase.
    pub progress: f64,
    /// Sunrise for automatic mode, when available.
    pub sunrise: Option<DateTime<Local>>,
    /// Sunset for automatic mode, when available.
    pub sunset: Option<DateTime<Local>>,
    /// Morning wall-clock event for fixed mode, when available.
    pub wakeup: Option<DateTime<Local>>,
    /// Evening wall-clock event for fixed mode, when available.
    pub bedtime: Option<DateTime<Local>>,
    /// Beginning of the active transition, when transitioning.
    pub transition_start: Option<DateTime<Local>>,
    /// End of the active transition, when transitioning.
    pub transition_end: Option<DateTime<Local>>,
    /// Next transition start after the sampled instant.
    pub next_transition: Option<DateTime<Local>>,
}

#[derive(Debug)]
/// Failure to validate or evaluate a schedule.
pub struct ScheduleError(String);

impl ScheduleError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ScheduleError {}

/// Deterministically maps wall-clock instants to automatic display states.
pub struct Scheduler {
    config: Config,
    coordinates: Option<Coordinates>,
    wakeup: Option<NaiveTime>,
    bedtime: Option<NaiveTime>,
}

impl Scheduler {
    /// Build a validated scheduler from configuration.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid mode-specific schedule inputs.
    pub fn new(config: Config) -> Result<Self, ScheduleError> {
        config
            .validate()
            .map_err(|error| ScheduleError::new(error.to_string()))?;
        let (coordinates, wakeup, bedtime) = match config.mode {
            Mode::Auto => {
                let location = config
                    .location
                    .as_ref()
                    .ok_or_else(|| ScheduleError::new("auto mode requires a location"))?;
                let coordinates = Coordinates::new(location.latitude, location.longitude)
                    .ok_or_else(|| ScheduleError::new("invalid coordinates"))?;
                (Some(coordinates), None, None)
            }
            Mode::Fixed => (
                None,
                Some(parse_time("wakeup", &config.schedule.wakeup)?),
                Some(parse_time("bedtime", &config.schedule.bedtime)?),
            ),
        };
        if matches!((wakeup, bedtime), (Some(morning), Some(evening)) if morning >= evening) {
            return Err(ScheduleError::new(
                "fixed wakeup must be earlier than bedtime on the same day",
            ));
        }
        Ok(Self {
            config,
            coordinates,
            wakeup,
            bedtime,
        })
    }

    #[must_use]
    /// Return the validated configuration used by this scheduler.
    pub const fn config(&self) -> &Config {
        &self.config
    }

    /// Derive the complete automatic display state at one wall-clock instant.
    ///
    /// # Errors
    ///
    /// Returns an error for nonexistent local or solar events and overlapping
    /// transition windows.
    pub fn snapshot(&self, now: DateTime<Local>) -> Result<ScheduleSnapshot, ScheduleError> {
        let today = self.events_for_date(now.date_naive())?;
        let mut windows = Vec::with_capacity(6);
        for date in surrounding_dates(now.date_naive())? {
            let events = self.events_for_date(date)?;
            windows.push(self.window(events.morning, Direction::Morning));
            windows.push(self.window(events.evening, Direction::Evening));
        }
        windows.sort_by_key(|window| window.start);
        if windows
            .windows(2)
            .any(|pair| pair[0].start < pair[0].end && pair[0].end > pair[1].start)
        {
            return Err(ScheduleError::new(
                "morning and evening transition windows overlap; shorten the duration",
            ));
        }

        let active: Vec<&TransitionWindow> = windows
            .iter()
            .filter(|window| window.contains(now))
            .collect();
        let next_transition = windows
            .iter()
            .filter(|window| window.start > now)
            .map(|window| window.start)
            .min();

        let metadata = match self.config.mode {
            Mode::Auto => EventMetadata {
                sunrise: Some(today.morning),
                sunset: Some(today.evening),
                wakeup: None,
                bedtime: None,
            },
            Mode::Fixed => EventMetadata {
                sunrise: None,
                sunset: None,
                wakeup: Some(today.morning),
                bedtime: Some(today.evening),
            },
        };

        if let Some(window) = active.first() {
            return Ok(self.transition_snapshot(now, window, metadata, next_transition));
        }

        let day = now >= today.morning && now < today.evening;
        let desired = if day {
            self.config.day.into()
        } else {
            self.config.night.into()
        };
        Ok(ScheduleSnapshot {
            phase: if day { Phase::Day } else { Phase::Night },
            desired,
            target: desired,
            progress: 1.0,
            sunrise: metadata.sunrise,
            sunset: metadata.sunset,
            wakeup: metadata.wakeup,
            bedtime: metadata.bedtime,
            transition_start: None,
            transition_end: None,
            next_transition,
        })
    }

    fn transition_snapshot(
        &self,
        now: DateTime<Local>,
        window: &TransitionWindow,
        metadata: EventMetadata,
        next_transition: Option<DateTime<Local>>,
    ) -> ScheduleSnapshot {
        let elapsed = now
            .signed_duration_since(window.start)
            .to_std()
            .map_or(0.0, |duration| duration.as_secs_f64());
        let duration = window
            .end
            .signed_duration_since(window.start)
            .to_std()
            .map_or(0.0, |duration| duration.as_secs_f64());
        let progress = if duration <= 0.0 {
            1.0
        } else {
            (elapsed / duration).clamp(0.0, 1.0)
        };

        let (phase, desired, target) = match window.direction {
            Direction::Morning => (
                Phase::TransitioningToDay,
                interpolate_state(
                    self.config.night,
                    self.config.day,
                    progress,
                    &self.config.transition.easing,
                ),
                self.config.day.into(),
            ),
            Direction::Evening => (
                Phase::TransitioningToNight,
                interpolate_state(
                    self.config.day,
                    self.config.night,
                    progress,
                    &self.config.transition.easing,
                ),
                self.config.night.into(),
            ),
        };

        ScheduleSnapshot {
            phase,
            desired,
            target,
            progress,
            sunrise: metadata.sunrise,
            sunset: metadata.sunset,
            wakeup: metadata.wakeup,
            bedtime: metadata.bedtime,
            transition_start: Some(window.start),
            transition_end: Some(window.end),
            next_transition,
        }
    }

    fn window(&self, event: DateTime<Local>, direction: Direction) -> TransitionWindow {
        let duration = Duration::minutes(i64::from(self.config.transition.duration_minutes));
        let anchor = match direction {
            Direction::Morning => self.config.transition.morning_anchor,
            Direction::Evening => self.config.transition.evening_anchor,
        };
        let start = match anchor {
            Anchor::Start => event,
            Anchor::Center => event - Duration::seconds(duration.num_seconds() / 2),
            Anchor::End => event - duration,
        };
        TransitionWindow {
            start,
            end: start + duration,
            direction,
        }
    }

    fn events_for_date(&self, date: NaiveDate) -> Result<DailyEvents, ScheduleError> {
        match self.config.mode {
            Mode::Auto => {
                let coordinates = self
                    .coordinates
                    .ok_or_else(|| ScheduleError::new("auto mode has no coordinates"))?;
                solar_events(coordinates, date)
            }
            Mode::Fixed => {
                let wakeup = self
                    .wakeup
                    .ok_or_else(|| ScheduleError::new("fixed mode has no wakeup time"))?;
                let bedtime = self
                    .bedtime
                    .ok_or_else(|| ScheduleError::new("fixed mode has no bedtime time"))?;
                let morning = local_datetime(date, wakeup)?;
                let evening = local_datetime(date, bedtime)?;
                if morning >= evening {
                    return Err(ScheduleError::new(
                        "fixed wakeup must be earlier than bedtime on the same day",
                    ));
                }
                Ok(DailyEvents { morning, evening })
            }
        }
    }
}

fn interpolate_state(
    start: LightLevels,
    end: LightLevels,
    progress: f64,
    easing: &str,
) -> DisplayState {
    DisplayState {
        brightness: transition::interpolate(start.brightness, end.brightness, progress, easing),
        green: transition::interpolate(start.green, end.green, progress, easing),
        blue: transition::interpolate(start.blue, end.blue, progress, easing),
    }
}

#[derive(Clone, Copy)]
struct EventMetadata {
    sunrise: Option<DateTime<Local>>,
    sunset: Option<DateTime<Local>>,
    wakeup: Option<DateTime<Local>>,
    bedtime: Option<DateTime<Local>>,
}

#[derive(Clone, Copy)]
struct DailyEvents {
    morning: DateTime<Local>,
    evening: DateTime<Local>,
}

#[derive(Clone, Copy)]
enum Direction {
    Morning,
    Evening,
}

struct TransitionWindow {
    start: DateTime<Local>,
    end: DateTime<Local>,
    direction: Direction,
}

impl TransitionWindow {
    fn contains(&self, now: DateTime<Local>) -> bool {
        self.start < self.end && now >= self.start && now < self.end
    }
}

fn parse_time(label: &str, value: &str) -> Result<NaiveTime, ScheduleError> {
    NaiveTime::parse_from_str(value, "%H:%M")
        .map_err(|error| ScheduleError::new(format!("invalid {label} time {value:?}: {error}")))
}

fn solar_events(coordinates: Coordinates, date: NaiveDate) -> Result<DailyEvents, ScheduleError> {
    let solar_day = SolarDay::new(coordinates, date);
    let morning = solar_day
        .event_time(SolarEvent::Sunrise)
        .with_timezone(&Local);
    let evening = solar_day
        .event_time(SolarEvent::Sunset)
        .with_timezone(&Local);
    let noon = local_datetime(
        date,
        NaiveTime::from_hms_opt(12, 0, 0)
            .ok_or_else(|| ScheduleError::new("cannot construct local noon"))?,
    )?;
    let plausible =
        |event: DateTime<Local>| event.signed_duration_since(noon).num_hours().abs() <= 36;
    if !plausible(morning) || !plausible(evening) || morning >= evening {
        return Err(ScheduleError::new(format!(
            "sunrise or sunset does not occur on {date} at these coordinates"
        )));
    }
    Ok(DailyEvents { morning, evening })
}

fn local_datetime(date: NaiveDate, time: NaiveTime) -> Result<DateTime<Local>, ScheduleError> {
    let value = Local.from_local_datetime(&date.and_time(time));
    value
        .single()
        .or_else(|| value.earliest())
        .or_else(|| value.latest())
        .ok_or_else(|| ScheduleError::new(format!("local time {date} {time} does not exist")))
}

fn surrounding_dates(date: NaiveDate) -> Result<[NaiveDate; 3], ScheduleError> {
    let previous = date
        .pred_opt()
        .ok_or_else(|| ScheduleError::new("date has no predecessor"))?;
    let next = date
        .succ_opt()
        .ok_or_else(|| ScheduleError::new("date has no successor"))?;
    Ok([previous, date, next])
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::field_reassign_with_default,
        reason = "tests use fixed valid fixtures"
    )]

    use super::*;
    use crate::config::{Location, Mode};
    use chrono::TimeZone;

    fn fixed_config() -> Config {
        let mut config = Config::default();
        config.mode = Mode::Fixed;
        config.transition.duration_minutes = 120;
        config.transition.morning_anchor = Anchor::End;
        config.transition.evening_anchor = Anchor::Start;
        config
    }

    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 8, 1, hour, minute, 0)
            .single()
            .expect("valid local fixture")
    }

    #[test]
    fn stable_day_uses_daylight_levels() {
        let scheduler = Scheduler::new(fixed_config()).expect("valid scheduler");
        let snapshot = scheduler.snapshot(at(12, 0)).expect("valid snapshot");
        assert_eq!(snapshot.phase, Phase::Day);
        assert_eq!(snapshot.desired, fixed_config().day.into());
    }

    #[test]
    fn evening_starts_at_bedtime_and_finishes_two_hours_later() {
        let scheduler = Scheduler::new(fixed_config()).expect("valid scheduler");
        let start = scheduler.snapshot(at(22, 0)).expect("valid snapshot");
        assert_eq!(start.phase, Phase::TransitioningToNight);
        assert_eq!(start.desired, fixed_config().day.into());

        let midpoint = scheduler.snapshot(at(23, 0)).expect("valid snapshot");
        assert_eq!(
            midpoint.desired,
            DisplayState {
                brightness: 28,
                green: 50,
                blue: 50,
            }
        );
    }

    #[test]
    fn morning_finishes_at_wakeup() {
        let scheduler = Scheduler::new(fixed_config()).expect("valid scheduler");
        let midpoint = scheduler.snapshot(at(6, 0)).expect("valid snapshot");
        assert_eq!(midpoint.phase, Phase::TransitioningToDay);
        assert_eq!(
            midpoint.desired,
            DisplayState {
                brightness: 28,
                green: 50,
                blue: 50,
            }
        );
        let end = scheduler.snapshot(at(7, 0)).expect("valid snapshot");
        assert_eq!(end.desired, fixed_config().day.into());
    }

    #[test]
    fn centered_anchor_straddles_event() {
        let mut config = fixed_config();
        config.transition.evening_anchor = Anchor::Center;
        let scheduler = Scheduler::new(config).expect("valid scheduler");
        let snapshot = scheduler.snapshot(at(22, 0)).expect("valid snapshot");
        assert_eq!(
            snapshot.desired,
            DisplayState {
                brightness: 28,
                green: 50,
                blue: 50,
            }
        );
    }

    #[test]
    fn wall_clock_jump_recomputes_absolute_night_state() {
        let scheduler = Scheduler::new(fixed_config()).expect("valid scheduler");
        assert_eq!(
            scheduler.snapshot(at(12, 0)).expect("day").desired,
            fixed_config().day.into()
        );
        let after_window = Local
            .with_ymd_and_hms(2026, 8, 2, 1, 0, 0)
            .single()
            .expect("valid local fixture");
        assert_eq!(
            scheduler.snapshot(after_window).expect("night").desired,
            fixed_config().night.into()
        );
    }

    #[test]
    fn polar_day_without_events_is_reported() {
        let mut config = Config::default();
        config.location = Some(Location {
            latitude: 90.0,
            longitude: 0.0,
        });
        let scheduler = Scheduler::new(config).expect("coordinates are valid");
        assert!(scheduler.snapshot(at(12, 0)).is_err());
    }

    #[test]
    fn overlapping_windows_are_rejected() {
        let mut config = fixed_config();
        config.schedule.bedtime = "10:00".to_string();
        config.transition.duration_minutes = 720;
        config.transition.evening_anchor = Anchor::Center;
        let scheduler = Scheduler::new(config).expect("valid scheduler inputs");
        assert!(scheduler.snapshot(at(6, 0)).is_err());
    }
}
