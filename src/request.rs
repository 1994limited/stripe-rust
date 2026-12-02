//! The request a service method returns: a builder that is sent when it is
//! awaited.
//!
//! ```no_run
//! # async fn run(client: stripe::StripeClient) -> stripe::Result<()> {
//! use stripe::json;
//!
//! let customer = client.customers().create(json!({"email": "jenny@example.com"})).await?;
//!
//! let customer = client
//!     .customers()
//!     .retrieve("cus_123")
//!     .expand(["subscriptions"])
//!     .stripe_account("acct_123")
//!     .await?;
//!
//! client.customers().update("cus_123", json!({"name": "Jenny"})).idempotency_key("key_1").await?;
//! # Ok(())
//! # }
//! ```
//!
//! Nothing happens until the request is awaited, and every problem found
//! while building it (a blank ID, parameters that do not serialize, an
//! unknown option) is reported by the `await`.

use crate::base_stripe_client::{BaseStripeClient, IntoStripeContextSetting};
use crate::error::{Error, Result};
use crate::http_client::ReadBodyChunk;
use crate::params::IntoParams;
use crate::service::abstract_service as svc;
use crate::stripe_object::{STRIPE_OBJECT, StripeClass, StripeObject};
use crate::util::request_options::{Opts, RequestOptions};
use crate::value::{Map, Value};
use std::fmt;
use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::pin::Pin;

/// What a request expects back (which `request*` method of the client sends
/// it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `AbstractService::request`
    Object,
    /// `AbstractService::requestCollection`
    Collection,
    /// `AbstractService::requestSearchResult`
    SearchResult,
}

/// Last-moment adjustments of the hand-written service methods (the files
/// base for uploads, the OAuth client secret, ...). Runs when the request is
/// sent, on the final parameters and options.
pub(crate) type Prepare = fn(&BaseStripeClient, &mut Value, &mut RequestOptions) -> Result<()>;

/// Everything about a request except its return type.
pub(crate) struct Core {
    client: BaseStripeClient,
    kind: Kind,
    method: &'static str,
    path: String,
    params: Value,
    expand: Vec<String>,
    opts: RequestOptions,
    /// The first problem found while building the path or the parameters.
    error: Option<Error>,
    /// The first problem found in the options. stripe-php reports those
    /// after the parameters have been prepared.
    opts_error: Option<Error>,
    /// Whether options are parsed strictly (unknown keys are an error).
    strict: bool,
    schemas: Option<fn() -> Value>,
    prepare: Option<Prepare>,
    opts_guard: Option<fn(&Opts) -> Result<()>>,
}

impl Core {
    fn new(client: &BaseStripeClient, kind: Kind, method: &'static str, path: Result<String>) -> Core {
        let (path, error) = match path {
            Ok(path) => (path, None),
            Err(e) => (String::new(), Some(e)),
        };
        Core {
            client: client.clone(),
            kind,
            method,
            path,
            params: Value::Null,
            expand: Vec::new(),
            opts: RequestOptions::default(),
            error,
            opts_error: None,
            strict: true,
            schemas: None,
            prepare: None,
            opts_guard: None,
        }
    }

