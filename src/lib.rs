//! Reusable scheduling, control, and daemon primitives for Circadian+.
//!
//! The crate keeps configuration, scheduling, display I/O, and local control
//! transport separate. Most consumers can build a [`Scheduler`] for previews,
//! a [`Controller`] with a custom [`DisplayDriver`], or use [`send_control`] to
//! communicate with a running daemon.

mod config;
mod controller;
mod daemon;
mod ddcutil;
mod protocol;
mod scheduler;
mod status;
mod transition;

pub use config::{
    expand_path, find_config, Anchor, Config, ConfigError, Daemon as DaemonConfig, LightLevels,
    Location, Mode, Monitor, Schedule, Transition,
};
pub use controller::{ControlCommand, Controller, ControllerError};
pub use daemon::{control_socket_path, run as run_daemon, DaemonError};
pub use ddcutil::{DdcutilDriver, DisplayDriver, DriverError};
pub use protocol::{send_control, ProtocolError};
pub use scheduler::{DisplayState, Phase, ScheduleError, ScheduleSnapshot, Scheduler};
pub use status::{OverrideMode, Status};
