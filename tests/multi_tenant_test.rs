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
use stripe::{ApiRequestor, Collection, Customer, Result, Stripe, StripeClass, StripeClient, StripeObject, Value, json};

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

    a.customers().retrieve("cus_123").await.unwrap();
    b.customers().retrieve("cus_123").await.unwrap();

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

    a.customers().retrieve("cus_123").await.unwrap();
    assert_eq!(a.request_telemetry().unwrap().request_id, "req_a");
    assert!(b.request_telemetry().is_none());
    // Nothing was written to the process-wide telemetry slot either.
    assert!(ApiRequestor::request_telemetry().is_none());

    // B's first request must not report A's last request.
    b.customers().retrieve("cus_123").await.unwrap();
    assert_eq!(header(&http_b.requests()[0], "X-Stripe-Client-Telemetry"), None);

    // A's second request reports A's own first request.
    a.customers().retrieve("cus_123").await.unwrap();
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
    c.customers().retrieve("cus_123").await.unwrap();
    c.customers().retrieve("cus_123").await.unwrap();
    assert_eq!(header(&http.requests()[1], "X-Stripe-Client-Telemetry"), None);
}

#[tokio::test]
async fn global_account_id_does_not_leak_into_client_requests() {
    let _t = TestHelper::set_up();
    Stripe::set_account_id("acct_global");
    let http = Recorder::new("req_a");

    let plain = client("sk_test_tenant_a", &http);
    plain.customers().retrieve("cus_123").await.unwrap();
    assert_eq!(header(&http.requests()[0], "Stripe-Account"), None);

    // The client's own setting still applies.
    let scoped = StripeClient::new(ClientConfig::new(json!({"api_key": "sk_test_tenant_a", "stripe_account": "acct_own"})).http_client(http.clone())).unwrap();
    scoped.customers().retrieve("cus_123").await.unwrap();
    assert_eq!(header(&http.requests()[1], "Stripe-Account"), Some("acct_own"));
}

#[tokio::test]
async fn client_derived_with_stripe_context_keeps_the_http_client() {
    let t = TestHelper::set_up();
    let http = Recorder::new("req_a");
    let derived = client("sk_test_tenant_a", &http).with_stripe_context("ctx_123").unwrap();
    let derived = StripeClient::from(derived);
    derived.customers().retrieve("cus_123").await.unwrap();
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
            tasks.push(tokio::spawn(async move { c.customers().retrieve("cus_123").await.map(|_| ()) }));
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

// -- Objects belong to the client that fetched them --------------------------

/// One recorded request of a [`Tenant`].
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    url: String,
    headers: Vec<String>,
    max_network_retries: Option<i64>,
}

/// A tenant's HTTP client: records every request and answers like a tiny
/// Stripe (a customer, or a two-page customer list).
#[derive(Default)]
struct Tenant {
    seen: Mutex<Vec<Seen>>,
}

impl Tenant {
    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl ClientInterface for Tenant {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, _has_file: bool, _api_mode: &str, max_network_retries: Option<i64>) -> Result<RawResponse> {
        self.seen.lock().unwrap().push(Seen { method: method.to_string(), url: abs_url.to_string(), headers: headers.to_vec(), max_network_retries });
        tokio::task::yield_now().await;
        let path = abs_url.split_once("/v1/").map(|(_, p)| p).unwrap_or_default();
        let body = if path == "customers" {
            match params["starting_after"].as_str() {
                None => json!({"object": "list", "url": "/v1/customers", "has_more": true, "data": [{"id": "cus_1", "object": "customer"}, {"id": "cus_2", "object": "customer"}]}),
                Some(_) => json!({"object": "list", "url": "/v1/customers", "has_more": false, "data": [{"id": "cus_3", "object": "customer"}]}),
            }
        } else if path.ends_with("/sources") {
            json!({"object": "list", "url": "/v1/customers/cus_1/sources", "has_more": false, "data": []})
        } else if method == "delete" {
            json!({"id": "cus_1", "object": "customer", "deleted": true})
        } else {
            json!({"id": "cus_1", "object": "customer", "name": "Jenny", "metadata": {}, "sources": {"object": "list", "url": "/v1/customers/cus_1/sources", "has_more": false, "data": []}})
        };
        Ok((body.to_string(), 200, CaseInsensitiveArray::from_pairs([("Request-Id", "req_tenant")])))
    }
}