    fn set_params(&mut self, params: Result<Value>) {
        match params {
            Ok(params) => self.params = params,
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
    }

    /// Merges options the way stripe-php merges two `$opts` arrays: what is
    /// given replaces what was there, headers are combined.
    fn merge_opts(&mut self, opts: Opts) {
        let parsed = match self.opts_guard {
            Some(guard) => guard(&opts).and_then(|_| RequestOptions::parse(opts, self.strict)),
            None => RequestOptions::parse(opts, self.strict),
        };
        match parsed {
            Ok(new) => {
                if new.api_key.is_some() {
                    self.opts.api_key = new.api_key;
                }
                if new.api_base.is_some() {
                    self.opts.api_base = new.api_base;
                }
                if new.max_network_retries.is_some() {
                    self.opts.max_network_retries = new.max_network_retries;
                }
                self.opts.headers.extend(new.headers);
            }
            Err(e) => {
                self.opts_error.get_or_insert(e);
            }
        }
    }

    fn set_header(&mut self, name: &str, value: String) {
        self.opts.headers.insert(name.to_string(), value);
    }

    /// The final path, parameters and options.
    fn finish(mut self) -> Result<(BaseStripeClient, Kind, &'static str, String, Value, Opts)> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let mut params = self.params;
        if !self.expand.is_empty() {
            params = merge_expand(params, std::mem::take(&mut self.expand))?;
        }
        if let Some(prepare) = self.prepare {
            // The hand-written methods parse their options first.
            if let Some(e) = self.opts_error.take() {
                return Err(e);
            }
            prepare(&self.client, &mut params, &mut self.opts)?;
        }
        let params = svc::prepare_params(&self.path, params, self.schemas.map(|schemas| schemas()).as_ref())?;
        if let Some(e) = self.opts_error {
            return Err(e);
        }
        Ok((self.client, self.kind, self.method, self.path, params, Opts::Options(self.opts)))
    }

    async fn send(self) -> Result<StripeObject> {
        let (client, kind, method, path, params, opts) = self.finish()?;
        match kind {
            Kind::Object => client.request(method, &path, params, opts).await,
            Kind::Collection => client.request_collection(method, &path, params, opts).await,
            Kind::SearchResult => client.request_search_result(method, &path, params, opts).await,
        }
    }

    async fn send_stream(self, read_body_chunk: ReadBodyChunk<'_>) -> Result<()> {
        let (client, _, method, path, params, opts) = self.finish()?;
        client.request_stream(method, &path, read_body_chunk, params, opts).await
    }

    fn debug(&self, name: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// Header values that identify rather than authenticate.
        const SHOWN: [&str; 4] = ["Idempotency-Key", "Stripe-Account", "Stripe-Context", "Stripe-Version"];
        let param_keys: Vec<&str> = match &self.params {
            Value::Map(m) => m.keys().map(String::as_str).collect(),
            _ => Vec::new(),
        };
        let headers: Vec<(&str, &str)> = self.opts.headers.iter().map(|(k, v)| (k.as_str(), if SHOWN.iter().any(|s| s.eq_ignore_ascii_case(k)) { v.as_str() } else { "[redacted]" })).collect();
        let mut d = f.debug_struct(name);
        d.field("method", &self.method).field("path", &self.path).field("param_keys", &param_keys);
        if !self.expand.is_empty() {
            d.field("expand", &self.expand);
        }
        if let Some(key) = &self.opts.api_key {
            d.field("api_key", &RequestOptions::redact_api_key(Some(key)));
        }
        if let Some(base) = &self.opts.api_base {
            d.field("api_base", base);
        }
        if let Some(retries) = &self.opts.max_network_retries {
            d.field("max_network_retries", retries);
        }
        if !headers.is_empty() {
            d.field("headers", &headers);
        }
        if let Some(e) = self.error.as_ref().or(self.opts_error.as_ref()) {
            d.field("error", &e.message());
        }
        d.finish()
    }
}

/// Adds `expand` entries to the parameters.
fn merge_expand(params: Value, expand: Vec<String>) -> Result<Value> {
    let mut map = match params {
        Value::Null => Map::new(),
        Value::Map(m) => m,
        Value::Array(a) if a.is_empty() => Map::new(),
        other => return Err(Error::invalid_argument(format!("Cannot add `expand` to parameters that are not a map (got {}).", other.type_name()))),
    };
    let expand = expand.into_iter().map(Value::String);
    match map.get_mut("expand") {
        Some(Value::Array(list)) => list.extend(expand),
        _ => {
            map.insert("expand".to_string(), Value::Array(expand.collect()));
        }
    }
    Ok(Value::Map(map))
}

/// The builder methods shared by [`Request`] and [`StreamRequest`].
macro_rules! builder_methods {
    () => {
        /// Sets the request parameters, replacing any given before:
        /// `json!({...})`, a `#[derive(Serialize)]` struct, a
        /// [`Value`](crate::Value), `()` for none.
        pub fn params(mut self, params: impl IntoParams) -> Self {
            self.core.set_params(params.into_params());
            self
        }

        /// Asks for the named fields to be expanded. Adds to the `expand`
        /// parameter, whenever `params` is set.
        pub fn expand<I>(mut self, fields: I) -> Self
        where
            I: IntoIterator,
            I::Item: AsRef<str>,
        {
            self.core.expand.extend(fields.into_iter().map(|f| f.as_ref().to_string()));
            self
        }

        /// Sends an `Idempotency-Key` header, making the request safe to
        /// retry.
        pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
            self.core.set_header("Idempotency-Key", key.into());
            self
        }

        /// Makes the request on behalf of a connected account
        /// (`Stripe-Account`), overriding the client's.
        pub fn stripe_account(mut self, account: impl Into<String>) -> Self {
            self.core.set_header("Stripe-Account", account.into());
            self
        }

        /// Makes the request in a Stripe Context (`Stripe-Context`),
        /// overriding the client's: a string or a
        /// [`StripeContext`](crate::StripeContext). An empty context removes
        /// the client's.
        pub fn stripe_context(mut self, context: impl IntoStripeContextSetting) -> Self {
            if let Some(context) = context.into_stripe_context_setting() {
                self.core.set_header("Stripe-Context", context.to_string());
            }
            self
        }

        /// Makes the request with another API version (`Stripe-Version`).
        pub fn stripe_version(mut self, version: impl Into<String>) -> Self {
            self.core.set_header("Stripe-Version", version.into());
            self
        }

        /// Makes the request with another API key than the client's.
        pub fn api_key(mut self, key: impl Into<String>) -> Self {
            self.core.opts.api_key = Some(key.into());
            self
        }

        /// Sends the request to another base URL than the client's.
        pub fn api_base(mut self, base: impl Into<String>) -> Self {
            self.core.opts.api_base = Some(base.into());
            self
        }

        /// How many times to retry the request when it fails in a way that
        /// is safe to retry, overriding the client's setting.
        pub fn max_network_retries(mut self, retries: u32) -> Self {
            self.core.opts.max_network_retries = Some(retries.into());
            self
        }

        /// Sends an extra header.
        pub fn header(mut self, name: impl AsRef<str>, value: impl Into<String>) -> Self {
            self.core.set_header(name.as_ref(), value.into());
            self
        }

        /// The dynamic form of the methods above: stripe-php's `$opts`
        /// (`json!({"stripe_account": "acct_123", "idempotency_key": "..."})`)
        /// or a [`RequestOptions`]. Merged into what has been set so far; an
        /// unknown key makes the request fail when it is awaited.
        pub fn options(mut self, options: impl Into<Opts>) -> Self {
            self.core.merge_opts(options.into());
            self
        }
    };
}

