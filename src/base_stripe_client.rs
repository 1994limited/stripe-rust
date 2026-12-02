//! Port of `Stripe\BaseStripeClient`.

use crate::api_requestor::ApiRequestor;
use crate::api_response::ApiResponse;
use crate::error::{ApiErrorKind, Error, Result};
use crate::http_client::ReadBodyChunk;
use crate::abstract_event_notification_handler::HandlerResult;
use crate::stripe_context::StripeContext;
use crate::stripe_event_notification_handler::{StripeEventNotificationHandler, StripeEventNotificationHandlerWithoutVerification};
use crate::stripe_object::StripeObject;
use crate::unhandled_notification_details::UnhandledNotificationDetails;
use crate::v2::event_notification::EventNotification;
use crate::util::agent_plugin_hint::AgentPluginHint;
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::{api_version, util};
use crate::value::{Map, Value};
use indexmap::IndexMap;
use std::fmt;
use std::sync::Arc;

/// Default base URL for Stripe's API.
pub const DEFAULT_API_BASE: &str = "https://api.stripe.com";
/// Default base URL for Stripe's OAuth API.
pub const DEFAULT_CONNECT_BASE: &str = "https://connect.stripe.com";
/// Default base URL for Stripe's Files API.
pub const DEFAULT_FILES_BASE: &str = "https://files.stripe.com";
/// Default base URL for Stripe's Meter Events API.
pub const DEFAULT_METER_EVENTS_BASE: &str = "https://meter-events.stripe.com";

pub(crate) struct Inner {
    /// The configuration array. A `StripeContext` given as `stripe_context`
    /// is held here in its string form and, as given, in `stripe_context`.
    pub(crate) config: Map,
    pub(crate) stripe_context: Option<StripeContext>,
    pub(crate) default_opts: RequestOptions,
    /// Request state owned by this client rather than the process.
    pub(crate) scope: Arc<crate::api_requestor::ClientScope>,
    /// What objects fetched through this client remember about it.
    pub(crate) binding: Arc<crate::api_requestor::ClientBinding>,
}

impl Inner {
    fn new(config: Map, stripe_context: Option<StripeContext>, default_opts: RequestOptions, scope: Arc<crate::api_requestor::ClientScope>) -> Self {
        let text = |key: &str| config.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let binding = Arc::new(crate::api_requestor::ClientBinding {
            scope: scope.clone(),
            api_base: text("api_base"),
            files_base: text("files_base"),
            app_info: config.get("app_info").filter(|v| !v.is_null()).cloned(),
        });
        Inner { config, stripe_context, default_opts, scope, binding }
    }
}

/// The argument of [`BaseStripeClient::new`]: an API key string or a
/// configuration map (anything that converts into a [`Value`]), optionally
/// with a [`StripeContext`] object as the `stripe_context` setting.
///
/// A [`Value`] cannot hold a `StripeContext` (it converts to its string
/// form), so a client that should hand the object back from
/// [`BaseStripeClient::get_stripe_context`] is configured with
/// `ClientConfig::new(json!({...})).stripe_context(context)`.
#[derive(Clone)]
pub struct ClientConfig {
    values: Value,
    stripe_context: Option<StripeContext>,
    http_client: Option<Arc<dyn crate::http_client::ClientInterface>>,
    streaming_http_client: Option<Arc<dyn crate::http_client::StreamingClientInterface>>,
    enable_telemetry: Option<bool>,
}

/// Like the client's `Debug`, this never prints the full API key.
impl fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redact = |key: &Value| match key {
            Value::String(key) => Value::from(RequestOptions::redact_api_key(Some(key))),
            other => other.clone(),
        };
        let values = match &self.values {
            key @ Value::String(_) => redact(key),
            Value::Map(m) => Value::Map(m.iter().map(|(k, v)| (k.clone(), if k == "api_key" { redact(v) } else { v.clone() })).collect()),
            other => other.clone(),
        };
        f.debug_struct("ClientConfig").field("values", &values).field("stripe_context", &self.stripe_context).finish()
    }
}

impl ClientConfig {
    pub fn new(values: impl Into<Value>) -> Self {
        ClientConfig { values: values.into(), stripe_context: None, http_client: None, streaming_http_client: None, enable_telemetry: None }
    }

    /// Sets the `stripe_context` setting to a [`StripeContext`] object.
    pub fn stripe_context(mut self, context: impl Into<StripeContext>) -> Self {
        self.stripe_context = Some(context.into());
        self
    }

