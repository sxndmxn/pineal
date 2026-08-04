use crate::transition;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Auto,
    Fixed,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Auto => "auto",
            Self::Fixed => "fixed",
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Anchor {
    Start,
    Center,
    #[default]
    End,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Schedule {
    pub wakeup: String,
    pub bedtime: String,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            wakeup: "07:00".to_string(),
            bedtime: "22:00".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Transition {
    pub duration_minutes: u32,
    pub morning_anchor: Anchor,
    pub evening_anchor: Anchor,
    pub easing: String,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            duration_minutes: 120,
            morning_anchor: Anchor::End,
            evening_anchor: Anchor::Start,
            easing: "smooth".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LightLevels {
    pub brightness: u16,
    pub green: u16,
    pub blue: u16,
}

impl Default for LightLevels {
    fn default() -> Self {
        Self {
            brightness: 50,
            green: 100,
            blue: 100,
        }
    }
}

impl LightLevels {
    #[must_use]
    pub const fn night() -> Self {
        Self {
            brightness: 5,
            green: 0,
            blue: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Monitor {
    pub display: u32,
}

impl Default for Monitor {
    fn default() -> Self {
        Self { display: 1 }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Daemon {
    pub transition_tick_seconds: u64,
    pub idle_tick_seconds: u64,
    pub retry_seconds: u64,
    pub status_file: String,
}

impl Default for Daemon {
    fn default() -> Self {
        Self {
            transition_tick_seconds: 5,
            idle_tick_seconds: 30,
            retry_seconds: 5,
            status_file: "$XDG_RUNTIME_DIR/circadian-plus/status.json".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub mode: Mode,
    pub location: Option<Location>,
    pub schedule: Schedule,
    pub transition: Transition,
    pub monitor: Monitor,
    pub day: LightLevels,
    pub night: LightLevels,
    pub daemon: Daemon,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            location: None,
            schedule: Schedule::default(),
            transition: Transition::default(),
            monitor: Monitor::default(),
            day: LightLevels::default(),
            night: LightLevels::night(),
            daemon: Daemon::default(),
        }
    }
}

#[derive(Debug)]
pub struct ConfigError(String);

impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Find the first Circadian+ configuration in the documented search order.
#[must_use]
pub fn find_config() -> Option<PathBuf> {
    let mut locations = Vec::with_capacity(3);
    locations.push(PathBuf::from("circadian-plus.toml"));
    if let Some(config_dir) = dirs::config_dir() {
        locations.push(config_dir.join("circadian-plus/config.toml"));
        locations.push(config_dir.join("circadian-plus.toml"));
    }
    locations.into_iter().find(|path| path.is_file())
}

impl Config {
    /// Load and validate a configuration file plus environment overrides.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read, parsed, or validated.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let content = std::fs::read_to_string(path).map_err(|error| {
            ConfigError::new(format!("cannot read config {}: {error}", path.display()))
        })?;
        let mut config: Self = toml::from_str(&content).map_err(|error| {
            ConfigError::new(format!("cannot parse config {}: {error}", path.display()))
        })?;
        config.apply_env()?;
        config.validate()?;
        Ok(config)
    }

    /// Discover or use an explicit configuration path, then load it.
    ///
    /// # Errors
    ///
    /// Returns an error when no configuration exists or loading fails.
    pub fn load_discovered(explicit: Option<&Path>) -> Result<(Self, PathBuf), ConfigError> {
        let path = explicit
            .map(Path::to_path_buf)
            .or_else(find_config)
            .ok_or_else(|| {
                ConfigError::new(
                    "no config found; create ~/.config/circadian-plus/config.toml or pass --config",
                )
            })?;
        Ok((Self::load(&path)?, path))
    }

    /// Validate mode-specific and shared configuration invariants.
    ///
    /// # Errors
    ///
    /// Returns a description of the first invalid setting.
    pub fn validate(&self) -> Result<(), ConfigError> {
        match self.mode {
            Mode::Auto => {
                let location = self.location.as_ref().ok_or_else(|| {
                    ConfigError::new("auto mode requires [location] latitude and longitude")
                })?;
                if !location.latitude.is_finite()
                    || !location.longitude.is_finite()
                    || !(-90.0..=90.0).contains(&location.latitude)
                    || !(-180.0..=180.0).contains(&location.longitude)
                {
                    return Err(ConfigError::new(format!(
                        "invalid coordinates: latitude={} longitude={}",
                        location.latitude, location.longitude
                    )));
                }
            }
            Mode::Fixed => {
                parse_clock("wakeup", &self.schedule.wakeup)?;
                parse_clock("bedtime", &self.schedule.bedtime)?;
                if self.schedule.wakeup == self.schedule.bedtime {
                    return Err(ConfigError::new("wakeup and bedtime must differ"));
                }
            }
        }

        if self.transition.duration_minutes > 720 {
            return Err(ConfigError::new(
                "transition.duration_minutes must be between 0 and 720",
            ));
        }
        transition::validate_easing(&self.transition.easing)
            .map_err(|error| ConfigError::new(format!("invalid transition.easing: {error}")))?;

        if self.monitor.display == 0 {
            return Err(ConfigError::new("monitor.display must be at least 1"));
        }
        for (name, value) in [
            ("day.brightness", self.day.brightness),
            ("day.green", self.day.green),
            ("day.blue", self.day.blue),
            ("night.brightness", self.night.brightness),
            ("night.green", self.night.green),
            ("night.blue", self.night.blue),
        ] {
            validate_vcp_value(name, value)?;
        }

        for (name, seconds) in [
            (
                "daemon.transition_tick_seconds",
                self.daemon.transition_tick_seconds,
            ),
            ("daemon.idle_tick_seconds", self.daemon.idle_tick_seconds),
            ("daemon.retry_seconds", self.daemon.retry_seconds),
        ] {
            if seconds == 0 || seconds > 3600 {
                return Err(ConfigError::new(format!(
                    "{name} must be between 1 and 3600"
                )));
            }
        }
        if self.daemon.status_file.trim().is_empty() {
            return Err(ConfigError::new("daemon.status_file must not be empty"));
        }
        Ok(())
    }

    fn apply_env(&mut self) -> Result<(), ConfigError> {
        if let Some(value) = env("CIRCADIAN_PLUS_MODE")? {
            self.mode = match value.to_ascii_lowercase().as_str() {
                "auto" => Mode::Auto,
                "fixed" => Mode::Fixed,
                _ => {
                    return Err(ConfigError::new(
                        "CIRCADIAN_PLUS_MODE must be auto or fixed",
                    ));
                }
            };
        }

        let latitude = env("CIRCADIAN_PLUS_LATITUDE")?
            .map(|value| parse_env("CIRCADIAN_PLUS_LATITUDE", &value))
            .transpose()?;
        let longitude = env("CIRCADIAN_PLUS_LONGITUDE")?
            .map(|value| parse_env("CIRCADIAN_PLUS_LONGITUDE", &value))
            .transpose()?;
        match (self.location.as_mut(), latitude, longitude) {
            (Some(location), latitude, longitude) => {
                if let Some(latitude) = latitude {
                    location.latitude = latitude;
                }
                if let Some(longitude) = longitude {
                    location.longitude = longitude;
                }
            }
            (None, Some(latitude), Some(longitude)) => {
                self.location = Some(Location {
                    latitude,
                    longitude,
                });
            }
            (None, None, None) => {}
            (None, _, _) => {
                return Err(ConfigError::new(
                    "CIRCADIAN_PLUS_LATITUDE and CIRCADIAN_PLUS_LONGITUDE must be set together when [location] is absent",
                ));
            }
        }
        apply_env_value("CIRCADIAN_PLUS_DISPLAY", &mut self.monitor.display)?;
        apply_env_value("CIRCADIAN_PLUS_DAY_BRIGHTNESS", &mut self.day.brightness)?;
        apply_env_value("CIRCADIAN_PLUS_DAY_GREEN", &mut self.day.green)?;
        apply_env_value("CIRCADIAN_PLUS_DAY_BLUE", &mut self.day.blue)?;
        apply_env_value(
            "CIRCADIAN_PLUS_NIGHT_BRIGHTNESS",
            &mut self.night.brightness,
        )?;
        apply_env_value("CIRCADIAN_PLUS_NIGHT_GREEN", &mut self.night.green)?;
        apply_env_value("CIRCADIAN_PLUS_NIGHT_BLUE", &mut self.night.blue)?;
        if let Some(value) = env("CIRCADIAN_PLUS_TRANSITION_DURATION")? {
            self.transition.duration_minutes =
                parse_env("CIRCADIAN_PLUS_TRANSITION_DURATION", &value)?;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_EASING")? {
            self.transition.easing = value;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_MORNING_ANCHOR")? {
            self.transition.morning_anchor = parse_anchor("CIRCADIAN_PLUS_MORNING_ANCHOR", &value)?;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_EVENING_ANCHOR")? {
            self.transition.evening_anchor = parse_anchor("CIRCADIAN_PLUS_EVENING_ANCHOR", &value)?;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_WAKEUP")? {
            self.schedule.wakeup = value;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_BEDTIME")? {
            self.schedule.bedtime = value;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_TRANSITION_TICK")? {
            self.daemon.transition_tick_seconds =
                parse_env("CIRCADIAN_PLUS_TRANSITION_TICK", &value)?;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_IDLE_TICK")? {
            self.daemon.idle_tick_seconds = parse_env("CIRCADIAN_PLUS_IDLE_TICK", &value)?;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_RETRY_SECONDS")? {
            self.daemon.retry_seconds = parse_env("CIRCADIAN_PLUS_RETRY_SECONDS", &value)?;
        }
        if let Some(value) = env("CIRCADIAN_PLUS_STATUS_FILE")? {
            self.daemon.status_file = value;
        }
        Ok(())
    }
}

pub(crate) fn validate_vcp_value(name: &str, value: u16) -> Result<(), ConfigError> {
    if value > 255 {
        return Err(ConfigError::new(format!(
            "{name} must be between 0 and 255"
        )));
    }
    Ok(())
}

/// Expand supported home and runtime-directory prefixes in a private path.
///
/// # Errors
///
/// Returns an error if the required home or runtime directory is unavailable.
pub fn expand_path(path: &str) -> Result<PathBuf, ConfigError> {
    if path == "~" {
        return dirs::home_dir().ok_or_else(|| ConfigError::new("home directory is unavailable"));
    }
    if let Some(relative) = path.strip_prefix("~/") {
        return dirs::home_dir()
            .map(|base| base.join(relative))
            .ok_or_else(|| ConfigError::new("home directory is unavailable"));
    }
    if path == "$XDG_RUNTIME_DIR" || path == "${XDG_RUNTIME_DIR}" {
        return runtime_dir();
    }
    if let Some(relative) = path
        .strip_prefix("$XDG_RUNTIME_DIR/")
        .or_else(|| path.strip_prefix("${XDG_RUNTIME_DIR}/"))
    {
        return runtime_dir().map(|base| base.join(relative));
    }
    Ok(PathBuf::from(path))
}

fn runtime_dir() -> Result<PathBuf, ConfigError> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| ConfigError::new("XDG_RUNTIME_DIR is unavailable"))
}

fn env(name: &str) -> Result<Option<String>, ConfigError> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(ConfigError::new(format!("invalid {name}: {error}"))),
    }
}

fn parse_env<T>(name: &str, value: &str) -> Result<T, ConfigError>
where
    T: std::str::FromStr,
    T::Err: fmt::Display,
{
    value
        .parse()
        .map_err(|error| ConfigError::new(format!("invalid {name}: {error}")))
}

fn apply_env_value<T>(name: &str, target: &mut T) -> Result<(), ConfigError>
where
    T: std::str::FromStr,
    T::Err: fmt::Display,
{
    if let Some(value) = env(name)? {
        *target = parse_env(name, &value)?;
    }
    Ok(())
}

fn parse_anchor(name: &str, value: &str) -> Result<Anchor, ConfigError> {
    match value.to_ascii_lowercase().as_str() {
        "start" => Ok(Anchor::Start),
        "center" => Ok(Anchor::Center),
        "end" => Ok(Anchor::End),
        _ => Err(ConfigError::new(format!(
            "{name} must be start, center, or end"
        ))),
    }
}

fn parse_clock(name: &str, value: &str) -> Result<chrono::NaiveTime, ConfigError> {
    chrono::NaiveTime::parse_from_str(value, "%H:%M")
        .map_err(|error| ConfigError::new(format!("invalid {name} time {value:?}: {error}")))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::field_reassign_with_default,
        reason = "tests mutate one setting at a time to isolate validation behavior"
    )]

    use super::*;

    fn auto_config() -> Config {
        Config {
            location: Some(Location {
                latitude: 34.05,
                longitude: -118.24,
            }),
            ..Config::default()
        }
    }

    #[test]
    fn auto_requires_location() {
        assert!(Config::default().validate().is_err());
    }

    #[test]
    fn auto_ignores_invalid_fixed_times() {
        let mut config = auto_config();
        config.schedule.wakeup = "not-a-time".to_string();
        assert!(config.validate().is_ok());
    }

    #[test]
    fn fixed_does_not_require_location() {
        let mut config = Config::default();
        config.mode = Mode::Fixed;
        assert!(config.validate().is_ok());
    }

    #[test]
    fn invalid_vcp_value_is_rejected() {
        let mut config = auto_config();
        config.night.blue = 256;
        assert!(config.validate().is_err());
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let result = toml::from_str::<Config>("mode = 'fixed'\nunknown = true\n");
        assert!(result.is_err());
    }

    #[test]
    fn expands_runtime_path() {
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") else {
            return;
        };
        assert_eq!(
            expand_path("$XDG_RUNTIME_DIR/circadian-plus/status.json").ok(),
            Some(PathBuf::from(runtime).join("circadian-plus/status.json"))
        );
    }

    #[test]
    fn missing_explicit_config_is_an_error() {
        let path = std::env::temp_dir().join(format!(
            "circadian-plus-missing-config-{}-{}.toml",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        assert!(Config::load(&path).is_err());
    }
}
