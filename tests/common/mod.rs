//! Shared test support: the port of stripe-php's `tests/TestHelper.php`.
//!
//! stripe-php tests mutate global state (`Stripe::$apiKey`, the HTTP client)
//! and PHPUnit runs them one at a time. [`TestHelper::set_up`] takes a
//! process-wide lock so tests in one binary also run one at a time, and
//! restores the global configuration when dropped.
#![allow(dead_code)]

use std::sync::{Arc, Mutex, MutexGuard};
use stripe::http_client::ReqwestClient;
use stripe::testing::Expectation;
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiRequestor, Stripe, Value};

// The mock HTTP client lives in the library (`stripe::testing`, behind the
// `testing` feature); this module is the stripe-php `TestHelper` on top of
// it: process-wide configuration for stripe-mock, saved and restored.
#[allow(unused_imports)]
pub use stripe::testing::{HeaderMatcher, MockClient, RecordingLogger};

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
            client_mock: MockClient::new(),
            streaming_client_mock: MockClient::new(),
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
        self.client_mock.expect(Expectation::forward(method, Self::abs_url(path, base)).params(params).headers(headers).has_file(has_file));
    }

    /// Streaming variant of [`TestHelper::expects_request_with`].
    pub fn expects_request_stream(&self, method: &str, path: &str, params: Option<Value>, headers: Option<HeaderMatcher>, has_file: bool, base: Option<&str>) {
        ApiRequestor::set_streaming_http_client(self.streaming_client_mock.clone());
        self.streaming_client_mock.expect(Expectation::forward(method, Self::abs_url(path, base)).params(params).headers(headers).has_file(has_file));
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
        self.client_mock.expect(Expectation::stub(method, Self::abs_url(path, base), body, rcode, rheaders).params(params).headers(headers).has_file(has_file));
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
