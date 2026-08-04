use crate::controller::ControlCommand;
use crate::scheduler::DisplayState;
use crate::status::Status;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub fn parse_request(value: &str) -> Result<ControlCommand, ProtocolError> {
    let mut fields = value.split_whitespace();
    let command = fields
        .next()
        .ok_or_else(|| ProtocolError::new("empty request"))?;
    let request = match command {
        "status" => ControlCommand::Status,
        "pause" => ControlCommand::Pause,
        "resume" => ControlCommand::Resume,
        "day" => ControlCommand::Day,
        "night" => ControlCommand::Night,
        "set" => {
            let brightness = parse_level(&mut fields, "brightness")?;
            let green = parse_level(&mut fields, "green")?;
            let blue = parse_level(&mut fields, "blue")?;
            ControlCommand::Set(DisplayState {
                brightness,
                green,
                blue,
            })
        }
        _ => return Err(ProtocolError::new(format!("unknown command {command:?}"))),
    };
    if fields.next().is_some() {
        return Err(ProtocolError::new("unexpected request arguments"));
    }
    Ok(request)
}

fn encode_request(command: ControlCommand) -> String {
    match command {
        ControlCommand::Status => "status".to_string(),
        ControlCommand::Pause => "pause".to_string(),
        ControlCommand::Resume => "resume".to_string(),
        ControlCommand::Day => "day".to_string(),
        ControlCommand::Night => "night".to_string(),
        ControlCommand::Set(state) => {
            format!("set {} {} {}", state.brightness, state.green, state.blue)
        }
    }
}

fn parse_level<'a>(
    fields: &mut impl Iterator<Item = &'a str>,
    name: &str,
) -> Result<u16, ProtocolError> {
    fields
        .next()
        .ok_or_else(|| ProtocolError::new("set requires brightness, green, and blue values"))?
        .parse()
        .map_err(|error| ProtocolError::new(format!("invalid {name}: {error}")))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ControlResponse {
    pub ok: bool,
    pub status: Option<Status>,
    pub error: Option<String>,
}

impl ControlResponse {
    #[must_use]
    pub const fn success(status: Status) -> Self {
        Self {
            ok: true,
            status: Some(status),
            error: None,
        }
    }

    pub fn failure(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            status: None,
            error: Some(error.into()),
        }
    }
}

/// Send one request to the running daemon and return its acknowledged status.
///
/// # Errors
///
/// Returns an error when the daemon is unavailable, the protocol is invalid,
/// or the daemon rejects the request.
pub fn send_control(socket: &Path, command: ControlCommand) -> Result<Status, ProtocolError> {
    let mut stream = UnixStream::connect(socket).map_err(|error| {
        ProtocolError::new(format!(
            "cannot connect to Circadian+ daemon at {}: {error}",
            socket.display()
        ))
    })?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(ProtocolError::from)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(ProtocolError::from)?;
    stream
        .write_all(encode_request(command).as_bytes())
        .map_err(ProtocolError::from)?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(ProtocolError::from)?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(ProtocolError::from)?;
    let response: ControlResponse = serde_json::from_str(&response)
        .map_err(|error| ProtocolError::new(format!("invalid daemon response: {error}")))?;
    if response.ok {
        response
            .status
            .ok_or_else(|| ProtocolError::new("daemon returned no status"))
    } else {
        Err(ProtocolError::new(
            response
                .error
                .unwrap_or_else(|| "daemon request failed".to_string()),
        ))
    }
}

#[derive(Debug)]
/// Failure to connect, exchange, or decode a daemon control request.
pub struct ProtocolError(String);

impl ProtocolError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl From<std::io::Error> for ProtocolError {
    fn from(error: std::io::Error) -> Self {
        Self::new(error.to_string())
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ProtocolError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands_strictly() {
        assert_eq!(parse_request("status").ok(), Some(ControlCommand::Status));
        assert_eq!(parse_request("pause").ok(), Some(ControlCommand::Pause));
        assert_eq!(parse_request("resume").ok(), Some(ControlCommand::Resume));
        assert_eq!(parse_request("day").ok(), Some(ControlCommand::Day));
        assert_eq!(parse_request("night").ok(), Some(ControlCommand::Night));
        assert_eq!(
            parse_request("set 5 0 0").ok(),
            Some(ControlCommand::Set(DisplayState {
                brightness: 5,
                green: 0,
                blue: 0,
            }))
        );
        assert!(parse_request("set").is_err());
        assert!(parse_request("status extra").is_err());
        assert!(parse_request("unknown").is_err());
    }

    #[test]
    fn encodes_every_command() {
        assert_eq!(encode_request(ControlCommand::Status), "status");
        assert_eq!(encode_request(ControlCommand::Pause), "pause");
        assert_eq!(encode_request(ControlCommand::Resume), "resume");
        assert_eq!(encode_request(ControlCommand::Day), "day");
        assert_eq!(encode_request(ControlCommand::Night), "night");
        assert_eq!(
            encode_request(ControlCommand::Set(DisplayState {
                brightness: 5,
                green: 0,
                blue: 0,
            })),
            "set 5 0 0"
        );
    }
}
