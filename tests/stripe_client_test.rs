//! Port of `tests/Stripe/StripeClientTest.php`.
//!
//! The PHP tests stub `CurlClient::executeRequestWithRetries`;
//! [`CurlClientStub`] does the same with `ReqwestClient` (see
//! `tests/base_stripe_client_test.rs`): the real client builds the request
//! and the stub answers with canned responses, recording the request options
//! and absolute URL of every call.

mod common;
use async_trait::async_trait;
use common::{TestHelper, mock_url};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use stripe::events::V1BillingMeterNoMeterFoundEvent;
use stripe::http_client::{ClientInterface, RawResponse, ReqwestClient, ReqwestOptions};
use stripe::service::CouponService;
use stripe::service::issuing::{CardService, IssuingServiceFactory};
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiRequestor, Map, Stripe, StripeClient, Value, json, v2};

/// A `ReqwestClient` whose `execute_request_with_retries` returns the given
/// responses on consecutive calls (`willReturnOnConsecutiveCalls`).
struct CurlClientStub {
    client: ReqwestClient,
    responses: Mutex<VecDeque<&'static str>>,
    /// `($opts, $absUrl)` of every call.
    calls: Mutex<Vec<(ReqwestOptions, String)>>,
}

impl CurlClientStub {
    fn new(responses: &[&'static str]) -> Arc<Self> {
        Arc::new(CurlClientStub { client: ReqwestClient::new(), responses: Mutex::new(responses.iter().copied().collect()), calls: Mutex::new(Vec::new()) })
    }

    fn calls(&self) -> Vec<(ReqwestOptions, String)> {
        self.calls.lock().unwrap().clone()
    }

    /// `expects(self::exactly(n))->withConsecutive([..., $url], ...)`.
    fn assert_urls(&self, expected: &[String]) {
        let urls: Vec<String> = self.calls().into_iter().map(|(_, url)| url).collect();
        assert_eq!(expected, urls);
    }
}

#[async_trait]
impl ClientInterface for CurlClientStub {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, max_network_retries: Option<i64>) -> stripe::Result<RawResponse> {
        let method = method.to_lowercase();
        let (abs_url, body) = self.client.construct_url_and_body(&method, abs_url, params, has_file, api_mode)?;
        let opts = self.client.construct_request_options(&method, &abs_url, headers, body, ReqwestOptions::default(), api_mode, max_network_retries)?;
        self.calls.lock().unwrap().push((opts, abs_url));
        let body = self.responses.lock().unwrap().pop_front().expect("executeRequestWithRetries was called more often than expected");
        Ok((body.to_string(), 200, CaseInsensitiveArray::new()))
    }

    fn get_user_agent_info(&self) -> Option<Map> {
        Some(self.client.get_user_agent_info())
    }
}

/// `setUpFixture`.
fn fixture() -> StripeClient {
    StripeClient::new("sk_test_123").unwrap()
}

#[tokio::test]
async fn test_exposes_properties_for_services() {
    let _t = TestHelper::set_up();
    let client = fixture();
    let _: CouponService = client.v1().coupons();
    let _: IssuingServiceFactory = client.v1().issuing();
    let _: CardService = client.v1().issuing().cards();
    assert!(client.v1().get_service("coupons").unwrap().is::<CouponService>());
    assert!(client.v1().get_service("issuing").unwrap().is::<IssuingServiceFactory>());
    assert!(client.v1().issuing().get_service("cards").unwrap().is::<CardService>());
}

// TODO(DEVSDK_3434): remove when the root accessors are dropped.
#[tokio::test]
async fn test_exposes_properties_for_services_via_root_accessors() {
    let _t = TestHelper::set_up();
    let client = fixture();
    let _: CouponService = client.coupons();
    let _: IssuingServiceFactory = client.issuing();
    let _: CardService = client.issuing().cards();
    assert!(client.get_service("coupons").unwrap().is::<CouponService>());
    assert!(client.get_service("issuing").unwrap().is::<IssuingServiceFactory>());
    assert!(client.issuing().get_service("cards").unwrap().is::<CardService>());
}

