//! Port of `Stripe\V2\Core\EventNotification`.
//!
//! PHP has one abstract `EventNotification` class and a generated subclass
//! per event type (`Stripe\Events\*EventNotification`). Like `StripeObject`,
//! this is one concrete [`EventNotification`] carrying its class (an
//! [`EventNotificationMeta`]) plus a `#[repr(transparent)]`-style typed
//! wrapper per PHP subclass (`stripe::events::*EventNotification`, declared
//! with `event_notification_class!` by the generated code). The wrappers
//! implement [`EventNotificationClass`]; `notification.is::<T>()` is
//! `instanceof` and `notification.downcast::<T>()` gives the typed wrapper
//! with its typed `fetch_event()` / `fetch_related_object()`.

use crate::base_stripe_client::BaseStripeClient;
use crate::error::{ApiErrorKind, Error, Result};
use crate::reason::Reason;
use crate::related_object::{AnyRelatedObject, RelatedObjectClass};
use crate::stripe_context::StripeContext;
use crate::stripe_object::{StripeClass, StripeObject};
use crate::util::util;
use crate::value::{Map, Value};
use std::fmt;

/// The class of an [`EventNotification`]: the port of what PHP knows about
/// an `EventNotification` subclass.
#[derive(Debug, PartialEq, Eq)]
pub struct EventNotificationMeta {
    /// The class name, e.g. `stripe::events::V1AccountUpdatedEventNotification`.
    pub name: &'static str,
    /// `LOOKUP_TYPE`: the event `type` this class is for (`None` for
    /// `UnknownEventNotification`).
    pub lookup_type: Option<&'static str>,
    /// `RELATED_OBJECT_CLASS`: the class used to deserialize the
    /// `related_object` payload.
    pub related_object_class: RelatedObjectClass,
}

/// Implemented by every typed notification (`stripe::events::*EventNotification`).
pub trait EventNotificationClass: Sized {
    /// The class description.
    const CLASS: &'static EventNotificationMeta;
    /// Wraps a notification without checking its runtime class.
    fn from_notification(notification: EventNotification) -> Self;
    fn as_notification(&self) -> &EventNotification;
    fn into_notification(self) -> EventNotification;
}

/// EventNotification represents the json that's delivered from an Event
/// Destination. It's a basic class with no additional methods or properties.
/// Use it to check basic information about a delivered event. If you want
/// more details, use [`fetch_event`](EventNotification::fetch_event) (or
/// `client.v2().core().events().retrieve(notification.id)`) to fetch the
/// full event object.
///
/// The scalar fields hold the payload's values as they were sent
/// (`Value::Null` when the payload had no such key).
#[derive(Clone)]
pub struct EventNotification {
    /// Unique identifier for the event.
    pub id: Value,
    /// String representing the object's type. Objects of the same type share
    /// the same value.
    pub object: Value,
    /// The type of the event.
    pub type_: Value,
    /// Time at which the object was created.
    pub created: Value,
    /// Authentication context needed to fetch the event or related object.
    pub context: Option<StripeContext>,
    /// Reason for the event.
    pub reason: Option<Reason>,
    /// Livemode indicates if the event is from a production(true) or
    /// test(false) account.
    pub livemode: Value,

    class: &'static EventNotificationMeta,
    /// `None` on a notification restored from its serialized form.
    client: Option<BaseStripeClient>,
    // only exposed by the typed notifications
    related_object: Option<AnyRelatedObject>,
}

impl EventNotification {
    /// The class used to deserialize the `related_object` payload.
    /// EventNotifications whose related object is a singleton override this
    /// with [`RelatedObjectClass::RelatedSingletonObject`] (in their
    /// [`EventNotificationMeta`]).
    pub const RELATED_OBJECT_CLASS: RelatedObjectClass = RelatedObjectClass::RelatedObject;

