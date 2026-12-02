//! A fake Stripe for your application's tests.
//!
//! Enable the `testing` cargo feature for your test builds:
//!
//! ```toml
//! [dev-dependencies]
//! stripe-rust = { version = "23", features = ["testing"] }
//! ```
//!
//! [`fake()`] returns a handle. Its [`client()`](Fake::client) is an ordinary
//! [`StripeClient`] whose requests never leave the process: they are answered
//! by the responses you registered and recorded for your assertions. Nothing
//! process-wide is touched, so tests using fakes can run in parallel.
//!
//! ```
//! use stripe::json;
//!
//! # async fn signup(stripe: &stripe::StripeClient, email: &str) -> stripe::Result<String> {
//! #     let customer = stripe.request("post", "/v1/customers", json!({"email": email}).into(), ()).await?;
//! #     Ok(customer.id().unwrap_or_default().to_string())
//! # }
//! # tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
//! let stripe = stripe::testing::fake();
//! stripe.respond("POST", "/v1/customers", json!({"id": "cus_1", "object": "customer"}));
//!
//! // The code under test receives `stripe.client()` instead of a live client.
//! let id = signup(&stripe.client(), "a@b.c").await.unwrap();
//!
//! assert_eq!(id, "cus_1");
//! stripe.assert_sent(|req| req.method == "POST" && req.path == "/v1/customers" && req.params["email"] == "a@b.c");
//! stripe.assert_sent_count(1);
//! # });
//! ```
//!
//! # Faking responses
//!
//! [`Fake::respond`] answers a method and path with `200` and a JSON body.
//! [`Fake::on`] gives the other outcomes:
//!
//! ```
//! # use stripe::json;
//! # use stripe::testing::FakeResponse;
//! # let stripe = stripe::testing::fake();
//! // `*` stands for one path segment (or part of one), `**` for the rest.
//! stripe.on("GET", "/v1/customers/*").respond(json!({"id": "cus_1", "object": "customer"}));
//! stripe.on("POST", "/v1/payment_intents").error(402, json!({"type": "card_error", "code": "card_declined", "message": "Your card was declined."}));
//! stripe.on("DELETE", "/v1/customers/*").respond_with(404, json!({"error": {"code": "resource_missing", "message": "No such customer"}}));
//! // One response per request, in order.
//! stripe.on("GET", "/v1/invoices").sequence([
//!     json!({"object": "list", "url": "/v1/invoices", "has_more": true, "data": [{"id": "in_1", "object": "invoice"}]}),
//!     json!({"object": "list", "url": "/v1/invoices", "has_more": false, "data": [{"id": "in_2", "object": "invoice"}]}),
//! ]);
//! stripe.on("POST", "/v1/refunds").fail_connection();
//! // Decide from the request.
//! stripe.on("POST", "/v1/customers").respond_using(|req| match req.idempotency_key.as_deref() {
//!     Some(_) => json!({"id": "cus_replayed", "object": "customer"}).into(),
//!     None => FakeResponse::error(400, json!({"message": "Idempotency key required"})),
//! });
//! ```
//!
//! Rules are tried in the order they were registered and the first match
//! answers. A sequence that has run out no longer matches, so a later rule
//! can serve as its fallback.
//!
//! # Stray requests
//!
//! A request that no rule matches is a *stray* request. It never reaches the
//! network: the fake panics with the request and the registered rules, which
//! fails the test. (If the request was made on another task, where a panic
//! goes unnoticed, the test fails when the [`Fake`] is dropped.)
//!
//! # Inspecting requests
//!
//! [`Fake::requests`] returns every [`RecordedRequest`];
//! [`assert_sent`](Fake::assert_sent), [`assert_not_sent`](Fake::assert_not_sent),
//! [`assert_sent_count`](Fake::assert_sent_count) and
//! [`assert_nothing_sent`](Fake::assert_nothing_sent) cover the common cases.
//!
//! # What the fake does not do
//!
//! It stands in for the HTTP client, so everything above it is real: request
//! encoding, headers, error mapping, object hydration, paging. Everything
//! below it is not: no TLS, no timeouts, and no automatic network retries
//! (`max_network_retries` is the HTTP client's job).
//!
//! The strict expectation queue stripe-php's own test suite uses
//! (`expectsRequest` / `stubRequest`) is [`MockClient`].

