mod client;
mod error;

pub use crate::client::Client;
pub use crate::client::daemon_is_running;
pub use crate::error::ClientError;