    /// The PHP constructor (`new $class($json, $client)`).
    ///
    /// * `class` — the notification class to instantiate
    /// * `json` — the raw json body, decoded
    /// * `client` — a client that this can use to make requests
    pub fn new(class: &'static EventNotificationMeta, json: &Value, client: &BaseStripeClient) -> Result<Self> {
        let mut notification = Self::construct(class, json);
        notification.client = Some(client.with_stripe_context(notification.context.clone())?);
        Ok(notification)
    }

    /// The constructor without the client.
    fn construct(class: &'static EventNotificationMeta, json: &Value) -> Self {
        let field = |key: &str| json.get(key).cloned().unwrap_or(Value::Null);

        let context = match json.get("context") {
            Some(Value::Null) | None => None,
            Some(context) => Some(StripeContext::parse(context.to_php_string())),
        };
        let related_object = match json.get("related_object") {
            Some(Value::Null) | None => None,
            // the class' RELATED_OBJECT_CLASS wins
            Some(related_object) => Some(AnyRelatedObject::new(class.related_object_class, related_object)),
        };
        let reason = json.get("reason").map(Reason::new);

        EventNotification {
            id: field("id"),
            object: field("object"),
            type_: field("type"),
            created: field("created"),
            context,
            reason,
            livemode: field("livemode"),
            class,
            client: None,
            related_object,
        }
    }

    /// Helper for constructing an Event Notification. Doesn't perform
    /// signature validation, so you should use
    /// [`BaseStripeClient::parse_event_notification`] instead for initial
    /// handling. This is useful in unit tests and working with
    /// EventNotifications whose authenticity you've already validated.
    ///
    /// * `payload` — the raw JSON string or the already-parsed map
    /// * `client` — a client that this can use to make requests
    ///
    /// Fails with `Error::UnexpectedValue` if the payload is a v1 event.
    pub fn from_json(payload: impl Into<Value>, client: &BaseStripeClient) -> Result<Self> {
        let json = match payload.into() {
            Value::String(payload) => crate::webhook::Webhook::parse_payload(payload)?,
            json => json,
        };
        if !json.is_array() {
            // PHP fails with a TypeError here.
            return Err(Error::unexpected_value("Invalid event notification payload: expected a JSON object."));
        }

        match json.get("object") {
            Some(Value::Null) | None => {}
            Some(object) => {
                if *object == "event" {
                    return Err(Error::unexpected_value(
                        "You passed a v1 Event to a method that expects a thin event notification. Use the corresponding constructEvent* method instead.",
                    ));
                }
                if *object != "v2.core.event" {
                    return Err(Error::unexpected_value(format!("Unexpected object type '{}'. Expected 'v2.core.event' for an event notification.", object.to_php_string())));
                }
            }
        }

        let class = json.get("type").and_then(Value::as_str).and_then(crate::util::event_notification_types::v2_event_mapping).unwrap_or(crate::events::UnknownEventNotification::CLASS);

        Self::new(class, &json, client)
    }