mod mock;

pub use mock::{Expectation, HeaderMatcher, MockClient, RecordingLogger};

use crate::base_stripe_client::ClientConfig;
use crate::error::{ApiError, ApiErrorKind, NetworkError};
use crate::http_client::{ClientInterface, RawResponse, ReadBodyChunk, StreamingClientInterface};
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::util::php_json;
use crate::util::request_options::RequestOptions;
use crate::{Result, StripeClient, Value};
use async_trait::async_trait;
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

/// The API key of [`Fake::client`].
pub const FAKE_API_KEY: &str = "sk_test_fake";

/// Creates a fake Stripe. See the [module documentation](self).
pub fn fake() -> Fake {
    Fake { http: Arc::new(FakeHttpClient::default()) }
}

/// A request the fake received.
#[derive(Clone, PartialEq)]
pub struct RecordedRequest {
    /// The HTTP method in upper case: `GET`, `POST` or `DELETE`.
    pub method: String,
    /// The absolute URL, e.g. `https://api.stripe.com/v1/customers`.
    pub url: String,
    /// The path without its query string, e.g. `/v1/customers`.
    pub path: String,
    /// The query string written into the path by the caller, if any.
    /// Parameters of `GET` requests are in [`params`](Self::params).
    pub query: Option<String>,
    /// The request parameters, before encoding: index with `req.params["email"]`.
    pub params: Value,
    /// The request headers, in the order they were sent.
    pub headers: Vec<(String, String)>,
    /// The API key of the `Authorization` header. Redacted in `Debug`.
    pub api_key: Option<String>,
    /// The `Stripe-Account` header.
    pub stripe_account: Option<String>,
    /// The `Stripe-Context` header.
    pub stripe_context: Option<String>,
    /// The `Stripe-Version` header.
    pub stripe_version: Option<String>,
    /// The `Idempotency-Key` header.
    pub idempotency_key: Option<String>,
    /// `"v1"` or `"v2"`.
    pub api_mode: String,
    /// Whether the parameters carry a file upload.
    pub has_file: bool,
}

impl RecordedRequest {
    fn new(method: &str, abs_url: &str, raw_headers: &[String], params: &Value, has_file: bool, api_mode: &str) -> Self {
        let headers: Vec<(String, String)> = raw_headers.iter().map(|h| h.split_once(": ").map_or((h.clone(), String::new()), |(k, v)| (k.to_string(), v.to_string()))).collect();
        let after_scheme = abs_url.find("://").map_or(0, |i| i + 3);
        let path_and_query = abs_url[after_scheme..].find('/').map_or("/", |i| &abs_url[after_scheme + i..]);
        let (path, query) = match path_and_query.split_once('?') {
            Some((path, query)) => (path, Some(query.to_string())),
            None => (path_and_query, None),
        };
        let mut request = RecordedRequest {
            method: method.to_uppercase(),
            url: abs_url.to_string(),
            path: path.to_string(),
            query,
            params: params.clone(),
            headers,
            api_key: None,
            stripe_account: None,
            stripe_context: None,
            stripe_version: None,
            idempotency_key: None,
            api_mode: api_mode.to_string(),
            has_file,
        };
        request.api_key = request.header("Authorization").and_then(|v| v.strip_prefix("Bearer ")).map(String::from);
        request.stripe_account = request.header("Stripe-Account").map(String::from);
        request.stripe_context = request.header("Stripe-Context").map(String::from);
        request.stripe_version = request.header("Stripe-Version").map(String::from);
        request.idempotency_key = request.header("Idempotency-Key").map(String::from);
        request
    }

    /// The value of a request header; the name is matched case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// Whether the request is `method` (any case, `*` for any) on a path
    /// matching `pattern` (see [`Fake::on`]).
    pub fn is(&self, method: &str, pattern: &str) -> bool {
        Matcher::new(method, pattern).matches(self)
    }

