use crate::config::{expand_path, Config};
use crate::controller::{ControlCommand, Controller};
use crate::ddcutil::DisplayDriver;
use crate::protocol::{self, ControlResponse};
use crate::scheduler::{Phase, Scheduler};
use crate::status::Status;
use chrono::Local;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CONTROL_POLL: Duration = Duration::from_millis(200);

/// Run a single Circadian+ daemon until it receives a termination signal.
///
/// # Errors
///
/// Returns an error for invalid runtime paths, duplicate daemons, schedule
/// failures, or status/control I/O failures. Display IPC failures remain in
/// the loop and are retried.
pub fn run<D: DisplayDriver>(config: &Config, driver: D) -> Result<(), DaemonError> {
    let shutdown = Arc::new(AtomicBool::new(false));
    let signal = shutdown.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::SeqCst))
        .map_err(|error| DaemonError::new(format!("cannot install signal handler: {error}")))?;
    run_until(config, driver, &shutdown)
}

fn run_until<D: DisplayDriver>(
    config: &Config,
    driver: D,
    shutdown: &AtomicBool,
) -> Result<(), DaemonError> {
    let status_path = expand_path(&config.daemon.status_file)
        .map_err(|error| DaemonError::new(error.to_string()))?;
    let socket_path = control_socket_path(&status_path);
    let listener = bind_control_socket(&socket_path)?;
    let _socket_guard = SocketGuard(socket_path);
    let scheduler = Scheduler::new(config.clone())
        .map_err(|error| DaemonError::new(format!("invalid schedule: {error}")))?;
    let mut controller = Controller::new(scheduler, driver);
    let mut next_evaluation = Instant::now();

    while !shutdown.load(Ordering::SeqCst) {
        while let Some(stream) = accept(&listener)? {
            let status = handle_stream(stream, &mut controller, &status_path)?;
            let candidate = Instant::now() + evaluation_delay(config, &status);
            next_evaluation = next_evaluation.min(candidate);
        }

        let now = Instant::now();
        if now >= next_evaluation {
            let status = controller
                .evaluate(Local::now())
                .map_err(|error| DaemonError::new(error.to_string()))?;
            if let Some(error) = &status.last_error {
                log::error!("display update failed: {error}");
            }
            write_status(&status_path, &status)?;
            next_evaluation = now + evaluation_delay(config, &status);
        }

        let remaining = next_evaluation.saturating_duration_since(Instant::now());
        std::thread::sleep(remaining.min(CONTROL_POLL));
    }
    Ok(())
}

/// Derive the private control socket beside the configured status file.
#[must_use]
pub fn control_socket_path(status_path: &Path) -> PathBuf {
    status_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("control.sock")
}

fn bind_control_socket(path: &Path) -> Result<UnixListener, DaemonError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            DaemonError::new(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.file_type().is_socket() => {
            return Err(DaemonError::new(format!(
                "refusing to replace non-socket control path {}",
                path.display()
            )));
        }
        Ok(_) => {
            if UnixStream::connect(path).is_ok() {
                return Err(DaemonError::new(format!(
                    "another Circadian+ daemon is already listening at {}",
                    path.display()
                )));
            }
            fs::remove_file(path).map_err(|error| {
                DaemonError::new(format!(
                    "cannot remove stale socket {}: {error}",
                    path.display()
                ))
            })?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(DaemonError::new(format!(
                "cannot inspect control path {}: {error}",
                path.display()
            )));
        }
    }
    let listener = UnixListener::bind(path).map_err(|error| {
        DaemonError::new(format!(
            "cannot bind control socket {}: {error}",
            path.display()
        ))
    })?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|error| {
        DaemonError::new(format!(
            "cannot secure control socket {}: {error}",
            path.display()
        ))
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|error| DaemonError::new(format!("cannot configure control socket: {error}")))?;
    Ok(listener)
}

fn accept(listener: &UnixListener) -> Result<Option<UnixStream>, DaemonError> {
    match listener.accept() {
        Ok((stream, _)) => Ok(Some(stream)),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(error) => Err(DaemonError::new(format!("control socket failed: {error}"))),
    }
}