    /// The class of this notification.
    pub fn class(&self) -> &'static EventNotificationMeta {
        self.class
    }

    /// The class name, e.g. `stripe::events::V1AccountUpdatedEventNotification`
    /// (PHP: `static::class`).
    pub fn class_name(&self) -> &'static str {
        self.class.name
    }

    /// PHP `$notification instanceof T`.
    pub fn is<T: EventNotificationClass>(&self) -> bool {
        std::ptr::eq(self.class, T::CLASS) || self.class.name == T::CLASS.name
    }

    /// Converts into a typed notification if the runtime class matches.
    pub fn downcast<T: EventNotificationClass>(self) -> std::result::Result<T, EventNotification> {
        if self.is::<T>() { Ok(T::from_notification(self)) } else { Err(self) }
    }

    /// Wraps into a typed notification without checking the runtime class.
    pub fn cast<T: EventNotificationClass>(self) -> T {
        T::from_notification(self)
    }

    /// The deserialized `related_object`, an instance of the class'
    /// `RELATED_OBJECT_CLASS`. The typed notifications that have a related
    /// object expose it, typed, as `related_object()`.
    pub fn any_related_object(&self) -> Option<&AnyRelatedObject> {
        self.related_object.as_ref()
    }

    /// Retrieve the full Event from the Stripe API. Makes an API request on
    /// every call.
    pub async fn fetch_event(&self) -> Result<crate::v2::core::Event> {
        self.fetch_event_object().await.map(StripeObject::cast)
    }

    /// `fetchEvent()` of a typed notification.
    #[doc(hidden)]
    pub async fn fetch_event_as<T: StripeClass>(&self) -> Result<T> {
        self.fetch_event_object().await.map(StripeObject::cast)
    }

    /// `fetchRelatedObject()` of a typed notification.
    #[doc(hidden)]
    pub async fn fetch_related_object_as<T: StripeClass>(&self) -> Result<Option<T>> {
        Ok(self.fetch_related_stripe_object().await?.map(StripeObject::cast))
    }

    async fn fetch_event_object(&self) -> Result<StripeObject> {
        let client = self.assert_has_client()?;
        let id = self.id.to_php_string();

        let mut headers = Map::new();
        headers.insert("Stripe-Request-Trigger".to_string(), Value::from(format!("event={id}")));
        let mut options = Map::new();
        options.insert("stripe_context".to_string(), Value::from(self.context.as_ref()));
        options.insert("headers".to_string(), Value::Map(headers));

        // `id` comes from the notification body, so encode it the way
        // build_path() does for generated services -- otherwise it can inject
        // extra path or query segments.
        let path = format!("/v2/core/events/{}", util::php_urlencode(&id));
        let response = client.raw_request("get", &path, (), Value::Map(options), None, Some(&["fetch_event"])).await?;

        Ok(into_object(client.deserialize(&response.body, "v2")))
    }

    /// `fetchRelatedObject()`: protected in PHP, re-exposed (typed) by each
    /// typed notification that has a related object.
    async fn fetch_related_stripe_object(&self) -> Result<Option<StripeObject>> {
        let Some(related_object) = &self.related_object else {
            return Ok(None);
        };
        let client = self.assert_has_client()?;

        let mut headers = Map::new();
        headers.insert("Stripe-Request-Trigger".to_string(), Value::from(format!("event={}", self.id.to_php_string())));
        let mut options = Map::new();
        options.insert("headers".to_string(), Value::Map(headers));
        if let Some(context) = &self.context {
            options.insert("stripe_context".to_string(), Value::from(context));
        }

        // The URL comes from the notification body: the requestor only
        // accepts an origin-relative path, so it cannot redirect the request
        // (and the API key) to another host.
        let Some(url) = related_object.url().as_str() else {
            return Err(Error::invalid_argument("Request path must be a string beginning with a single \"/\"."));
        };
        let response = client.raw_request("get", url, (), Value::Map(options), None, Some(&["fetch_related_object"])).await?;

        Ok(Some(into_object(client.deserialize(&response.body, util::get_api_mode(url)))))
    }

    /// Port of `__serialize`: the notification's fields without its client,
    /// which holds the API key. Notifications are commonly handed to queued
    /// jobs, and job payloads aren't protected like secrets.
    ///
    /// The result has the shape of the notification payload; it is also what
    /// the `serde::Serialize` implementation writes.
    pub fn serialize(&self) -> Value {
        let mut data = Map::new();
        data.insert("id".to_string(), self.id.clone());
        data.insert("object".to_string(), self.object.clone());
        data.insert("type".to_string(), self.type_.clone());
        data.insert("created".to_string(), self.created.clone());
        data.insert("context".to_string(), Value::from(self.context.as_ref()));
        if let Some(reason) = &self.reason {
            let mut r = Map::new();
            r.insert("type".to_string(), reason.type_.clone());
            r.insert(
                "request".to_string(),
                match &reason.request {
                    Some(request) => {
                        let mut q = Map::new();
                        q.insert("id".to_string(), request.id.clone());
                        q.insert("idempotency_key".to_string(), request.idempotency_key.clone());
                        Value::Map(q)
                    }
                    None => Value::Null,
                },
            );
            data.insert("reason".to_string(), Value::Map(r));
        }
        data.insert("livemode".to_string(), self.livemode.clone());
        data.insert(
            "related_object".to_string(),
            match &self.related_object {
                Some(related_object) => {
                    let mut r = Map::new();
                    if let AnyRelatedObject::Object(o) = related_object {
                        r.insert("id".to_string(), o.id.clone());
                    }
                    r.insert("type".to_string(), related_object.type_().clone());
                    r.insert("url".to_string(), related_object.url().clone());
                    Value::Map(r)
                }
                None => Value::Null,
            },
        );
        Value::Map(data)
    }

    /// Port of `__unserialize`: restores the notification's fields without a
    /// client, discarding clients embedded by older SDK versions too. A
    /// restored notification can't make requests.
    ///
    /// `class` is the class to restore; `None` picks it from the `type`
    /// field, as [`from_json`](Self::from_json) does.
    pub fn unserialize(class: Option<&'static EventNotificationMeta>, data: &Value) -> Self {
        let class = class
            .or_else(|| data.get("type").and_then(Value::as_str).and_then(crate::util::event_notification_types::v2_event_mapping))
            .unwrap_or(crate::events::UnknownEventNotification::CLASS);
        Self::construct(class, data)
    }

    /// The notification as it comes back from a serialize/unserialize round
    /// trip: the same fields, without a client.
    pub fn to_serialized_form(&self) -> Self {
        let mut restored = self.clone();
        restored.client = None;
        restored
    }

    fn assert_has_client(&self) -> Result<&BaseStripeClient> {
        self.client.as_ref().ok_or_else(|| {
            Error::api(
                ApiErrorKind::Authentication,
                "This EventNotification was restored from a serialized copy and has no client. \
                 Parse the original payload with StripeClient::parseEventNotification() to make requests.",
            )
        })
    }
}