    fn summary(&self) -> String {
        let params = if self.params.is_truthy() { format!(" {}", php_json::encode(&self.params)) } else { String::new() };
        let query = self.query.as_ref().map(|q| format!("?{q}")).unwrap_or_default();
        format!("{} {}{query}{params}", self.method, self.path)
    }
}

/// Never prints the API key in full.
impl fmt::Debug for RecordedRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<(&str, String)> =
            self.headers.iter().map(|(k, v)| (k.as_str(), if k.eq_ignore_ascii_case("Authorization") { format!("Bearer {}", RequestOptions::redact_api_key(self.api_key.as_deref())) } else { v.clone() })).collect();
        f.debug_struct("RecordedRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("path", &self.path)
            .field("query", &self.query)
            .field("params", &self.params)
            .field("headers", &headers)
            .field("api_key", &self.api_key.as_deref().map(|k| RequestOptions::redact_api_key(Some(k))))
            .field("stripe_account", &self.stripe_account)
            .field("stripe_context", &self.stripe_context)
            .field("stripe_version", &self.stripe_version)
            .field("idempotency_key", &self.idempotency_key)
            .field("api_mode", &self.api_mode)
            .field("has_file", &self.has_file)
            .finish()
    }
}

/// What the fake answers with: an HTTP response, or a connection failure.
#[derive(Clone, Debug)]
pub struct FakeResponse {
    status: u16,
    body: String,
    headers: Vec<(String, String)>,
    connection_error: Option<String>,
}

impl FakeResponse {
    /// A response with the given status and JSON body.
    pub fn json(status: u16, body: impl Into<Value>) -> Self {
        FakeResponse { status, body: php_json::encode(&body.into()), headers: Vec::new(), connection_error: None }
    }

    /// A response with the given status and a raw body, for testing how
    /// your code copes with something that is not JSON.
    pub fn raw(status: u16, body: impl Into<String>) -> Self {
        FakeResponse { status, body: body.into(), headers: Vec::new(), connection_error: None }
    }

    /// An API error. `error` is the error object (`type`, `code`,
    /// `message`, `decline_code`, `param`, ...); a body that already has an
    /// `error` key is sent as it is.
    pub fn error(status: u16, error: impl Into<Value>) -> Self {
        let error = error.into();
        let body = if error.get("error").is_some() { error } else { Value::Map(crate::Map::from_iter([("error".to_string(), error)])) };
        Self::json(status, body)
    }

    /// A request that never gets an answer: the client reports a connection
    /// error (`Error::is_connection_error`).
    pub fn connection_error() -> Self {
        FakeResponse { status: 0, body: String::new(), headers: Vec::new(), connection_error: Some("connection refused (stripe::testing fake)".to_string()) }
    }

    /// Adds a response header, e.g. `Stripe-Should-Retry`.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

/// `200` with this JSON body.
impl From<serde_json::Value> for FakeResponse {
    fn from(body: serde_json::Value) -> Self {
        FakeResponse::json(200, body)
    }
}
/// `200` with this body.
impl From<Value> for FakeResponse {
    fn from(body: Value) -> Self {
        FakeResponse::json(200, body)
    }
}
/// A bare status: an empty object for a success, a generic API error
/// otherwise.
impl From<u16> for FakeResponse {
    fn from(status: u16) -> Self {
        if (200..300).contains(&status) {
            FakeResponse::raw(status, "{}")
        } else {
            FakeResponse::error(status, serde_json::json!({"type": "api_error", "message": format!("Fake response with status {status}")}))
        }
    }
}
/// A status and a JSON body.
impl<B: Into<Value>> From<(u16, B)> for FakeResponse {
    fn from((status, body): (u16, B)) -> Self {
        FakeResponse::json(status, body)
    }
}

struct Matcher {
    method: String,
    pattern: String,
}

impl Matcher {
    fn new(method: &str, pattern: &str) -> Self {
        Matcher { method: method.to_uppercase(), pattern: pattern.split('?').next().unwrap_or_default().to_string() }
    }

