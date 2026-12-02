//! Port of `Stripe\ApiResponse`.

use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::value::Value;

/// A response from the Stripe API.
#[derive(Clone, Debug, PartialEq)]
pub struct ApiResponse {
    pub headers: CaseInsensitiveArray,
    pub body: String,
    /// The decoded body, as plain arrays/maps (never objects).
    pub json: Value,
    pub code: u16,
}

impl ApiResponse {
    pub fn new(body: impl Into<String>, code: u16, headers: CaseInsensitiveArray, json: Value) -> Self {
        ApiResponse { body: body.into(), code, headers, json }
    }
}
