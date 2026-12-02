//! Port of `Stripe\UnhandledNotificationDetails`.

/// What the fallback callback of an event notification handler is told about
/// the notification no callback was registered for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnhandledNotificationDetails {
    /// Whether the SDK has types for this event.
    pub is_known_event_type: bool,
}

impl UnhandledNotificationDetails {
    pub fn new(is_known_event_type: bool) -> Self {
        UnhandledNotificationDetails { is_known_event_type }
    }
}
