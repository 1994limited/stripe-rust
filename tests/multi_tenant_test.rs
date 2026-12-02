//! Tests for running several Stripe accounts in one process.
//!
//! stripe-php keeps its HTTP client, last-request telemetry and
//! `Stripe::$accountId` in static properties, which is safe when a process
//! serves one request at a time. These tests pin down that requests made
//! through a `StripeClient` do not share that state with other clients.
//! They have no PHP counterpart.

mod common;
use async_trait::async_trait;
use common::TestHelper;
use std::sync::{Arc, Mutex};
use stripe::base_stripe_client::ClientConfig;
use stripe::http_client::{ClientInterface, RawResponse};
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiRequestor, Result, Stripe, StripeClient, Value, json};

/// Records the headers of every request and answers with a canned customer.
struct Recorder {
    request_id: &'static str,
    seen: Mutex<Vec<Vec<String>>>,
}

impl Recorder {
    fn new(request_id: &'static str) -> Arc<Self> {
        Arc::new(Recorder { request_id, seen: Mutex::new(Vec::new()) })
    }
    fn requests(&self) -> Vec<Vec<String>> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl ClientInterface for Recorder {
    async fn request(&self, _method: &str, _abs_url: &str, headers: &[String], _params: &Value, _has_file: bool, _api_mode: &str, _max_network_retries: Option<i64>) -> Result<RawResponse> {
        self.seen.lock().unwrap().push(headers.to_vec());
        // Yield so concurrent requests interleave.
        tokio::task::yield_now().await;
        Ok((r#"{"id":"cus_123","object":"customer"}"#.to_string(), 200, CaseInsensitiveArray::from_pairs([("Request-Id", self.request_id)])))
    }
}

fn header<'a>(headers: &'a [String], name: &str) -> Option<&'a str> {
    let prefix = format!("{name}: ");
    headers.iter().find_map(|h| h.strip_prefix(prefix.as_str()))
}

fn client(key: &str, http: &Arc<Recorder>) -> StripeClient {
    StripeClient::new(ClientConfig::new(json!({"api_key": key})).http_client(http.clone()).enable_telemetry(true)).unwrap()
}

#[tokio::test]
async fn each_client_uses_its_own_http_client_and_key() {
    let t = TestHelper::set_up();
    let (http_a, http_b) = (Recorder::new("req_a"), Recorder::new("req_b"));
    let (a, b) = (client("sk_test_tenant_a", &http_a), client("sk_test_tenant_b", &http_b));

    a.customers().retrieve("cus_123", (), ()).await.unwrap();
    b.customers().retrieve("cus_123", (), ()).await.unwrap();

    assert_eq!(http_a.requests().len(), 1);
    assert_eq!(http_b.requests().len(), 1);
    assert_eq!(header(&http_a.requests()[0], "Authorization"), Some("Bearer sk_test_tenant_a"));
    assert_eq!(header(&http_b.requests()[0], "Authorization"), Some("Bearer sk_test_tenant_b"));
    // Neither request went through the process-wide HTTP client.
    assert_eq!(*t.client_mock.calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn telemetry_is_not_shared_between_clients() {
    let _t = TestHelper::set_up();
    ApiRequestor::reset_telemetry();
    let (http_a, http_b) = (Recorder::new("req_a"), Recorder::new("req_b"));
    let (a, b) = (client("sk_test_tenant_a", &http_a), client("sk_test_tenant_b", &http_b));

    a.customers().retrieve("cus_123", (), ()).await.unwrap();
    assert_eq!(a.request_telemetry().unwrap().request_id, "req_a");
    assert!(b.request_telemetry().is_none());
    // Nothing was written to the process-wide telemetry slot either.
    assert!(ApiRequestor::request_telemetry().is_none());

    // B's first request must not report A's last request.
    b.customers().retrieve("cus_123", (), ()).await.unwrap();
    assert_eq!(header(&http_b.requests()[0], "X-Stripe-Client-Telemetry"), None);

    // A's second request reports A's own first request.
    a.customers().retrieve("cus_123", (), ()).await.unwrap();
    let telemetry = header(&http_a.requests()[1], "X-Stripe-Client-Telemetry").expect("telemetry header").to_string();
    assert!(telemetry.contains("req_a"), "{telemetry}");
    assert!(!telemetry.contains("req_b"), "{telemetry}");
}

#[tokio::test]
async fn telemetry_can_be_turned_off_per_client() {
    let _t = TestHelper::set_up();
    Stripe::set_enable_telemetry(true);
    let http = Recorder::new("req_a");
    let c = StripeClient::new(ClientConfig::new(json!({"api_key": "sk_test_tenant_a"})).http_client(http.clone()).enable_telemetry(false)).unwrap();
    c.customers().retrieve("cus_123", (), ()).await.unwrap();
    c.customers().retrieve("cus_123", (), ()).await.unwrap();
    assert_eq!(header(&http.requests()[1], "X-Stripe-Client-Telemetry"), None);
}

#[tokio::test]
async fn global_account_id_does_not_leak_into_client_requests() {
    let _t = TestHelper::set_up();
    Stripe::set_account_id("acct_global");
    let http = Recorder::new("req_a");

    let plain = client("sk_test_tenant_a", &http);
    plain.customers().retrieve("cus_123", (), ()).await.unwrap();
    assert_eq!(header(&http.requests()[0], "Stripe-Account"), None);

    // The client's own setting still applies.
    let scoped = StripeClient::new(ClientConfig::new(json!({"api_key": "sk_test_tenant_a", "stripe_account": "acct_own"})).http_client(http.clone())).unwrap();
    scoped.customers().retrieve("cus_123", (), ()).await.unwrap();
    assert_eq!(header(&http.requests()[1], "Stripe-Account"), Some("acct_own"));
}

#[tokio::test]
async fn client_derived_with_stripe_context_keeps_the_http_client() {
    let t = TestHelper::set_up();
    let http = Recorder::new("req_a");
    let derived = client("sk_test_tenant_a", &http).with_stripe_context("ctx_123").unwrap();
    let derived = StripeClient::from(derived);
    derived.customers().retrieve("cus_123", (), ()).await.unwrap();
    assert_eq!(header(&http.requests()[0], "Stripe-Context"), Some("ctx_123"));
    assert_eq!(*t.client_mock.calls.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_tenants_never_cross_credentials() {
    let _t = TestHelper::set_up();
    let tenants: Vec<(String, Arc<Recorder>, StripeClient)> = (0..8)
        .map(|i| {
            let key = format!("sk_test_tenant_{i}");
            let http = Recorder::new("req_x");
            let c = client(&key, &http);
            (key, http, c)
        })
        .collect();

    let mut tasks = Vec::new();
    for (_, _, c) in &tenants {
        for _ in 0..25 {
            let c = c.clone();
            tasks.push(tokio::spawn(async move { c.customers().retrieve("cus_123", (), ()).await.map(|_| ()) }));
        }
    }
    for task in tasks {
        task.await.unwrap().unwrap();
    }

    for (key, http, _) in &tenants {
        let requests = http.requests();
        assert_eq!(requests.len(), 25);
        let expected = format!("Bearer {key}");
        for headers in &requests {
            assert_eq!(header(headers, "Authorization"), Some(expected.as_str()));
        }
    }
}
