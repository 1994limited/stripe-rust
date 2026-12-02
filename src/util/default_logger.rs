//! Port of `Stripe\Util\DefaultLogger`.

use super::logger_interface::LoggerInterface;
use std::io::Write;
use std::sync::{Arc, Mutex};

/// A very basic implementation of [`LoggerInterface`] that has just enough
/// functionality that it can be the default for this library.
///
/// It mirrors PHP's `error_log($message, $messageType, $destination)`: by
/// default (`message_type` 0) messages go to stderr; with `message_type` 3
/// they are appended verbatim to the file named by `destination`.
#[derive(Clone, Default)]
pub struct DefaultLogger {
    pub message_type: i32,
    pub destination: Option<String>,
    /// When set, messages are written here instead.
    sink: Option<Arc<Mutex<Vec<String>>>>,
}

impl DefaultLogger {
    pub fn new() -> Self {
        Self::default()
    }

    /// A logger capturing into a shared buffer instead of stderr.
    pub fn with_sink(sink: Arc<Mutex<Vec<String>>>) -> Self {
        DefaultLogger { sink: Some(sink), ..Self::default() }
    }

    /// A logger appending to a file (`error_log($message, 3, $destination)`).
    pub fn with_destination(destination: impl Into<String>) -> Self {
        DefaultLogger { message_type: 3, destination: Some(destination.into()), sink: None }
    }
}

impl LoggerInterface for DefaultLogger {
    fn error(&self, message: &str) {
        if let Some(s) = &self.sink {
            s.lock().unwrap_or_else(|e| e.into_inner()).push(message.to_string());
            return;
        }
        if let (3, Some(destination)) = (self.message_type, &self.destination) {
            // Like error_log, failures to log are not errors of the caller.
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(destination) {
                let _ = file.write_all(message.as_bytes());
            }
            return;
        }
        eprintln!("{message}");
    }
}
