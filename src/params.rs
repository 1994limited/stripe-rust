//! Request parameters.
//!
//! Anything that implements [`serde::Serialize`] can be passed where a
//! service method takes parameters:
//!
//! ```
//! use serde::Serialize;
//! use stripe::{IntoParams, json};
//!
//! #[derive(Serialize)]
//! struct CreateCustomer<'a> {
//!     email: &'a str,
//!     #[serde(skip_serializing_if = "Option::is_none")]
//!     name: Option<&'a str>,
//! }
//!
//! let typed = CreateCustomer { email: "jenny@example.com", name: None }.into_params().unwrap();
//! let dynamic = json!({"email": "jenny@example.com"}).into_params().unwrap();
//! assert_eq!(typed, dynamic);
//!
//! // `()` is "no parameters".
//! assert!(().into_params().unwrap().is_null());
//! ```
//!
//! A field that is `None` and is not skipped is sent as `null`, which in the
//! v1 API unsets the attribute (stripe-php's behaviour for a `null` in
//! `$params`); skip it with `#[serde(skip_serializing_if = "Option::is_none")]`
//! to leave the attribute alone.

use crate::error::Result;
use crate::value::Value;
use serde::Serialize;

pub use crate::serde_impls::to_value;

/// Conversion into request parameters: `json!({...})`, `()`, a
/// [`Value`], a map, an `Option`, a reference to any of these, or your own
/// `#[derive(Serialize)]` struct.
///
/// The conversion keeps integers, floats and key order as they are, and a
/// [`Value`] (file uploads and nested objects included) comes out unchanged.
pub trait IntoParams {
    fn into_params(self) -> Result<Value>;
}

impl<T: Serialize> IntoParams for T {
    fn into_params(self) -> Result<Value> {
        to_value(&self)
    }
}
