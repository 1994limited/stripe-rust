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
//!
//! # Typed parameters
//!
//! Every service method whose parameters stripe-php documents has a struct
//! here, generated from the array shape in its docblock, so that a misspelt
//! key or a value of the wrong type does not compile:
//!
//! ```
//! use stripe::params::subscriptions::{Create, CreateItems, SubscriptionCollectionMethod};
//! use stripe::{IntoParams, json};
//!
//! let typed = Create::new()
//!     .customer("cus_123")
//!     .items([CreateItems::new().price("price_123").quantity(2)])
//!     .collection_method(SubscriptionCollectionMethod::SendInvoice)
//!     .days_until_due(30)
//!     .metadata([("order", "6735")])
//!     .expand(["latest_invoice"]);
//!
//! let dynamic = json!({
//!     "collection_method": "send_invoice",
//!     "customer": "cus_123",
//!     "days_until_due": 30,
//!     "expand": ["latest_invoice"],
//!     "items": [{"price": "price_123", "quantity": 2}],
//!     "metadata": {"order": "6735"},
//! });
//! assert_eq!(typed.into_params().unwrap(), dynamic.into_params().unwrap());
//! ```
//!
//! **Where to find a struct.** The module is the accessor chain of the
//! service and the struct is the method name in CamelCase:
//! `client.subscriptions().create(..)` takes
//! [`params::subscriptions::Create`](subscriptions::Create),
//! `client.checkout().sessions().list_line_items(..)` takes
//! [`params::checkout::sessions::ListLineItems`](checkout::sessions::ListLineItems).
//! A nested array shape is a struct named after its parent and its key
//! (`items` of `Create` is `CreateItems`, its `price_data` is
//! `CreateItemsPriceData`). Two names in one module may be the same type: a
//! nested shape that repeats an earlier one is a type alias of it
//! (`UpdateItemsPriceData` is `CreateItemsPriceData`).
//!
//! **Building one.** Required keys are the arguments of `new(..)`, in
//! stripe-php's order; every optional key is a by-value setter. Strings take
//! `impl Into<String>`, lists any iterator, maps such as `metadata` any
//! iterator of pairs. Fields are public. A struct is sent with its keys in
//! stripe-php's order and without the optional keys that were not set, which
//! is exactly what the equivalent `json!` sends.
//!
//! **Unsetting.** A key stripe-php documents as `null|T` also has an
//! `unset_<key>()` method, which sends it empty (stripe-php's `null`):
//! `customers::Update::new().unset_metadata()`. In the field this is
//! `Some(Nullable::Null)`, as opposed to `None` for "not sent".
//!
//! **Enums.** A string key the returned resource has class constants for
//! (`Subscription::COLLECTION_METHOD_*`) takes an enum,
//! `#[non_exhaustive]` and with an `Other(String)` variant; the setter also
//! takes the string, so a value newer than this library needs no escape
//! hatch: `.collection_method("send_invoice")`. Unions have enums with a
//! `From` for each member: [`IntOrString`] (`up_to: 1000` or `"inf"`),
//! [`BoolOrString`], [`IntOrRange`] (`created(1700000000)` or
//! `created(RangeQuery::new().gte(1700000000))`), and a generated one where
//! a key is an object or an ID.
//!
//! **Escape hatches.** `json!` is accepted everywhere a typed struct is, and
//! a typed struct converts into a [`Value`] to be changed by hand:
//! `Value::from(params)` or [`Params::into_value`]. The few keys stripe-php
//! does not type precisely are `Value`s (listed in
//! `src/generated/MANIFEST.txt`), and so are the methods whose docblock has
//! no array shape (they have no struct).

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

// Typed parameters: one struct per service method, generated from the array
// shapes in stripe-php's docblocks (`src/generated/params/`), and what they
// are built from (`src/params_support.rs`).
pub use crate::generated::params::*;
pub use crate::params_support::{BoolOrString, IntOrRange, IntOrString, Nullable, Params, RangeQuery, StringMap};
