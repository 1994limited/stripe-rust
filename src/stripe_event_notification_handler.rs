//! Port of `Stripe\StripeEventNotificationHandler` and
//! `Stripe\StripeEventNotificationHandlerWithoutVerification`.
//!
//! ```no_run
//! # async fn example(payload: &str, sig_header: &str) -> stripe::HandlerResult {
//! let client = stripe::StripeClient::new("sk_test_123")?;
//! // Register the callbacks once, at startup.
//! let mut handler = client.notification_handler("whsec_123", |notification, _client, details| async move {
//!     println!("unhandled {} (known: {})", notification.type_, details.is_known_event_type);
//!     Ok(())
//! })?;
//! handler.on_v1_billing_meter_error_report_triggered(|notification, _client| async move {
//!     // The typed related object, fetched with the event's context.
//!     if let Some(meter) = notification.fetch_related_object().await? {
//!         println!("meter {} reported errors", meter["id"]);
//!     }
//!     let _event = notification.fetch_event().await?;
//!     Ok(())
//! })?;
//!
//! // Then, for each incoming webhook request:
//! handler.handle(payload, sig_header).await
//! # }
//! ```

use crate::abstract_event_notification_handler::{AbstractEventNotificationHandler, HandlerResult};
use crate::base_stripe_client::BaseStripeClient;
use crate::error::{Error, Result};
use crate::stripe_client::StripeClient;
use crate::unhandled_notification_details::UnhandledNotificationDetails;
use crate::v2::event_notification::EventNotification;
use crate::webhook::Webhook;
use std::future::Future;
use std::ops::{Deref, DerefMut};

/// Routes incoming event notifications to the callback registered for their
/// event type (`handler.on_v1_billing_meter_error_report_triggered(...)`),
/// or to the fallback callback.
pub struct StripeEventNotificationHandler {
    base: AbstractEventNotificationHandler,
    webhook_secret: String,
}

impl StripeEventNotificationHandler {
    /// Constructor for StripeEventNotificationHandler.
    ///
    /// * `client` — the Stripe client to use for API interactions
    /// * `webhook_secret` — the webhook secret for verifying signatures
    /// * `fallback_callback` — a callback that's invoked for unhandled events
    pub fn new<F, Fut>(client: &BaseStripeClient, webhook_secret: &str, fallback_callback: F) -> Result<Self>
    where
        F: Fn(EventNotification, StripeClient, UnhandledNotificationDetails) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HandlerResult> + Send + 'static,
    {
        // PHP `empty()`
        if webhook_secret.is_empty() || webhook_secret == "0" {
            return Err(Error::invalid_argument("webhookSecret must be a non-empty string"));
        }

        Ok(StripeEventNotificationHandler { base: AbstractEventNotificationHandler::new(client, fallback_callback), webhook_secret: webhook_secret.to_string() })
    }

    /// Creates a handler that processes events without webhook signature
    /// verification. Intended for pre-authenticated channels like AWS
    /// EventBridge or Azure Event Grid.
    ///
    /// * `client` — the Stripe client to use for API interactions
    /// * `fallback_callback` — a callback that's invoked for unhandled events
    pub fn without_verification<F, Fut>(client: &BaseStripeClient, fallback_callback: F) -> StripeEventNotificationHandlerWithoutVerification
    where
        F: Fn(EventNotification, StripeClient, UnhandledNotificationDetails) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HandlerResult> + Send + 'static,
    {
        StripeEventNotificationHandlerWithoutVerification::new(client, fallback_callback)
    }

    /// Handles an incoming webhook payload by dispatching to the appropriate
    /// registered handler, if available.
    ///
    /// * `payload` — the raw webhook payload
    /// * `sig_header` — the value of the Stripe-Signature header
    ///
    /// Fails with a [`stripe::Error`](crate::Error) if the signature or the
    /// payload is invalid, and with any error returned by a registered
    /// callback.
    pub async fn handle(&self, payload: impl AsRef<[u8]>, sig_header: impl AsRef<[u8]>) -> HandlerResult {
        self.base.mark_handled();

        let notif = self.base.client.parse_event_notification(payload, sig_header, self.webhook_secret.as_str(), Webhook::DEFAULT_TOLERANCE)?;

        self.base.dispatch(notif).await
    }
}

impl Deref for StripeEventNotificationHandler {
    type Target = AbstractEventNotificationHandler;
    fn deref(&self) -> &AbstractEventNotificationHandler {
        &self.base
    }
}
impl DerefMut for StripeEventNotificationHandler {
    fn deref_mut(&mut self) -> &mut AbstractEventNotificationHandler {
        &mut self.base
    }
}

/// A variant of [`StripeEventNotificationHandler`] that parses events
/// without verifying webhook signatures. Intended for pre-authenticated
/// channels like AWS EventBridge or Azure Event Grid.
///
/// Because this is a sibling of `StripeEventNotificationHandler` rather than
/// a subclass, `handle()` takes only the payload; there is no vestigial
/// signature parameter.
///
/// Prefer [`StripeEventNotificationHandler::without_verification`] or
/// [`BaseStripeClient::notification_handler_without_verification`] to
/// construct one.
pub struct StripeEventNotificationHandlerWithoutVerification {
    base: AbstractEventNotificationHandler,
}

impl StripeEventNotificationHandlerWithoutVerification {
    /// * `client` — the Stripe client to use for API interactions
    /// * `fallback_callback` — a callback that's invoked for unhandled events
    pub fn new<F, Fut>(client: &BaseStripeClient, fallback_callback: F) -> Self
    where
        F: Fn(EventNotification, StripeClient, UnhandledNotificationDetails) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HandlerResult> + Send + 'static,
    {
        StripeEventNotificationHandlerWithoutVerification { base: AbstractEventNotificationHandler::new(client, fallback_callback) }
    }

    /// Handles an incoming webhook payload without signature verification.
    ///
    /// * `payload` — the raw webhook payload
    pub async fn handle(&self, payload: impl AsRef<[u8]>) -> HandlerResult {
        self.base.mark_handled();

        let notif = self.base.client.parse_event_notification_without_verification(payload)?;

        self.base.dispatch(notif).await
    }
}

impl Deref for StripeEventNotificationHandlerWithoutVerification {
    type Target = AbstractEventNotificationHandler;
    fn deref(&self) -> &AbstractEventNotificationHandler {
        &self.base
    }
}
impl DerefMut for StripeEventNotificationHandlerWithoutVerification {
    fn deref_mut(&mut self) -> &mut AbstractEventNotificationHandler {
        &mut self.base
    }
}