    /// Gives this client its own HTTP client instead of the process-wide one
    /// set with `ApiRequestor::set_http_client`. Use it to give one client
    /// its own TLS settings, proxy or timeouts, for example
    /// `ReqwestClient::new_with(...)`.
    pub fn http_client(mut self, client: Arc<dyn crate::http_client::ClientInterface>) -> Self {
        self.http_client = Some(client);
        self
    }

    /// Like [`ClientConfig::http_client`], for streaming requests.
    pub fn streaming_http_client(mut self, client: Arc<dyn crate::http_client::StreamingClientInterface>) -> Self {
        self.streaming_http_client = Some(client);
        self
    }

    /// Turns the `X-Stripe-Client-Telemetry` header on or off for this
    /// client, overriding `Stripe::set_enable_telemetry`.
    pub fn enable_telemetry(mut self, enable: bool) -> Self {
        self.enable_telemetry = Some(enable);
        self
    }

    /// Pins the settings a client would otherwise inherit from the
    /// process-wide configuration when it is created (retry count,
    /// telemetry), so that a test client behaves the same whatever the
    /// process-wide configuration is.
    #[cfg(feature = "testing")]
    pub(crate) fn isolated_from_process_defaults(mut self) -> Self {
        if let Value::String(key) = &self.values {
            self.values = Value::Map(Map::from_iter([("api_key".to_string(), Value::from(key.as_str()))]));
        }
        if let Value::Map(values) = &mut self.values {
            values.entry("max_network_retries".to_string()).or_insert(Value::from(0));
        }
        self.enable_telemetry.get_or_insert(false);
        self
    }
}

impl<T: Into<Value>> From<T> for ClientConfig {
    fn from(values: T) -> Self {
        ClientConfig::new(values)
    }
}

/// A configured `stripe_context`: PHP's `string|StripeContext`.
#[derive(Clone, Debug, PartialEq)]
pub enum StripeContextSetting {
    String(String),
    Context(StripeContext),
}

impl StripeContextSetting {
    /// `$value instanceof StripeContext`.
    pub fn is_context(&self) -> bool {
        matches!(self, StripeContextSetting::Context(_))
    }
    pub fn as_context(&self) -> Option<&StripeContext> {
        match self {
            StripeContextSetting::Context(c) => Some(c),
            StripeContextSetting::String(_) => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            StripeContextSetting::String(s) => Some(s),
            StripeContextSetting::Context(_) => None,
        }
    }
}

/// The `Stripe-Context` header value.
impl fmt::Display for StripeContextSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StripeContextSetting::String(s) => f.write_str(s),
            StripeContextSetting::Context(c) => c.fmt(f),
        }
    }
}

/// Accepted by [`BaseStripeClient::with_stripe_context`]: `()`/`None` for
/// null, a string, or a [`StripeContext`].
pub trait IntoStripeContextSetting {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting>;
}
impl IntoStripeContextSetting for () {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting> {
        None
    }
}
impl IntoStripeContextSetting for &str {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting> {
        Some(StripeContextSetting::String(self.to_string()))
    }
}
impl IntoStripeContextSetting for String {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting> {
        Some(StripeContextSetting::String(self))
    }
}
impl IntoStripeContextSetting for StripeContext {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting> {
        Some(StripeContextSetting::Context(self))
    }
}
impl IntoStripeContextSetting for &StripeContext {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting> {
        Some(StripeContextSetting::Context(self.clone()))
    }
}
impl IntoStripeContextSetting for StripeContextSetting {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting> {
        Some(self)
    }
}
impl<T: IntoStripeContextSetting> IntoStripeContextSetting for Option<T> {
    fn into_stripe_context_setting(self) -> Option<StripeContextSetting> {
        self.and_then(IntoStripeContextSetting::into_stripe_context_setting)
    }
}

/// Client used to send requests to Stripe's API.
#[derive(Clone)]
pub struct BaseStripeClient {
    pub(crate) inner: Arc<Inner>,
}

/// What a client keeps when it is serialized (the port of `__serialize`):
/// everything except its API key.
#[derive(Clone, Debug, PartialEq)]
pub struct SerializedClient {
    /// The client configuration; `api_key` is always null.
    pub config: Map,
    /// The `stripe_context` setting, if it was given as an object.
    pub stripe_context: Option<StripeContext>,
    pub default_opts: RequestOptions,
}

impl BaseStripeClient {
    pub const DEFAULT_API_BASE: &'static str = DEFAULT_API_BASE;
    pub const DEFAULT_CONNECT_BASE: &'static str = DEFAULT_CONNECT_BASE;
    pub const DEFAULT_FILES_BASE: &'static str = DEFAULT_FILES_BASE;
    pub const DEFAULT_METER_EVENTS_BASE: &'static str = DEFAULT_METER_EVENTS_BASE;