fn tenant(key: &str, base: &str) -> (Arc<Tenant>, StripeClient) {
    let http = Arc::new(Tenant::default());
    let config = json!({"api_key": key, "api_base": base, "max_network_retries": 3, "app_info": {"name": format!("app-{key}")}});
    let client = StripeClient::new(ClientConfig::new(config).http_client(http.clone()).enable_telemetry(true)).unwrap();
    (http, client)
}

async fn fetch_customer(client: &StripeClient) -> Customer {
    client.request("get", "/v1/customers/cus_1", Value::Null, ()).await.unwrap().cast()
}

async fn fetch_customers(client: &StripeClient) -> Collection<Customer> {
    client.request_collection("get", "/v1/customers", json!({"limit": 2}).into(), ()).await.unwrap().cast()
}

/// Every request the tenant's HTTP client saw carries the tenant's key, went
/// to the tenant's base and asked for the tenant's retry count.
fn assert_all_belong_to(http: &Tenant, key: &str, base: &str, expected: &[(&str, &str)]) {
    let seen = http.seen();
    let actual: Vec<(String, String)> = seen.iter().map(|s| (s.method.clone(), s.url.clone())).collect();
    let expected: Vec<(String, String)> = expected.iter().map(|(m, path)| (m.to_string(), format!("{base}{path}"))).collect();
    assert_eq!(actual, expected);
    for s in &seen {
        assert_eq!(header(&s.headers, "Authorization"), Some(format!("Bearer {key}").as_str()), "{s:?}");
        assert_eq!(header(&s.headers, "Stripe-Account"), None, "{s:?}");
        assert!(header(&s.headers, "User-Agent").unwrap().contains(&format!("app-{key}")), "{s:?}");
        assert_eq!(s.max_network_retries, Some(3), "{s:?}");
    }
}

/// Points every process-wide setting somewhere a tenant must never go: a
/// different key, account and base, and an HTTP client that fails the test
/// on any request.
fn poison_globals(t: &TestHelper) {
    Stripe::set_api_key("sk_test_global");
    Stripe::set_account_id("acct_global");
    Stripe::set_api_base("https://global.invalid");
    Stripe::set_api_upload_base("https://global-files.invalid");
    ApiRequestor::set_http_client(t.client_mock.clone());
    ApiRequestor::set_streaming_http_client(t.streaming_client_mock.clone());
    ApiRequestor::reset_telemetry();
}

#[tokio::test]
async fn objects_use_the_client_that_fetched_them() {
    let t = TestHelper::set_up();
    poison_globals(&t);
    let (http, client) = tenant("sk_test_tenant_a", "https://a.invalid");

    let mut customer = fetch_customer(&client).await;
    assert!(customer.opts().is_client_bound());

    // refresh, save, a nested list's `all`, delete: all through the client.
    customer.refresh().await.unwrap();
    customer.set("name", "Jane").unwrap();
    customer.save(()).await.unwrap();
    let mut sources: Collection = customer.object("sources").unwrap().clone().cast();
    assert!(sources.opts().is_client_bound());
    sources.all((), ()).await.unwrap();
    customer.delete((), ()).await.unwrap();
    assert!(customer.is_deleted());
    assert!(customer.opts().is_client_bound());

    assert_all_belong_to(
        &http,
        "sk_test_tenant_a",
        "https://a.invalid",
        &[("get", "/v1/customers/cus_1"), ("get", "/v1/customers/cus_1"), ("post", "/v1/customers/cus_1"), ("get", "/v1/customers/cus_1/sources"), ("delete", "/v1/customers/cus_1")],
    );
    // Follow-up requests report the client's own telemetry...
    assert!(header(&http.seen()[1].headers, "X-Stripe-Client-Telemetry").unwrap().contains("req_tenant"));
    // ...and nothing touched the process-wide HTTP client or telemetry slot.
    assert_eq!(*t.client_mock.calls.lock().unwrap(), 0);
    assert!(ApiRequestor::request_telemetry().is_none());
}

