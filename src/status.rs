use crate::config::Mode;
use crate::scheduler::{DisplayState, Phase};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverrideMode {
    Automatic,
    Paused,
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
pub struct Status {
    pub schema_version: u8,
    pub updated_at: DateTime<Local>,
    pub mode: Mode,
    pub phase: Phase,
    pub desired: DisplayState,
    pub applied: Option<DisplayState>,
    pub target: DisplayState,
    pub progress: f64,
    pub override_mode: OverrideMode,
    pub sunrise: Option<DateTime<Local>>,
    pub sunset: Option<DateTime<Local>>,
    pub wakeup: Option<DateTime<Local>>,
    pub bedtime: Option<DateTime<Local>>,
    pub transition_start: Option<DateTime<Local>>,
    pub transition_end: Option<DateTime<Local>>,
    pub next_transition: Option<DateTime<Local>>,
    pub last_error: Option<String>,
}
