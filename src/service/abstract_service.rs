//! Port of `Stripe\Service\AbstractService`: the request helpers shared by
//! all services.
//!
//! In stripe-php every service extends `AbstractService` and calls its
//! protected `request*` methods. Here the generated services are small
//! structs holding a [`BaseStripeClient`]; their methods return a
//! [`Request`](crate::Request) builder, which does what the free functions
//! of this module do when it is awaited.

use crate::base_stripe_client::BaseStripeClient;
use crate::error::{Error, Result};
use crate::http_client::ReadBodyChunk;
use crate::stripe_object::StripeObject;
use crate::util::request_options::Opts;
use crate::util::{int64, util};
use crate::value::Value;
use async_trait::async_trait;

/// The part of `Stripe\StripeClientInterface` /
/// `Stripe\StripeStreamingClientInterface` that services use to send
/// requests. [`BaseStripeClient`] implements it; tests can substitute their
/// own client.
#[async_trait]
pub trait ServiceClient: Send + Sync {
    /// Sends a request to Stripe's API.
    async fn request(&self, method: &str, path: &str, params: Value, opts: Opts) -> Result<StripeObject>;

    /// Sends a request to Stripe's API, passing chunks of the streamed
    /// response into the provided callback.
    async fn request_stream(&self, method: &str, path: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, opts: Opts) -> Result<()>;

    /// Sends a request to Stripe's API expecting a list.
    async fn request_collection(&self, method: &str, path: &str, params: Value, opts: Opts) -> Result<StripeObject>;

    /// Sends a request to Stripe's API expecting search results.
    async fn request_search_result(&self, method: &str, path: &str, params: Value, opts: Opts) -> Result<StripeObject>;
}

#[async_trait]
impl ServiceClient for BaseStripeClient {
    async fn request(&self, method: &str, path: &str, params: Value, opts: Opts) -> Result<StripeObject> {
        BaseStripeClient::request(self, method, path, params, opts).await
    }
    async fn request_stream(&self, method: &str, path: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, opts: Opts) -> Result<()> {
        BaseStripeClient::request_stream(self, method, path, read_body_chunk, params, opts).await
    }
    async fn request_collection(&self, method: &str, path: &str, params: Value, opts: Opts) -> Result<StripeObject> {
        BaseStripeClient::request_collection(self, method, path, params, opts).await
    }
    async fn request_search_result(&self, method: &str, path: &str, params: Value, opts: Opts) -> Result<StripeObject> {
        BaseStripeClient::request_search_result(self, method, path, params, opts).await
    }
}

/// Declares a service (or service factory) struct: the port of a class
/// extending `AbstractService` / `AbstractServiceFactory`, holding the
/// client it sends requests with.
#[macro_export]
#[doc(hidden)]
macro_rules! service_struct {
    ($(#[$attr:meta])* $name:ident) => {
        $(#[$attr])*
        #[derive(Clone, Debug)]
        pub struct $name {
            pub(crate) client: $crate::base_stripe_client::BaseStripeClient,
        }

        impl $name {
            /// Initializes a new instance for the given client.
            #[inline]
            pub fn new(client: &$crate::base_stripe_client::BaseStripeClient) -> Self {
                $name { client: client.clone() }
            }

            /// Gets the client used by this service to send requests.
            #[inline]
            pub fn get_client(&self) -> &$crate::base_stripe_client::BaseStripeClient {
                &self.client
            }

            /// Gets the client used by this service to send streaming
            /// requests.
            #[inline]
            pub fn get_streaming_client(&self) -> &$crate::base_stripe_client::BaseStripeClient {
                &self.client
            }
        }

        /// Two handles are equal when they are the same service of the same
        /// client instance. (stripe-php hands out one lazily created
        /// instance per client; here a service is a cheap handle created on
        /// each access.)
        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                ::std::sync::Arc::ptr_eq(&self.client.inner, &other.client.inner)
            }
        }
    };
}

/// Translate null values to empty strings for v1 API requests.
/// For v1, we interpret null as a request to unset the field,
/// which corresponds to sending an empty string in the
/// form-encoded body.
///
/// For v2, null values are preserved as-is so they serialize
/// to JSON null, which is the v2 mechanism for clearing fields.
pub fn format_params(params: Value, api_mode: &str) -> Value {
    if params.is_null() || api_mode == "v2" {
        return params;
    }
    // `array_walk_recursive` visits the leaves of nested arrays; nested
    // objects are left alone.
    fn walk(v: Value) -> Value {
        match v {
            Value::Null => Value::from(""),
            Value::Array(a) => Value::Array(a.into_iter().map(walk).collect()),
            Value::Map(m) => Value::Map(m.into_iter().map(|(k, v)| (k, walk(v))).collect()),
            other => other,
        }
    }
    match params {
        Value::Array(a) => Value::Array(a.into_iter().map(walk).collect()),
        Value::Map(m) => Value::Map(m.into_iter().map(|(k, v)| (k, walk(v))).collect()),
        other => other,
    }
}

/// `formatParams` followed by the int64 coercion the optional `$schemas`
/// argument asks for.
pub(crate) fn prepare_params(path: &str, params: Value, schemas: Option<&Value>) -> Result<Value> {
    let api_mode = util::get_api_mode(path);
    let params = format_params(params, api_mode);
    match schemas.and_then(|s| s.get("request_schema")).filter(|s| !s.is_null()) {
        Some(request_schema) => int64::coerce_request_params(params, request_schema),
        None => Ok(params),
    }
}

/// Port of `AbstractService::request`.
pub async fn request(client: &dyn ServiceClient, method: &str, path: &str, params: Value, opts: Opts, schemas: Option<&Value>) -> Result<StripeObject> {
    let params = prepare_params(path, params, schemas)?;
    client.request(method, path, params, opts).await
}

/// Port of `AbstractService::requestStream`.
pub async fn request_stream(client: &dyn ServiceClient, method: &str, path: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, opts: Opts) -> Result<()> {
    let api_mode = util::get_api_mode(path);
    client.request_stream(method, path, read_body_chunk, format_params(params, api_mode), opts).await
}

/// Port of `AbstractService::requestCollection`.
pub async fn request_collection(client: &dyn ServiceClient, method: &str, path: &str, params: Value, opts: Opts, schemas: Option<&Value>) -> Result<StripeObject> {
    let params = prepare_params(path, params, schemas)?;
    client.request_collection(method, path, params, opts).await
}

/// Port of `AbstractService::requestSearchResult`.
pub async fn request_search_result(client: &dyn ServiceClient, method: &str, path: &str, params: Value, opts: Opts, schemas: Option<&Value>) -> Result<StripeObject> {
    let params = prepare_params(path, params, schemas)?;
    client.request_search_result(method, path, params, opts).await
}

/// Port of `buildPath`: substitutes url-encoded IDs for each `%s`.
pub fn build_path(base_path: &str, ids: &[&str]) -> Result<String> {
    for id in ids {
        if id.trim().is_empty() {
            return Err(Error::invalid_argument("The resource ID cannot be null or whitespace."));
        }
    }
    let mut out = String::new();
    let mut ids = ids.iter();
    let mut rest = base_path;
    while let Some(pos) = rest.find("%s") {
        out.push_str(&rest[..pos]);
        if let Some(id) = ids.next() {
            out.push_str(&util::php_urlencode(id));
        }
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    Ok(out)
}
