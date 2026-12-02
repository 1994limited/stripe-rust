//! Port of `tests/Stripe/StripeTelemetryTest.php`.

mod common;
use async_trait::async_trait;
use common::TestHelper;
use indexmap::IndexMap;
use std::sync::{Arc, Mutex};
use stripe::http_client::{ClientInterface, RawResponse};
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiRequestor, Stripe, StripeClass, StripeClient, Value, json};

const FAKE_VALID_RESPONSE: &str = r#"{
      "data": [],
      "has_more": false,
      "object": "list",
      "url": "/v1/accounts"
    }"#;

/// What the stub answers to `customers.create`: service methods check the
/// class of what they return, so the list of [`FAKE_VALID_RESPONSE`] would be
/// an error there (see `tests/porting_notes/StripeTelemetryTest.md`).
const FAKE_VALID_CUSTOMER_RESPONSE: &str = r#"{
      "id": "cus_123",
      "object": "customer"
    }"#;

/// The PHPUnit stub of `ClientInterface`: answers every request with
/// [`FAKE_VALID_RESPONSE`] (or the given body) and the given `request-id`,
/// and captures the request headers, formatted back into an associative
/// array.
struct HeaderCapturingClient {
    request_id: &'static str,
    body: &'static str,
    request_headers: Mutex<Option<IndexMap<String, String>>>,
}

impl HeaderCapturingClient {
    fn new(request_id: &'static str) -> Arc<Self> {
        Self::answering(request_id, FAKE_VALID_RESPONSE)
    }

    fn answering(request_id: &'static str, body: &'static str) -> Arc<Self> {
        Arc::new(HeaderCapturingClient { request_id, body, request_headers: Mutex::new(None) })
    }

    /// `$requestheaders`. Like the PHP variable, it accumulates over requests.
    fn request_headers(&self) -> IndexMap<String, String> {
        self.request_headers.lock().unwrap().clone().expect("no request was made")
    }
}

#[async_trait]
impl ClientInterface for HeaderCapturingClient {
    async fn request(&self, _method: &str, _abs_url: &str, headers: &[String], _params: &Value, _has_file: bool, _api_mode: &str, _max_network_retries: Option<i64>) -> stripe::Result<RawResponse> {
        let mut request_headers = self.request_headers.lock().unwrap();
        let request_headers = request_headers.get_or_insert_with(IndexMap::new);
        for header in headers {
            let (name, value) = header.split_once(": ").unwrap();
            request_headers.insert(name.to_string(), value.to_string());
        }
        Ok((self.body.to_string(), 200, CaseInsensitiveArray::from_pairs([("request-id", self.request_id)])))
    }
}

/// `TestHelper` plus the `@before` hook `setUpTelemetry`.
fn set_up() -> TestHelper {
    let t = TestHelper::set_up();
    // clear static telemetry data
    ApiRequestor::reset_telemetry();
    t
}

#[tokio::test]
async fn test_no_telemetry_sent_if_not_enabled() {
    let _t = set_up();
    Stripe::set_enable_telemetry(false);

    let stub = HeaderCapturingClient::new("123");
    ApiRequestor::set_http_client(stub.clone());

    // make one request to capture its result
    stripe::Charge::all((), ()).await.unwrap();
    assert!(!stub.request_headers().contains_key("X-Stripe-Client-Telemetry"));

    // make another request and verify telemetry isn't sent
    stripe::Charge::all((), ()).await.unwrap();
    assert!(!stub.request_headers().contains_key("X-Stripe-Client-Telemetry"));

    ApiRequestor::reset_http_clients();
}

#[tokio::test]
async fn test_telemetry_set_if_enabled_global_interface() {
    let _t = set_up();
    Stripe::set_enable_telemetry(true);

    let stub = HeaderCapturingClient::new("req_123");
    ApiRequestor::set_http_client(stub.clone());

    let mut cus = stripe::Customer::new_instance("cus_xyz", ()).unwrap();
    cus.set("description", "test").unwrap();
    // make one request to capture its result
    cus.save(()).await.unwrap();
    assert!(!stub.request_headers().contains_key("X-Stripe-Client-Telemetry"));

    // make another request to send the previous
    stripe::Charge::all((), ()).await.unwrap();
    let request_headers = stub.request_headers();
    assert!(request_headers.contains_key("X-Stripe-Client-Telemetry"));

    let data: serde_json::Value = serde_json::from_str(&request_headers["X-Stripe-Client-Telemetry"]).unwrap();
    assert_eq!("req_123", data["last_request_metrics"]["request_id"]);
    assert_eq!(json!(["save"]), data["last_request_metrics"]["usage"]);
    assert!(!data["last_request_metrics"]["request_duration_ms"].is_null());

    ApiRequestor::reset_http_clients();
}

#[tokio::test]
async fn test_telemetry_set_if_enabled_stripe_client() {
    let _t = set_up();
    Stripe::set_enable_telemetry(true);

    let stub = HeaderCapturingClient::answering("req_123", FAKE_VALID_CUSTOMER_RESPONSE);
    ApiRequestor::set_http_client(stub.clone());

    let client = StripeClient::new("sk_test_123").unwrap();
    client.v1().customers().create(json!({"description": "test"})).await.unwrap();
    assert!(!stub.request_headers().contains_key("X-Stripe-Client-Telemetry"));
    client.v1().customers().create(json!({"description": "test2"})).await.unwrap();
    let request_headers = stub.request_headers();
    assert!(request_headers.contains_key("X-Stripe-Client-Telemetry"));
    let data: serde_json::Value = serde_json::from_str(&request_headers["X-Stripe-Client-Telemetry"]).unwrap();
    assert_eq!("req_123", data["last_request_metrics"]["request_id"]);
    assert_eq!(json!(["stripe_client"]), data["last_request_metrics"]["usage"]);
    assert!(!data["last_request_metrics"]["request_duration_ms"].is_null());

    ApiRequestor::reset_http_clients();
}

// TODO(DEVSDK_3434): remove when the root accessors are dropped.
#[tokio::test]
async fn test_telemetry_set_if_enabled_stripe_client_via_root_accessors_via_root_accessors() {
    let _t = set_up();
    Stripe::set_enable_telemetry(true);

    let stub = HeaderCapturingClient::answering("req_123", FAKE_VALID_CUSTOMER_RESPONSE);
    ApiRequestor::set_http_client(stub.clone());

    let client = StripeClient::new("sk_test_123").unwrap();
    client.customers().create(json!({"description": "test"})).await.unwrap();
    assert!(!stub.request_headers().contains_key("X-Stripe-Client-Telemetry"));
    client.customers().create(json!({"description": "test2"})).await.unwrap();
    let request_headers = stub.request_headers();
    assert!(request_headers.contains_key("X-Stripe-Client-Telemetry"));
    let data: serde_json::Value = serde_json::from_str(&request_headers["X-Stripe-Client-Telemetry"]).unwrap();
    assert_eq!("req_123", data["last_request_metrics"]["request_id"]);
    assert_eq!(json!(["stripe_client"]), data["last_request_metrics"]["usage"]);
    assert!(!data["last_request_metrics"]["request_duration_ms"].is_null());

    ApiRequestor::reset_http_clients();
}
