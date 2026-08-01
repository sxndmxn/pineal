use crate::scheduler::DisplayState;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub trait DisplayDriver {
    /// Apply one complete display state.
    ///
    /// # Errors
    ///
    /// Returns an error when the backing display service cannot accept it.
    fn apply(&mut self, state: DisplayState) -> Result<(), DriverError>;
}

pub struct HyprsunsetDriver {
    hyprctl: PathBuf,
}

impl Default for HyprsunsetDriver {
    fn default() -> Self {
        Self::new("hyprctl")
    }
}

impl HyprsunsetDriver {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            hyprctl: path.as_ref().to_path_buf(),
        }
    }
}

impl DisplayDriver for HyprsunsetDriver {
    fn apply(&mut self, state: DisplayState) -> Result<(), DriverError> {
        let mut command = Command::new(&self.hyprctl);
        command.arg("hyprsunset");
        match state {
            DisplayState::Identity => {
                command.arg("identity");
            }
            DisplayState::Temperature { kelvin } => {
                command.args(["temperature", &kelvin.to_string()]);
            }
        }
        let output = command.output().map_err(|error| {
            DriverError::new(format!(
                "cannot execute {}: {error}",
                self.hyprctl.display()
            ))
        })?;
        if output.status.success() {
            Ok(())
        } else {
            Err(DriverError::new(command_error(
                "hyprctl hyprsunset",
                &output,
            )))
        }
    }
}

#[derive(Debug, Clone)]
pub struct DriverError(String);

impl DriverError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DriverError {}

fn command_error(command: &str, output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = match (stdout.trim(), stderr.trim()) {
        ("", "") => String::new(),
        (stdout, "") => format!(": {stdout}"),
        ("", stderr) => format!(": {stderr}"),
        (stdout, stderr) => format!(": stdout: {stdout}; stderr: {stderr}"),
    };
    format!("{command} failed with {}{detail}", output.status)
}