fn handle_stream<D: DisplayDriver>(
    mut stream: UnixStream,
    controller: &mut Controller<D>,
    status_path: &Path,
) -> Result<Status, DaemonError> {
    if let Err(error) = stream.set_nonblocking(false) {
        log::warn!("cannot configure disconnected control client: {error}");
        return controller
            .status(Local::now())
            .map_err(|error| DaemonError::new(error.to_string()));
    }
    if let Err(error) = stream.set_read_timeout(Some(Duration::from_secs(2))) {
        log::warn!("cannot configure disconnected control client timeout: {error}");
        return controller
            .status(Local::now())
            .map_err(|error| DaemonError::new(error.to_string()));
    }
    let mut input = String::new();
    let response = match stream.read_to_string(&mut input) {
        Ok(_) => match protocol::parse_request(&input) {
            Ok(command) => match controller.handle(command, Local::now()) {
                Ok(status)
                    if !matches!(command, ControlCommand::Status)
                        && status.last_error.is_some() =>
                {
                    ControlResponse {
                        ok: false,
                        error: status.last_error.clone(),
                        status: Some(status),
                    }
                }
                Ok(status) => ControlResponse::success(status),
                Err(error) => ControlResponse::failure(error.to_string()),
            },
            Err(error) => ControlResponse::failure(error.to_string()),
        },
        Err(error) => ControlResponse::failure(format!("cannot read request: {error}")),
    };
    let status = response
        .status
        .clone()
        .or_else(|| controller.status(Local::now()).ok())
        .ok_or_else(|| DaemonError::new("cannot produce daemon status"))?;
    let encoded = serde_json::to_vec(&response)
        .map_err(|error| DaemonError::new(format!("cannot encode response: {error}")))?;
    write_status(status_path, &status)?;
    if let Err(error) = stream.write_all(&encoded) {
        log::warn!("cannot write control response: {error}");
    }
    Ok(status)
}

fn evaluation_delay(config: &Config, status: &Status) -> Duration {
    if status.last_error.is_some() {
        return Duration::from_secs(config.daemon.retry_seconds);
    }
    match status.phase {
        Phase::TransitioningToDay | Phase::TransitioningToNight => {
            Duration::from_secs(config.daemon.transition_tick_seconds)
        }
        Phase::Day | Phase::Night => {
            let idle = Duration::from_secs(config.daemon.idle_tick_seconds);
            status.next_transition.map_or(idle, |next| {
                next.signed_duration_since(Local::now())
                    .to_std()
                    .map_or(idle, |until| until.min(idle).max(Duration::from_secs(1)))
            })
        }
    }
}

fn write_status(path: &Path, status: &Status) -> Result<(), DaemonError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            DaemonError::new(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    let temporary = path.with_extension("tmp");
    let encoded = serde_json::to_vec(status)
        .map_err(|error| DaemonError::new(format!("cannot encode status: {error}")))?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(|error| {
            DaemonError::new(format!("cannot write {}: {error}", temporary.display()))
        })?;
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(|error| {
            DaemonError::new(format!("cannot secure {}: {error}", temporary.display()))
        })?;
    file.write_all(&encoded).map_err(|error| {
        DaemonError::new(format!("cannot write {}: {error}", temporary.display()))
    })?;
    file.sync_all().map_err(|error| {
        DaemonError::new(format!("cannot sync {}: {error}", temporary.display()))
    })?;
    fs::rename(&temporary, path)
        .map_err(|error| DaemonError::new(format!("cannot publish {}: {error}", path.display())))
}

struct SocketGuard(PathBuf);

impl Drop for SocketGuard {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!("cannot remove control socket {}: {error}", self.0.display());
            }
        }
    }
}

#[derive(Debug)]
/// Failure to initialize or operate the daemon runtime.
pub struct DaemonError(String);

