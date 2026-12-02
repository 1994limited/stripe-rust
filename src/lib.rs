//! A Rust port of [stripe-php](https://github.com/stripe/stripe-php).
//!
//! The API mirrors stripe-php closely: a dynamic [`StripeObject`] at the
//! core, typed resource wrappers on top, a [`StripeClient`] with services,
//! and the legacy resource-level static API driven by the global [`Stripe`]
//! configuration. Everything that talks to the network is `async` (Tokio).

#[doc(hidden)]
pub use serde_json as __serde_json;
pub use serde_json::json;

pub mod api_requestor;
pub mod api_resource;
pub mod api_response;
pub mod base_stripe_client;
pub mod collection;
pub mod error;
pub mod error_object;
pub mod generated;
pub mod http_client;
pub mod oauth;
pub mod object_types;
pub mod request_telemetry;
pub mod resources_ext;
pub mod search_result;
pub mod service;
pub mod stripe;
pub mod stripe_client;
pub mod stripe_context;
pub mod stripe_object;
pub mod telemetry_id;
pub mod util;
pub mod v2;
pub mod value;
pub mod webhook;
pub mod webhook_signature;

pub use api_requestor::ApiRequestor;
pub use api_response::ApiResponse;
pub use base_stripe_client::BaseStripeClient;
pub use collection::Collection;
pub use error::{ApiError, ApiErrorKind, Error, Result, SignatureVerificationError};
pub use error_object::{ErrorObject, OAuthErrorObject};
pub use generated::resources::*;
pub use oauth::OAuth;
pub use request_telemetry::RequestTelemetry;
pub use search_result::SearchResult;
pub use stripe::Stripe;
pub use stripe_client::StripeClient;
pub use stripe_context::StripeContext;
pub use stripe_object::{ClassMeta, StripeClass, StripeObject};
pub use telemetry_id::TelemetryId;
pub use util::request_options::{Opts, RequestOptions};
pub use value::{FileParam, Map, Value};
pub use webhook::Webhook;
pub use webhook_signature::WebhookSignature;
