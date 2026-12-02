//! Shared bodies of the generated resource methods. Each helper is the port
//! of one method shape stripe-php's own generator emits; the generated
//! methods are thin typed wrappers around them.

use crate::api_resource;
use crate::error::Result;
use crate::http_client::ReadBodyChunk;
use crate::stripe::Stripe;
use crate::stripe_object::{ClassMeta, StripeObject};
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::util;
use crate::value::{Map, Value};

/// The members every `ApiResource` subclass inherits: `classUrl()`,
/// `resourceUrl($id)`, `instanceUrl()`, `baseUrl()` and `refresh()`.
/// Expands inside the `impl` block of a generated resource type.
#[macro_export]
#[doc(hidden)]
macro_rules! api_resource_methods {
    () => {
        /// The base URL for this class.
        #[inline]
        pub fn base_url() -> String {
            $crate::api_resource::base_url(<Self as $crate::StripeClass>::CLASS)
        }
        /// The endpoint URL for this class.
        #[inline]
        pub fn class_url() -> $crate::Result<String> {
            $crate::api_resource::class_url(<Self as $crate::StripeClass>::CLASS)
        }
        /// The instance endpoint URL for the given ID.
        #[inline]
        pub fn resource_url(id: impl Into<$crate::Value>) -> $crate::Result<String> {
            $crate::api_resource::resource_url(<Self as $crate::StripeClass>::CLASS, Some(&id.into()))
        }
        /// The full API URL for this API resource.
        #[inline]
        pub fn instance_url(&self) -> $crate::Result<String> {
            $crate::api_resource::instance_url(&self.0)
        }
        /// Refreshes this object from the API.
        #[inline]
        pub async fn refresh(&mut self) -> $crate::Result<&mut Self> {
            $crate::api_resource::refresh(&mut self.0).await?;
            Ok(self)
        }
    };
}

/// `SingletonApiResource::instanceUrl()`: the class URL.
pub fn singleton_instance_url(obj: &StripeObject) -> Result<String> {
    api_resource::class_url(obj.class())
}