    fn matches(&self, request: &RecordedRequest) -> bool {
        if !matches!(self.method.as_str(), "*" | "ANY") && self.method != request.method {
            return false;
        }
        if self.pattern == "*" || self.pattern == "**" {
            return true;
        }
        // A pattern with a scheme is matched against the whole URL, so that
        // `https://files.stripe.com/**` can be told from the API host.
        let subject = if self.pattern.contains("://") { request.url.split('?').next().unwrap_or_default() } else { request.path.as_str() };
        let (mut pattern, mut subject) = (self.pattern.split('/'), subject.split('/'));
        loop {
            match (pattern.next(), subject.next()) {
                (Some("**"), _) => return true,
                (Some(p), Some(s)) if segment_matches(p, s) => {}
                (None, None) => return true,
                _ => return false,
            }
        }
    }
}

/// Glob match of one path segment: `*` stands for any run of characters
/// (at least one when the segment is just `*`).
fn segment_matches(pattern: &str, segment: &str) -> bool {
    if pattern == "*" {
        return !segment.is_empty();
    }
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = segment.strip_prefix(first) else { return false };
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return rest.is_empty();
    }
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    true
}

type Responder = Box<dyn Fn(&RecordedRequest) -> FakeResponse + Send + Sync>;

enum Outcome {
    Always(FakeResponse),
    Sequence(VecDeque<FakeResponse>),
    Using(Responder),
}

struct Rule {
    matcher: Matcher,
    outcome: Outcome,
}

#[derive(Default)]
struct State {
    rules: Vec<Rule>,
    requests: Vec<RecordedRequest>,
    strays: Vec<String>,
}

/// The HTTP client behind a [`Fake`]: answers from the registered rules and
/// records every request. Obtain it with [`Fake::http_client`] to wire a
/// client of your own to the fake.
#[derive(Default)]
pub struct FakeHttpClient {
    state: Mutex<State>,
}

impl FakeHttpClient {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn respond(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str) -> Result<RawResponse> {
        let request = RecordedRequest::new(method, abs_url, headers, params, has_file, api_mode);
        let response = {
            let mut state = self.state();
            state.requests.push(request.clone());
            let number = state.requests.len();
            let mut response = None;
            for rule in state.rules.iter_mut().filter(|rule| rule.matcher.matches(&request)) {
                response = match &mut rule.outcome {
                    Outcome::Always(response) => Some(response.clone()),
                    Outcome::Sequence(queue) => queue.pop_front(),
                    Outcome::Using(responder) => Some(responder(&request)),
                };
                if response.is_some() {
                    break;
                }
            }
            match response {
                Some(response) => (response, number),
                None => {
                    let message = stray_message(&request, &state.rules);
                    state.strays.push(message.clone());
                    drop(state);
                    panic!("{message}");
                }
            }
        };
        let (response, number) = response;
        if let Some(reason) = response.connection_error {
            let message = format!("Could not connect to Stripe ({abs_url}).  Please check your internet connection and try again.\n\n(Network error [errno 7]: {reason})");
            return Err(ApiError::new(ApiErrorKind::ApiConnection, message).with_source(NetworkError::new(crate::http_client::curl_errno::CURLE_COULDNT_CONNECT, reason)).into());
        }
        let mut rheaders = CaseInsensitiveArray::new();
        rheaders.set("Request-Id", format!("req_fake_{number}"));
        for (name, value) in response.headers {
            rheaders.set(&name, value);
        }
        Ok((response.body, response.status, rheaders))
    }
}

fn stray_message(request: &RecordedRequest, rules: &[Rule]) -> String {
    let mut message = format!("stray request to the Stripe fake: {}\n  no fake response matches it, and it was not sent to the network.\n", request.summary());
    if rules.is_empty() {
        message.push_str("  No responses are registered.\n");
    } else {
        message.push_str("  Registered responses:\n");
        for rule in rules {
            let note = match &rule.outcome {
                Outcome::Sequence(queue) if queue.is_empty() => " (sequence, exhausted)",
                Outcome::Sequence(_) => " (sequence)",
                _ => "",
            };
            message.push_str(&format!("    {} {}{note}\n", rule.matcher.method, rule.matcher.pattern));
        }
    }
    message.push_str(&format!("  Register one with `fake.respond(\"{}\", \"{}\", json!({{...}}))`.", request.method, request.path));
    message
}

