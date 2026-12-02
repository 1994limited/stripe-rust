//! A strict mock HTTP client: a FIFO queue of expected requests.
//!
//! This is the mock behind stripe-php's `TestHelper` (`expectsRequest`,
//! `stubRequest`). Every request must match the expectation at the head of
//! the queue, in order. Prefer [`fake`](super::fake) for application tests:
//! it matches by pattern, records what was sent, and needs no ordering.

use crate::http_client::{ClientInterface, RawResponse, ReadBodyChunk, ReqwestClient, StreamingClientInterface};
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::util::logger_interface::LoggerInterface;
use crate::{ApiRequestor, Result, Value};
use async_trait::async_trait;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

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

/// One expected request and what happens when it arrives.
pub struct Expectation {
    method: String,
    abs_url: String,
    params: Option<Value>,
    headers: Option<HeaderMatcher>,
    has_file: bool,
    outcome: Outcome,
}

impl Expectation {
    /// Expects `method` on the absolute URL `abs_url` and lets the request
    /// through to the real HTTP client. After a forwarded request the mock
    /// puts the real client back as the process-wide HTTP client, as
    /// stripe-php's `expectsRequest` does.
    pub fn forward(method: &str, abs_url: impl Into<String>) -> Self {
        Expectation { method: method.to_lowercase(), abs_url: abs_url.into(), params: None, headers: None, has_file: false, outcome: Outcome::Forward }
    }

    /// Expects `method` on `abs_url` and answers with the given response
    /// without sending anything.
    pub fn stub(method: &str, abs_url: impl Into<String>, body: impl Into<String>, status: u16, headers: CaseInsensitiveArray) -> Self {
        Expectation { method: method.to_lowercase(), abs_url: abs_url.into(), params: None, headers: None, has_file: false, outcome: Outcome::Stub(body.into(), status, headers) }
    }

    /// Also checks the request parameters (`None`: not checked).
    pub fn params(mut self, params: Option<Value>) -> Self {
        self.params = params;
        self
    }

    /// Also checks the request headers (`None`: not checked).
    pub fn headers(mut self, headers: Option<HeaderMatcher>) -> Self {
        self.headers = headers;
        self
    }

    /// Whether the request parameters are expected to contain a file.
    pub fn has_file(mut self, has_file: bool) -> Self {
        self.has_file = has_file;
        self
    }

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

/// A mock HTTP client with a FIFO queue of expected requests. A request
/// that does not match the head of the queue, or arrives when the queue is
/// empty, panics.
#[derive(Default)]
pub struct MockClient {
    expectations: Mutex<VecDeque<Expectation>>,
    /// Number of requests this mock has received.
    pub calls: Mutex<usize>,
}

impl MockClient {
    pub fn new() -> Arc<Self> {
        Arc::new(MockClient::default())
    }

    /// Queues an expectation.
    pub fn expect(&self, expectation: Expectation) {
        self.expectations.lock().unwrap_or_else(|e| e.into_inner()).push_back(expectation);
    }

    /// Number of expected requests that have not been made yet.
    pub fn pending(&self) -> usize {
        self.expectations.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Number of requests this mock has received.
    pub fn calls(&self) -> usize {
        *self.calls.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn next(&self, what: &str, method: &str, abs_url: &str) -> Expectation {
        *self.calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        let next = self.expectations.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
        next.unwrap_or_else(|| panic!("unexpected {what}: {method} {abs_url} (no expectation left)"))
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
        self.messages.lock().unwrap_or_else(|e| e.into_inner()).push(message.to_string());
    }
}
impl RecordingLogger {
    pub fn messages(&self) -> Vec<String> {
        self.messages.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
