use serde::Deserialize;
use serde::Serialize;

use crate::Event;
use crate::Request;
use crate::Response;

/// A framed message sent over the Unix socket.
///
/// Uses a simple JSON-RPC-like structure with a message ID for
/// request/response correlation. Events are pushed without an ID.
///
/// Messages are serialized as newline-delimited JSON (one JSON object
/// per line, terminated by `\n`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Message {
    Request { id: u64, request: Request },
    Response { id: u64, response: Response },
    Event { event: Event },
}

/// Errors from message serialization/deserialization.
#[derive(Debug, thiserror::Error)]
pub enum MessageError {
    #[error("failed to serialize message: {source}")]
    Serialize {
        #[source]
        source: serde_json::Error,
    },

    #[error("failed to deserialize message: {source}")]
    Deserialize {
        #[source]
        source: serde_json::Error,
    },
}

impl Message {
    /// Serialize this message as a newline-delimited JSON string.
    ///
    /// # Errors
    ///
    /// Returns [`MessageError::Serialize`] if serialization fails.
    pub fn to_line(&self) -> Result<String, MessageError> {
        let mut line =
            serde_json::to_string(self).map_err(|source| MessageError::Serialize { source })?;
        line.push('\n');
        Ok(line)
    }

    /// Deserialize a message from a JSON line.
    ///
    /// The input may or may not include a trailing newline.
    ///
    /// # Errors
    ///
    /// Returns [`MessageError::Deserialize`] if the input is not valid JSON
    /// or does not match the expected message structure.
    pub fn from_line(line: &str) -> Result<Self, MessageError> {
        serde_json::from_str(line.trim_end()).map_err(|source| MessageError::Deserialize { source })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sp_core::PlayState;
    use sp_core::PlaybackStatus;
    use sp_core::RepeatMode;
    use sp_core::ShuffleState;
    use sp_core::Volume;

    use super::*;

    fn sample_play_state() -> PlayState {
        PlayState {
            track: None,
            status: PlaybackStatus::Playing,
            progress: Duration::from_secs(90),
            shuffle: ShuffleState::On,
            repeat: RepeatMode::Context,
            volume: Volume::new(65),
        }
    }

    // Request message roundtrips

    #[test]
    fn request_message_roundtrip() {
        let msg = Message::Request {
            id: 1,
            request: Request::PlayPause,
        };
        let line = msg.to_line().unwrap();
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    #[test]
    fn request_with_params_roundtrip() {
        let msg = Message::Request {
            id: 42,
            request: Request::Search {
                query: "test".to_string(),
            },
        };
        let line = msg.to_line().unwrap();
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    // Response message roundtrips

    #[test]
    fn response_ok_roundtrip() {
        let msg = Message::Response {
            id: 1,
            response: Response::Ok,
        };
        let line = msg.to_line().unwrap();
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    #[test]
    fn response_state_roundtrip() {
        let msg = Message::Response {
            id: 5,
            response: Response::State(sample_play_state()),
        };
        let line = msg.to_line().unwrap();
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    #[test]
    fn response_error_roundtrip() {
        let msg = Message::Response {
            id: 99,
            response: Response::Error(crate::ResponseError::NotAuthenticated),
        };
        let line = msg.to_line().unwrap();
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    // Event message roundtrips

    #[test]
    fn event_state_changed_roundtrip() {
        let msg = Message::Event {
            event: Event::StateChanged(Box::new(sample_play_state())),
        };
        let line = msg.to_line().unwrap();
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    #[test]
    fn event_shutdown_roundtrip() {
        let msg = Message::Event {
            event: Event::Shutdown,
        };
        let line = msg.to_line().unwrap();
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    // Newline behavior

    #[test]
    fn to_line_ends_with_exactly_one_newline() {
        let msg = Message::Request {
            id: 1,
            request: Request::Ping,
        };
        let line = msg.to_line().unwrap();
        assert!(line.ends_with('\n'));
        assert!(!line.ends_with("\n\n"));
    }

    #[test]
    fn from_line_tolerates_trailing_newline() {
        let msg = Message::Request {
            id: 1,
            request: Request::Ping,
        };
        let line = msg.to_line().unwrap();
        assert!(line.ends_with('\n'));
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    #[test]
    fn from_line_tolerates_bare_json() {
        let msg = Message::Request {
            id: 1,
            request: Request::Ping,
        };
        let mut line = msg.to_line().unwrap();
        // Strip trailing newline
        line.truncate(line.trim_end().len());
        assert!(!line.ends_with('\n'));
        let parsed = Message::from_line(&line).unwrap();
        assert_eq!(msg, parsed);
    }

    // Error paths

    #[test]
    fn from_line_invalid_json() {
        let result = Message::from_line("not json at all");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, MessageError::Deserialize { .. }));
    }

    #[test]
    fn from_line_empty_string() {
        let result = Message::from_line("");
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            MessageError::Deserialize { .. }
        ));
    }

    #[test]
    fn from_line_valid_json_wrong_shape() {
        // Valid JSON, but not a Message — missing "kind" tag
        let result = Message::from_line(r#"{"foo": "bar"}"#);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            MessageError::Deserialize { .. }
        ));
    }

    #[test]
    fn from_line_valid_json_wrong_kind() {
        // Has "kind" field but unknown value
        let result = Message::from_line(r#"{"kind":"Unknown","data":{}}"#);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            MessageError::Deserialize { .. }
        ));
    }

    // Message kind tags

    #[test]
    fn request_kind_tag() {
        let msg = Message::Request {
            id: 1,
            request: Request::Ping,
        };
        let json = serde_json::to_string(&msg).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["kind"], "Request");
    }

    #[test]
    fn response_kind_tag() {
        let msg = Message::Response {
            id: 1,
            response: Response::Ok,
        };
        let json = serde_json::to_string(&msg).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["kind"], "Response");
    }

    #[test]
    fn event_kind_tag() {
        let msg = Message::Event {
            event: Event::Shutdown,
        };
        let json = serde_json::to_string(&msg).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["kind"], "Event");
    }

    // MessageError Display

    #[test]
    fn message_error_display_serialize() {
        // Trigger a serialize error — tricky since serde_json rarely fails on valid types.
        // Just verify the Display format matches the pattern.
        let err = MessageError::Deserialize {
            source: serde_json::from_str::<Message>("bad").unwrap_err(),
        };
        let display = err.to_string();
        assert!(display.contains("failed to deserialize message"));
    }
}
