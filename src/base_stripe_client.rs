//! Port of `Stripe\BaseStripeClient`. (Minimal: the full port adds config
//! validation, raw requests, event parsing and the remaining accessors.)

use crate::api_requestor::ApiRequestor;
use crate::error::{ApiErrorKind, Error, Result};
use crate::http_client::ReadBodyChunk;
use crate::stripe_object::StripeObject;
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::{api_version, util};
use crate::value::{Map, Value};
use std::sync::Arc;

pub const DEFAULT_API_BASE: &str = "https://api.stripe.com";
pub const DEFAULT_CONNECT_BASE: &str = "https://connect.stripe.com";
pub const DEFAULT_FILES_BASE: &str = "https://files.stripe.com";
pub const DEFAULT_METER_EVENTS_BASE: &str = "https://meter-events.stripe.com";

#[derive(Debug)]
pub(crate) struct Inner {
    pub(crate) config: Map,
    pub(crate) default_opts: RequestOptions,
}

/// Client used to send requests to Stripe's API.
#[derive(Clone, Debug)]
pub struct BaseStripeClient {
    pub(crate) inner: Arc<Inner>,
}

impl BaseStripeClient {
    /// Initializes a new client. `config` is an API key string or a
    /// configuration map.
    pub fn new(config: impl Into<Value>) -> Result<Self> {
        let config = match config.into() {
            Value::String(s) => {
                let mut m = Map::new();
                m.insert("api_key".into(), Value::String(s));
                m
            }
            Value::Map(m) => m,
            Value::Array(a) if a.is_empty() => Map::new(),
            Value::Null => Map::new(),
            _ => return Err(Error::invalid_argument("$config must be a string or an array")),
        };
        let mut merged = Self::default_config();
        if !config.contains_key("max_network_retries") {
            merged.insert("max_network_retries".into(), Value::from(crate::Stripe::get_max_network_retries()));
        }
        for (k, v) in config {
            merged.insert(k, v);
        }
        let mut opts = Map::new();
        for k in ["stripe_account", "stripe_context", "stripe_version", "max_network_retries"] {
            opts.insert(k.into(), merged.get(k).cloned().unwrap_or(Value::Null));
        }
        let default_opts = RequestOptions::parse(Value::Map(opts), false)?;
        Ok(BaseStripeClient { inner: Arc::new(Inner { config: merged, default_opts }) })
    }

    fn default_config() -> Map {
        let mut m = Map::new();
        m.insert("api_key".into(), Value::Null);
        m.insert("app_info".into(), Value::Null);
        m.insert("client_id".into(), Value::Null);
        m.insert("stripe_account".into(), Value::Null);
        m.insert("stripe_context".into(), Value::Null);
        m.insert("stripe_version".into(), Value::from(api_version::CURRENT));
        m.insert("api_base".into(), Value::from(DEFAULT_API_BASE));
        m.insert("connect_base".into(), Value::from(DEFAULT_CONNECT_BASE));
        m.insert("files_base".into(), Value::from(DEFAULT_FILES_BASE));
        m.insert("meter_events_base".into(), Value::from(DEFAULT_METER_EVENTS_BASE));
        m.insert("max_network_retries".into(), Value::Null);
        m
    }

    fn config_str(&self, key: &str) -> Option<String> {
        self.inner.config.get(key).and_then(Value::as_str).map(String::from)
    }

    pub fn get_api_key(&self) -> Option<String> {
        self.config_str("api_key")
    }
    pub fn get_api_base(&self) -> String {
        self.config_str("api_base").unwrap_or_default()
    }
    pub fn get_app_info(&self) -> Option<Value> {
        self.inner.config.get("app_info").filter(|v| !v.is_null()).cloned()
    }

    fn api_key_for_request(&self, opts: &RequestOptions) -> Result<String> {
        match opts.api_key.clone().filter(|k| !k.is_empty()).or_else(|| self.get_api_key()) {
            Some(k) => Ok(k),
            None => Err(Error::api(
                ApiErrorKind::Authentication,
                "No API key provided. Set your API key when constructing the \
                 StripeClient instance, or provide it on a per-request basis \
                 using the `api_key` key in the $opts argument.",
            )),
        }
    }

    /// Sends a request to Stripe's API.
    pub async fn request(&self, method: &str, path: &str, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
        let api_mode = util::get_api_mode(path);
        let mut opts = self.inner.default_opts.merge(opts, true)?;
        let base_url = opts.api_base.clone().filter(|b| !b.is_empty()).unwrap_or_else(|| self.get_api_base());
        opts.api_base = Some(base_url.clone());
        let requestor = ApiRequestor::new(Some(self.api_key_for_request(&opts)?), Some(base_url), self.get_app_info());
        let params = if params.is_null() { None } else { Some(params) };
        let (response, api_key) = requestor.request(method, path, params, Some(opts.headers.clone()), api_mode, &["stripe_client"], opts.max_network_retries).await?;
        opts.api_key = Some(api_key);
        opts.discard_non_persistent_headers();
        let mut obj = match util::convert_to_stripe_object(response.json.clone(), &opts, api_mode, util::is_v2_delete_request(method, api_mode)) {
            Value::Object(o) => *o,
            _ => StripeObject::new(),
        };
        obj.set_last_response(response);
        Ok(obj)
    }

    /// Sends a request to Stripe's API, passing chunks of the streamed
    /// response into the provided callback.
    pub async fn request_stream(&self, method: &str, path: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, opts: impl Into<Opts>) -> Result<()> {
        let opts = self.inner.default_opts.merge(opts, true)?;
        let base_url = opts.api_base.clone().filter(|b| !b.is_empty()).unwrap_or_else(|| self.get_api_base());
        let requestor = ApiRequestor::new(Some(self.api_key_for_request(&opts)?), Some(base_url), self.get_app_info());
        let api_mode = util::get_api_mode(path);
        let params = if params.is_null() { None } else { Some(params) };
        requestor.request_stream(method, path, read_body_chunk, params, Some(opts.headers.clone()), api_mode, &["stripe_client"], opts.max_network_retries).await
    }

    /// Sends a request to Stripe's API expecting a list.
    pub async fn request_collection(&self, method: &str, path: &str, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
        let mut obj = self.request(method, path, params.clone(), opts).await?;
        let api_mode = util::get_api_mode(path);
        if api_mode == "v1" {
            if !obj.class().is_a(crate::object_types::collection_class()) {
                return Err(Error::unexpected_value(format!("Expected to receive `stripe::Collection` object from Stripe API. Instead received `{}`.", obj.class_name())));
            }
            obj.set_filters(params);
        } else if !obj.class().is_a(crate::object_types::v2_collection_class()) {
            return Err(Error::unexpected_value(format!("Expected to receive `stripe::v2::Collection` object from Stripe API. Instead received `{}`.", obj.class_name())));
        }
        Ok(obj)
    }

    /// Sends a request to Stripe's API expecting search results.
    pub async fn request_search_result(&self, method: &str, path: &str, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
        let mut obj = self.request(method, path, params.clone(), opts).await?;
        if !obj.class().is_a(crate::object_types::search_result_class()) {
            return Err(Error::unexpected_value(format!("Expected to receive `stripe::SearchResult` object from Stripe API. Instead received `{}`.", obj.class_name())));
        }
        obj.set_filters(params);
        Ok(obj)
    }
}
