//! The default HTTP client: the port of stripe-php's `CurlClient` onto
//! reqwest.
//!
//! Everything in `CurlClient` that has meaning outside libcurl is kept:
//! request construction, idempotency keys, timeouts, the retry loop, the
//! connection error messages and streaming. libcurl's option array becomes
//! [`ReqwestOptions`], and curl error numbers are kept (see [`curl_errno`])
//! so the retry rules and error messages read the same as in PHP.

use super::{ClientInterface, RawResponse, ReadBodyChunk, StreamingClientInterface};
use crate::error::{ApiErrorKind, Error, Result};
use crate::stripe::Stripe;
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::util::random_generator::{RandomGenerator, RandomGeneratorInterface};
use crate::util::{php_json, util};
use crate::value::{Map, Value};
use async_trait::async_trait;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

/// The libcurl error numbers `CurlClient` gives a meaning to. Transport
/// errors from reqwest are mapped onto the closest of these.
pub mod curl_errno {
    /// No error.
    pub const CURLE_OK: i32 = 0;
    /// The URL was not properly formatted.
    pub const CURLE_URL_MALFORMAT: i32 = 3;
    pub const CURLE_COULDNT_RESOLVE_HOST: i32 = 6;
    pub const CURLE_COULDNT_CONNECT: i32 = 7;
    /// The transfer ended before the announced body was complete.
    pub const CURLE_PARTIAL_FILE: i32 = 18;
    pub const CURLE_OPERATION_TIMEOUTED: i32 = 28;
    pub const CURLE_TOO_MANY_REDIRECTS: i32 = 47;
    pub const CURLE_SEND_ERROR: i32 = 55;
    pub const CURLE_RECV_ERROR: i32 = 56;
    pub const CURLE_SSL_CACERT: i32 = 60;
    pub const CURLE_SSL_PEER_CERTIFICATE: i32 = 60;
    /// Problem with reading the SSL CA cert (path? access rights?).
    pub const CURLE_SSL_CACERT_BADFILE: i32 = 77;
}
use curl_errno::*;

/// `CURLOPT_HTTP_VERSION`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpVersion {
    /// `CURL_HTTP_VERSION_1_1`: never use HTTP/2.
    Http1_1,
    /// `CURL_HTTP_VERSION_2TLS`: HTTP/2 for HTTPS when the server supports
    /// it (ALPN), HTTP/1.1 otherwise.
    Http2Tls,
    /// `CURL_HTTP_VERSION_2_PRIOR_KNOWLEDGE`.
    Http2PriorKnowledge,
}

/// `CURLOPT_SSLVERSION`: the minimum TLS version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SslVersion {
    Default,
    Tlsv1,
    Tlsv1_0,
    Tlsv1_1,
    Tlsv1_2,
    Tlsv1_3,
}

/// `CURLOPT_IPRESOLVE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpResolve {
    Whatever,
    V4,
    V6,
}

/// The body of a prepared request (`CURLOPT_POSTFIELDS`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum RequestBody {
    /// No `CURLOPT_POSTFIELDS`.
    #[default]
    None,
    /// An already encoded body (form encoded for v1, JSON for v2).
    Text(String),
    /// Flat parameters sent as `multipart/form-data` (PHP: an array passed
    /// to `CURLOPT_POSTFIELDS`); files are `Value::File`.
    Multipart(Value),
}

impl RequestBody {
    /// PHP truthiness of the body (`if ($body)`).
    fn is_truthy(&self) -> bool {
        match self {
            RequestBody::None => false,
            RequestBody::Text(s) => !s.is_empty() && s != "0",
            RequestBody::Multipart(v) => !v.is_empty(),
        }
    }
}

/// The equivalent of the `CURLOPT_*` array `CurlClient` works with: both
/// the user-provided default options and the fully constructed request.
///
/// The first group of fields can be given as default options. The second
/// group is filled in (overridden) by request construction, as in PHP.
#[derive(Clone, Default, PartialEq)]
pub struct ReqwestOptions {
    /// `CURLOPT_PROXY`, e.g. `localhost:80` or `http://proxy:3128`.
    pub proxy: Option<String>,
    /// `CURLOPT_SSLVERSION`.
    pub ssl_version: Option<SslVersion>,
    /// `CURLOPT_IPRESOLVE`.
    pub ip_resolve: Option<IpResolve>,
    /// `CURLOPT_HTTP_VERSION`. When unset, request construction picks
    /// HTTP/2-over-TLS or HTTP/1.1 from `get_enable_http2()`.
    pub http_version: Option<HttpVersion>,

    /// `CURLOPT_HTTPGET` / `CURLOPT_POST` / `CURLOPT_CUSTOMREQUEST`
    /// (lowercase method; `get` when unset).
    pub method: Option<String>,
    /// `CURLOPT_URL`.
    pub url: String,
    /// `CURLOPT_HTTPHEADER`: full `Name: value` strings. As with curl, a
    /// header with an empty value (`Expect: `) is not sent.
    pub headers: Vec<String>,
    /// `CURLOPT_POSTFIELDS`.
    pub body: RequestBody,
    /// `CURLOPT_CONNECTTIMEOUT` in seconds (`0`/unset: no explicit limit).
    pub connect_timeout: Option<i64>,
    /// `CURLOPT_TIMEOUT` in seconds (`0`/unset: no limit).
    pub timeout: Option<i64>,
    /// `CURLOPT_CAINFO`: a PEM bundle replacing the built-in roots.
    pub ca_info: Option<String>,
    /// `CURLOPT_SSL_VERIFYPEER` (`true` when unset).
    pub ssl_verify_peer: Option<bool>,
}

