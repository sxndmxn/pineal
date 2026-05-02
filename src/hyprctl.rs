use std::process::{Command, Output};
use std::thread;
use std::time::Duration;

const HYPRSUNSET_STARTUP_DELAY: Duration = Duration::from_millis(250);

pub fn set_temperature(kelvin: u16) -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new("hyprctl")
        .args(["hyprsunset", "temperature", &kelvin.to_string()])
        .output()?;

    if !output.status.success() {
        return Err(command_error("hyprctl hyprsunset temperature", &output).into());
    }

    Ok(())
}

fn ensure_hyprland_available() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new("hyprctl").arg("version").output()?;

    if output.status.success() {
        return Ok(());
    }

    Err(format!(
        "{}. Is candela running inside your Hyprland session with XDG_RUNTIME_DIR, WAYLAND_DISPLAY, and HYPRLAND_INSTANCE_SIGNATURE set?",
        command_error("hyprctl version", &output)
    )
    .into())
}

fn is_hyprsunset_running() -> bool {
    Command::new("pidof")
        .arg("hyprsunset")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn ensure_hyprsunset_running() -> Result<(), Box<dyn std::error::Error>> {
    ensure_hyprland_available()?;

    if !is_hyprsunset_running() {
        log::info!("Starting hyprsunset...");
        Command::new("hyprsunset").spawn()?;
        thread::sleep(HYPRSUNSET_STARTUP_DELAY);
    }
    Ok(())
}

fn command_error(command: &str, output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = stdout.trim();
    let stderr = stderr.trim();

    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => format!("{command} failed with status {}", output.status),
        (false, true) => format!("{command} failed with status {}: {stdout}", output.status),
        (true, false) => format!("{command} failed with status {}: {stderr}", output.status),
        (false, false) => format!(
            "{command} failed with status {}: stdout: {stdout}; stderr: {stderr}",
            output.status
        ),
    }
}
