//! Shared test support: the port of stripe-php's `tests/TestHelper.php`.
//!
//! stripe-php tests mutate global state (`Stripe::$apiKey`, the HTTP client)
//! and PHPUnit runs them one at a time. [`TestHelper::set_up`] takes a
//! process-wide lock so tests in one binary also run one at a time, and
//! restores the global configuration when dropped.
#![allow(dead_code)]

use async_trait::async_trait;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use stripe::http_client::{ClientInterface, RawResponse, ReadBodyChunk, ReqwestClient, StreamingClientInterface};
use stripe::util::CaseInsensitiveArray;
use stripe::util::logger_interface::LoggerInterface;
use stripe::{ApiRequestor, Result, Stripe, Value};

pub fn mock_host() -> String {
    std::env::var("STRIPE_MOCK_HOST").unwrap_or_else(|_| "localhost".to_string())
}
pub fn mock_port() -> String {
    std::env::var("STRIPE_MOCK_PORT").unwrap_or_else(|_| "12111".to_string())
}
/// `MOCK_URL`: where stripe-mock listens.
pub fn mock_url() -> String {
    format!("http://{}:{}", mock_host(), mock_port())
}

static TEST_LOCK: Mutex<()> = Mutex::new(());

/// How expected request headers are checked.
pub enum HeaderMatcher {
    /// Every listed `Name: value` header must be present (not exhaustive).
    Contains(Vec<String>),
    /// Custom logic over the full list of raw headers.
    Callback(Box<dyn Fn(&[String]) -> bool + Send + Sync>),
}

impl From<Vec<&str>> for HeaderMatcher {
    fn from(v: Vec<&str>) -> Self {
        HeaderMatcher::Contains(v.into_iter().map(String::from).collect())
    }
}
impl From<Vec<String>> for HeaderMatcher {
    fn from(v: Vec<String>) -> Self {
        HeaderMatcher::Contains(v)
    }
}
impl<const N: usize> From<[&str; N]> for HeaderMatcher {
    fn from(v: [&str; N]) -> Self {
        HeaderMatcher::Contains(v.into_iter().map(String::from).collect())
    }
}

impl HeaderMatcher {
    pub fn callback(f: impl Fn(&[String]) -> bool + Send + Sync + 'static) -> Self {
        HeaderMatcher::Callback(Box::new(f))
    }
    fn matches(&self, actual: &[String]) -> bool {
        match self {
            HeaderMatcher::Contains(expected) => expected.iter().all(|h| actual.contains(h)),
            HeaderMatcher::Callback(f) => f(actual),
        }
    }
}

enum Outcome {
    /// Forward to the real client (stripe-mock), then stop mocking.
    Forward,
    /// Return a canned response without sending anything.
    Stub(String, u16, CaseInsensitiveArray),
}

struct Expectation {
    method: String,
    abs_url: String,
    params: Option<Value>,
    headers: Option<HeaderMatcher>,
    has_file: bool,
    outcome: Outcome,
}

impl Expectation {
    fn check(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool) {
        assert_eq!(self.method, method, "unexpected HTTP method");
        assert_eq!(self.abs_url, abs_url, "unexpected request URL");
        if let Some(h) = &self.headers {
            assert!(h.matches(headers), "request headers did not match expectation; actual headers: {headers:#?}");
        }
        if let Some(p) = &self.params {
            assert_eq!(p, params, "unexpected request params");
        }
        assert_eq!(self.has_file, has_file, "unexpected hasFile flag");
    }
}

/// A mock HTTP client with a FIFO queue of expected requests.
#[derive(Default)]
pub struct MockClient {
    expectations: Mutex<VecDeque<Expectation>>,
    /// Number of requests this mock has received.
    pub calls: Mutex<usize>,
}

impl MockClient {
    fn next(&self, what: &str, method: &str, abs_url: &str) -> Expectation {
        *self.calls.lock().unwrap() += 1;
        self.expectations.lock().unwrap().pop_front().unwrap_or_else(|| panic!("unexpected {what}: {method} {abs_url} (no expectation left)"))
    }
    fn pending(&self) -> usize {
        self.expectations.lock().unwrap().len()
    }
}

