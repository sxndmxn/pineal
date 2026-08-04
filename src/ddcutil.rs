use crate::scheduler::DisplayState;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Applies complete display states to a monitor control backend.
pub trait DisplayDriver {
    /// Apply one complete display state.
    ///
    /// # Errors
    ///
    /// Returns an error when the hardware update fails.
    fn apply(&mut self, state: DisplayState) -> Result<(), DriverError>;
}

/// Hardware display driver backed by the `ddcutil` command.
pub struct DdcutilDriver {
    ddcutil: PathBuf,
    display: u32,
}

impl Default for DdcutilDriver {
    fn default() -> Self {
        Self::new("ddcutil", 1)
    }
}

impl DdcutilDriver {
    /// Build a driver from a `ddcutil` executable path and display number.
    #[must_use]
    pub fn new(path: impl AsRef<Path>, display: u32) -> Self {
        Self {
            ddcutil: path.as_ref().to_path_buf(),
            display,
        }
    }
}

impl DisplayDriver for DdcutilDriver {
    fn apply(&mut self, state: DisplayState) -> Result<(), DriverError> {
        let output = Command::new(&self.ddcutil)
            .args([
                "setvcp",
                "--display",
                &self.display.to_string(),
                "10",
                &state.brightness.to_string(),
                "18",
                &state.green.to_string(),
                "1A",
                &state.blue.to_string(),
            ])
            .output()
            .map_err(|error| {
                DriverError::new(format!(
                    "cannot execute {}: {error}",
                    self.ddcutil.display()
                ))
            })?;
        if output.status.success() {
            Ok(())
        } else {
            Err(DriverError::new(command_error("ddcutil setvcp", &output)))
        }
    }
}

#[derive(Debug, Clone)]
/// Failure reported by a display driver.
pub struct DriverError(String);

impl DriverError {
    /// Build a driver error from a user-facing description.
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
