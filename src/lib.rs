//! A Rust port of [stripe-php](https://github.com/stripe/stripe-php).
//!
//! The API mirrors stripe-php closely: a dynamic [`StripeObject`] at the
//! core, typed resource wrappers on top, a [`StripeClient`] with services,
//! and the legacy resource-level static API driven by the global [`Stripe`]
//! configuration. Everything that talks to the network is `async` (Tokio).

#[doc(hidden)]
pub use serde_json as __serde_json;
#[doc(hidden)]
pub use serde as __serde;
pub use serde_json::json;

pub mod abstract_event_notification_handler;
pub mod api_requestor;
pub mod api_resource;
pub mod api_response;
pub mod base_stripe_client;
pub mod collection;
pub mod error;
pub mod error_object;
pub mod expandable;
pub mod generated;
pub mod http_client;
#[cfg(feature = "legacy-static-api")]
pub mod oauth;
pub mod reason;
pub mod related_object;
pub mod object_types;
pub mod params;
pub mod params_support;
pub mod request;
pub mod request_telemetry;
pub mod resources_ext;
pub mod search_result;
pub mod serde_impls;
pub mod service;
pub mod stripe;
pub mod stripe_client;
pub mod stripe_context;
pub mod stripe_event_notification_handler;
pub mod stripe_object;
pub mod telemetry_id;
#[cfg(feature = "testing")]
pub mod testing;
pub mod typed;
pub mod unhandled_notification_details;
pub mod util;
pub mod v2;
pub mod value;
pub mod webhook;
pub mod webhook_signature;

pub use abstract_event_notification_handler::{AbstractEventNotificationHandler, HandlerError, HandlerResult};
pub use api_requestor::ApiRequestor;
pub use api_response::ApiResponse;
pub use base_stripe_client::BaseStripeClient;
pub use collection::Collection;
pub use error::{ApiError, ApiErrorKind, Error, NetworkError, Result, SignatureVerificationError};
pub use error_object::{ErrorObject, OAuthErrorObject};
pub use expandable::Expandable;
pub use generated::resources::*;
#[cfg(feature = "legacy-static-api")]
pub use oauth::OAuth;
pub use params::IntoParams;
pub use reason::{Reason, ReasonRequest};
pub use related_object::{AnyRelatedObject, RelatedObject, RelatedObjectClass, RelatedSingletonObject};
pub use request::{Request, StreamRequest};
pub use request_telemetry::RequestTelemetry;
pub use search_result::SearchResult;
pub use stripe::Stripe;
pub use stripe_client::StripeClient;
pub use stripe_context::StripeContext;
pub use stripe_event_notification_handler::{StripeEventNotificationHandler, StripeEventNotificationHandlerWithoutVerification};
pub use stripe_object::{ClassMeta, StripeClass, StripeObject};
pub use telemetry_id::TelemetryId;
pub use unhandled_notification_details::UnhandledNotificationDetails;
pub use util::request_options::{Opts, RequestOptions};
pub use value::{FileParam, Map, Value};
pub use webhook::Webhook;
pub use webhook_signature::WebhookSignature;

/// Compiles the examples in the README as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