#[async_trait]
impl ClientInterface for MockClient {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, max_network_retries: Option<i64>) -> Result<RawResponse> {
        let exp = self.next("request", method, abs_url);
        exp.check(method, abs_url, headers, params, has_file);
        match exp.outcome {
            Outcome::Stub(body, code, rheaders) => Ok((body, code, rheaders)),
            Outcome::Forward => {
                let real = ReqwestClient::instance();
                ApiRequestor::set_http_client(real.clone());
                real.request(method, abs_url, headers, params, has_file, api_mode, max_network_retries).await
            }
        }
    }
}

#[async_trait]
impl StreamingClientInterface for MockClient {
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
        let exp = self.next("streaming request", method, abs_url);
        exp.check(method, abs_url, headers, params, has_file);
        match exp.outcome {
            Outcome::Stub(body, code, rheaders) => Ok((body, code, rheaders)),
            Outcome::Forward => {
                let real = ReqwestClient::instance();
                ApiRequestor::set_streaming_http_client(real.clone());
                real.request_stream(method, abs_url, headers, params, has_file, read_body_chunk, api_mode, max_network_retries).await
            }
        }
    }
}

/// A logger that records messages, for asserting on logged errors.
#[derive(Default)]
pub struct RecordingLogger {
    pub messages: Mutex<Vec<String>>,
}
impl LoggerInterface for RecordingLogger {
    fn error(&self, message: &str) {
        self.messages.lock().unwrap().push(message.to_string());
    }
}
impl RecordingLogger {
    pub fn messages(&self) -> Vec<String> {
        self.messages.lock().unwrap().clone()
    }
}

/// Port of the `TestHelper` trait: `set_up` is `setUpConfig`, `Drop` is
/// `tearDownConfig`.
pub struct TestHelper {
    orig_api_base: String,
    orig_api_upload_base: String,
    orig_api_key: Option<String>,
    orig_client_id: Option<String>,
    orig_api_version: Option<String>,
    orig_account_id: Option<String>,
    /// HTTP client mocker.
    pub client_mock: Arc<MockClient>,
    /// Streaming HTTP client mocker.
    pub streaming_client_mock: Arc<MockClient>,
    warnings: Arc<Mutex<Vec<String>>>,
    _guard: MutexGuard<'static, ()>,
}