/// Prints the `Authorization` header redacted, so a logged request never
/// carries the API key.
impl std::fmt::Debug for ReqwestOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<String> = self
            .headers
            .iter()
            .map(|h| match h.split_once(':') {
                Some((name, value)) if name.trim().eq_ignore_ascii_case("authorization") => {
                    let value = value.trim();
                    let redacted = match value.split_once(' ') {
                        Some((scheme, key)) => format!("{scheme} {}", crate::util::request_options::RequestOptions::redact_api_key(Some(key))),
                        None => crate::util::request_options::RequestOptions::redact_api_key(Some(value)),
                    };
                    format!("{}: {redacted}", name.trim())
                }
                _ => h.clone(),
            })
            .collect();
        f.debug_struct("ReqwestOptions")
            .field("proxy", &self.proxy)
            .field("ssl_version", &self.ssl_version)
            .field("ip_resolve", &self.ip_resolve)
            .field("http_version", &self.http_version)
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            .field("body", &self.body)
            .field("connect_timeout", &self.connect_timeout)
            .field("timeout", &self.timeout)
            .field("ca_info", &self.ca_info)
            .field("ssl_verify_peer", &self.ssl_verify_peer)
            .finish()
    }
}

/// The `defaultOptions` callable: receives
/// `(method, abs_url, headers, params, has_file)` and returns the options to
/// start the request off with. Returning `None` is the port of a PHP
/// callback returning a non-array: the request fails with
/// `UnexpectedValueException`.
pub type DefaultOptionsCallback = Arc<dyn Fn(&str, &str, &[String], &Value, bool) -> Option<ReqwestOptions> + Send + Sync>;

/// PHP's `null|array|callable $defaultOptions`.
#[derive(Clone, Default)]
#[allow(clippy::large_enum_variant)]
pub enum DefaultOptions {
    #[default]
    None,
    /// A static set of options.
    Options(ReqwestOptions),
    /// A callback producing the options for each request.
    Callback(DefaultOptionsCallback),
}

impl DefaultOptions {
    pub fn callback(f: impl Fn(&str, &str, &[String], &Value, bool) -> Option<ReqwestOptions> + Send + Sync + 'static) -> Self {
        DefaultOptions::Callback(Arc::new(f))
    }
    pub fn is_none(&self) -> bool {
        matches!(self, DefaultOptions::None)
    }
    /// The static options, if that is what was configured.
    pub fn as_options(&self) -> Option<&ReqwestOptions> {
        match self {
            DefaultOptions::Options(o) => Some(o),
            _ => None,
        }
    }
    pub fn is_callable(&self) -> bool {
        matches!(self, DefaultOptions::Callback(_))
    }
}

impl From<()> for DefaultOptions {
    fn from(_: ()) -> Self {
        DefaultOptions::None
    }
}
impl From<ReqwestOptions> for DefaultOptions {
    fn from(o: ReqwestOptions) -> Self {
        DefaultOptions::Options(o)
    }
}
impl From<Option<ReqwestOptions>> for DefaultOptions {
    fn from(o: Option<ReqwestOptions>) -> Self {
        o.map_or(DefaultOptions::None, DefaultOptions::Options)
    }
}

/// The callback set with [`ReqwestClient::set_request_status_callback`],
/// called after each request with:
///
/// 1. `rbody` — the response body (`None` when there is none: a transport
///    error, or a streamed body)
/// 2. `rcode` — the response status code (`0` when no response was received)
/// 3. `rheaders` — the response headers
/// 4. `errno` — the curl-equivalent error number (see [`curl_errno`])
/// 5. `message` — the transport error message
/// 6. `should_retry` — whether the request will be retried
/// 7. `num_retries` — the number of the retry attempt
pub type RequestStatusCallback = Arc<dyn Fn(Option<&str>, i64, &CaseInsensitiveArray, i32, Option<&str>, bool, i64) + Send + Sync>;

/// A transport-level failure, as curl reports it (`curl_errno` / `curl_error`).
#[derive(Clone, Debug)]
struct TransportError {
    errno: i32,
    message: String,
}

/// What a `reqwest::Client` was built from; a change rebuilds the client.
#[derive(Clone, Debug, PartialEq)]
struct ClientKey {
    proxy: Option<String>,
    ssl_version: Option<SslVersion>,
    ip_resolve: Option<IpResolve>,
    http_version: Option<HttpVersion>,
    connect_timeout: i64,
    ca_info: Option<String>,
    ssl_verify_peer: bool,
    persistent: bool,
}

/// The port of `$curlHandle`: the reusable connection state.
struct Handle {
    id: u64,
    key: ClientKey,
    client: reqwest::Client,
}

