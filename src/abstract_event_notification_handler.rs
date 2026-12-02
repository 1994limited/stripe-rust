//! Port of `Stripe\AbstractEventNotificationHandler`.
//!
//! Shared registration and dispatch machinery for
//! [`StripeEventNotificationHandler`](crate::StripeEventNotificationHandler)
//! and
//! [`StripeEventNotificationHandlerWithoutVerification`](crate::StripeEventNotificationHandlerWithoutVerification),
//! which both deref to it. It deliberately has no `handle()`: each handler
//! declares its own signature.
//!
//! Callbacks are async: a callback is any `Fn(notification, client)`
//! returning a future of [`HandlerResult`], so it can `.await` API calls
//! (`notification.fetch_related_object().await?`). An error a callback
//! returns is the port of an exception thrown by a PHP callback: it
//! propagates, unchanged, out of `handle()`.

use crate::base_stripe_client::{BaseStripeClient, ClientConfig};
use crate::error::{Error, Result};
use crate::stripe_client::StripeClient;
use crate::stripe_context::StripeContext;
use crate::unhandled_notification_details::UnhandledNotificationDetails;
use crate::v2::event_notification::{EventNotification, EventNotificationClass};
use crate::value::{Map, Value};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a callback (and therefore `handle()`) can fail with: any error. A
/// [`stripe::Error`](crate::Error) converts into it with `?`, and is found
/// again with `err.downcast_ref::<stripe::Error>()`.
pub type HandlerError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// The result of a callback and of `handle()`.
pub type HandlerResult<T = ()> = std::result::Result<T, HandlerError>;

type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;
type Callback = Box<dyn Fn(EventNotification, StripeClient) -> BoxFuture<HandlerResult> + Send + Sync>;
type FallbackCallback = Box<dyn Fn(EventNotification, StripeClient, UnhandledNotificationDetails) -> BoxFuture<HandlerResult> + Send + Sync>;
type PreHandleCallback = Box<dyn Fn(EventNotification, StripeClient) -> BoxFuture<HandlerResult<bool>> + Send + Sync>;

/// Implementation detail of the two handlers; do not construct directly.
pub struct AbstractEventNotificationHandler {
    registered_handlers: HashMap<String, Callback>,
    pub(crate) client: BaseStripeClient,
    has_handled_events: AtomicBool,
    fallback_callback: FallbackCallback,
    /// everything we need to duplicate a client
    client_config: Map,
    pre_handle_callback: Option<PreHandleCallback>,
}

impl AbstractEventNotificationHandler {
    /// * `client` — the Stripe client to use for API interactions
    /// * `fallback_callback` — a callback that's invoked for unhandled
    ///   events. It receives the notification as parsed, so it's of a
    ///   specific class for event types this SDK knows about and an
    ///   [`UnknownEventNotification`](crate::events::UnknownEventNotification)
    ///   otherwise; check
    ///   [`UnhandledNotificationDetails::is_known_event_type`] or use
    ///   `is::<T>()` / `downcast::<T>()` to narrow
    pub(crate) fn new<F, Fut>(client: &BaseStripeClient, fallback_callback: F) -> Self
    where
        F: Fn(EventNotification, StripeClient, UnhandledNotificationDetails) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HandlerResult> + Send + 'static,
    {
        // Extract configuration from the client for creating new instances
        let mut client_config = Map::new();
        client_config.insert("api_key".to_string(), Value::from(client.get_api_key()));
        client_config.insert("client_id".to_string(), Value::from(client.get_client_id()));
        client_config.insert("stripe_account".to_string(), Value::from(client.get_stripe_account()));
        client_config.insert("stripe_version".to_string(), Value::from(client.get_stripe_version()));
        client_config.insert("api_base".to_string(), Value::from(client.get_api_base()));
        client_config.insert("connect_base".to_string(), Value::from(client.get_connect_base()));
        client_config.insert("files_base".to_string(), Value::from(client.get_files_base()));
        client_config.insert("meter_events_base".to_string(), Value::from(client.get_meter_events_base()));
        client_config.insert("max_network_retries".to_string(), Value::Int(client.get_max_network_retries()));
        client_config.insert("app_info".to_string(), Value::from(client.get_app_info()));

        AbstractEventNotificationHandler {
            registered_handlers: HashMap::new(),
            client: client.clone(),
            has_handled_events: AtomicBool::new(false),
            fallback_callback: Box::new(move |notif, client, details| Box::pin(fallback_callback(notif, client, details))),
            client_config,
            pre_handle_callback: None,
        }
    }

    /// Returns a sorted list of registered event types.
    pub fn get_registered_handlers(&self) -> Vec<String> {
        let mut event_types: Vec<String> = self.registered_handlers.keys().cloned().collect();
        event_types.sort();

        event_types
    }

    pub(crate) fn mark_handled(&self) {
        // we're ok with this write being naive because the expectation is that users register functions
        self.has_handled_events.store(true, Ordering::Relaxed);
    }