    /// Initializes a new instance of the [`BaseStripeClient`] class.
    ///
    /// The constructor takes a single argument. The argument can be a string,
    /// in which case it should be the API key. It can also be a map with
    /// various configuration settings (or `()` for none).
    ///
    /// Configuration settings include the following options:
    ///
    /// - `api_key` (null|string): the Stripe API key, to be used in regular
    ///   API requests.
    /// - `app_info` (null|map): information to identify a plugin that
    ///   integrates Stripe using this library. Expects
    ///   `{name: string, version?: string, url?: string, partner_id?: string}`.
    /// - `client_id` (null|string): the Stripe client ID, to be used in OAuth
    ///   requests.
    /// - `stripe_account` (null|string): a Stripe account ID. If set, all
    ///   requests sent by the client will automatically use the
    ///   `Stripe-Account` header with that account ID.
    /// - `stripe_context` (null|string|`StripeContext`): a Stripe account or
    ///   compartment ID. If set, all requests sent by the client will
    ///   automatically use the `Stripe-Context` header with that ID.
    /// - `stripe_version` (null|string): a Stripe API version. If set, all
    ///   requests sent by the client will include the `Stripe-Version` header
    ///   with that API version.
    /// - `max_network_retries` (int): the number of times this client should
    ///   retry API failures; defaults to the global value (0).
    ///
    /// The following configuration settings are also available, though
    /// setting these should rarely be necessary (only useful if you want to
    /// send requests to a mock server like stripe-mock):
    ///
    /// - `api_base` (string): the base URL for regular API requests. Defaults
    ///   to [`DEFAULT_API_BASE`].
    /// - `connect_base` (string): the base URL for OAuth requests. Defaults to
    ///   [`DEFAULT_CONNECT_BASE`].
    /// - `files_base` (string): the base URL for file creation requests.
    ///   Defaults to [`DEFAULT_FILES_BASE`].
    /// - `meter_events_base` (string): the base URL for high throughput
    ///   requests. Defaults to [`DEFAULT_METER_EVENTS_BASE`].
    pub fn new(config: impl Into<ClientConfig>) -> Result<Self> {
        let ClientConfig { values, stripe_context, http_client, streaming_http_client, enable_telemetry } = config.into();
        let scope = Arc::new(crate::api_requestor::ClientScope::new(http_client, streaming_http_client, enable_telemetry));
        let mut config = match values {
            Value::String(s) => {
                let mut m = Map::new();
                m.insert("api_key".into(), Value::String(s));
                m
            }
            Value::Map(m) => m,
            // A PHP list is an array with integer keys.
            Value::Array(a) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
            // `()`: the constructor's default argument, `[]`.
            Value::Null => Map::new(),
            _ => return Err(Error::invalid_argument("$config must be a string or an array")),
        };

        if let Some(context) = &stripe_context {
            config.insert("stripe_context".into(), Value::from(context));
        }

        if !config.contains_key("max_network_retries") {
            // if no value is passed, inherit the global value at the time of client creation
            config.insert("max_network_retries".into(), Value::from(crate::Stripe::get_max_network_retries()));
        }

        let mut merged = Self::default_config();
        for (k, v) in config {
            merged.insert(k, v);
        }
        Self::validate_config(&merged)?;

        let mut opts = Map::new();
        for k in ["stripe_account", "stripe_context", "stripe_version", "max_network_retries"] {
            opts.insert(k.into(), merged[k].clone());
        }
        let default_opts = RequestOptions::parse(Value::Map(opts), false)?;

        AgentPluginHint::maybe_emit();

        Ok(BaseStripeClient { inner: Arc::new(Inner::new(merged, stripe_context, default_opts, scope)) })
    }

    /// `DEFAULT_CONFIG`.
    pub fn default_config() -> Map {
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
        // inherit from global
        m.insert("max_network_retries".into(), Value::Null);
        m
    }

    /// Port of `__serialize`: the client without its API key. Clients end up
    /// in sessions, caches, and queued jobs (often inside an event
    /// notification), which aren't protected like secrets.
    pub fn serialize(&self) -> SerializedClient {
        let mut config = self.inner.config.clone();
        config.insert("api_key".into(), Value::Null);
        SerializedClient { config, stripe_context: self.inner.stripe_context.clone(), default_opts: self.inner.default_opts.to_serialized_form() }
    }