/// Where a static custom method sends its request.
pub enum Url<'a> {
    /// `static::classUrl()`
    Class,
    /// `static::resourceUrl($id)`
    Resource(&'a Value),
    /// A literal path.
    Literal(&'a str),
}

/// Static method shape:
///
/// ```php
/// self::_validateParams($params);   // when `validate`
/// $url = <url> . '<suffix>';
/// list($response, $opts) = static::_staticRequest($method, $url, $params, $opts);
/// $obj = Util::convertToStripeObject($response->json, $opts);
/// $obj->setLastResponse($response);
/// return $obj;
/// ```
pub async fn static_op(class: &ClassMeta, validate: bool, method: &str, url: Url<'_>, suffix: &str, params: Value, opts: Opts) -> Result<StripeObject> {
    if validate {
        api_resource::validate_params(&params)?;
    }
    let mut url = match url {
        Url::Class => api_resource::class_url(class)?,
        Url::Resource(id) => api_resource::resource_url(class, Some(id))?,
        Url::Literal(path) => path.to_string(),
    };
    url.push_str(suffix);
    let (response, opts) = api_resource::static_request(class, method, &url, params, opts, &[], "v1").await?;
    Ok(api_resource::object_from_response(response, &opts))
}

/// Instance method shape:
///
/// ```php
/// $url = $this->instanceUrl() . '<suffix>';
/// list($response, $opts) = $this->_request($method, $url, $params, $opts);
/// $this->refreshFrom($response, $opts);
/// return $this;
/// ```
pub async fn instance_op(obj: &mut StripeObject, method: &str, suffix: &str, params: Value, opts: Opts) -> Result<()> {
    let url = format!("{}{}", api_resource::instance_url(obj)?, suffix);
    let (response, opts) = api_resource::instance_request(obj, method, &url, params, opts, &[], "v1").await?;
    obj.refresh_from(response, opts, false, "v1");
    Ok(())
}

/// Like [`instance_op`], but instead of refreshing from the response it
/// nulls one attribute: `$this->refreshFrom(['<key>' => null], $opts, true)`.
pub async fn instance_op_unset(obj: &mut StripeObject, method: &str, suffix: &str, key: &str, params: Value, opts: Opts) -> Result<()> {
    let url = format!("{}{}", api_resource::instance_url(obj)?, suffix);
    let (_response, opts) = api_resource::instance_request(obj, method, &url, params, opts, &[], "v1").await?;
    let mut values = Map::new();
    values.insert(key.to_string(), Value::Null);
    obj.refresh_from(Value::Map(values), opts, true, "v1");
    Ok(())
}

/// Instance method shape returning another object:
///
/// ```php
/// $url = $this->instanceUrl() . '<suffix>';
/// list($response, $opts) = $this->_request($method, $url, $params, $opts);
/// $obj = Util::convertToStripeObject($response, $opts);
/// $obj->setLastResponse($response);
/// return $obj;
/// ```
pub async fn instance_fetch(obj: &mut StripeObject, method: &str, suffix: &str, params: Value, opts: Opts) -> Result<StripeObject> {
    let url = format!("{}{}", api_resource::instance_url(obj)?, suffix);
    let (response, opts) = api_resource::instance_request(obj, method, &url, params, opts, &[], "v1").await?;
    let mut result = match util::convert_to_stripe_object(response, &opts, "v1", false) {
        Value::Object(o) => *o,
        _ => StripeObject::new(),
    };
    if let Some(last) = obj.get_last_response() {
        result.set_last_response(last.clone());
    }
    Ok(result)
}

/// Streaming instance method shape (`Quote::pdf`): the request goes to
/// `Stripe::$apiUploadBase` unless the options carry an API base.
pub async fn instance_stream_upload(obj: &mut StripeObject, method: &str, suffix: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, opts: Opts) -> Result<()> {
    let mut opts = RequestOptions::parse(opts, false)?;
    if opts.api_base.is_none() {
        // An object fetched through a client streams from that client's
        // files base, not the process-wide one.
        opts.api_base = Some(match &obj.opts.client {
            Some(client) => client.files_base.clone(),
            None => Stripe::api_upload_base(),
        });
    }
    let url = format!("{}{}", api_resource::instance_url(obj)?, suffix);
    api_resource::instance_request_stream(obj, method, &url, read_body_chunk, params, opts, &[]).await
}

/// `fetchRelatedObject()` of the generated event classes: retrieves the
/// related object from the API, on behalf of the event's context. Makes an
/// API request on every call.
pub async fn fetch_related_object(event: &mut StripeObject) -> Result<StripeObject> {
    let url = event["related_object"]["url"].to_php_string();
    let api_mode = util::get_api_mode(&url);

    let mut headers = Map::new();
    headers.insert("Stripe-Request-Trigger".to_string(), Value::from(format!("event={}", event["id"].to_php_string())));
    let mut options = Map::new();
    options.insert("stripe_context".to_string(), event["context"].clone());
    options.insert("headers".to_string(), Value::Map(headers));

    let (object, options) = api_resource::instance_request(event, "get", &url, Value::Array(vec![]), Value::Map(options), &[], api_mode).await?;
    Ok(match util::convert_to_stripe_object(object, &options, api_mode, false) {
        Value::Object(o) => *o,
        _ => StripeObject::new(),
    })
}

/// `constructFrom()` of the generated event classes that carry typed data:
///
/// ```php
/// $evt = parent::constructFrom($values, $opts, $apiMode);
/// if (null !== $evt->data) {
///     $evt->data = <EventData>::constructFrom($evt->data, $opts, $apiMode);
/// }
/// ```
pub fn event_construct_data(event: &mut StripeObject, data_class: &'static ClassMeta, opts: &RequestOptions, api_mode: &str) {
    let data = match event.get("data") {
        Some(v) if !v.is_null() => v.clone(),
        _ => return,
    };
    let data = StripeObject::construct_from_class(data_class, data, opts.clone(), api_mode);
    // Cannot fail: `data` is neither a permanent attribute nor an empty string.
    let _ = event.set("data", data);
}

/// `urlencode(Util::utf8($value))` of an attribute; null encodes to `""`.
pub fn url_part(value: &Value) -> String {
    if value.is_null() { String::new() } else { util::php_urlencode(&value.to_php_string()) }
}

/// The value of `$this[$key]` interpolated into a string.
pub fn interpolate(value: &Value) -> String {
    if value.is_null() { String::new() } else { value.to_php_string() }
}
