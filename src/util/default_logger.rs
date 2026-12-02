//! Port of `Stripe\Util\DefaultLogger`.

use super::logger_interface::LoggerInterface;
use std::sync::{Arc, Mutex};

/// A very basic logger that writes to stderr (PHP: `error_log`).
#[derive(Clone, Default)]
pub struct DefaultLogger {
    /// When set, messages are written here instead of stderr.
    sink: Option<Arc<Mutex<Vec<String>>>>,
}

impl DefaultLogger {
    pub fn new() -> Self {
        Self::default()
    }

    /// A logger capturing into a shared buffer instead of stderr.
    pub fn with_sink(sink: Arc<Mutex<Vec<String>>>) -> Self {
        DefaultLogger { sink: Some(sink) }
    }
}

impl LoggerInterface for DefaultLogger {
    fn error(&self, message: &str) {
        match &self.sink {
            Some(s) => s.lock().unwrap_or_else(|e| e.into_inner()).push(message.to_string()),
            None => eprintln!("{message}"),
        }
    }
}