impl TestHelper {
    pub fn set_up() -> Self {
        let guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // Save original values so that we can restore them after running tests
        let helper = TestHelper {
            orig_api_base: Stripe::api_base(),
            orig_api_upload_base: Stripe::api_upload_base(),
            orig_api_key: Stripe::get_api_key(),
            orig_client_id: Stripe::get_client_id(),
            orig_api_version: Stripe::get_api_version(),
            orig_account_id: Stripe::get_account_id(),
            client_mock: Arc::new(MockClient::default()),
            streaming_client_mock: Arc::new(MockClient::default()),
            warnings: Arc::new(Mutex::new(Vec::new())),
            _guard: guard,
        };

        // Set up host and credentials for stripe-mock
        Stripe::set_api_base(mock_url());
        Stripe::set_api_upload_base(mock_url());
        Stripe::set_api_key("sk_test_123");
        Stripe::set_client_id("ca_123");
        Stripe::set_account_id(());

        // By default, use the real HTTP client
        ApiRequestor::set_http_client(ReqwestClient::instance());
        ApiRequestor::set_streaming_http_client(ReqwestClient::instance());

        // Collect warnings (PHP: E_USER_WARNING) so tests can assert on them.
        let sink = helper.warnings.clone();
        Stripe::set_warning_handler(Some(Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_string()))));

        helper
    }

    /// Warnings triggered since `set_up` (the port of `expectWarning`).
    pub fn warnings(&self) -> Vec<String> {
        self.warnings.lock().unwrap().clone()
    }

    fn abs_url(path: &str, base: Option<&str>) -> String {
        format!("{}{}", base.map(String::from).unwrap_or_else(Stripe::api_base), path)
    }

    /// Sets up a request expectation with the provided parameters. The
    /// request will actually go through and be emitted.
    pub fn expects_request(&self, method: &str, path: &str) {
        self.expects_request_with(method, path, None, None, false, None);
    }

    /// `expectsRequest` with all optional arguments:
    /// * `params` — if `None`, parameters will not be checked
    /// * `headers` — does not need to be exhaustive; if `None`, not checked
    /// * `has_file` — whether the request parameters contain a file
    /// * `base` — base URL (e.g. `https://api.stripe.com`)
    pub fn expects_request_with(&self, method: &str, path: &str, params: Option<Value>, headers: Option<HeaderMatcher>, has_file: bool, base: Option<&str>) {
        ApiRequestor::set_http_client(self.client_mock.clone());
        self.client_mock.expectations.lock().unwrap().push_back(Expectation {
            method: method.to_lowercase(),
            abs_url: Self::abs_url(path, base),
            params,
            headers,
            has_file,
            outcome: Outcome::Forward,
        });
    }

    /// Streaming variant of [`TestHelper::expects_request_with`].
    pub fn expects_request_stream(&self, method: &str, path: &str, params: Option<Value>, headers: Option<HeaderMatcher>, has_file: bool, base: Option<&str>) {
        ApiRequestor::set_streaming_http_client(self.streaming_client_mock.clone());
        self.streaming_client_mock.expectations.lock().unwrap().push_back(Expectation {
            method: method.to_lowercase(),
            abs_url: Self::abs_url(path, base),
            params,
            headers,
            has_file,
            outcome: Outcome::Forward,
        });
    }

    /// Sets up a request expectation with the provided parameters. The
    /// request will not actually be emitted, instead the provided response
    /// parameters will be returned.
    #[allow(clippy::too_many_arguments)]
    pub fn stub_request(&self, method: &str, path: &str, params: Option<Value>, headers: Option<HeaderMatcher>, has_file: bool, response: impl Into<Value>, rcode: u16, base: Option<&str>) {
        let body = stripe::util::php_json::encode(&response.into());
        self.stub_request_raw(method, path, params, headers, has_file, body, rcode, CaseInsensitiveArray::new(), base);
    }

    /// Like [`TestHelper::stub_request`] with a raw body and response headers.
    #[allow(clippy::too_many_arguments)]
    pub fn stub_request_raw(
        &self,
        method: &str,
        path: &str,
        params: Option<Value>,
        headers: Option<HeaderMatcher>,
        has_file: bool,
        body: impl Into<String>,
        rcode: u16,
        rheaders: CaseInsensitiveArray,
        base: Option<&str>,
    ) {
        ApiRequestor::set_http_client(self.client_mock.clone());
        self.client_mock.expectations.lock().unwrap().push_back(Expectation {
            method: method.to_lowercase(),
            abs_url: Self::abs_url(path, base),
            params,
            headers,
            has_file,
            outcome: Outcome::Stub(body.into(), rcode, rheaders),
        });
    }
}

impl Drop for TestHelper {
    fn drop(&mut self) {
        // Restore original values
        Stripe::set_api_base(self.orig_api_base.clone());
        Stripe::set_api_upload_base(self.orig_api_upload_base.clone());
        Stripe::set_enable_telemetry(false);
        Stripe::set_api_key(self.orig_api_key.clone());
        Stripe::set_client_id(self.orig_client_id.clone());
        Stripe::set_api_version(self.orig_api_version.clone());
        Stripe::set_account_id(self.orig_account_id.clone());
        Stripe::set_max_network_retries(0);
        Stripe::set_warning_handler(None);
        Stripe::set_logger(None);
        ApiRequestor::set_http_client(ReqwestClient::instance());
        ApiRequestor::set_streaming_http_client(ReqwestClient::instance());

        if !std::thread::panicking() {
            let pending = self.client_mock.pending() + self.streaming_client_mock.pending();
            assert_eq!(pending, 0, "{pending} expected request(s) were never made");
        }
    }
}
