use crate::scheduler::DisplayState;
use crate::status::Status;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlRequest {
    Status,
    Pause,
    Resume,
    Day,
    Night,
    Set(DisplayState),
}

impl ControlRequest {
    /// Parse the one-line local control protocol.
    ///
    /// # Errors
    ///
    /// Returns an error for unknown commands, missing values, or extra fields.
    pub fn parse(value: &str) -> Result<Self, ProtocolError> {
        let mut fields = value.split_whitespace();
        let command = fields
            .next()
            .ok_or_else(|| ProtocolError::new("empty request"))?;
        let request = match command {
            "status" => Self::Status,
            "pause" => Self::Pause,
            "resume" => Self::Resume,
            "day" => Self::Day,
            "night" => Self::Night,
            "set" => {
                let brightness = parse_level(&mut fields, "brightness")?;
                let green = parse_level(&mut fields, "green")?;
                let blue = parse_level(&mut fields, "blue")?;
                Self::Set(DisplayState {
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

    fn wire(self) -> String {
        match self {
            Self::Status => "status".to_string(),
            Self::Pause => "pause".to_string(),
            Self::Resume => "resume".to_string(),
            Self::Day => "day".to_string(),
            Self::Night => "night".to_string(),
            Self::Set(state) => {
                format!("set {} {} {}", state.brightness, state.green, state.blue)
            }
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
    pub(crate) const fn success(status: Status) -> Self {
        Self {
            ok: true,
            status: Some(status),
            error: None,
        }
    }

    pub(crate) fn failure(error: impl Into<String>) -> Self {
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
pub fn request(socket: &Path, command: ControlRequest) -> Result<Status, ProtocolError> {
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
        .write_all(command.wire().as_bytes())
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
        assert_eq!(
            ControlRequest::parse("status").ok(),
            Some(ControlRequest::Status)
        );
        assert_eq!(
            ControlRequest::parse("set 5 0 0").ok(),
            Some(ControlRequest::Set(DisplayState {
                brightness: 5,
                green: 0,
                blue: 0,
            }))
        );
        assert!(ControlRequest::parse("set").is_err());
        assert!(ControlRequest::parse("status extra").is_err());
        assert!(ControlRequest::parse("unknown").is_err());
    }
}