/// What `deserialize()` returned, as an object.
fn into_object(value: Value) -> StripeObject {
    match value {
        Value::Object(o) => *o,
        _ => StripeObject::new(),
    }
}

/// Port of `__debugInfo`: the fields without the client (and its API key).
impl fmt::Debug for EventNotification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(self.class.name)
            .field("id", &self.id)
            .field("object", &self.object)
            .field("type", &self.type_)
            .field("created", &self.created)
            .field("context", &self.context)
            .field("reason", &self.reason)
            .field("livemode", &self.livemode)
            .field("related_object", &self.related_object)
            .finish()
    }
}

/// Serializes [`EventNotification::serialize`]: the fields, never the client.
impl serde::Serialize for EventNotification {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        EventNotification::serialize(self).to_json().serialize(serializer)
    }
}

/// Restores a notification without a client (see
/// [`EventNotification::unserialize`]); its class is picked from `type`.
impl<'de> serde::Deserialize<'de> for EventNotification {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let data = Value::from(serde_json::Value::deserialize(deserializer)?);
        if !data.is_array() {
            return Err(serde::de::Error::custom("an event notification is serialized as a map"));
        }
        Ok(EventNotification::unserialize(None, &data))
    }
}

/// Declares a typed event notification: the port of one
/// `Stripe\Events\*EventNotification` class.
#[doc(hidden)]
#[macro_export]
macro_rules! event_notification_class {
    (
        $(#[$attr:meta])*
        $name:ident, $class_name:literal, lookup: $lookup:expr, event: $event:ty
        $(, related: $related_class:ident => $related:ty)? $(,)?
    ) => {
        $(#[$attr])*
        #[derive(Clone)]
        pub struct $name(pub(crate) $crate::v2::event_notification::EventNotification);

        impl $crate::v2::event_notification::EventNotificationClass for $name {
            const CLASS: &'static $crate::v2::event_notification::EventNotificationMeta = &$crate::v2::event_notification::EventNotificationMeta {
                name: $class_name,
                lookup_type: $lookup,
                related_object_class: $crate::event_notification_class!(@related_class $($related_class)?),
            };
            #[inline]
            fn from_notification(notification: $crate::v2::event_notification::EventNotification) -> Self {
                $name(notification)
            }
            #[inline]
            fn as_notification(&self) -> &$crate::v2::event_notification::EventNotification {
                &self.0
            }
            #[inline]
            fn into_notification(self) -> $crate::v2::event_notification::EventNotification {
                self.0
            }
        }
        impl ::std::ops::Deref for $name {
            type Target = $crate::v2::event_notification::EventNotification;
            #[inline]
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
        impl From<$name> for $crate::v2::event_notification::EventNotification {
            #[inline]
            fn from(v: $name) -> Self {
                v.0
            }
        }
        impl ::std::fmt::Debug for $name {
            #[inline]
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Debug::fmt(&self.0, f)
            }
        }
        impl $crate::v2::event_notification::__serde::Serialize for $name {
            #[inline]
            fn serialize<S: $crate::v2::event_notification::__serde::Serializer>(&self, serializer: S) -> ::std::result::Result<S::Ok, S::Error> {
                $crate::v2::event_notification::__serde::Serialize::serialize(&self.0, serializer)
            }
        }
        impl<'de> $crate::v2::event_notification::__serde::Deserialize<'de> for $name {
            #[inline]
            fn deserialize<D: $crate::v2::event_notification::__serde::Deserializer<'de>>(deserializer: D) -> ::std::result::Result<Self, D::Error> {
                $crate::v2::event_notification::deserialize_typed(deserializer)
            }
        }
        impl $name {
            /// Retrieves the full event object from the API. Make an API request on every call.
            #[inline]
            pub fn fetch_event(&self) -> impl ::std::future::Future<Output = $crate::Result<$event>> + Send + '_ {
                self.0.fetch_event_as::<$event>()
            }
            $(
                /// Object containing the reference to API resource relevant to the event.
                #[inline]
                pub fn related_object(&self) -> Option<&$crate::related_object::$related_class> {
                    $crate::event_notification_class!(@related_ref $related_class, self.0.any_related_object())
                }

                /// Retrieves the related object from the API. Make an API request on every call.
                ///
                /// `None` if the notification carries no related object.
                #[inline]
                pub fn fetch_related_object(&self) -> impl ::std::future::Future<Output = $crate::Result<Option<$related>>> + Send + '_ {
                    self.0.fetch_related_object_as::<$related>()
                }
            )?
        }
    };
    (@related_class) => { $crate::related_object::RelatedObjectClass::RelatedObject };
    (@related_class $c:ident) => { $crate::related_object::RelatedObjectClass::$c };
    (@related_ref RelatedObject, $e:expr) => { $e.and_then($crate::related_object::AnyRelatedObject::as_object) };
    (@related_ref RelatedSingletonObject, $e:expr) => { $e.and_then($crate::related_object::AnyRelatedObject::as_singleton) };
}

#[doc(hidden)]
pub use serde as __serde;

/// `Deserialize` of the typed notifications: the restored notification must
/// be of the requested class.
#[doc(hidden)]
pub fn deserialize_typed<'de, T: EventNotificationClass, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<T, D::Error> {
    let notification = <EventNotification as serde::Deserialize>::deserialize(deserializer)?;
    notification.downcast::<T>().map_err(|other| serde::de::Error::custom(format!("expected a serialized {}, found a {}", T::CLASS.name, other.class_name())))
}