/// A multipart field read up front so that it can be re-sent on a retry.
enum PartData {
    Text(String),
    File { bytes: Vec<u8>, file_name: String, mime_type: Option<String> },
}

pub struct ReqwestClient {
    default_options: DefaultOptions,
    random_generator: Arc<dyn RandomGeneratorInterface>,
    user_agent_info: Map,
    enable_persistent_connections: AtomicBool,
    enable_http2: AtomicBool,
    handle: Mutex<Option<Handle>>,
    next_handle_id: AtomicU64,
    request_status_callback: Mutex<Option<RequestStatusCallback>>,
    timeout: AtomicI64,
    connect_timeout: AtomicI64,
}

static INSTANCE: LazyLock<Arc<ReqwestClient>> = LazyLock::new(|| Arc::new(ReqwestClient::new()));

impl Default for ReqwestClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestClient {
    // USER DEFINED TIMEOUTS

    pub const DEFAULT_TIMEOUT: i64 = 80;
    pub const DEFAULT_CONNECT_TIMEOUT: i64 = 30;

    /// `new CurlClient()`.
    pub fn new() -> Self {
        Self::new_with(DefaultOptions::None, None)
    }

    /// `new CurlClient($defaultOptions, $randomGenerator)`.
    ///
    /// Pass a callback as `default_options` that returns the
    /// [`ReqwestOptions`] to start off a request with, or a static set of
    /// options. Note that many options are overridden later in the request
    /// call, including timeouts, which can be set via `set_timeout()` and
    /// `set_connect_timeout()`.
    pub fn new_with(default_options: impl Into<DefaultOptions>, random_generator: Option<Arc<dyn RandomGeneratorInterface>>) -> Self {
        let mut client = ReqwestClient {
            default_options: default_options.into(),
            random_generator: random_generator.unwrap_or_else(|| Arc::new(RandomGenerator::new())),
            user_agent_info: Map::new(),
            enable_persistent_connections: AtomicBool::new(true),
            enable_http2: AtomicBool::new(Self::can_safely_use_http2()),
            handle: Mutex::new(None),
            next_handle_id: AtomicU64::new(1),
            request_status_callback: Mutex::new(None),
            timeout: AtomicI64::new(Self::DEFAULT_TIMEOUT),
            connect_timeout: AtomicI64::new(Self::DEFAULT_CONNECT_TIMEOUT),
        };
        client.init_user_agent_info();
        client
    }

    /// The shared instance (PHP: `CurlClient::instance()`).
    pub fn instance() -> Arc<ReqwestClient> {
        INSTANCE.clone()
    }

    pub fn init_user_agent_info(&mut self) {
        let mut info = Map::new();
        info.insert("httplib".into(), Value::from("reqwest 0.12"));
        info.insert("ssllib".into(), Value::from("rustls"));
        self.user_agent_info = info;
    }

    pub fn get_default_options(&self) -> &DefaultOptions {
        &self.default_options
    }

    /// Inherent twin of [`ClientInterface::get_user_agent_info`].
    pub fn get_user_agent_info(&self) -> Map {
        self.user_agent_info.clone()
    }

    pub fn get_enable_persistent_connections(&self) -> bool {
        self.enable_persistent_connections.load(Ordering::SeqCst)
    }

    /// When disabled, connections are closed after each request instead of
    /// being kept alive for the next one.
    pub fn set_enable_persistent_connections(&self, enable: bool) {
        self.enable_persistent_connections.store(enable, Ordering::SeqCst);
    }

    pub fn get_enable_http2(&self) -> bool {
        self.enable_http2.load(Ordering::SeqCst)
    }

    /// When enabled (the default), HTTPS requests use HTTP/2 if the server
    /// supports it. When disabled, requests are HTTP/1.1 only.
    pub fn set_enable_http2(&self, enable: bool) {
        self.enable_http2.store(enable, Ordering::SeqCst);
    }