#[tokio::test]
async fn pages_use_the_client_that_fetched_the_list() {
    let t = TestHelper::set_up();
    poison_globals(&t);
    let (http, client) = tenant("sk_test_tenant_a", "https://a.invalid");

    let mut first = fetch_customers(&client).await;
    let second = first.next_page((), ()).await.unwrap();
    assert!(second.opts().is_client_bound());
    assert_eq!(second.first().unwrap().id(), Some("cus_3"));
    // Items of a derived page belong to the client too.
    let mut item = second.first().unwrap().clone();
    item.refresh().await.unwrap();

    let all = fetch_customers(&client).await.into_auto_paging_iterator().to_array().await.unwrap();
    assert_eq!(all.iter().map(|c| c.id().unwrap().to_string()).collect::<Vec<_>>(), ["cus_1", "cus_2", "cus_3"]);
    assert!(all.iter().all(|c| c.opts().is_client_bound()));

    assert_all_belong_to(
        &http,
        "sk_test_tenant_a",
        "https://a.invalid",
        &[("get", "/v1/customers"), ("get", "/v1/customers"), ("get", "/v1/customers/cus_3"), ("get", "/v1/customers"), ("get", "/v1/customers")],
    );
    assert_eq!(*t.client_mock.calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn serialization_drops_the_client_and_reattach_does_not_restore_it() {
    let t = TestHelper::set_up();
    let (http, client) = tenant("sk_test_tenant_a", "https://a.invalid");
    let customer = fetch_customer(&client).await;

    // The client is not part of equality or Debug output.
    let plain = Customer::construct_from(customer.to_array(), customer.opts().to_serialized_form());
    assert_eq!(customer.opts(), &{
        let mut o = plain.opts().clone();
        o.api_key = customer.opts().api_key.clone();
        o
    });
    let debug = format!("{customer:?} {:?}", customer.opts());
    assert!(!debug.contains("sk_test_tenant_a") && !debug.contains("ClientScope"), "{debug}");

    let mut restored: Customer = customer.to_serialized_form().cast();
    assert!(!restored.opts().is_client_bound());
    assert!(!restored.object("metadata").unwrap().opts().is_client_bound());
    assert!(restored.refresh().await.unwrap_err().is_authentication_error());

    // A reattached key makes it an ordinary static-API object again: the
    // process-wide HTTP client, with the reattached key.
    restored.reattach_api_key("sk_test_reattached").unwrap();
    t.stub_request("get", "/v1/customers/cus_1", None, Some(vec!["Authorization: Bearer sk_test_reattached"].into()), false, json!({"id": "cus_1", "object": "customer"}), 200, None);
    restored.refresh().await.unwrap();
    assert_eq!(http.seen().len(), 1);
}

#[tokio::test]
async fn objects_built_without_a_client_use_the_static_api() {
    let t = TestHelper::set_up();
    let mut customer = Customer::construct_from(json!({"id": "cus_1", "object": "customer"}), ());
    assert!(!customer.opts().is_client_bound());
    t.stub_request("get", "/v1/customers/cus_1", None, Some(vec!["Authorization: Bearer sk_test_123"].into()), false, json!({"id": "cus_1", "object": "customer"}), 200, None);
    customer.refresh().await.unwrap();
    assert!(!customer.opts().is_client_bound());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_tenants_keep_their_objects_apart() {
    let t = TestHelper::set_up();
    poison_globals(&t);
    let tenants: Vec<(String, String, Arc<Tenant>, StripeClient)> = (0..2)
        .map(|i| {
            let (key, base) = (format!("sk_test_tenant_{i}"), format!("https://tenant-{i}.invalid"));
            let (http, client) = tenant(&key, &base);
            (key, base, http, client)
        })
        .collect();

    let mut tasks = Vec::new();
    for (_, _, _, client) in &tenants {
        for _ in 0..20 {
            let client = client.clone();
            tasks.push(tokio::spawn(async move {
                let mut customer = fetch_customer(&client).await;
                customer.set("name", "Jane")?;
                customer.save(()).await?;
                customer.refresh().await?;
                let pages = fetch_customers(&client).await.into_auto_paging_iterator().to_array().await?;
                assert_eq!(pages.len(), 3);
                Ok::<_, stripe::Error>(())
            }));
        }
    }
    for task in tasks {
        task.await.unwrap().unwrap();
    }

    for (key, base, http, _) in &tenants {
        let seen = http.seen();
        // fetch, save, refresh, first page, second page
        assert_eq!(seen.len(), 20 * 5);
        for s in &seen {
            assert!(s.url.starts_with(base.as_str()), "{s:?}");
            assert_eq!(header(&s.headers, "Authorization"), Some(format!("Bearer {key}").as_str()), "{s:?}");
            assert_eq!(header(&s.headers, "Stripe-Account"), None, "{s:?}");
        }
    }
    assert_eq!(*t.client_mock.calls.lock().unwrap(), 0);
    assert!(ApiRequestor::request_telemetry().is_none());
}

/// `StripeObject` and typed wrappers stay `Send + Sync` with the client
/// attached, so they can cross tasks.
#[test]
fn client_bound_objects_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<StripeObject>();
    assert_send_sync::<Customer>();
    assert_send_sync::<Collection<Customer>>();
    assert_send_sync::<stripe::RequestOptions>();
}
