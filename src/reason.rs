//! Port of `Stripe\Reason` and `Stripe\ReasonRequest`.

use crate::value::Value;

/// Information on the API request that instigated the event.
#[derive(Clone, Debug, PartialEq)]
pub struct ReasonRequest {
    /// ID of the API request that caused the event.
    pub id: Value,
    /// The idempotency key transmitted during the request.
    pub idempotency_key: Value,
}

impl ReasonRequest {
    pub fn new(json: &Value) -> Self {
        ReasonRequest { id: json["id"].clone(), idempotency_key: json["idempotency_key"].clone() }
    }
}

/// Reason for an event.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    /// Event reason type.
    pub type_: Value,
    /// Information on the API request that instigated the event.
    pub request: Option<ReasonRequest>,
}

impl Reason {
    pub fn new(json: &Value) -> Self {
        let type_ = json["type"].clone();

        let request = if type_ == "request" { Some(ReasonRequest::new(&json["request"])) } else { None };
        Reason { type_, request }
    }
}