    pub fn get_request_status_callback(&self) -> Option<RequestStatusCallback> {
        self.request_status_callback.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Sets a callback that is called after each request. See
    /// [`RequestStatusCallback`] for the parameters it receives.
    pub fn set_request_status_callback(&self, request_status_callback: Option<RequestStatusCallback>) {
        *self.request_status_callback.lock().unwrap_or_else(|e| e.into_inner()) = request_status_callback;
    }

    pub fn set_timeout(&self, seconds: i64) -> &Self {
        self.timeout.store(seconds.max(0), Ordering::SeqCst);
        self
    }

    pub fn set_connect_timeout(&self, seconds: i64) -> &Self {
        self.connect_timeout.store(seconds.max(0), Ordering::SeqCst);
        self
    }

    pub fn get_timeout(&self) -> i64 {
        self.timeout.load(Ordering::SeqCst)
    }

    pub fn get_connect_timeout(&self) -> i64 {
        self.connect_timeout.load(Ordering::SeqCst)
    }

    // END OF USER DEFINED TIMEOUTS

    /// Port of `constructUrlAndBody`. Returns `(abs_url, body)`.
    #[doc(hidden)]
    pub fn construct_url_and_body(&self, method: &str, abs_url: &str, params: &Value, has_file: bool, api_mode: &str) -> Result<(String, RequestBody)> {
        // For V2 POST bodies, preserve null values so they serialize to JSON
        // null (the V2 mechanism for clearing fields / metadata keys).
        // For all other cases (V1, GET/DELETE query params), strip nulls as
        // before — null values become empty strings in query params which
        // causes server errors.
        let serialize_null = method == "post" && api_mode == "v2";
        let params = util::objects_to_ids(params, serialize_null);
        if method == "post" {
            let abs_url = util::utf8(abs_url);
            if has_file {
                return Ok((abs_url, RequestBody::Multipart(params)));
            }
            if api_mode == "v2" {
                if params.is_empty() {
                    // Send a request with empty body if we have no params set
                    // (rather than the `[]` that encoding an empty array gives).
                    return Ok((abs_url, RequestBody::None));
                }

                return Ok((abs_url, RequestBody::Text(php_json::encode(&params))));
            }

            return Ok((abs_url, RequestBody::Text(util::encode_parameters(&params, "v1"))));
        }
        if has_file {
            return Err(Error::unexpected_value(format!("Unexpected. {method} methods don't support file attachments")));
        }
        if params.is_empty() {
            return Ok((util::utf8(abs_url), RequestBody::None));
        }
        let encoded = util::encode_parameters(&params, api_mode);

        let abs_url = format!("{abs_url}?{encoded}");
        Ok((util::utf8(&abs_url), RequestBody::None))
    }

    /// Port of `calculateDefaultOptions`.
    fn calculate_default_options(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool) -> Result<ReqwestOptions> {
        match &self.default_options {
            // call default_options callback, set options to return value
            DefaultOptions::Callback(f) => f(method, abs_url, headers, params, has_file).ok_or_else(|| Error::unexpected_value("Non-array value returned by defaultOptions CurlClient callback")),
            // set default options from the static set
            DefaultOptions::Options(o) => Ok(o.clone()),
            DefaultOptions::None => Ok(ReqwestOptions::default()),
        }
    }

    fn get_max_network_retries(&self, max_network_retries: Option<i64>) -> i64 {
        max_network_retries.unwrap_or_else(Stripe::get_max_network_retries)
    }

    /// Port of `constructCurlOptions`: completes `opts` (the default
    /// options) into the full description of the request.
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn construct_request_options(&self, method: &str, abs_url: &str, headers: &[String], body: RequestBody, opts: ReqwestOptions, api_mode: &str, max_network_retries: Option<i64>) -> Result<ReqwestOptions> {
        let mut opts = opts;
        let mut headers = headers.to_vec();

        match method {
            "get" | "post" | "delete" => opts.method = Some(method.to_string()),
            _ => return Err(Error::unexpected_value(format!("Unrecognized method {method}"))),
        }

        if body.is_truthy() {
            opts.body = body;
        }
        // inspired by https://github.com/stripe/stripe-php/issues/1817#issuecomment-2670463182
        else if method == "post" {
            opts.body = RequestBody::Text(String::new());
        }

        // this is a little verbose, but makes v1 vs v2 behavior really clear
        if !Self::has_header(&headers, "Idempotency-Key") {
            // all v2 requests should have an IK
            if api_mode == "v2" {
                if method == "post" || method == "delete" {
                    headers.push(format!("Idempotency-Key: {}", self.random_generator.uuid()));
                }
            } else {
                // v1 requests should keep old behavior for consistency
                if method == "post" && self.get_max_network_retries(max_network_retries) > 0 {
                    headers.push(format!("Idempotency-Key: {}", self.random_generator.uuid()));
                }
            }
        }

        // PHP always sends an empty `Expect:` header to stop cURL from
        // sending `Expect: 100-continue` for large bodies. It is kept in the
        // header list for parity; an empty header is curl's way of removing
        // one, and reqwest never sends `Expect`, so nothing goes on the wire.
        headers.push("Expect: ".to_string());

        opts.url = abs_url.to_string();
        opts.connect_timeout = Some(self.get_connect_timeout());
        opts.timeout = Some(self.get_timeout());
        opts.headers = headers;
        opts.ca_info = Stripe::get_ca_bundle_path();
        if !Stripe::get_verify_ssl_certs() {
            opts.ssl_verify_peer = Some(false);
        }

        if opts.http_version.is_none() {
            // For HTTPS requests, enable HTTP/2, if supported
            opts.http_version = Some(if self.get_enable_http2() { HttpVersion::Http2Tls } else { HttpVersion::Http1_1 });
        }

        Ok(opts)
    }

    /// Port of `constructRequest`. Returns `(opts, abs_url)`.
    #[allow(clippy::too_many_arguments)]
    fn construct_request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, max_network_retries: Option<i64>) -> Result<(ReqwestOptions, String)> {
        let method = method.to_lowercase();

        let opts = self.calculate_default_options(&method, abs_url, headers, params, has_file)?;
        let (abs_url, body) = self.construct_url_and_body(&method, abs_url, params, has_file, api_mode)?;
        let opts = self.construct_request_options(&method, &abs_url, headers, body, opts, api_mode, max_network_retries)?;

        Ok((opts, abs_url))
    }