impl DaemonError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DaemonError {}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "integration-style tests use bounded local fixtures"
    )]

    use super::*;
    use crate::config::Mode;
    use crate::ddcutil::DriverError;
    use crate::protocol;
    use crate::scheduler::DisplayState;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Clone, Default)]
    struct MockDriver {
        applied: Arc<Mutex<Vec<DisplayState>>>,
        failures_remaining: Arc<Mutex<u32>>,
    }

    impl DisplayDriver for MockDriver {
        fn apply(&mut self, state: DisplayState) -> Result<(), DriverError> {
            self.applied.lock().expect("mock lock").push(state);
            let should_fail = {
                let mut failures = self.failures_remaining.lock().expect("failure lock");
                if *failures > 0 {
                    *failures -= 1;
                    true
                } else {
                    false
                }
            };
            if should_fail {
                return Err(DriverError::new("mock display unavailable"));
            }
            Ok(())
        }
    }

    fn runtime_fixture() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        std::env::temp_dir().join(format!("cp-{}-{nonce:x}", std::process::id()))
    }

    const fn manual_state() -> DisplayState {
        DisplayState {
            brightness: 12,
            green: 34,
            blue: 56,
        }
    }

    fn wait_for_daemon(socket: &Path) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if socket.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(socket.exists(), "daemon socket did not appear");
    }

    #[test]
    fn socket_path_shares_status_runtime_directory() {
        assert_eq!(
            control_socket_path(Path::new("/run/user/1000/circadian-plus/status.json")),
            PathBuf::from("/run/user/1000/circadian-plus/control.sock")
        );
    }

    #[test]
    fn control_socket_drives_and_acknowledges_state() {
        let runtime = runtime_fixture();
        let status_path = runtime.join("status.json");
        let socket_path = control_socket_path(&status_path);
        let config = Config {
            mode: Mode::Fixed,
            daemon: crate::config::Daemon {
                status_file: status_path.to_string_lossy().into_owned(),
                idle_tick_seconds: 1,
                retry_seconds: 1,
                ..crate::config::Daemon::default()
            },
            ..Config::default()
        };
        let driver = MockDriver::default();
        let applied = driver.applied.clone();
        let shutdown = Arc::new(AtomicBool::new(false));
        let thread_shutdown = shutdown.clone();
        let daemon = std::thread::spawn(move || run_until(&config, driver, &thread_shutdown));

        wait_for_daemon(&socket_path);
        let initial = protocol::send_control(&socket_path, ControlCommand::Status)
            .expect("status request succeeds");
        let automatic = initial.desired;

        let manual = protocol::send_control(&socket_path, ControlCommand::Set(manual_state()))
            .expect("set request is acknowledged");
        assert_eq!(manual.applied, Some(manual_state()));
        assert_eq!(manual.target, manual_state());

        let resumed = protocol::send_control(&socket_path, ControlCommand::Resume)
            .expect("resume request is acknowledged");
        assert_eq!(resumed.applied, Some(automatic));

        let published: Status = serde_json::from_slice(
            &fs::read(&status_path).expect("atomic status file is readable"),
        )
        .expect("published status is valid JSON");
        assert_eq!(published.applied, Some(automatic));
        let mode = fs::metadata(&socket_path)
            .expect("socket metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        shutdown.store(true, Ordering::SeqCst);
        daemon
            .join()
            .expect("daemon thread joins")
            .expect("daemon exits cleanly");
        assert!(!socket_path.exists());
        assert!(applied.lock().expect("mock lock").len() >= 3);
        fs::remove_dir_all(&runtime).expect("remove isolated fixture");
    }

    #[test]
    fn duplicate_daemon_socket_is_rejected() {
        let runtime = runtime_fixture();
        let socket = runtime.join("control.sock");
        let first = bind_control_socket(&socket).expect("first bind succeeds");
        assert!(bind_control_socket(&socket).is_err());
        drop(first);
        fs::remove_file(&socket).expect("remove fixture socket");
        fs::remove_dir_all(&runtime).expect("remove isolated fixture");
    }

    #[test]
    fn stale_socket_is_replaced() {
        let runtime = runtime_fixture();
        fs::create_dir_all(&runtime).expect("create fixture directory");
        let socket = runtime.join("control.sock");
        drop(UnixListener::bind(&socket).expect("create stale socket"));

        let replacement = bind_control_socket(&socket).expect("replace stale socket");
        drop(replacement);
        fs::remove_file(&socket).expect("remove fixture socket");
        fs::remove_dir_all(&runtime).expect("remove isolated fixture");
    }

    #[test]
    fn non_socket_control_path_is_preserved() {
        let runtime = runtime_fixture();
        fs::create_dir_all(&runtime).expect("create fixture directory");
        let path = runtime.join("control.sock");
        fs::write(&path, b"do not remove").expect("create fixture file");

        assert!(bind_control_socket(&path).is_err());
        assert_eq!(
            fs::read(&path).expect("fixture file remains"),
            b"do not remove"
        );
        fs::remove_file(&path).expect("remove fixture file");
        fs::remove_dir_all(&runtime).expect("remove isolated fixture");
    }

    #[test]
    fn failed_display_write_retries_while_status_is_polled() {
        let runtime = runtime_fixture();
        let status_path = runtime.join("status.json");
        let socket_path = control_socket_path(&status_path);
        let config = Config {
            mode: Mode::Fixed,
            daemon: crate::config::Daemon {
                status_file: status_path.to_string_lossy().into_owned(),
                idle_tick_seconds: 30,
                retry_seconds: 1,
                ..crate::config::Daemon::default()
            },
            ..Config::default()
        };
        let driver = MockDriver {
            failures_remaining: Arc::new(Mutex::new(1)),
            ..MockDriver::default()
        };
        let applied = driver.applied.clone();
        let shutdown = Arc::new(AtomicBool::new(false));
        let thread_shutdown = shutdown.clone();
        let daemon = std::thread::spawn(move || run_until(&config, driver, &thread_shutdown));

        wait_for_daemon(&socket_path);
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_error = false;
        let mut recovered = false;
        while Instant::now() < deadline {
            let status = protocol::send_control(&socket_path, ControlCommand::Status)
                .expect("status polling succeeds");
            saw_error |= status.last_error.is_some();
            if saw_error && status.last_error.is_none() && status.applied == Some(status.desired) {
                recovered = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        shutdown.store(true, Ordering::SeqCst);
        daemon
            .join()
            .expect("daemon thread joins")
            .expect("daemon exits cleanly");
        assert!(saw_error, "failed display write was not published");
        assert!(recovered, "failed display write was not retried promptly");
        assert!(applied.lock().expect("mock lock").len() >= 2);
        fs::remove_dir_all(&runtime).expect("remove isolated fixture");
    }
}
