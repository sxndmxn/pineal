use crate::config::Mode;
use crate::scheduler::{DisplayState, Phase};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Identifies automatic, paused, or explicit manual control.
pub enum OverrideMode {
    /// The display follows the automatic schedule.
    Automatic,
    /// The display holds the state current when pause was requested.
    Paused,
    /// The display holds an explicit day, night, or custom state.
    Manual,
}

impl fmt::Display for OverrideMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Automatic => "automatic",
            Self::Paused => "paused",
            Self::Manual => "manual",
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Versioned daemon state published to JSON and control clients.
pub struct Status {
    /// Version of the serialized status contract.
    pub schema_version: u8,
    /// Wall-clock instant when this status was evaluated.
    pub updated_at: DateTime<Local>,
    /// Configured scheduling mode.
    pub mode: Mode,
    /// Current automatic schedule phase.
    pub phase: Phase,
    /// State currently requested by automatic or override selection.
    pub desired: DisplayState,
    /// Most recent state successfully applied to the display.
    pub applied: Option<DisplayState>,
    /// Stable endpoint of the current phase, adjusted for overrides.
    pub target: DisplayState,
    /// Normalized active-transition progress, or `1.0` in a stable phase.
    pub progress: f64,
    /// Active automatic or manual control mode.
    pub override_mode: OverrideMode,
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
    /// Next transition start after the updated instant.
    pub next_transition: Option<DateTime<Local>>,
    /// Most recent display-write error awaiting a successful retry.
    pub last_error: Option<String>,
}