    /// Port of `parseLineIntoHeaderArray`, applied to a whole response.
    fn collect_headers(resp: &reqwest::Response) -> CaseInsensitiveArray {
        let mut headers = CaseInsensitiveArray::new();
        for (k, v) in resp.headers() {
            headers.set(k.as_str(), String::from_utf8_lossy(v.as_bytes()).trim().to_string());
        }
        headers
    }

    /// Maps a reqwest error onto the closest curl error number and message.
    fn transport_error(e: &reqwest::Error) -> TransportError {
        let mut message = e.to_string();
        let mut source = std::error::Error::source(e);
        while let Some(s) = source {
            message.push_str(": ");
            message.push_str(&s.to_string());
            source = s.source();
        }
        let lower = message.to_lowercase();
        let is_cert = lower.contains("certificate") || lower.contains("unknownissuer");
        let errno = if e.is_timeout() {
            CURLE_OPERATION_TIMEOUTED
        } else if e.is_builder() {
            CURLE_URL_MALFORMAT
        } else if is_cert {
            CURLE_SSL_PEER_CERTIFICATE
        } else if e.is_connect() {
            if lower.contains("dns error") || lower.contains("failed to lookup address") { CURLE_COULDNT_RESOLVE_HOST } else { CURLE_COULDNT_CONNECT }
        } else if e.is_redirect() {
            CURLE_TOO_MANY_REDIRECTS
        } else if e.is_body() || e.is_decode() {
            CURLE_PARTIAL_FILE
        } else if e.is_request() {
            CURLE_SEND_ERROR
        } else {
            CURLE_RECV_ERROR
        };
        TransportError { errno, message }
    }