    /// Port of `__unserialize`: restores a client without an API key,
    /// discarding keys embedded by older SDK versions too. Both parts are
    /// optional, as they are when PHP restores a foreign payload.
    pub fn unserialize(config: Option<Map>, default_opts: Option<RequestOptions>) -> Self {
        Self::restore(config, None, default_opts)
    }

    fn restore(config: Option<Map>, stripe_context: Option<StripeContext>, default_opts: Option<RequestOptions>) -> Self {
        let mut config = config.unwrap_or_else(Self::default_config);
        config.insert("api_key".into(), Value::Null);
        let default_opts = default_opts.unwrap_or_default().to_serialized_form();
        BaseStripeClient { inner: Arc::new(Inner::new(config, stripe_context, default_opts, Arc::default())) }
    }

    /// The client as it comes back from a serialize/unserialize round trip:
    /// the same configuration, without API credentials.
    pub fn to_serialized_form(&self) -> Self {
        let data = self.serialize();
        Self::restore(Some(data.config), data.stripe_context, Some(data.default_opts))
    }

    /// Port of `__debugInfo`: the configuration and default options with a
    /// redacted API key.
    pub fn debug_info(&self) -> Value {
        let mut config = self.inner.config.clone();
        let api_key = self.get_api_key();
        config.insert("api_key".into(), Value::from(RequestOptions::redact_api_key(api_key.as_deref())));
        let mut m = Map::new();
        m.insert("config".into(), Value::Map(config));
        m.insert("defaultOpts".into(), self.inner.default_opts.debug_info());
        Value::Map(m)
    }

    fn config_str(&self, key: &str) -> Option<String> {
        self.inner.config.get(key).and_then(Value::as_str).map(String::from)
    }

    /// Gets the API key used by the client to send requests.
    pub fn get_api_key(&self) -> Option<String> {
        self.config_str("api_key")
    }

    /// Gets the client ID used by the client in OAuth requests.
    pub fn get_client_id(&self) -> Option<String> {
        self.config_str("client_id")
    }

    /// Gets the Stripe account ID used by the client to send requests.
    pub fn get_stripe_account(&self) -> Option<String> {
        self.config_str("stripe_account")
    }

    /// Gets the Stripe Context ID used by the client to send requests, as it
    /// was configured: `None`, a string, or a [`StripeContext`].
    pub fn get_stripe_context(&self) -> Option<StripeContextSetting> {
        if let Some(context) = &self.inner.stripe_context {
            return Some(StripeContextSetting::Context(context.clone()));
        }
        self.config_str("stripe_context").map(StripeContextSetting::String)
    }

    /// FOR INTERNAL USE ONLY. MAY CHANGE WITHOUT WARNING. Gets the Stripe
    /// Context header value used by the client to send requests.
    pub fn get_stripe_context_header(&self) -> Option<String> {
        // use opts instead of config because we want to make sure we get fresh reads
        self.inner.default_opts.headers.get("Stripe-Context").cloned()
    }

    /// Returns a new client with the same configuration, scoped to the given
    /// Stripe Context: `()` for null, a string, or a [`StripeContext`].
    pub fn with_stripe_context(&self, context: impl IntoStripeContextSetting) -> Result<Self> {
        let mut config = self.inner.config.clone();
        config.insert("stripe_account".into(), Value::Null);
        let mut config_context = None;
        let context = match context.into_stripe_context_setting() {
            None => Value::Null,
            Some(StripeContextSetting::String(s)) => Value::String(s),
            Some(StripeContextSetting::Context(c)) => {
                let value = Value::from(&c);
                config_context = Some(c);
                value
            }
        };
        config.insert("stripe_context".into(), context);

        let mut config = ClientConfig::new(Value::Map(config));
        config.stripe_context = config_context;
        // The new client is the same tenant: it keeps this client's HTTP
        // client, telemetry setting and telemetry state.
        let client = Self::new(config)?;
        Ok(BaseStripeClient { inner: Arc::new(Inner::new(client.inner.config.clone(), client.inner.stripe_context.clone(), client.inner.default_opts.clone(), self.inner.scope.clone())) })
    }

    /// Telemetry of the last request made through this client (sent as
    /// `X-Stripe-Client-Telemetry` on its next request when telemetry is on).
    /// It is kept per client, never shared between clients.
    pub fn request_telemetry(&self) -> Option<crate::RequestTelemetry> {
        self.inner.scope.request_telemetry()
    }

    /// Gets the Stripe Version used by the client to send requests.
    pub fn get_stripe_version(&self) -> Option<String> {
        self.config_str("stripe_version")
    }

