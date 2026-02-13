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