/// A request to the Stripe API, sent by `.await`ing it. `T` is what the
/// response is returned as.
#[must_use = "a request does nothing until it is awaited"]
pub struct Request<T = StripeObject> {
    core: Core,
    _returns: PhantomData<fn() -> T>,
}

impl<T> Request<T> {
    pub(crate) fn new(client: &BaseStripeClient, kind: Kind, method: &'static str, path: Result<String>) -> Self {
        Request { core: Core::new(client, kind, method, path), _returns: PhantomData }
    }

    /// A request for one object at a fixed path.
    pub(crate) fn object(client: &BaseStripeClient, method: &'static str, path: &str) -> Self {
        Self::new(client, Kind::Object, method, Ok(path.to_string()))
    }

    /// A request for one object at a path with IDs in it.
    pub(crate) fn object_at(client: &BaseStripeClient, method: &'static str, path: &str, ids: &[&str]) -> Self {
        Self::new(client, Kind::Object, method, svc::build_path(path, ids))
    }

    /// A request for a list.
    pub(crate) fn collection(client: &BaseStripeClient, method: &'static str, path: &str) -> Self {
        Self::new(client, Kind::Collection, method, Ok(path.to_string()))
    }

    pub(crate) fn collection_at(client: &BaseStripeClient, method: &'static str, path: &str, ids: &[&str]) -> Self {
        Self::new(client, Kind::Collection, method, svc::build_path(path, ids))
    }

