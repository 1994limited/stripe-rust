//! Port of `Stripe\RequestTelemetry`.

/// Tracks client request telemetry.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestTelemetry {
    /// The request's request ID.
    pub request_id: String,
    /// The request's duration in milliseconds.
    pub request_duration: i64,
    /// Names of tracked behaviors associated with this request.
    pub usage: Vec<String>,
}

impl RequestTelemetry {
    /// Initialize a new telemetry object.
    pub fn new(request_id: impl Into<String>, request_duration: i64, usage: Vec<String>) -> Self {
        RequestTelemetry { request_id: request_id.into(), request_duration, usage }
    }
}
