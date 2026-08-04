//! Process-level coverage of the Circadian+ CLI, daemon, and control socket.

#![allow(
    clippy::expect_used,
    reason = "process-level tests use isolated fixtures and fail with contextual diagnostics"
)]

use circadian_plus::{
    control_socket_path, send_control, ControlCommand, DisplayState, OverrideMode, Status,
};
use serde::Deserialize;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const CIRCADIAN_PLUS_ENV: &[&str] = &[
    "CIRCADIAN_PLUS_MODE",
    "CIRCADIAN_PLUS_LATITUDE",
    "CIRCADIAN_PLUS_LONGITUDE",
    "CIRCADIAN_PLUS_DISPLAY",
    "CIRCADIAN_PLUS_DAY_BRIGHTNESS",
    "CIRCADIAN_PLUS_DAY_GREEN",
    "CIRCADIAN_PLUS_DAY_BLUE",
    "CIRCADIAN_PLUS_NIGHT_BRIGHTNESS",
    "CIRCADIAN_PLUS_NIGHT_GREEN",
    "CIRCADIAN_PLUS_NIGHT_BLUE",
    "CIRCADIAN_PLUS_TRANSITION_DURATION",
    "CIRCADIAN_PLUS_EASING",
    "CIRCADIAN_PLUS_MORNING_ANCHOR",
    "CIRCADIAN_PLUS_EVENING_ANCHOR",
    "CIRCADIAN_PLUS_WAKEUP",
    "CIRCADIAN_PLUS_BEDTIME",
    "CIRCADIAN_PLUS_TRANSITION_TICK",
    "CIRCADIAN_PLUS_IDLE_TICK",
];
static FIXTURE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    config: PathBuf,
    status: PathBuf,
    socket: PathBuf,
    driver_log: PathBuf,
    failure_marker: PathBuf,
    search_path: OsString,
}

impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time is after the Unix epoch")
            .as_nanos();
        let sequence = FIXTURE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("cp-{}-{nonce:x}-{sequence}", std::process::id()));
        let fake_bin = root.join("bin");
        fs::create_dir_all(&fake_bin).expect("create isolated fake binary directory");

        let status = root.join("runtime/status.json");
        let socket = control_socket_path(&status);
        let config = root.join("config.toml");
        let status_value = status.to_string_lossy();
        fs::write(
            &config,
            format!(
                r#"mode = "fixed"

[schedule]
wakeup = "00:01"
bedtime = "23:59"

[transition]
duration_minutes = 0
morning_anchor = "end"
evening_anchor = "start"
easing = "linear"

[monitor]
display = 1

[day]
brightness = 50
green = 100
blue = 100

[night]
brightness = 5
green = 0
blue = 0

[daemon]
transition_tick_seconds = 1
idle_tick_seconds = 1
retry_seconds = 1
status_file = "{status_value}"
"#
            ),
        )
        .expect("write isolated configuration");

        let fake_ddcutil = fake_bin.join("ddcutil");
        fs::write(
            &fake_ddcutil,
            r#"#!/bin/sh
printf '%s\n' "$*" >> "$CIRCADIAN_PLUS_TEST_DRIVER_LOG"
if [ -e "$CIRCADIAN_PLUS_TEST_FAILURE_MARKER" ]; then
    printf 'fake ddcutil unavailable\n' >&2
    exit 23
fi
"#,
        )
        .expect("write fake ddcutil");
        fs::set_permissions(&fake_ddcutil, fs::Permissions::from_mode(0o700))
            .expect("make fake ddcutil executable");

        let mut paths = vec![fake_bin];
        if let Some(existing) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&existing));
        }
        let search_path = std::env::join_paths(paths).expect("construct isolated executable path");

        Self {
            driver_log: root.join("driver.log"),
            failure_marker: root.join("fail-ddcutil"),
            root,
            config,
            status,
            socket,
            search_path,
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_circadian-plus"));
        command
            .arg("--config")
            .arg(&self.config)
            .env("PATH", &self.search_path)
            .env("CIRCADIAN_PLUS_TEST_DRIVER_LOG", &self.driver_log)
            .env("CIRCADIAN_PLUS_TEST_FAILURE_MARKER", &self.failure_marker);
        for name in CIRCADIAN_PLUS_ENV {
            command.env_remove(name);
        }
        command.env_remove("CIRCADIAN_PLUS_RETRY_SECONDS");
        command.env_remove("CIRCADIAN_PLUS_STATUS_FILE");
        command
    }

    fn start_daemon(&self) -> DaemonGuard {
        let mut command = self.command();
        let child = command
            .arg("daemon")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start isolated Circadian+ daemon");
        DaemonGuard { child }
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = self.command();
        command.args(args);
        bounded_output(command)
    }

    fn run_json<T: serde::de::DeserializeOwned>(&self, args: &[&str]) -> T {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "circadian-plus {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("Circadian+ emits valid JSON")
    }

    fn wait_for_status(&self, predicate: impl Fn(&Status) -> bool) -> Status {
        let deadline = Instant::now() + COMMAND_TIMEOUT;
        while Instant::now() < deadline {
            if let Ok(encoded) = fs::read(&self.status) {
                if let Ok(status) = serde_json::from_slice::<Status>(&encoded) {
                    if predicate(&status) {
                        return status;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let encoded =
            fs::read(&self.status).expect("daemon publishes a status file before timeout");
        let status: Status =
            serde_json::from_slice(&encoded).expect("published status remains valid JSON");
        assert!(
            predicate(&status),
            "daemon did not reach expected status: {status:?}"
        );
        status
    }

    fn wait_until_ready(&self) -> Status {
        self.wait_for_status(|status| status.applied.is_some() && status.last_error.is_none())
    }
}

const fn manual_state() -> DisplayState {
    DisplayState {
        brightness: 12,
        green: 34,
        blue: 56,
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _cleanup_result = fs::remove_dir_all(&self.root);
    }
}

struct DaemonGuard {
    child: Child,
}

impl Drop for DaemonGuard {
    fn drop(&mut self) {
        let _kill_result = self.child.kill();
        let _wait_result = self.child.wait();
    }
}

fn bounded_output(mut command: Command) -> Output {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start bounded Circadian+ command");
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    let timed_out = loop {
        if child
            .try_wait()
            .expect("inspect bounded Circadian+ command")
            .is_some()
        {
            break false;
        }
        if Instant::now() >= deadline {
            child.kill().expect("stop timed-out Circadian+ command");
            break true;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let output = child
        .wait_with_output()
        .expect("collect bounded Circadian+ command output");
    assert!(
        !timed_out,
        "Circadian+ command exceeded {COMMAND_TIMEOUT:?}"
    );
    output
}

#[derive(Debug, Deserialize)]
struct RawControlResponse {
    ok: bool,
    error: Option<String>,
}

fn raw_request(socket: &Path, request: &str) -> RawControlResponse {
    let mut stream = UnixStream::connect(socket).expect("connect raw protocol client");
    stream
        .set_read_timeout(Some(COMMAND_TIMEOUT))
        .expect("bound raw protocol read");
    stream
        .write_all(request.as_bytes())
        .expect("write raw protocol request");
    stream
        .shutdown(std::net::Shutdown::Write)
        .expect("finish raw protocol request");
    let mut encoded = Vec::new();
    stream
        .read_to_end(&mut encoded)
        .expect("read raw protocol response");
    serde_json::from_slice(&encoded).expect("daemon emits a valid protocol response")
}

#[test]
fn user_control_flow_reaches_the_driver_over_the_real_socket() {
    let fixture = Fixture::new();
    let _daemon = fixture.start_daemon();
    let initial = fixture.wait_until_ready();

    let invalid = fixture.run(&["set", "256", "0", "0"]);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("between 0 and 255"));
    let unchanged: Status = fixture.run_json(&["--json", "status"]);
    assert_eq!(unchanged.override_mode, OverrideMode::Automatic);
    assert_eq!(unchanged.applied, initial.applied);

    let manual: Status = fixture.run_json(&["--json", "set", "12", "34", "56"]);
    assert_eq!(manual.override_mode, OverrideMode::Manual);
    assert_eq!(manual.applied, Some(manual_state()));
    let now: DisplayState = fixture.run_json(&["--json", "now"]);
    assert_eq!(now, manual_state());

    let paused: Status = fixture.run_json(&["--json", "pause"]);
    assert_eq!(paused.override_mode, OverrideMode::Paused);
    assert_eq!(paused.applied, manual.applied);

    let night: Status = fixture.run_json(&["--json", "night"]);
    assert_eq!(night.override_mode, OverrideMode::Manual);
    assert_eq!(
        night.applied,
        Some(DisplayState {
            brightness: 5,
            green: 0,
            blue: 0,
        })
    );
    let now: DisplayState = fixture.run_json(&["--json", "now"]);
    assert_eq!(now, night.applied.expect("night state was applied"));

    let day: Status = fixture.run_json(&["--json", "day"]);
    assert_eq!(day.override_mode, OverrideMode::Manual);
    assert_eq!(
        day.applied,
        Some(DisplayState {
            brightness: 50,
            green: 100,
            blue: 100,
        })
    );

    let resumed: Status = fixture.run_json(&["--json", "resume"]);
    assert_eq!(resumed.override_mode, OverrideMode::Automatic);
    assert_eq!(resumed.applied, Some(resumed.desired));
    assert!(resumed.last_error.is_none());

    let driver_log = fs::read_to_string(&fixture.driver_log).expect("read fake driver log");
    assert!(driver_log.contains("setvcp --display 1 10 12 18 34 1A 56\n"));
    assert!(driver_log.contains("setvcp --display 1 10 5 18 0 1A 0\n"));
}

#[test]
fn driver_outage_is_visible_and_manual_state_retries_after_recovery() {
    let fixture = Fixture::new();
    fs::write(&fixture.failure_marker, b"fail").expect("enable fake driver failure");
    let _daemon = fixture.start_daemon();

    let failed = fixture.wait_for_status(|status| status.last_error.is_some());
    assert_eq!(failed.applied, None);
    assert!(failed
        .last_error
        .as_deref()
        .is_some_and(|error| error.contains("fake ddcutil unavailable")));
    let now = fixture.run(&["now"]);
    assert!(!now.status.success());
    assert!(String::from_utf8_lossy(&now.stderr).contains("display state is stale"));

    let manual = fixture.run(&["set", "12", "34", "56"]);
    assert!(!manual.status.success());
    let pending: Status = fixture.run_json(&["--json", "status"]);
    assert_eq!(pending.override_mode, OverrideMode::Manual);
    assert_eq!(pending.desired, manual_state());
    assert!(pending.last_error.is_some());

    fs::remove_file(&fixture.failure_marker).expect("restore fake driver");
    let recovery_started = Instant::now();
    let recovered = fixture.wait_for_status(|status| {
        status.last_error.is_none() && status.applied == Some(manual_state())
    });
    assert!(recovery_started.elapsed() < Duration::from_secs(3));
    assert_eq!(recovered.override_mode, OverrideMode::Manual);
    let now: DisplayState = fixture.run_json(&["--json", "now"]);
    assert_eq!(now, manual_state());

    let resumed: Status = fixture.run_json(&["--json", "resume"]);
    assert_eq!(resumed.override_mode, OverrideMode::Automatic);
    assert!(resumed.last_error.is_none());
}

#[test]
fn malformed_clients_and_duplicate_daemons_do_not_disrupt_the_server() {
    let fixture = Fixture::new();
    let _daemon = fixture.start_daemon();
    fixture.wait_until_ready();

    let malformed = raw_request(&fixture.socket, "status unexpected\n");
    assert!(!malformed.ok);
    assert!(malformed
        .error
        .as_deref()
        .is_some_and(|error| error.contains("unexpected request arguments")));

    let empty = raw_request(&fixture.socket, "\n");
    assert!(!empty.ok);
    assert!(empty
        .error
        .as_deref()
        .is_some_and(|error| error.contains("empty request")));

    let duplicate = fixture.run(&["daemon"]);
    assert!(!duplicate.status.success());
    assert!(String::from_utf8_lossy(&duplicate.stderr)
        .contains("another Circadian+ daemon is already listening"));

    let status = send_control(&fixture.socket, ControlCommand::Status)
        .expect("original daemon remains responsive");
    assert!(status.last_error.is_none());
    let published: Status = serde_json::from_slice(
        &fs::read(&fixture.status).expect("read atomically published status"),
    )
    .expect("published status is valid JSON");
    assert_eq!(published.schema_version, 2);

    let socket_mode = fs::metadata(&fixture.socket)
        .expect("inspect control socket")
        .permissions()
        .mode()
        & 0o777;
    let status_mode = fs::metadata(&fixture.status)
        .expect("inspect status file")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(socket_mode, 0o600);
    assert_eq!(status_mode, 0o600);
}

#[test]
fn minimal_cli_features_preserve_help_and_usage() {
    let fixture = Fixture::new();
    let help = fixture.run(&["--help"]);
    assert!(help.status.success());
    let help = String::from_utf8_lossy(&help.stdout);
    assert!(help.contains("Usage:"));
    assert!(help.contains("Commands:"));
    assert!(help.contains("preview"));

    let invalid = fixture.run(&["not-a-command"]);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("Usage:"));

    let preview = fixture.run(&["--verbose", "preview"]);
    assert!(preview.status.success());
}