    /// A request for search results.
    pub(crate) fn search_result(client: &BaseStripeClient, method: &'static str, path: &str) -> Self {
        Self::new(client, Kind::SearchResult, method, Ok(path.to_string()))
    }

    // No stripe-php search method has an ID in its path yet; the generator
    // emits this when one does.
    #[allow(dead_code)]
    pub(crate) fn search_result_at(client: &BaseStripeClient, method: &'static str, path: &str, ids: &[&str]) -> Self {
        Self::new(client, Kind::SearchResult, method, svc::build_path(path, ids))
    }

    /// The `$schemas` argument of `AbstractService::request`: which
    /// parameters are 64-bit integers sent as strings.
    pub(crate) fn schemas(mut self, schemas: fn() -> Value) -> Self {
        self.core.schemas = Some(schemas);
        self
    }

    pub(crate) fn prepare(mut self, prepare: Prepare) -> Self {
        self.core.prepare = Some(prepare);
        self
    }

    /// Options are parsed leniently, as the hand-written stripe-php methods
    /// do: an API key string is accepted and unknown keys are ignored.
    pub(crate) fn lenient_options(mut self) -> Self {
        self.core.strict = false;
        self
    }

    pub(crate) fn opts_guard(mut self, guard: fn(&Opts) -> Result<()>) -> Self {
        self.core.opts_guard = Some(guard);
        self
    }

    /// Turns the request into a streaming one.
    pub(crate) fn into_stream(self, read_body_chunk: ReadBodyChunk<'_>) -> StreamRequest<'_> {
        StreamRequest { core: self.core, read_body_chunk }
    }

    builder_methods!();
}

/// Never prints an API key or a parameter value: requests end up in logs.
impl<T> fmt::Debug for Request<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.core.debug("Request", f)
    }
}

impl<T: FromResponse> IntoFuture for Request<T> {
    type Output = Result<T>;
    type IntoFuture = Pin<Box<dyn Future<Output = Result<T>> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        let core = self.core;
        Box::pin(async move { T::from_response(core.send().await?) })
    }
}

/// A request whose response body is handed to a callback chunk by chunk
/// instead of being decoded (`client.quotes().pdf(...)`). Sent by
/// `.await`ing it.
#[must_use = "a request does nothing until it is awaited"]
pub struct StreamRequest<'a> {
    core: Core,
    read_body_chunk: ReadBodyChunk<'a>,
}

impl StreamRequest<'_> {
    builder_methods!();
}

impl fmt::Debug for StreamRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.core.debug("StreamRequest", f)
    }
}

impl<'a> IntoFuture for StreamRequest<'a> {
    type Output = Result<()>;
    type IntoFuture = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.core.send_stream(self.read_body_chunk))
    }
}

/// What a [`Request`] can return: any class (checked with [`into_class`]),
/// or `()` for endpoints without a response body.
pub trait FromResponse: Sized {
    fn from_response(object: StripeObject) -> Result<Self>;
}

impl<T: StripeClass> FromResponse for T {
    fn from_response(object: StripeObject) -> Result<T> {
        into_class(object)
    }
}

impl FromResponse for () {
    fn from_response(_: StripeObject) -> Result<()> {
        Ok(())
    }
}

/// Returns `object` as the class `T`, checking its runtime class:
///
/// * an object of class `T` or of a subclass is wrapped as it is;
/// * a plain `StripeObject` (the API sent no `object` name this library
///   knows) becomes a `T`;
/// * an object of another class is an [`Error::UnexpectedValue`] naming
///   both classes.
///
/// Asking for a plain [`StripeObject`] accepts everything.
pub fn into_class<T: StripeClass>(mut object: StripeObject) -> Result<T> {
    let expected = T::CLASS;
    if expected.name == STRIPE_OBJECT.name || object.class.is_a(expected) {
        return Ok(T::from_object(object));
    }
    if object.class.name == STRIPE_OBJECT.name {
        object.class = expected;
        return Ok(T::from_object(object));
    }
    Err(Error::unexpected_value(format!("Expected to receive `{}` object from Stripe API. Instead received `{}`.", expected.name, object.class.name)))
}