    /// Dispatches a parsed event notification to the appropriate handler.
    pub(crate) async fn dispatch(&self, notif: EventNotification) -> HandlerResult {
        // Create a new client instance with the event's context instead of modifying the shared client
        let event_client = self.create_client_with_context(notif.context.clone())?;

        if let Some(pre_handle) = &self.pre_handle_callback
            && !pre_handle(notif.clone(), event_client.clone()).await?
        {
            return Ok(());
        }

        match notif.type_.as_str().and_then(|event_type| self.registered_handlers.get(event_type)) {
            Some(handler) => handler(notif, event_client).await,
            None => {
                let details = UnhandledNotificationDetails::new(!notif.is::<crate::events::UnknownEventNotification>());
                (self.fallback_callback)(notif, event_client, details).await
            }
        }
    }

    /// Creates a new StripeClient instance with the specified stripe_context.
    pub(crate) fn create_client_with_context(&self, context: Option<StripeContext>) -> Result<StripeClient> {
        let mut config = self.client_config.clone();
        config.insert("stripe_account".to_string(), Value::Null);
        config.insert("stripe_context".to_string(), Value::Null);

        let mut config = ClientConfig::new(Value::Map(config));
        if let Some(context) = context {
            config = config.stripe_context(context);
        }
        StripeClient::new(config)
    }

    /// Callbacks are expected to be registered on startup, so registering
    /// anything after handling an event indicates a bug.
    fn assert_hasnt_handled_yet(&self) -> Result<()> {
        if self.has_handled_events.load(Ordering::Relaxed) {
            return Err(Error::bad_method_call("Cannot register new callbacks after an event has been handled. This is indicative of a bug."));
        }
        Ok(())
    }

    /// Registers a handler for a specific event type: the class `N` is for.
    ///
    /// Fails with `Error::InvalidArgument` if this event type is already
    /// registered and with `Error::BadMethodCall` if `handle()` has already
    /// been called on this handler.
    #[doc(hidden)]
    pub fn register<N, F, Fut>(&mut self, event_type: &str, handler: F) -> Result<()>
    where
        N: EventNotificationClass,
        F: Fn(N, StripeClient) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HandlerResult> + Send + 'static,
    {
        self.assert_hasnt_handled_yet()?;
        if self.registered_handlers.contains_key(event_type) {
            return Err(Error::invalid_argument(format!("Callback for event type \"{event_type}\" is already registered")));
        }

        let callback: Callback = Box::new(move |notif, client| match notif.downcast::<N>() {
            Ok(notif) => Box::pin(handler(notif, client)),
            Err(other) => {
                let message = format!("Expected a {} for this callback, received a {}", N::CLASS.name, other.class_name());
                Box::pin(async move { Err(HandlerError::from(Error::unexpected_value(message))) })
            }
        });
        self.registered_handlers.insert(event_type.to_string(), callback);
        Ok(())
    }

    /// Registers a function that will be run before any event-specific
    /// callbacks. A useful place to store event-agnostic logic, such as
    /// logging or checking for
    /// [duplicate event deliveries](https://docs.stripe.com/webhooks#handle-duplicate-events).
    ///
    /// Returning `true` causes handling to continue as normal; returning
    /// `false` returns from `handle()` immediately, so neither the
    /// registered callback nor the fallback callback are called.
    ///
    /// Fails with `Error::InvalidArgument` if a pre-handle hook is already
    /// registered and with `Error::BadMethodCall` if `handle()` has already
    /// been called on this handler.
    pub fn pre_handle<F, Fut>(&mut self, handler: F) -> Result<()>
    where
        F: Fn(EventNotification, StripeClient) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HandlerResult<bool>> + Send + 'static,
    {
        self.assert_hasnt_handled_yet()?;
        if self.pre_handle_callback.is_some() {
            return Err(Error::invalid_argument("A preHandle callback is already registered"));
        }

        self.pre_handle_callback = Some(Box::new(move |notif, client| Box::pin(handler(notif, client))));
        Ok(())
    }
}

/// Generates the `on_*` registration methods (one per event type) of
/// [`AbstractEventNotificationHandler`].
#[doc(hidden)]
#[macro_export]
macro_rules! event_notification_handler_methods {
    ($($(#[$attr:meta])* $method:ident, $event_type:literal, $notification:ty;)*) => {
        impl $crate::abstract_event_notification_handler::AbstractEventNotificationHandler {
            $(
                $(#[$attr])*
                ///
                /// Fails with `Error::InvalidArgument` if this event type is already
                /// registered and with `Error::BadMethodCall` if `handle()` has
                /// already been called on this handler.
                pub fn $method<F, Fut>(&mut self, handler: F) -> $crate::Result<()>
                where
                    F: Fn($notification, $crate::StripeClient) -> Fut + Send + Sync + 'static,
                    Fut: ::std::future::Future<Output = $crate::abstract_event_notification_handler::HandlerResult> + Send + 'static,
                {
                    self.register::<$notification, F, Fut>($event_type, handler)
                }
            )*
        }
    };
}