    /// Gets the base URL for Stripe's API.
    pub fn get_api_base(&self) -> String {
        self.config_str("api_base").unwrap_or_default()
    }

    /// Gets the base URL for Stripe's OAuth API.
    pub fn get_connect_base(&self) -> String {
        self.config_str("connect_base").unwrap_or_default()
    }

    /// Gets the base URL for Stripe's Files API.
    pub fn get_files_base(&self) -> String {
        self.config_str("files_base").unwrap_or_default()
    }

    /// Gets the base URL for Stripe's Meter Events API.
    pub fn get_meter_events_base(&self) -> String {
        self.config_str("meter_events_base").unwrap_or_default()
    }

    /// Gets the number of times this client will retry failed requests.
    pub fn get_max_network_retries(&self) -> i64 {
        self.inner.config.get("max_network_retries").and_then(Value::as_i64).unwrap_or(0)
    }

    /// Gets the app info for this client: information to identify a plugin
    /// that integrates Stripe using this library.
    pub fn get_app_info(&self) -> Option<Value> {
        self.inner.config.get("app_info").filter(|v| !v.is_null()).cloned()
    }

    /// `$opts->apiBase ?: $this->getApiBase()`.
    fn base_url_for_request(&self, opts: &RequestOptions) -> String {
        opts.api_base.clone().filter(|b| !b.is_empty() && b != "0").unwrap_or_else(|| self.get_api_base())
    }