#[tokio::test]
async fn test_list_method_returns_pageable_collection() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::new(&[
        r#"{"data": [{"id": "evnt_123", "object": "v2.core.event", "type": "v1.billing.meter.no_meter_found"}, {"id": "evnt_456", "object": "v2.core.event", "type": "v1.billing.meter.no_meter_found"}], "next_page_url": "/v2/core/events?limit=2&page=page_2"}"#,
        r#"{"data": [{"id": "evnt_789", "object": "v2.core.event", "type": "v1.billing.meter.no_meter_found"}], "next_page_url": null}"#,
    ]);

    ApiRequestor::set_http_client(curl_client_stub.clone());

    let client = StripeClient::new(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }))
    .unwrap();

    let events = client.v2().core().events().all(json!({"limit": 2}), ()).await.unwrap();
    assert!(events.is::<v2::Collection>());
    assert!(events.data()[0].as_object().unwrap().is::<V1BillingMeterNoMeterFoundEvent>());

    let mut seen = vec![];
    let mut pager = events.auto_paging_iterator();
    while let Some(event) = pager.next().await.unwrap() {
        seen.push(event["id"].to_string());
    }

    assert_eq!(seen, ["evnt_123", "evnt_456", "evnt_789"]);

    curl_client_stub.assert_urls(&[format!("{}/v2/core/events?limit=2", mock_url()), format!("{}/v2/core/events?limit=2&page=page_2", mock_url())]);
    for (opts, _) in curl_client_stub.calls() {
        assert!(opts.headers.iter().any(|h| h == "Authorization: Bearer sk_test_client"), "{:?}", opts.headers);
        assert!(opts.headers.iter().any(|h| h == "Content-Type: application/json"), "{:?}", opts.headers);
    }
}

#[tokio::test]
async fn test_list_method_uses_client_api_base_for_pagination() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::new(&[
        r#"{"object": "list", "data": [{"id": "pi_123", "object": "payment_intent"}], "has_more": true, "url": "/v1/payment_intents"}"#,
        r#"{"object": "list", "data": [{"id": "pi_456", "object": "payment_intent"}], "has_more": false, "url": "/v1/payment_intents"}"#,
    ]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    Stripe::set_api_base("https://global-api-base.example");

    let client = StripeClient::new(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }))
    .unwrap();

    let payment_intents = client.v1().payment_intents().all(json!({"limit": 1}), ()).await.unwrap();
    let mut seen = vec![];
    let mut pager = payment_intents.auto_paging_iterator();
    while let Some(payment_intent) = pager.next().await.unwrap() {
        seen.push(payment_intent.id().unwrap().to_string());
    }

    assert_eq!(seen, ["pi_123", "pi_456"]);

    curl_client_stub.assert_urls(&[format!("{}/v1/payment_intents?limit=1", mock_url()), format!("{}/v1/payment_intents?limit=1&starting_after=pi_123", mock_url())]);
}

// TODO(DEVSDK_3434): remove when the root accessors are dropped.
#[tokio::test]
async fn test_list_method_uses_client_api_base_for_pagination_via_root_accessors() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::new(&[
        r#"{"object": "list", "data": [{"id": "pi_123", "object": "payment_intent"}], "has_more": true, "url": "/v1/payment_intents"}"#,
        r#"{"object": "list", "data": [{"id": "pi_456", "object": "payment_intent"}], "has_more": false, "url": "/v1/payment_intents"}"#,
    ]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    Stripe::set_api_base("https://global-api-base.example");

    let client = StripeClient::new(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }))
    .unwrap();

    let payment_intents = client.payment_intents().all(json!({"limit": 1}), ()).await.unwrap();
    let mut seen = vec![];
    let mut pager = payment_intents.auto_paging_iterator();
    while let Some(payment_intent) = pager.next().await.unwrap() {
        seen.push(payment_intent.id().unwrap().to_string());
    }

    assert_eq!(seen, ["pi_123", "pi_456"]);

    curl_client_stub.assert_urls(&[format!("{}/v1/payment_intents?limit=1", mock_url()), format!("{}/v1/payment_intents?limit=1&starting_after=pi_123", mock_url())]);
}