#[async_trait]
impl ClientInterface for FakeHttpClient {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, _max_network_retries: Option<i64>) -> Result<RawResponse> {
        self.respond(method, abs_url, headers, params, has_file, api_mode)
    }
}

#[async_trait]
impl StreamingClientInterface for FakeHttpClient {
    async fn request_stream(
        &self,
        method: &str,
        abs_url: &str,
        headers: &[String],
        params: &Value,
        has_file: bool,
        read_body_chunk: ReadBodyChunk<'_>,
        api_mode: &str,
        _max_network_retries: Option<i64>,
    ) -> Result<RawResponse> {
        let (body, status, rheaders) = self.respond(method, abs_url, headers, params, has_file, api_mode)?;
        // Like the real client: a successful body is streamed to the caller,
        // an error body is returned for the error to be built from.
        if status < 300 {
            read_body_chunk(body.as_bytes());
            return Ok((String::new(), status, rheaders));
        }
        Ok((body, status, rheaders))
    }
}

/// A fake Stripe: registers responses, hands out clients wired to them, and
/// records what was sent. Create one with [`fake()`].
pub struct Fake {
    http: Arc<FakeHttpClient>,
}

impl Fake {
    /// A client whose requests are answered by this fake. It has its own
    /// HTTP client and telemetry state and reads nothing process-wide, so
    /// it behaves the same whatever other tests are doing.
    pub fn client(&self) -> StripeClient {
        self.client_with(serde_json::json!({"api_key": FAKE_API_KEY}))
    }

    /// Like [`Fake::client`], with your own configuration (API key,
    /// `stripe_account`, `stripe_version`, bases, ...).
    ///
    /// # Panics
    ///
    /// If the configuration is not valid (see [`StripeClient::new`]).
    #[track_caller]
    pub fn client_with(&self, config: impl Into<ClientConfig>) -> StripeClient {
        let config: ClientConfig = config.into();
        let config = config.isolated_from_process_defaults().http_client(self.http.clone()).streaming_http_client(self.http.clone());
        StripeClient::new(config).unwrap_or_else(|e| panic!("invalid client configuration for the Stripe fake: {e}"))
    }

    /// The fake as an HTTP client, for a [`ClientConfig`] you build yourself
    /// (`ClientConfig::new(...).http_client(fake.http_client())`).
    pub fn http_client(&self) -> Arc<FakeHttpClient> {
        self.http.clone()
    }

    /// Answers `method` requests on paths matching `pattern` with `200` and
    /// the given JSON body. Shorthand for `on(method, pattern).respond(body)`.
    pub fn respond(&self, method: &str, pattern: &str, body: impl Into<Value>) -> &Self {
        self.on(method, pattern).respond(body)
    }

    /// Starts a rule for `method` requests on paths matching `pattern`;
    /// finish it with one of the [`RuleBuilder`] methods.
    ///
    /// `method` is an HTTP method in any case, or `*` for any. `pattern` is
    /// a path such as `/v1/customers/*`: `*` stands for one segment (or part
    /// of one, as in `cus_*`), a trailing `**` for everything that follows,
    /// and a lone `*` for any path. A pattern that starts with a scheme
    /// (`https://files.stripe.com/**`) is matched against the whole URL.
    /// Query strings are never part of the match.
    pub fn on(&self, method: &str, pattern: &str) -> RuleBuilder<'_> {
        RuleBuilder { fake: self, matcher: Matcher::new(method, pattern) }
    }

    fn add(&self, matcher: Matcher, outcome: Outcome) -> &Self {
        self.http.state().rules.push(Rule { matcher, outcome });
        self
    }

    /// Every request received so far, in order.
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.http.state().requests.clone()
    }

    /// Forgets the recorded requests (the rules stay).
    pub fn clear_requests(&self) {
        self.http.state().requests.clear();
    }

    fn sent_summary(requests: &[RecordedRequest]) -> String {
        if requests.is_empty() {
            return "No requests were sent.".to_string();
        }
        let lines: Vec<String> = requests.iter().map(|r| format!("  {}", r.summary())).collect();
        format!("{} request(s) were sent:\n{}", requests.len(), lines.join("\n"))
    }

    /// Asserts that at least one recorded request satisfies `predicate`.
    #[track_caller]
    pub fn assert_sent(&self, predicate: impl Fn(&RecordedRequest) -> bool) -> &Self {
        let requests = self.requests();
        assert!(requests.iter().any(predicate), "expected a request matching the predicate to have been sent to Stripe, but none was. {}", Self::sent_summary(&requests));
        self
    }

    /// Asserts that no recorded request satisfies `predicate`.
    #[track_caller]
    pub fn assert_not_sent(&self, predicate: impl Fn(&RecordedRequest) -> bool) -> &Self {
        let requests = self.requests();
        if let Some(request) = requests.iter().find(|r| predicate(r)) {
            panic!("expected no request matching the predicate to have been sent to Stripe, but this one was: {}", request.summary());
        }
        self
    }

    /// Asserts that exactly `count` requests were sent.
    #[track_caller]
    pub fn assert_sent_count(&self, count: usize) -> &Self {
        let requests = self.requests();
        assert!(requests.len() == count, "expected {count} request(s) to have been sent to Stripe. {}", Self::sent_summary(&requests));
        self
    }

    /// Asserts that no request was sent at all.
    #[track_caller]
    pub fn assert_nothing_sent(&self) -> &Self {
        let requests = self.requests();
        assert!(requests.is_empty(), "expected no requests to have been sent to Stripe. {}", Self::sent_summary(&requests));
        self
    }
}