    fn api_key_for_request(&self, opts: &RequestOptions) -> Result<String> {
        match opts.api_key.clone().filter(|k| !k.is_empty() && k != "0").or_else(|| self.get_api_key()) {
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
    ///
    /// * `method` — the HTTP method (`"get"`, `"post"` or `"delete"`)
    /// * `path` — the path of the request
    /// * `params` — the parameters of the request
    /// * `opts` — the special modifiers of the request
    pub async fn request(&self, method: &str, path: &str, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
        let api_mode = util::get_api_mode(path);

        let mut opts = self.inner.default_opts.merge(opts, true)?;

        let base_url = self.base_url_for_request(&opts);
        opts.api_base = Some(base_url.clone());
        let requestor = ApiRequestor::for_client(Some(self.api_key_for_request(&opts)?), Some(base_url), self.get_app_info(), self.inner.scope.clone());
        let params = if params.is_null() { None } else { Some(params) };
        let (response, api_key) = requestor.request(method, path, params, Some(opts.headers.clone()), api_mode, &["stripe_client"], opts.max_network_retries).await?;
        opts.api_key = Some(api_key);
        opts.discard_non_persistent_headers();
        // The object, and everything nested in or derived from it, belongs
        // to this client: its own requests use this client's HTTP client,
        // bases and telemetry, never the process-wide ones.
        opts.client = Some(self.inner.binding.clone());
        let mut obj = match util::convert_to_stripe_object(response.json.clone(), &opts, api_mode, util::is_v2_delete_request(method, api_mode)) {
            Value::Object(o) => *o,
            // Edge case for v2 endpoints that return empty/void response
            // Example: client.v2().billing().meter_event_stream().create
            _ => StripeObject::new(),
        };
        obj.set_last_response(response);

        Ok(obj)
    }

    /// Sends a raw request to Stripe's API. This is the lowest level method
    /// for interacting with the Stripe API. This method is useful for
    /// interacting with endpoints that are not covered yet in this library.
    ///
    /// * `method` — the HTTP method (`"get"`, `"post"` or `"delete"`)
    /// * `path` — the path of the request
    /// * `params` — the parameters of the request; must be null (`()`) unless
    ///   `method` is `"post"`
    /// * `opts` — the special modifiers of the request; may carry extra
    ///   `headers`
    /// * `usage` — used internally by the SDK
    pub async fn raw_request(&self, method: &str, path: &str, params: impl Into<Value>, opts: impl Into<Opts>, max_network_retries: Option<i64>, usage: Option<&[&str]>) -> Result<ApiResponse> {
        let params = params.into();
        if method != "post" && !params.is_null() {
            return Err(Error::invalid_argument("Error: rawRequest only supports $params on post requests. Please pass null and add your parameters to $path"));
        }
        let api_mode = util::get_api_mode(path);
        let mut headers: IndexMap<String, String> = IndexMap::new();
        let mut opts = opts.into();
        if let Opts::Value(Value::Map(m)) = &mut opts {
            if let Some(h) = m.shift_remove("headers") {
                match h {
                    Value::Map(h) => headers.extend(h.into_iter().map(|(k, v)| (k, v.to_php_string()))),
                    Value::Array(h) => headers.extend(h.into_iter().enumerate().map(|(i, v)| (i.to_string(), v.to_php_string()))),
                    _ => {}
                }
            }
        }

        let mut opts = self.inner.default_opts.merge(opts, true)?;

        // Concatenate `headers` to `opts.headers`, removing duplicates.
        opts.headers.extend(headers);
        let base_url = self.base_url_for_request(&opts);
        let requestor = ApiRequestor::for_client(Some(self.api_key_for_request(&opts)?), Some(base_url), None, self.inner.scope.clone());

        let usage = usage.unwrap_or(&["raw_request"]);

        let params = if params.is_null() { None } else { Some(params) };
        let (response, _api_key) = requestor.request(method, path, params, Some(opts.headers), api_mode, usage, max_network_retries).await?;

        Ok(response)
    }

    /// Sends a request to Stripe's API, passing chunks of the streamed
    /// response into a user-provided `read_body_chunk` callback.
    ///
    /// * `method` — the HTTP method (`"get"`, `"post"` or `"delete"`)
    /// * `path` — the path of the request
    /// * `read_body_chunk` — a function that will be called with chunks of
    ///   bytes from the body if the request is successful
    /// * `params` — the parameters of the request
    /// * `opts` — the special modifiers of the request
    pub async fn request_stream(&self, method: &str, path: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, opts: impl Into<Opts>) -> Result<()> {
        let opts = self.inner.default_opts.merge(opts, true)?;
        let base_url = self.base_url_for_request(&opts);
        let requestor = ApiRequestor::for_client(Some(self.api_key_for_request(&opts)?), Some(base_url), self.get_app_info(), self.inner.scope.clone());
        let api_mode = util::get_api_mode(path);
        let params = if params.is_null() { None } else { Some(params) };
        requestor.request_stream(method, path, read_body_chunk, params, Some(opts.headers.clone()), api_mode, &["stripe_client"], opts.max_network_retries).await
    }

    /// Sends a request to Stripe's API expecting a list: a
    /// [`Collection`](crate::Collection) for v1 paths, a
    /// [`v2::Collection`](crate::v2::Collection) for v2 paths.
    pub async fn request_collection(&self, method: &str, path: &str, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
        let mut obj = self.request(method, path, params.clone(), opts).await?;
        let api_mode = util::get_api_mode(path);
        if api_mode == "v1" {
            if !obj.class().is_a(crate::object_types::collection_class()) {
                let received_class = obj.class_name();
                let msg = format!("Expected to receive `stripe::Collection` object from Stripe API. Instead received `{received_class}`.");

                return Err(Error::unexpected_value(msg));
            }
            obj.set_filters(params);
        } else if !obj.class().is_a(crate::object_types::v2_collection_class()) {
            let received_class = obj.class_name();
            let msg = format!("Expected to receive `stripe::v2::Collection` object from Stripe API. Instead received `{received_class}`.");

            return Err(Error::unexpected_value(msg));
        }

        Ok(obj)
    }

    /// Sends a request to Stripe's API expecting search results: a
    /// [`SearchResult`](crate::SearchResult) for v1 paths, a v2 search result
    /// for v2 paths.
    pub async fn request_search_result(&self, method: &str, path: &str, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
        let api_mode = util::get_api_mode(path);
        if api_mode == "v1" {
            let mut obj = self.request(method, path, params.clone(), opts).await?;
            if !obj.class().is_a(crate::object_types::search_result_class()) {
                let received_class = obj.class_name();
                let msg = format!("Expected to receive `stripe::SearchResult` object from Stripe API. Instead received `{received_class}`.");

                return Err(Error::unexpected_value(msg));
            }
            obj.set_filters(params);

            Ok(obj)
        } else {
            let mut params = if params.is_null() { Value::Array(vec![]) } else { params };
            let filters = params.clone();
            let mut path = path.split('?').next().unwrap_or_default().to_string();
            // v2 search endpoints read the page size from the query string,
            // not from the JSON body.
            if let Value::Map(m) = &mut params {
                if let Some(limit) = m.shift_remove("limit") {
                    path.push_str("?limit=");
                    path.push_str(&util::php_rawurlencode(&limit.to_php_string()));
                }
            }
            let mut obj = self.request(method, &path, params, opts).await?;
            let is_search_result = crate::object_types::lookup_v2("v2.search_result").is_some_and(|class| obj.class().is_a(class));
            if !is_search_result {
                let received_class = obj.class_name();
                let msg = format!("Expected to receive `stripe::v2::SearchResult` object from Stripe API. Instead received `{received_class}`.");

                return Err(Error::unexpected_value(msg));
            }
            obj.set_filters(filters);

            Ok(obj)
        }
    }

    fn validate_config(config: &Map) -> Result<()> {
        let null_or_string = |key: &str| matches!(config[key], Value::Null | Value::String(_));

        // api_key
        if !null_or_string("api_key") {
            return Err(Error::invalid_argument("api_key must be null or a string"));
        }

        if let Value::String(api_key) = &config["api_key"] {
            if api_key.is_empty() {
                return Err(Error::invalid_argument("api_key cannot be the empty string"));
            }

            // PCRE's `\s`.
            if api_key.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{0b}' | '\u{0c}')) {
                return Err(Error::invalid_argument("api_key cannot contain whitespace"));
            }
        }

        // client_id
        if !null_or_string("client_id") {
            return Err(Error::invalid_argument("client_id must be null or a string"));
        }

        // stripe_account
        if !null_or_string("stripe_account") {
            return Err(Error::invalid_argument("stripe_account must be null or a string"));
        }

        // stripe_context (a StripeContext instance is held in its string form)
        if !null_or_string("stripe_context") {
            return Err(Error::invalid_argument("stripe_context must be null, a string, or a StripeContext instance"));
        }

        // stripe_version
        if !null_or_string("stripe_version") {
            return Err(Error::invalid_argument("stripe_version must be null or a string"));
        }

        // api_base
        if !config["api_base"].is_string() {
            return Err(Error::invalid_argument("api_base must be a string"));
        }

        // connect_base
        if !config["connect_base"].is_string() {
            return Err(Error::invalid_argument("connect_base must be a string"));
        }

        // files_base
        if !config["files_base"].is_string() {
            return Err(Error::invalid_argument("files_base must be a string"));
        }

        // app info
        let app_info = &config["app_info"];
        if !app_info.is_null() && !app_info.is_array() {
            return Err(Error::invalid_argument("app_info must be an array"));
        }

        // max_network_retries
        if !config["max_network_retries"].is_int() {
            return Err(Error::invalid_argument("max_network_retries must an int"));
        }

        let app_info_keys = ["name", "version", "url", "partner_id"];
        let has_extra_app_info_keys = match app_info {
            Value::Map(m) => m.keys().any(|k| !app_info_keys.contains(&k.as_str())),
            // a list only has integer keys
            Value::Array(a) => !a.is_empty(),
            _ => false,
        };
        if has_extra_app_info_keys {
            let msg = "app_info must be of type array{name: string, version?: string, url?: string, partner_id?: string}";

            return Err(Error::invalid_argument(msg));
        }

        // check absence of extra keys
        let defaults = Self::default_config();
        let extra_config_keys: Vec<&str> = config.keys().map(String::as_str).filter(|k| !defaults.contains_key(*k)).collect();
        if !extra_config_keys.is_empty() {
            // Wrap in single quote to more easily catch trailing spaces errors
            let invalid_keys = format!("'{}'", extra_config_keys.join("', '"));

            return Err(Error::invalid_argument(format!("Found unknown key(s) in configuration array: {invalid_keys}")));
        }

        Ok(())
    }

    /// Deserializes the raw JSON string returned by
    /// [`raw_request`](Self::raw_request) into a similar class. `api_mode` is
    /// `"v1"` or `"v2"`. JSON that does not decode yields null.
    pub fn deserialize(&self, json: &str, api_mode: &str) -> Value {
        let mut opts = self.inner.default_opts.clone();
        opts.api_key = self.get_api_key();
        opts.api_base = Some(self.get_api_base());
        opts.discard_non_persistent_headers();
        opts.client = Some(self.inner.binding.clone());

        let decoded = serde_json::from_str::<serde_json::Value>(json).map(Value::from).unwrap_or(Value::Null);
        util::convert_to_stripe_object(decoded, &opts, api_mode, false)
    }

    /// Constructs a [snapshot event](https://docs.stripe.com/event-destinations#snapshot-payload)
    /// from an incoming webhook without first verifying its authenticity.
    /// Should be used after calling
    /// [`WebhookSignature::verify_header`](crate::WebhookSignature::verify_header)
    /// or with input from a trusted source (such as an AWS EventBridge or
    /// Azure Event Grid payload). Or, to verify & construct in a single call,
    /// use [`Webhook::construct_event`](crate::Webhook::construct_event)
    /// instead.
    ///
    /// Fails with `Error::UnexpectedValue` if the payload is not valid JSON
    /// or is a v2 thin event.
    pub fn construct_event_without_verification(&self, payload: impl AsRef<[u8]>) -> Result<StripeObject> {
        crate::webhook::Webhook::construct_event_without_verification(payload)
    }

    /// Returns a [thin event notification](https://docs.stripe.com/event-destinations#thin-payload)
    /// (of the class registered for its `type`, e.g.
    /// `stripe::events::V1BillingMeterErrorReportTriggeredEventNotification`)
    /// using the provided JSON payload. Returns an
    /// `Error::UnexpectedValue` if the payload is not valid JSON or is a v1
    /// event, and an `Error::SignatureVerification` if the signature
    /// verification fails for any reason. To work with a webhook that has
    /// already been verified (i.e. one from a cloud provider, an
    /// asynchronous queue, or during testing), see
    /// [`parse_event_notification_without_verification`](Self::parse_event_notification_without_verification).
    ///
    /// * `payload` — the payload sent by Stripe
    /// * `sig_header` — the contents of the signature header sent by Stripe
    /// * `secret` — secret used to generate the signature
    /// * `tolerance` — maximum difference allowed between the header's
    ///   timestamp and the current time (PHP's default is
    ///   [`Webhook::DEFAULT_TOLERANCE`](crate::Webhook::DEFAULT_TOLERANCE),
    ///   300 seconds)
    pub fn parse_event_notification(&self, payload: impl AsRef<[u8]>, sig_header: impl AsRef<[u8]>, secret: impl crate::stripe::IntoOptString, tolerance: i64) -> Result<EventNotification> {
        let payload = payload.as_ref();
        crate::webhook_signature::WebhookSignature::verify_header(payload, sig_header, secret, Some(tolerance))?;

        EventNotification::from_json(util::utf8_bytes(payload), self)
    }

    /// Constructs a [thin event notification](https://docs.stripe.com/event-destinations#thin-payload)
    /// from an incoming webhook without first verifying its authenticity.
    /// Should be used after calling
    /// [`WebhookSignature::verify_header`](crate::WebhookSignature::verify_header)
    /// or with input from a trusted source (such as an
    /// [AWS EventBridge](https://docs.stripe.com/event-destinations/eventbridge)
    /// or [Azure Event Grid](https://docs.stripe.com/event-destinations/eventgrid)
    /// payload). Or, to verify & parse in a single call, use
    /// [`parse_event_notification`](Self::parse_event_notification) instead.
    ///
    /// Fails with `Error::UnexpectedValue` if the payload is not valid JSON
    /// or is a v1 event.
    pub fn parse_event_notification_without_verification(&self, payload: impl AsRef<[u8]>) -> Result<EventNotification> {
        EventNotification::from_json(crate::webhook::Webhook::maybe_extract_from_cloud_provider_envelope(payload)?, self)
    }

    /// Creates a new [`StripeEventNotificationHandler`] associated with this
    /// client.
    ///
    /// * `webhook_secret` — the webhook secret to use for verifying incoming
    ///   webhook signatures
    /// * `fallback_callback` — a function to call if no other handler
    ///   processes an event notification
    pub fn notification_handler<F, Fut>(&self, webhook_secret: &str, fallback_callback: F) -> Result<StripeEventNotificationHandler>
    where
        F: Fn(EventNotification, crate::StripeClient, UnhandledNotificationDetails) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = HandlerResult> + Send + 'static,
    {
        StripeEventNotificationHandler::new(self, webhook_secret, fallback_callback)
    }

    /// Creates a handler that processes events without webhook signature
    /// verification. Intended for pre-authenticated channels like AWS
    /// EventBridge or Azure Event Grid.
    ///
    /// * `fallback_callback` — a callback that's invoked for unhandled events
    pub fn notification_handler_without_verification<F, Fut>(&self, fallback_callback: F) -> StripeEventNotificationHandlerWithoutVerification
    where
        F: Fn(EventNotification, crate::StripeClient, UnhandledNotificationDetails) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = HandlerResult> + Send + 'static,
    {
        StripeEventNotificationHandler::without_verification(self, fallback_callback)
    }
}

impl fmt::Debug for BaseStripeClient {
    /// Prints [`debug_info`](BaseStripeClient::debug_info): the API key is
    /// redacted.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let info = self.debug_info();
        f.debug_struct("BaseStripeClient").field("config", &info["config"]).field("defaultOpts", &self.inner.default_opts).finish()
    }
}
