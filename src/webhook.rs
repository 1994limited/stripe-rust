//! Port of `Stripe\Webhook`.

use crate::error::{Error, Result};
use crate::stripe::IntoOptString;
use crate::generated::resources::Event;
use crate::stripe_object::{StripeClass, StripeObject};
use crate::util::request_options::RequestOptions;
use crate::value::Value;
use crate::webhook_signature::WebhookSignature;

pub struct Webhook;

impl Webhook {
    pub const DEFAULT_TOLERANCE: i64 = 300;

    /// Returns a [snapshot Event](https://docs.stripe.com/event-destinations#snapshot-payload)
    /// instance (an object of class `stripe::Event`) using the provided JSON
    /// payload. Returns an `Error::UnexpectedValue` if the payload is not
    /// valid JSON, and an `Error::SignatureVerification` if the signature
    /// verification fails for any reason. To work with a webhook that has
    /// already been verified (i.e. one from a cloud provider, an
    /// asynchronous queue, or during testing), see
    /// [`Webhook::construct_event_without_verification`].
    ///
    /// * `payload` — the payload sent by Stripe
    /// * `sig_header` — the contents of the signature header sent by Stripe
    /// * `secret` — secret used to generate the signature
    /// * `tolerance` — maximum difference allowed between the header's
    ///   timestamp and the current time (PHP's default is
    ///   [`Webhook::DEFAULT_TOLERANCE`])
    pub fn construct_event(payload: impl AsRef<[u8]>, sig_header: impl AsRef<[u8]>, secret: impl IntoOptString, tolerance: i64) -> Result<StripeObject> {
        let payload = payload.as_ref();
        WebhookSignature::verify_header(payload, sig_header, secret, Some(tolerance))?;

        Self::build_v1_event(Self::parse_payload(payload)?)
    }

    /// Constructs a snapshot event from an incoming webhook without first
    /// verifying its authenticity. Should be used after calling
    /// [`WebhookSignature::verify_header`] or with input from a trusted
    /// source (such as an AWS EventBridge or Azure Event Grid payload). Or,
    /// to verify & construct in a single call, use
    /// [`Webhook::construct_event`] instead.
    pub fn construct_event_without_verification(payload: impl AsRef<[u8]>) -> Result<StripeObject> {
        Self::build_v1_event(Self::maybe_extract_from_cloud_provider_envelope(payload)?)
    }

    fn build_v1_event(data: Value) -> Result<StripeObject> {
        if data.get("object").is_some_and(|o| *o == "v2.core.event") {
            return Err(Error::unexpected_value(
                "You passed a thin event notification to a method that expects a webhook body. Use the corresponding parseEventNotification* method instead.",
            ));
        }

        // `Event::constructFrom($data)`: always an Event, whatever the
        // payload's own `object` field says.
        Ok(StripeObject::construct_from_class(Event::CLASS, data, RequestOptions::default(), "v1"))
    }

    /// Internal helper for parsing a JSON string into an associative array.
    /// Returns an `Error::UnexpectedValue` if the payload is not valid JSON.
    pub fn parse_payload(payload: impl AsRef<[u8]>) -> Result<Value> {
        let Ok(text) = std::str::from_utf8(payload.as_ref()) else {
            return Err(Error::unexpected_value("Invalid JSON payload: Malformed UTF-8 characters, possibly incorrectly encoded"));
        };
        match serde_json::from_str::<serde_json::Value>(text) {
            Ok(data) => Ok(Value::from(data)),
            Err(_) => Err(Error::unexpected_value("Invalid JSON payload: Syntax error")),
        }
    }

    /// Internal helper to extract the inner event data from an AWS
    /// EventBridge or Azure Event Grid envelope, or returns the parsed
    /// payload as-is if it is already a raw Stripe event.
    ///
    /// Returns an `Error::UnexpectedValue` if the payload is not valid JSON
    /// or not recognized.
    pub fn maybe_extract_from_cloud_provider_envelope(payload: impl AsRef<[u8]>) -> Result<Value> {
        let data = Self::parse_payload(payload)?;

        // Could add as many checks as we want here, but we'll start simple
        if let Value::Map(map) = &data {
            if let Some(detail) = map.get("detail") {
                // AWS
                // https://docs.stripe.com/event-destinations/eventbridge#event-structure
                return Ok(detail.clone());
            }
            if map.contains_key("specversion") {
                if let Some(inner) = map.get("data") {
                    // Azure
                    // https://docs.stripe.com/event-destinations/eventgrid#event-structure
                    return Ok(inner.clone());
                }
            }
            if map.get("object").is_some_and(|o| *o == "event" || *o == "v2.core.event") {
                // Raw Stripe event: return as-is
                return Ok(data);
            }
        }

        Err(Error::unexpected_value(
            "Unrecognized event format. The payload must be an AWS EventBridge/Azure Event Grid event envelope or a Stripe webhook (thin event notification or snapshot).",
        ))
    }
}