impl fmt::Debug for Fake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.http.state();
        f.debug_struct("Fake").field("rules", &state.rules.len()).field("requests", &state.requests).finish()
    }
}

/// A stray request made on another task panicked there, where nobody may
/// have been looking: fail the test here too.
impl Drop for Fake {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let strays = std::mem::take(&mut self.http.state().strays);
        if let Some(first) = strays.first() {
            panic!("{first}");
        }
    }
}

/// A rule in the making: says how the requests selected by [`Fake::on`] are
/// answered.
#[must_use = "a rule does nothing until it is given a response: call `.respond(..)`, `.error(..)`, `.sequence(..)`, ..."]
pub struct RuleBuilder<'a> {
    fake: &'a Fake,
    matcher: Matcher,
}

impl<'a> RuleBuilder<'a> {
    /// `200` with the given JSON body.
    pub fn respond(self, body: impl Into<Value>) -> &'a Fake {
        self.fake.add(self.matcher, Outcome::Always(FakeResponse::json(200, body)))
    }

    /// The given status with the given JSON body.
    pub fn respond_with(self, status: u16, body: impl Into<Value>) -> &'a Fake {
        self.fake.add(self.matcher, Outcome::Always(FakeResponse::json(status, body)))
    }

    /// An API error with the given status. `error` is the error object
    /// (`type`, `code`, `message`, `decline_code`, ...); see
    /// [`FakeResponse::error`].
    pub fn error(self, status: u16, error: impl Into<Value>) -> &'a Fake {
        self.fake.add(self.matcher, Outcome::Always(FakeResponse::error(status, error)))
    }

    /// Any [`FakeResponse`], for every matching request.
    pub fn reply(self, response: impl Into<FakeResponse>) -> &'a Fake {
        self.fake.add(self.matcher, Outcome::Always(response.into()))
    }

    /// One response per matching request, in order: pages of a list, or a
    /// failure followed by a success. Once the sequence has run out the rule
    /// no longer matches (a later rule may; otherwise the request is stray).
    pub fn sequence<R: Into<FakeResponse>>(self, responses: impl IntoIterator<Item = R>) -> &'a Fake {
        self.fake.add(self.matcher, Outcome::Sequence(responses.into_iter().map(Into::into).collect()))
    }

    /// A response computed from the request.
    pub fn respond_using(self, responder: impl Fn(&RecordedRequest) -> FakeResponse + Send + Sync + 'static) -> &'a Fake {
        self.fake.add(self.matcher, Outcome::Using(Box::new(responder)))
    }

    /// The request fails without an answer, as when Stripe cannot be
    /// reached.
    pub fn fail_connection(self) -> &'a Fake {
        self.fake.add(self.matcher, Outcome::Always(FakeResponse::connection_error()))
    }
}
