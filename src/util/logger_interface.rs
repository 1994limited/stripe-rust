//! Port of `Stripe\Util\LoggerInterface`.

/// Describes a logger instance. Compatible in spirit with PSR-3's `error`.
pub trait LoggerInterface: Send + Sync {
    /// Runtime errors that do not require immediate action but should
    /// typically be logged and monitored.
    fn error(&self, message: &str);
}