    fn build_client(key: &ClientKey) -> std::result::Result<reqwest::Client, TransportError> {
        // curl does not follow redirects unless asked to.
        let mut builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
        if key.connect_timeout > 0 {
            builder = builder.connect_timeout(Duration::from_secs(key.connect_timeout as u64));
        }
        if !key.persistent {
            builder = builder.pool_max_idle_per_host(0);
        }
        match key.http_version {
            Some(HttpVersion::Http1_1) => builder = builder.http1_only(),
            Some(HttpVersion::Http2PriorKnowledge) => builder = builder.http2_prior_knowledge(),
            Some(HttpVersion::Http2Tls) | None => {}
        }
        match key.ssl_version {
            // rustls never goes below TLS 1.2, so the older minimums hold.
            Some(SslVersion::Tlsv1_2) => builder = builder.min_tls_version(reqwest::tls::Version::TLS_1_2),
            Some(SslVersion::Tlsv1_3) => builder = builder.min_tls_version(reqwest::tls::Version::TLS_1_3),
            _ => {}
        }
        match key.ip_resolve {
            Some(IpResolve::V4) => builder = builder.local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)),
            Some(IpResolve::V6) => builder = builder.local_address(std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)),
            _ => {}
        }
        if let Some(proxy) = &key.proxy {
            let url = if proxy.contains("://") { proxy.clone() } else { format!("http://{proxy}") };
            let proxy = reqwest::Proxy::all(&url).map_err(|e| TransportError { errno: CURLE_COULDNT_RESOLVE_HOST, message: format!("Unsupported proxy '{url}': {e}") })?;
            builder = builder.proxy(proxy);
        }
        if let Some(path) = &key.ca_info {
            let bad_file = |detail: String| TransportError { errno: CURLE_SSL_CACERT_BADFILE, message: format!("error setting certificate verify locations: CAfile: {path}: {detail}") };
            let pem = std::fs::read(path).map_err(|e| bad_file(e.to_string()))?;
            let certs = reqwest::Certificate::from_pem_bundle(&pem).map_err(|e| bad_file(e.to_string()))?;
            if certs.is_empty() {
                return Err(bad_file("no certificates found".to_string()));
            }
            builder = builder.tls_built_in_root_certs(false);
            for cert in certs {
                builder = builder.add_root_certificate(cert);
            }
        }
        if !key.ssl_verify_peer {
            builder = builder.danger_accept_invalid_certs(true);
        }
        builder.build().map_err(|e| Self::transport_error(&e))
    }

    /// Port of `resetCurlHandle`: reuses the handle when it is initialized,
    /// persistent connections are enabled and its configuration is
    /// unchanged; otherwise it is reinitialized.
    fn reset_handle(&self, opts: &ReqwestOptions) -> std::result::Result<reqwest::Client, TransportError> {
        let key = ClientKey {
            proxy: opts.proxy.clone(),
            ssl_version: opts.ssl_version,
            ip_resolve: opts.ip_resolve,
            http_version: opts.http_version,
            connect_timeout: opts.connect_timeout.unwrap_or(0),
            ca_info: opts.ca_info.clone(),
            ssl_verify_peer: opts.ssl_verify_peer.unwrap_or(true),
            persistent: self.get_enable_persistent_connections(),
        };
        let mut handle = self.handle.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = handle.as_ref().filter(|h| key.persistent && h.key == key) {
            return Ok(h.client.clone());
        }
        *handle = None;
        let client = Self::build_client(&key)?;
        *handle = Some(Handle { id: self.next_handle_id.fetch_add(1, Ordering::SeqCst), key, client: client.clone() });
        Ok(client)
    }

    /// Port of `closeCurlHandle`.
    fn close_handle(&self) {
        *self.handle.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Identifies the current connection handle (PHP tests read the private
    /// `$curlHandle` through reflection): `None` when there is none, and the
    /// same number for as long as the handle is reused.
    #[doc(hidden)]
    pub fn handle_id(&self) -> Option<u64> {
        self.handle.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.id)
    }

    /// Reads the files of a multipart body, once for all attempts.
    async fn read_parts(opts: &ReqwestOptions) -> Result<Option<Vec<(String, PartData)>>> {
        let RequestBody::Multipart(params) = &opts.body else {
            return Ok(None);
        };
        let mut parts = Vec::new();
        for (k, v) in util::flatten_params(params, None, "v1") {
            match v {
                Value::File(file) => {
                    let bytes = tokio::fs::read(&file.path).await.map_err(|e| Error::invalid_argument(format!("Could not read file {}: {e}", file.path.display())))?;
                    let file_name = file.posted_filename.clone().unwrap_or_else(|| file.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    parts.push((k, PartData::File { bytes, file_name, mime_type: file.mime_type.clone() }));
                }
                other => parts.push((k, PartData::Text(other.to_php_string()))),
            }
        }
        Ok(Some(parts))
    }

    /// One `curl_exec`, up to the response headers.
    async fn send(&self, opts: &ReqwestOptions, parts: Option<&[(String, PartData)]>) -> std::result::Result<reqwest::Response, TransportError> {
        let client = self.reset_handle(opts)?;
        let method = match opts.method.as_deref() {
            Some("post") => reqwest::Method::POST,
            Some("delete") => reqwest::Method::DELETE,
            _ => reqwest::Method::GET,
        };
        let mut req = client.request(method, &opts.url);
        if let Some(timeout) = opts.timeout.filter(|t| *t > 0) {
            req = req.timeout(Duration::from_secs(timeout as u64));
        }
        for h in &opts.headers {
            let Some((name, value)) = h.split_once(':') else { continue };
            let (name, value) = (name.trim(), value.trim());
            // An empty value removes the header (curl semantics).
            if value.is_empty() {
                continue;
            }
            // The multipart encoder provides its own content type, with the boundary.
            if parts.is_some() && name.eq_ignore_ascii_case("content-type") {
                continue;
            }
            // Header values are sent as raw bytes, as curl does, so UTF-8
            // (an app name, an idempotency key) is not rejected.
            let value = reqwest::header::HeaderValue::from_bytes(value.as_bytes()).map_err(|e| TransportError { errno: 3, message: format!("invalid value for header {name}: {e}") })?;
            req = req.header(name, value);
        }
        if let Some(parts) = parts {
            let mut form = reqwest::multipart::Form::new();
            for (k, part) in parts {
                match part {
                    PartData::Text(s) => form = form.text(k.clone(), s.clone()),
                    PartData::File { bytes, file_name, mime_type } => {
                        let mut p = reqwest::multipart::Part::bytes(bytes.clone()).file_name(file_name.clone());
                        // curl labels a file part without an explicit type this way.
                        let m = mime_type.as_deref().unwrap_or("application/octet-stream");
                        p = p.mime_str(m).map_err(|e| Self::transport_error(&e))?;
                        form = form.part(k.clone(), p);
                    }
                }
            }
            req = req.multipart(form);
        } else if let RequestBody::Text(body) = &opts.body {
            if body.is_empty() && opts.method.as_deref() == Some("post") {
                // curl sends `Content-Length: 0` for a body-less POST;
                // without it some HTTP/1.1 intermediaries answer 411.
                req = req.header(reqwest::header::CONTENT_LENGTH, "0");
            }
            req = req.body(body.clone());
        }
        req.send().await.map_err(|e| Self::transport_error(&e))
    }

    #[allow(clippy::too_many_arguments)]
    fn call_request_status_callback(&self, rbody: Option<&str>, rcode: i64, rheaders: &CaseInsensitiveArray, errno: i32, message: Option<&str>, should_retry: bool, num_retries: i64) {
        if let Some(cb) = self.get_request_status_callback() {
            cb(rbody, rcode, rheaders, errno, message, should_retry, num_retries);
        }
    }

    /// Like [`ReqwestClient::execute_request_with_retries`] except:
    ///   1. Does not buffer the body of a successful (status code < 300)
    ///      response into memory -- instead, calls the caller-provided
    ///      `read_body_chunk` with each chunk of incoming data.
    ///   2. Does not retry if a network error occurs while streaming the
    ///      body of a successful response.
    ///
    /// As in PHP, whether to retry is decided when the first bytes of the
    /// response body arrive. A request that fails before that (connection
    /// refused, timeout waiting for headers) is therefore not retried, and
    /// neither is a response without a body.
    pub async fn execute_streaming_request_with_retries(&self, opts: &ReqwestOptions, abs_url: &str, read_body_chunk: ReadBodyChunk<'_>, max_network_retries: Option<i64>) -> Result<RawResponse> {
        use futures_util::StreamExt;

        let parts = Self::read_parts(opts).await?;
        let mut num_retries: i64 = 0;

        // Will contain the bytes of the body of the last request
        // if it was not successful and should not be retried
        let mut rbody: Option<Vec<u8>>;
        // Status code of the last request
        let mut rcode: i64 = 0;
        // Headers from the last request
        let mut last_rheaders = CaseInsensitiveArray::new();
        let mut errno;
        let mut message: Option<String> = None;

        loop {
            let mut should_retry = false;
            rbody = None;
            errno = CURLE_OK;

            match self.send(opts, parts.as_deref()).await {
                Err(e) => {
                    errno = e.errno;
                    message = Some(e.message);
                }
                Ok(resp) => {
                    rcode = i64::from(resp.status().as_u16());
                    last_rheaders = Self::collect_headers(&resp);
                    let mut stream = resp.bytes_stream();
                    let mut first = true;
                    // What to do with the body: 0 = hand to the caller,
                    // 1 = discard, 2 = buffer.
                    let mut mode = 0;
                    while let Some(chunk) = stream.next().await {
                        let chunk = match chunk {
                            Ok(c) => c,
                            Err(e) => {
                                let e = Self::transport_error(&e);
                                errno = e.errno;
                                message = Some(e.message);
                                break;
                            }
                        };
                        if chunk.is_empty() {
                            continue;
                        }
                        if first {
                            first = false;
                            if rcode < 300 {
                                // Send the bytes from the body of a successful request to the caller-provided read_body_chunk.
                                mode = 0;
                            } else {
                                should_retry = self.should_retry(errno, rcode, &last_rheaders, num_retries, max_network_retries);
                                if should_retry {
                                    // Discard the body from an unsuccessful request that should be retried.
                                    mode = 1;
                                } else {
                                    // Otherwise, buffer the body into rbody. It will need to be parsed to determine
                                    // which exception to throw to the user.
                                    mode = 2;
                                    rbody = Some(Vec::new());
                                }
                            }
                        }
                        match mode {
                            0 => read_body_chunk(&chunk),
                            2 => rbody.get_or_insert_with(Vec::new).extend_from_slice(&chunk),
                            _ => {}
                        }
                    }
                }
            }
            if !self.get_enable_persistent_connections() {
                self.close_handle();
            }

            let rbody_str = rbody.as_deref().map(|b| String::from_utf8_lossy(b).into_owned());
            self.call_request_status_callback(rbody_str.as_deref(), rcode, &last_rheaders, errno, message.as_deref(), should_retry, num_retries);

            if should_retry {
                num_retries += 1;
                let sleep_seconds = self.sleep_time(num_retries);
                tokio::time::sleep(Duration::from_micros((sleep_seconds * 1_000_000.0) as u64)).await;
            } else {
                break;
            }
        }

        if errno != CURLE_OK {
            return Err(self.handle_curl_error(abs_url, errno, message.as_deref().unwrap_or_default(), num_retries));
        }

        Ok((rbody.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default(), rcode as u16, last_rheaders))
    }

    /// Port of `executeRequestWithRetries`.
    pub async fn execute_request_with_retries(&self, opts: &ReqwestOptions, abs_url: &str, max_network_retries: Option<i64>) -> Result<RawResponse> {
        let parts = Self::read_parts(opts).await?;
        let mut num_retries: i64 = 0;

        let (rbody, rcode, rheaders, errno, message) = loop {
            let mut rcode: i64 = 0;
            let mut errno = CURLE_OK;
            let mut message: Option<String> = None;
            let mut rheaders = CaseInsensitiveArray::new();
            let mut rbody: Option<String> = None;

            match self.send(opts, parts.as_deref()).await {
                Err(e) => {
                    errno = e.errno;
                    message = Some(e.message);
                }
                Ok(resp) => {
                    let status = i64::from(resp.status().as_u16());
                    // Capture HTTP headers for the response
                    rheaders = Self::collect_headers(&resp);
                    match resp.bytes().await {
                        Ok(bytes) => {
                            rbody = Some(String::from_utf8_lossy(&bytes).into_owned());
                            rcode = status;
                        }
                        Err(e) => {
                            let e = Self::transport_error(&e);
                            errno = e.errno;
                            message = Some(e.message);
                        }
                    }
                }
            }
            if !self.get_enable_persistent_connections() {
                self.close_handle();
            }

            let should_retry = self.should_retry(errno, rcode, &rheaders, num_retries, max_network_retries);

            self.call_request_status_callback(rbody.as_deref(), rcode, &rheaders, errno, message.as_deref(), should_retry, num_retries);

            if should_retry {
                num_retries += 1;
                let sleep_seconds = self.sleep_time(num_retries);
                tokio::time::sleep(Duration::from_micros((sleep_seconds * 1_000_000.0) as u64)).await;
            } else {
                break (rbody, rcode, rheaders, errno, message);
            }
        };

        match rbody {
            Some(rbody) => Ok((rbody, rcode as u16, rheaders)),
            None => Err(self.handle_curl_error(abs_url, errno, message.as_deref().unwrap_or_default(), num_retries)),
        }
    }

    /// Port of `handleCurlError`: builds the `ApiConnectionException`.
    #[doc(hidden)]
    pub fn handle_curl_error(&self, url: &str, errno: i32, message: &str, num_retries: i64) -> Error {
        let mut msg = if errno == CURLE_COULDNT_CONNECT || errno == CURLE_COULDNT_RESOLVE_HOST || errno == CURLE_OPERATION_TIMEOUTED {
            format!(
                "Could not connect to Stripe ({url}).  Please check your \
                 internet connection and try again.  If this problem persists, \
                 you should check Stripe's service status at \
                 https://twitter.com/stripestatus, or"
            )
        } else if errno == CURLE_SSL_CACERT || errno == CURLE_SSL_PEER_CERTIFICATE {
            format!(
                "Could not verify Stripe's SSL certificate.  Please make sure \
                 that your network is not intercepting certificates.  \
                 (Try going to {url} in your browser.)  \
                 If this problem persists,"
            )
        } else {
            "Unexpected error communicating with Stripe.  If this problem persists,".to_string()
        };
        msg.push_str(" let us know at support@stripe.com.");

        msg.push_str(&format!("\n\n(Network error [errno {errno}]: {message})"));

        if num_retries > 0 {
            msg.push_str(&format!("\n\nRequest was retried {num_retries} times."));
        }

        // The transport's own account of the failure is the error's `source()`.
        crate::error::ApiError::new(ApiErrorKind::ApiConnection, msg).with_source(crate::error::NetworkError::new(errno, message)).into()
    }

    /// Checks if an error is a problem that we should retry on. This includes both
    /// socket errors that may represent an intermittent problem and some special
    /// HTTP statuses.
    ///
    /// `errno` is a [`curl_errno`] value and `rcode` the HTTP status (`0`
    /// when there is none).
    #[doc(hidden)]
    pub fn should_retry(&self, errno: i32, rcode: i64, rheaders: &CaseInsensitiveArray, num_retries: i64, max_network_retries: Option<i64>) -> bool {
        if num_retries >= self.get_max_network_retries(max_network_retries) {
            return false;
        }

        // Retry on timeout-related problems (either on open or read).
        if errno == CURLE_OPERATION_TIMEOUTED {
            return true;
        }

        // Destination refused the connection, the connection was reset, or a
        // variety of other connection failures. This could occur from a single
        // saturated server, so retry in case it's intermittent.
        if errno == CURLE_COULDNT_CONNECT {
            return true;
        }

        // The API may ask us not to retry (eg; if doing so would be a no-op)
        // or advise us to retry (eg; in cases of lock timeouts); we defer to that.
        match rheaders.get("stripe-should-retry") {
            Some("false") => return false,
            Some("true") => return true,
            _ => {}
        }

        // 409 Conflict
        if rcode == 409 {
            return true;
        }

        // Retry on 500, 503, and other internal errors.
        //
        // Note that we expect the stripe-should-retry header to be false
        // in most cases when a 500 is returned, since our idempotency framework
        // would typically replay it anyway.
        if rcode >= 500 {
            return true;
        }

        false
    }

    /// Provides the number of seconds to wait before retrying a request.
    #[doc(hidden)]
    pub fn sleep_time(&self, num_retries: i64) -> f64 {
        // Apply exponential backoff with the initial network retry delay on
        // the number of num_retries so far as inputs. Do not allow the number
        // to exceed the max network retry delay.
        let sleep_seconds = (Stripe::get_initial_network_retry_delay() * 1.0 * 2f64.powi((num_retries - 1) as i32)).min(Stripe::get_max_network_retry_delay());

        // Apply some jitter by randomizing the value in the range of
        // (sleep_seconds / 2) to (sleep_seconds).
        // But never sleep less than the base sleep seconds.
        Stripe::get_initial_network_retry_delay().max(sleep_seconds * 0.5 * (1.0 + self.random_generator.rand_float(1.0)))
    }

    /// Indicates whether it is safe to use HTTP/2 or not. (PHP checks for a
    /// curl old enough to mishandle GOAWAY frames; hyper handles them.)
    fn can_safely_use_http2() -> bool {
        true
    }

    /// Checks if a list of headers contains a specific header name.
    fn has_header(headers: &[String], name: &str) -> bool {
        let prefix = format!("{name}: ");
        headers.iter().any(|header| header.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(&prefix)))
    }
}

#[async_trait]
impl ClientInterface for ReqwestClient {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, max_network_retries: Option<i64>) -> Result<RawResponse> {
        let (opts, abs_url) = self.construct_request(method, abs_url, headers, params, has_file, api_mode, max_network_retries)?;
        self.execute_request_with_retries(&opts, &abs_url, max_network_retries).await
    }

    fn get_user_agent_info(&self) -> Option<Map> {
        Some(self.user_agent_info.clone())
    }
}

#[async_trait]
impl StreamingClientInterface for ReqwestClient {
    async fn request_stream(
        &self,
        method: &str,
        abs_url: &str,
        headers: &[String],
        params: &Value,
        has_file: bool,
        read_body_chunk: ReadBodyChunk<'_>,
        api_mode: &str,
        max_network_retries: Option<i64>,
    ) -> Result<RawResponse> {
        let (opts, abs_url) = self.construct_request(method, abs_url, headers, params, has_file, api_mode, max_network_retries)?;
        self.execute_streaming_request_with_retries(&opts, &abs_url, read_body_chunk, max_network_retries).await
    }
}
