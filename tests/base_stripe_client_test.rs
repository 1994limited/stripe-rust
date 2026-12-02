//! Port of `tests/Stripe/BaseStripeClientTest.php`.
//!
//! The PHP tests stub `CurlClient::executeRequestWithRetries`, i.e. they
//! let the real client build the request and look at the resulting curl
//! options. [`CurlClientStub`] does the same with `ReqwestClient`: the
//! `ReqwestOptions` it builds are the `CURLOPT_*` array (`method` is
//! `CURLOPT_HTTPGET`/`CURLOPT_POST`/`CURLOPT_CUSTOMREQUEST`, `body` is
//! `CURLOPT_POSTFIELDS`, `headers` is `CURLOPT_HTTPHEADER`). Other
//! differences are listed in `tests/porting_notes/BaseStripeClientTest.md`.

mod common;
use async_trait::async_trait;
use common::{HeaderMatcher, TestHelper, mock_url};
use std::sync::{Arc, Mutex};
use stripe::base_stripe_client::{ClientConfig, StripeContextSetting};
use stripe::http_client::{ClientInterface, RawResponse, ReadBodyChunk, ReqwestClient, ReqwestOptions, RequestBody, StreamingClientInterface};
use stripe::util::CaseInsensitiveArray;
use stripe::util::api_version;
use stripe::events::{UnknownEventNotification, V1BillingMeterErrorReportTriggeredEventNotification, V1ProductUpdatedEventNotification};
use stripe::v2::core::EventNotification;
use stripe::v2::event_notification::EventNotificationMeta;
use stripe::{
    AnyRelatedObject, ApiErrorKind, ApiRequestor, BaseStripeClient, Map, RelatedObject, RelatedObjectClass, RelatedSingletonObject, RequestOptions, Stripe, StripeClient, StripeContext,
    StripeObject, Value, Webhook, WebhookSignature, json,
};

/// `WebhookTest::SECRET`.
const WEBHOOK_SECRET: &str = "whsec_test_secret";

type Execute = Box<dyn Fn(&ReqwestOptions, &str, Option<i64>) -> RawResponse + Send + Sync>;

/// One call of the stubbed `executeRequestWithRetries`: `($opts, $absUrl,
/// $maxNetworkRetries)`.
#[derive(Clone)]
struct ExecuteCall {
    opts: ReqwestOptions,
    abs_url: String,
    max_network_retries: Option<i64>,
}

/// A `ReqwestClient` whose `execute_request_with_retries` /
/// `execute_streaming_request_with_retries` are replaced by a callback.
struct CurlClientStub {
    client: ReqwestClient,
    execute: Execute,
    calls: Mutex<Vec<ExecuteCall>>,
}

impl CurlClientStub {
    fn new(execute: impl Fn(&ReqwestOptions, &str, Option<i64>) -> RawResponse + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(CurlClientStub { client: ReqwestClient::new(), execute: Box::new(execute), calls: Mutex::new(Vec::new()) })
    }

    /// `->willReturn([$body, $code, $headers])`.
    fn returning(body: &str, code: u16, headers: &[(&str, &str)]) -> Arc<Self> {
        let body = body.to_string();
        let headers: CaseInsensitiveArray = headers.iter().copied().collect();
        Self::new(move |_, _, _| (body.clone(), code, headers.clone()))
    }

    fn calls(&self) -> Vec<ExecuteCall> {
        self.calls.lock().unwrap().clone()
    }

    /// `expects(self::once())`: the single call that was made.
    fn once(&self) -> ExecuteCall {
        let calls = self.calls();
        assert_eq!(1, calls.len(), "executeRequestWithRetries was expected to be called once");
        calls.into_iter().next().unwrap()
    }

    fn construct(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, max_network_retries: Option<i64>) -> stripe::Result<RawResponse> {
        let method = method.to_lowercase();
        let (abs_url, body) = self.client.construct_url_and_body(&method, abs_url, params, has_file, api_mode)?;
        let opts = self.client.construct_request_options(&method, &abs_url, headers, body, ReqwestOptions::default(), api_mode, max_network_retries)?;
        self.calls.lock().unwrap().push(ExecuteCall { opts: opts.clone(), abs_url: abs_url.clone(), max_network_retries });
        Ok((self.execute)(&opts, &abs_url, max_network_retries))
    }
}

#[async_trait]
impl ClientInterface for CurlClientStub {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, max_network_retries: Option<i64>) -> stripe::Result<RawResponse> {
        self.construct(method, abs_url, headers, params, has_file, api_mode, max_network_retries)
    }

    fn get_user_agent_info(&self) -> Option<Map> {
        Some(self.client.get_user_agent_info())
    }
}

#[async_trait]
impl StreamingClientInterface for CurlClientStub {
    async fn request_stream(
        &self,
        method: &str,
        abs_url: &str,
        headers: &[String],
        params: &Value,
        has_file: bool,
        _read_body_chunk: ReadBodyChunk<'_>,
        api_mode: &str,
        max_network_retries: Option<i64>,
    ) -> stripe::Result<RawResponse> {
        self.construct(method, abs_url, headers, params, has_file, api_mode, max_network_retries)
    }
}

/// The exact `User-Agent` assertions below only hold when the tests are not
/// themselves run by an AI coding agent (which appends `AIAgent/<name>`), so
/// the detection variables are cleared first, as `ApiRequestorTest` does.
fn clear_agent_env_vars() {
    for (var, _agent) in stripe::api_requestor::AI_AGENTS {
        // SAFETY: tests that touch the environment hold the `TestHelper` lock.
        unsafe { std::env::remove_var(var) };
    }
}

fn header_starts_with(header: &str, name: &str) -> bool {
    header.starts_with(name)
}

/// PHP's `[]`.
fn empty() -> Value {
    Value::Array(vec![])
}

fn client(config: serde_json::Value) -> BaseStripeClient {
    BaseStripeClient::new(config).unwrap()
}

fn contains(headers: &[String], header: &str) -> bool {
    headers.iter().any(|h| h == header)
}

fn context_opts(context: StripeContext) -> Value {
    let mut opts = Map::new();
    opts.insert("stripe_context".into(), Value::from(context));
    Value::Map(opts)
}

#[tokio::test]
async fn test_search_dispatches_once() {
    // [method, path, params, expected path, body, v2]
    let cases = [
        ("get", "/v1/widgets/search", json!({"limit": 2}), "/v1/widgets/search", json!({"limit": 2}), false),
        ("post", "/v2/widgets/search", json!({"query": "widgets", "limit": 2}), "/v2/widgets/search?limit=2", json!({"query": "widgets"}), true),
        ("post", "/v2/widgets/search", json!({"query": "widgets"}), "/v2/widgets/search", json!({"query": "widgets"}), true),
        ("post", "/v2/widgets/search", json!(null), "/v2/widgets/search", json!([]), true),
        ("post", "/v2/widgets/search?page=2&limit=2", json!({"query": "widgets", "limit": 9}), "/v2/widgets/search?limit=9", json!({"query": "widgets"}), true),
        ("post", "/v2/widgets/search?page=2", json!({"query": "widgets", "limit": 9}), "/v2/widgets/search?limit=9", json!({"query": "widgets"}), true),
        ("post", "/v2/widgets/search?limit=2&unused=value", json!({"query": "widgets"}), "/v2/widgets/search", json!({"query": "widgets"}), true),
        ("post", "/v2/widgets/search?limit=2", json!(null), "/v2/widgets/search", json!([]), true),
    ];
    for (method, path, params, expected_path, body, v2) in cases {
        let t = TestHelper::set_up();
        let client = client(json!({"api_key": "sk_test_123"}));
        let result = if v2 { json!({"object": "v2.search_result", "data": []}) } else { json!({"object": "search_result", "data": []}) };
        let opts = json!({"stripe_account": "acct_123"});
        let params = Value::from(params);
        let original = params.clone();
        t.stub_request(method, expected_path, Some(body.into()), Some(["Stripe-Account: acct_123"].into()), false, result, 200, Some(BaseStripeClient::DEFAULT_API_BASE));

        let result = client.request_search_result(method, path, params.clone(), opts).await.unwrap();

        assert_eq!(1, *t.client_mock.calls.lock().unwrap());
        assert_eq!(original, params);
        if v2 {
            assert!(result.is::<stripe::v2::SearchResult>());
            assert_eq!(&if params.is_null() { empty() } else { params }, result.get_filters());
        } else {
            assert!(result.is::<stripe::SearchResult>());
            assert_eq!(&params, result.get_filters());
        }
    }
}

#[tokio::test]
async fn test_search_propagates_error_without_another_dispatch() {
    let t = TestHelper::set_up();
    let client = client(json!({"api_key": "sk_test_123"}));
    t.stub_request(
        "post",
        "/v2/widgets/search?limit=2",
        Some(json!({"query": "widgets"}).into()),
        None,
        false,
        json!({"error": {"type": "invalid_request_error", "message": "search failed"}}),
        400,
        Some(BaseStripeClient::DEFAULT_API_BASE),
    );
    let err = client.request_search_result("post", "/v2/widgets/search", json!({"limit": 2, "query": "widgets"}).into(), empty()).await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::InvalidRequest));
    assert_eq!(1, *t.client_mock.calls.lock().unwrap());
}

#[test]
fn test_ctor_does_not_throw_when_no_params() {
    let _t = TestHelper::set_up();
    let client = BaseStripeClient::new(()).unwrap();
    assert!(client.get_api_key().is_none());
}

#[test]
fn test_ctor_throws_if_config_is_unexpected_type() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new(234).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("$config must be a string or an array"));
}

#[test]
fn test_ctor_throws_if_api_key_is_empty() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new("").unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("api_key cannot be the empty string"));
}

#[test]
fn test_ctor_throws_if_api_key_contains_whitespace() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new("sk_test_123\n").unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("api_key cannot contain whitespace"));
}

#[test]
fn test_ctor_throws_if_api_key_is_unexpected_type() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new(json!({"api_key": 234})).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("api_key must be null or a string"));
}

#[test]
fn test_ctor_throws_if_context_is_unexpected_type() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new(json!({"stripe_context": 234})).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("stripe_context must be null, a string, or a StripeContext instance"));
}

#[test]
fn test_ctor_accepts_stripe_client_class() {
    let _t = TestHelper::set_up();
    let client = BaseStripeClient::new(ClientConfig::new(()).stripe_context(StripeContext::new(()))).unwrap();
    assert!(client.get_stripe_context().unwrap().is_context());
}

#[test]
fn test_ctor_accepts_stripe_client_string() {
    let _t = TestHelper::set_up();
    let client = client(json!({"stripe_context": "test_context"}));
    assert_eq!(Some(StripeContextSetting::String("test_context".to_string())), client.get_stripe_context());
}

#[test]
fn test_ctor_throws_if_config_array_contains_unexpected_key() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new(json!({"foo": "bar", "foo2": "bar2"})).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("Found unknown key(s) in configuration array: 'foo', 'foo2'"));
}

#[tokio::test]
async fn test_request_with_client_api_key() {
    let _t = TestHelper::set_up();
    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url()}));
    let charge = client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();
    assert_eq!(Some("sk_test_client"), charge.opts().api_key.as_deref());
}

#[tokio::test]
async fn test_request_with_opts_api_key() {
    let _t = TestHelper::set_up();
    let client = client(json!({"api_base": mock_url()}));
    let charge = client.request("get", "/v1/charges/ch_123", empty(), json!({"api_key": "sk_test_opts"})).await.unwrap();
    assert_eq!(Some("sk_test_opts"), charge.opts().api_key.as_deref());
}

#[tokio::test]
async fn test_client_max_network_retries_reach_curl_client() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "charge"}"#, 200, &[]);
    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "test_key",
        "api_base": mock_url(),
        "max_network_retries": 3,
    }));

    client.request("post", "/v1/charges", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert!(call.opts.headers.iter().any(|header| header_starts_with(header, "Idempotency-Key: ")));
    assert_eq!(format!("{}/v1/charges", mock_url()), call.abs_url);
    assert_eq!(Some(3), call.max_network_retries);
}

#[tokio::test]
async fn test_client_max_network_retries_reach_streaming_curl_client() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning("", 200, &[]);
    ApiRequestor::set_streaming_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "test_key",
        "api_base": mock_url(),
        "max_network_retries": 3,
    }));

    client.request_stream("post", "/v1/charges", &mut |_chunk: &[u8]| {}, empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert!(call.opts.headers.iter().any(|header| header_starts_with(header, "Idempotency-Key: ")));
    assert_eq!(format!("{}/v1/charges", mock_url()), call.abs_url);
    assert_eq!(Some(3), call.max_network_retries);
}

#[tokio::test]
async fn test_request_throws_if_no_api_key_in_client_and_opts() {
    let _t = TestHelper::set_up();
    let client = client(json!({"api_base": mock_url()}));
    let err = client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication));
    assert!(err.message().contains("No API key provided."));
}

#[tokio::test]
async fn test_request_throws_if_opts_is_string() {
    let _t = TestHelper::set_up();
    let client = client(json!({"api_base": mock_url()}));
    let err = client.request("get", "/v1/charges/ch_123", empty(), "foo").await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("Do not pass a string for request options."));
}

#[tokio::test]
async fn test_request_throws_if_opts_is_array_with_unexpected_keys() {
    let _t = TestHelper::set_up();
    let client = client(json!({"api_base": mock_url()}));
    let err = client.request("get", "/v1/charges/ch_123", empty(), json!({"foo": "bar"})).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("Got unexpected keys in options array: foo"));
}

#[tokio::test]
async fn test_request_with_client_stripe_version() {
    let _t = TestHelper::set_up();
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_version": "2020-03-02",
        "api_base": mock_url(),
    }));
    let charge = client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();
    assert_eq!("2020-03-02", charge.opts().headers["Stripe-Version"]);
}

#[tokio::test]
async fn test_request_with_opts_stripe_version() {
    let _t = TestHelper::set_up();
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_version": "2020-03-02",
        "api_base": mock_url(),
    }));
    let charge = client.request("get", "/v1/charges/ch_123", empty(), json!({"stripe_version": "2019-12-03"})).await.unwrap();
    assert_eq!("2019-12-03", charge.opts().headers["Stripe-Version"]);
}

#[tokio::test]
async fn test_request_with_client_stripe_account() {
    let _t = TestHelper::set_up();
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    let charge = client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();
    assert_eq!("acct_123", charge.opts().headers["Stripe-Account"]);
}

#[tokio::test]
async fn test_request_with_opts_stripe_account() {
    let _t = TestHelper::set_up();
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    let charge = client.request("get", "/v1/charges/ch_123", empty(), json!({"stripe_account": "acct_456"})).await.unwrap();
    assert_eq!("acct_456", charge.opts().headers["Stripe-Account"]);
}

/// The stub shared by the three "does not inherit the global Stripe-Account"
/// tests.
fn stub_asserting_no_stripe_account() -> Arc<CurlClientStub> {
    CurlClientStub::new(|opts, _url, _| {
        assert!(contains(&opts.headers, "Authorization: Bearer sk_test_client"));
        for header in &opts.headers {
            assert!(!header.starts_with("Stripe-Account"));
        }

        (r#"{"id":"ch_123","object":"charge"}"#.to_string(), 200, CaseInsensitiveArray::new())
    })
}

#[tokio::test]
async fn test_request_with_bare_client_does_not_inherit_global_stripe_account() {
    let _t = TestHelper::set_up();
    Stripe::set_account_id("acct_global");

    let curl_client_stub = stub_asserting_no_stripe_account();
    ApiRequestor::set_http_client(curl_client_stub.clone());

    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url()}));
    client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();
    curl_client_stub.once();
}

#[tokio::test]
async fn test_request_with_client_stripe_account_null_does_not_inherit_global_stripe_account() {
    let _t = TestHelper::set_up();
    Stripe::set_account_id("acct_global");

    let curl_client_stub = stub_asserting_no_stripe_account();
    ApiRequestor::set_http_client(curl_client_stub.clone());

    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": null,
        "api_base": mock_url(),
    }));
    client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();
    curl_client_stub.once();
}

#[tokio::test]
async fn test_request_with_opts_stripe_account_null_does_not_inherit_global_stripe_account() {
    let _t = TestHelper::set_up();
    Stripe::set_account_id("acct_global");

    let curl_client_stub = stub_asserting_no_stripe_account();
    ApiRequestor::set_http_client(curl_client_stub.clone());

    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url()}));
    client.request("get", "/v1/charges/ch_123", empty(), json!({"stripe_account": null})).await.unwrap();
    curl_client_stub.once();
}

#[tokio::test]
async fn test_request_collection_with_client_api_key() {
    let _t = TestHelper::set_up();
    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url()}));
    let charges = client.request_collection("get", "/v1/charges", empty(), empty()).await.unwrap();
    assert_eq!(Some("sk_test_client"), charges.opts().api_key.as_deref());
}

#[tokio::test]
async fn test_request_collection_throws_for_non_list() {
    let _t = TestHelper::set_up();
    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url()}));
    let err = client.request_collection("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().contains("Expected to receive `stripe::Collection` object from Stripe API. Instead received `stripe::Charge`."));
}

#[tokio::test]
async fn test_request_with_opts_in_params_warns() {
    let t = TestHelper::set_up();
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    t.stub_request("get", "/v1/charges/ch_123", None, None, false, json!({"id": "ch_123", "object": "charge"}), 200, None);
    let charge = client
        .request(
            "get",
            "/v1/charges/ch_123",
            json!({
                "api_key": "sk_test_client",
                "stripe_account": "acct_123",
                "api_base": mock_url(),
            })
            .into(),
            json!({"stripe_account": "acct_456"}),
        )
        .await
        .unwrap();
    assert_eq!(
        vec![
            "Options found in $params: api_key, stripe_account, api_base. Options should be \
             passed in their own array after $params. (HINT: pass an empty array to $params if you do not have any.)"
                .to_string()
        ],
        t.warnings()
    );
    assert_eq!("acct_456", charge.opts().headers["Stripe-Account"]);
}

#[tokio::test]
async fn test_request_with_no_version_defaults_to_pinned_version() {
    let t = TestHelper::set_up();
    let client = client(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }));
    t.expects_request_with("get", "/v1/charges/ch_123", None, Some(HeaderMatcher::Contains(vec![format!("Stripe-Version: {}", api_version::CURRENT)])), false, None);
    client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();
}

#[tokio::test]
async fn test_json_raw_request_get_with_url_params() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning("{}", 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    client.raw_request("get", "/v1/xyz?foo=bar", (), empty(), None, None).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v1/xyz?foo=bar", mock_url()), call.abs_url);
    let opts = call.opts;
    assert_ne!(Some("post"), opts.method.as_deref());
    assert_eq!(RequestBody::None, opts.body);
    let mut content_type = None;
    let mut stripe_version = None;
    for header in &opts.headers {
        if header_starts_with(header, "Content-Type:") {
            content_type = Some(header.clone());
        }
        if header_starts_with(header, "Stripe-Version:") {
            stripe_version = Some(header.clone());
        }
    }
    // The library sends Content-Type even with no body, so assert this
    // But it would be more correct to not send Content-Type
    assert_eq!(Some("Content-Type: application/x-www-form-urlencoded".to_string()), content_type);
    assert_eq!(Some(format!("Stripe-Version: {}", api_version::CURRENT)), stripe_version);
}

#[tokio::test]
async fn test_raw_request_usage_telemetry() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning("{}", 200, &[("request-id", "req_123")]);
    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }));
    client.raw_request("post", "/v1/xyz", empty(), empty(), None, None).await.unwrap();

    assert_eq!(format!("{}/v1/xyz", mock_url()), curl_client_stub.once().abs_url);
    assert_eq!(vec!["raw_request".to_string()], ApiRequestor::request_telemetry().unwrap().usage);
}

#[tokio::test]
async fn test_json_raw_request_post() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "xyz", "isPHPBestLanguage": true, "abc": {"object": "abc", "a": 2}}"#, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    let params = json!({"foo": "bar", "baz": {"qux": false}});
    let resp = client.raw_request("post", "/v2/xyz", params, empty(), None, None).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/xyz", mock_url()), call.abs_url);
    assert_eq!(Some("post"), call.opts.method.as_deref());
    assert_eq!(RequestBody::Text(r#"{"foo":"bar","baz":{"qux":false}}"#.to_string()), call.opts.body);
    assert!(contains(&call.opts.headers, "Content-Type: application/json"));

    let xyz = client.deserialize(&resp.body, "v2");

    assert_eq!(xyz["object"], "xyz");
    assert_eq!(xyz["isPHPBestLanguage"], true);
    assert_eq!(xyz["abc"]["a"], 2);
    assert!(xyz["abc"].as_object().unwrap().is::<StripeObject>());
}

#[tokio::test]
async fn test_form_raw_request_post() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning("{}", 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    let params = json!({"foo": "bar", "baz": {"qux": false}});
    client.raw_request("post", "/v1/xyz", params, empty(), None, None).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v1/xyz", mock_url()), call.abs_url);
    assert_eq!(Some("post"), call.opts.method.as_deref());
    assert_eq!(RequestBody::Text("foo=bar&baz[qux]=false".to_string()), call.opts.body);
    assert!(contains(&call.opts.headers, "Content-Type: application/x-www-form-urlencoded"));
}

#[tokio::test]
async fn test_json_raw_request_get_with_non_null_params() {
    let _t = TestHelper::set_up();
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    let params = empty();
    let err = client.raw_request("get", "/v2/xyz", params, empty(), None, None).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("Error: rawRequest only supports $params on post requests. Please pass null and add your parameters to $path"));
}

#[tokio::test]
async fn test_raw_request_with_stripe_context_option() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning("{}", 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_account": "acct_123",
        "api_base": mock_url(),
    }));
    let params = empty();
    client
        .raw_request(
            "post",
            "/v2/xyz",
            params,
            json!({
                "stripe_context": "acct_456",
            }),
            None,
            None,
        )
        .await
        .unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/xyz", mock_url()), call.abs_url);
    assert!(contains(&call.opts.headers, "Stripe-Context: acct_456"));
}

#[tokio::test]
async fn test_req_overrides_client_context() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning("{}", 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = BaseStripeClient::new(
        ClientConfig::new(json!({
            "api_key": "sk_test_client",
            "api_base": mock_url(),
        }))
        .stripe_context(StripeContext::new(["acct_123"])),
    )
    .unwrap();
    let params = empty();
    client
        .raw_request(
            "post",
            "/v2/xyz",
            params,
            // this should unset the header
            context_opts(StripeContext::new(())),
            None,
            None,
        )
        .await
        .unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/xyz", mock_url()), call.abs_url);
    for header in &call.opts.headers {
        assert!(!header.starts_with("Stripe-Context: "));
    }
}

const METER_EVENT_SESSION: &str = r#"{"object": "v2.billing.meter_event_session"}"#;

#[tokio::test]
async fn test_v2_get_request() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(METER_EVENT_SESSION, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_version": "2222-22-22.preview-v2",
        "api_base": mock_url(),
    }));
    let meter_event_session = client.request("get", "/v2/billing/meter_event_session", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/billing/meter_event_session", mock_url()), call.abs_url);
    assert_eq!(Some("get"), call.opts.method.as_deref());
    // The library sends Content-Type even with no body, so assert this
    // But it would be more correct to not send Content-Type
    assert!(contains(&call.opts.headers, "Content-Type: application/json"));
    assert!(meter_event_session.is::<stripe::v2::billing::MeterEventSession>());
}

#[tokio::test]
async fn test_v2_get_request_unset_context() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(METER_EVENT_SESSION, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = BaseStripeClient::new(
        ClientConfig::new(json!({
            "api_key": "sk_test_client",
            "stripe_version": "2222-22-22.preview-v2",
            "api_base": mock_url(),
        }))
        .stripe_context(StripeContext::new(["acct_123"])),
    )
    .unwrap();
    let meter_event_session = client.request("get", "/v2/billing/meter_event_session", empty(), context_opts(StripeContext::new(()))).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/billing/meter_event_session", mock_url()), call.abs_url);
    for header in &call.opts.headers {
        assert!(!header.starts_with("Stripe-Context: "));
    }
    assert!(meter_event_session.is::<stripe::v2::billing::MeterEventSession>());
}

#[tokio::test]
async fn test_v2_get_request_overwrites_context() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(METER_EVENT_SESSION, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = BaseStripeClient::new(
        ClientConfig::new(json!({
            "api_key": "sk_test_client",
            "stripe_version": "2222-22-22.preview-v2",
            "api_base": mock_url(),
        }))
        .stripe_context(StripeContext::new(["acct_123"])),
    )
    .unwrap();
    let meter_event_session = client.request("get", "/v2/billing/meter_event_session", empty(), context_opts(StripeContext::new(["acct_456"]))).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/billing/meter_event_session", mock_url()), call.abs_url);
    assert!(contains(&call.opts.headers, "Stripe-Context: acct_456"));
    assert!(meter_event_session.is::<stripe::v2::billing::MeterEventSession>());
}

#[tokio::test]
async fn test_v2_post_request() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(METER_EVENT_SESSION, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_version": "2222-22-22.preview-v2",
        "api_base": mock_url(),
    }));

    let meter_event_session = client.request("post", "/v2/billing/meter_event_session", json!({"foo": "bar"}).into(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/billing/meter_event_session", mock_url()), call.abs_url);
    assert_eq!(Some("post"), call.opts.method.as_deref());
    assert_eq!(RequestBody::Text(r#"{"foo":"bar"}"#.to_string()), call.opts.body);
    assert!(contains(&call.opts.headers, "Content-Type: application/json"));
    assert!(meter_event_session.is::<stripe::v2::billing::MeterEventSession>());
}

#[tokio::test]
async fn test_v2_post_request_with_empty_params() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(METER_EVENT_SESSION, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_version": "2222-22-22.preview-v2",
        "api_base": mock_url(),
    }));

    let meter_event_session = client.request("post", "/v2/billing/meter_event_session", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/billing/meter_event_session", mock_url()), call.abs_url);
    assert_eq!(Some("post"), call.opts.method.as_deref());
    assert_eq!(RequestBody::Text(String::new()), call.opts.body);
    assert!(contains(&call.opts.headers, "Content-Type: application/json"));
    assert!(meter_event_session.is::<stripe::v2::billing::MeterEventSession>());
}

#[tokio::test]
async fn test_v2_request_with_client_stripe_context() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "account"}"#, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_context": "acct_123",
        "api_base": mock_url(),
    }));

    client.request("post", "/v2/accounts", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/accounts", mock_url()), call.abs_url);
    assert!(contains(&call.opts.headers, "Stripe-Context: acct_123"));
}

#[tokio::test]
async fn test_v2_request_with_opts_stripe_context() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "account"}"#, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_context": "acct_123",
        "api_base": mock_url(),
    }));

    client.request("post", "/v2/accounts", empty(), json!({"stripe_context": "acct_456"})).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/accounts", mock_url()), call.abs_url);
    assert!(contains(&call.opts.headers, "Stripe-Context: acct_456"));
}

/// Port of `assertAppInfo`. The PHP helper only ever checks the
/// `User-Agent` header: its `strpos(...)` test for the
/// `X-Stripe-Client-User-Agent` header is 0 (falsy) for the header it is
/// looking for. Here the `application` entry of that header is compared with
/// the expected app info as well.
fn assert_app_info(ua: &str, ua_dict: serde_json::Value, headers: &[String]) {
    assert!(contains(headers, ua), "{ua:?} not found in {headers:#?}");
    let client_ua = headers.iter().find_map(|h| h.strip_prefix("X-Stripe-Client-User-Agent: ")).expect("no X-Stripe-Client-User-Agent header");
    let client_ua: serde_json::Value = serde_json::from_str(client_ua).unwrap();
    assert_eq!(ua_dict, client_ua["application"]);
}

#[tokio::test]
async fn test_set_client_app_info() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "charge"}"#, 200, &[]);
    let app_info = json!({
        "name": "MyTestApp",
        "version": "1.2.34",
        "url": "https://mytestapp.example",
        "partner_id": "partner_1234",
    });
    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_appinfo",
        "api_base": mock_url(),
        "app_info": app_info,
    }));

    client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v1/charges/ch_123", mock_url()), call.abs_url);
    assert_app_info(
        &format!("User-Agent: Stripe/v1 RustBindings/{} MyTestApp/1.2.34 (https://mytestapp.example)", Stripe::VERSION),
        json!({"name": "MyTestApp", "version": "1.2.34", "url": "https://mytestapp.example", "partner_id": "partner_1234"}),
        &call.opts.headers,
    );
}

#[tokio::test]
async fn test_set_client_app_info_only_name() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "charge"}"#, 200, &[]);
    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_appinfo",
        "api_base": mock_url(),
        "app_info": {
            "name": "MyTestApp",
        },
    }));
    client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v1/charges/ch_123", mock_url()), call.abs_url);
    assert_app_info(&format!("User-Agent: Stripe/v1 RustBindings/{} MyTestApp", Stripe::VERSION), json!({"name": "MyTestApp"}), &call.opts.headers);
}

/// Restores the global app info, which `TestHelper` does not reset.
struct RestoreAppInfo;
impl Drop for RestoreAppInfo {
    fn drop(&mut self) {
        Stripe::clear_app_info();
    }
}

#[tokio::test]
async fn test_client_app_info_falls_back_to_global() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();
    let _restore = RestoreAppInfo;
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "charge"}"#, 200, &[]);
    ApiRequestor::set_http_client(curl_client_stub.clone());
    Stripe::set_app_info("MyTestApp", Some("1.2.34"), Some("https://mytestapp.example"), None);
    let client = client(json!({
        "api_key": "sk_test_appinfo",
        "api_base": mock_url(),
    }));
    client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v1/charges/ch_123", mock_url()), call.abs_url);
    assert_app_info(
        &format!("User-Agent: Stripe/v1 RustBindings/{} MyTestApp/1.2.34 (https://mytestapp.example)", Stripe::VERSION),
        // `Stripe::setAppInfo()` always records all four keys.
        json!({"name": "MyTestApp", "partner_id": null, "url": "https://mytestapp.example", "version": "1.2.34"}),
        &call.opts.headers,
    );
}

#[tokio::test]
async fn test_client_app_info_overrides_global() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();
    let _restore = RestoreAppInfo;
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "charge"}"#, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    Stripe::set_app_info("NotMyTestApp", Some("1.2.34"), Some("https://notmytestapp.example"), None);
    let client = client(json!({
        "api_key": "sk_test_appinfo",
        "api_base": mock_url(),
        "app_info": {
            "name": "MyTestApp",
            "version": "2.3.45",
            "url": "https://mytestapp.example",
        },
    }));

    client.request("get", "/v1/charges/ch_123", empty(), empty()).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v1/charges/ch_123", mock_url()), call.abs_url);
    assert_app_info(
        &format!("User-Agent: Stripe/v1 RustBindings/{} MyTestApp/2.3.45 (https://mytestapp.example)", Stripe::VERSION),
        json!({"name": "MyTestApp", "version": "2.3.45", "url": "https://mytestapp.example"}),
        &call.opts.headers,
    );
}

#[test]
fn test_config_validation_finds_extra_app_info_keys() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new(json!({
        "api_key": "sk_test_appinfo",
        "app_info": {
            "name": "MyTestApp",
            "foo": "bar",
        },
    }))
    .unwrap_err();
    assert!(err.is_invalid_argument());
}

#[test]
fn test_parse_event_notification() {
    let _t = TestHelper::set_up();
    let json_event = json!({
        "id": "evt_234",
        "object": "v2.core.event",
        "type": "v1.billing.meter.error_report_triggered",
        "created": "2022-02-15T00:27:45.330Z",
        "context": "acct_123",
        "livemode": false,
        "related_object": {
            "id": "meter_123",
            "type": "billing.meter",
            "url": "/v1/financial_accounts/meter_123",
        },
    });

    let event_data = stripe::util::php_json::encode(&json_event.into());
    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url(), "stripe_account": "acc_123"}));

    let sig_header = WebhookSignature::generate_signature_header(&event_data, WEBHOOK_SECRET, ());
    let event = client.parse_event_notification(&event_data, &sig_header, WEBHOOK_SECRET, Webhook::DEFAULT_TOLERANCE).unwrap();

    assert_eq!(event.id, "evt_234");
    assert_eq!(event.object, "v2.core.event");
    assert_eq!(event.type_, "v1.billing.meter.error_report_triggered");
    assert_eq!("acct_123", event.context.as_ref().unwrap().to_string());
    assert_eq!(event.created, "2022-02-15T00:27:45.330Z");
    assert_eq!(Value::Bool(false), event.livemode);

    assert!(event.is::<V1BillingMeterErrorReportTriggeredEventNotification>());

    let event = event.downcast::<V1BillingMeterErrorReportTriggeredEventNotification>().unwrap();
    let related_object: &RelatedObject = event.related_object().unwrap();
    assert_eq!(related_object.id, "meter_123");
}

#[tokio::test]
async fn test_event_fetched_related_object_retains_context() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::new(|opts, url, _| {
        let deleted = url.contains("/v1/products/prod_shared") && opts.method.as_deref() == Some("delete");

        (stripe::util::php_json::encode(&json!({"id": "prod_shared", "object": "product", "deleted": deleted}).into()), 200, CaseInsensitiveArray::new())
    });
    ApiRequestor::set_http_client(curl_client_stub.clone());

    let payload = stripe::util::php_json::encode(
        &json!({
            "id": "evt_123",
            "object": "v2.core.event",
            "type": "v1.product.updated",
            "created": "2022-02-15T00:27:45.330Z",
            "context": "acct_child",
            "related_object": {
                "id": "prod_shared",
                "type": "product",
                "url": "/v1/products/prod_shared",
            },
        })
        .into(),
    );
    let client = client(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
        "stripe_account": "acct_platform",
        "stripe_context": "ctx_platform",
    }));
    let signature = WebhookSignature::generate_signature_header(&payload, WEBHOOK_SECRET, ());

    let notification = client.parse_event_notification(&payload, &signature, WEBHOOK_SECRET, Webhook::DEFAULT_TOLERANCE).unwrap();
    assert!(notification.is::<V1ProductUpdatedEventNotification>());
    let notification = notification.downcast::<V1ProductUpdatedEventNotification>().unwrap();
    let mut product: stripe::Product = notification.fetch_related_object().await.unwrap().unwrap();
    product.delete((), ()).await.unwrap();

    let requests = curl_client_stub.calls();
    assert_eq!(2, requests.len());
    for request in &requests {
        assert_eq!(format!("{}/v1/products/prod_shared", mock_url()), request.abs_url);
        assert!(contains(&request.opts.headers, "Authorization: Bearer sk_test_client"));
        assert!(contains(&request.opts.headers, "Stripe-Context: acct_child"));
        assert!(!contains(&request.opts.headers, "Stripe-Account: acct_platform"));
    }
}

const PRODUCT_UPDATED_EVENT: &str = r#"{"id":"evt_123","object":"v2.core.event","type":"v1.product.updated","created":"2022-02-15T00:27:45.330Z","context":"acct_child","related_object":{"id":"prod_shared","type":"product","url":"/v1/products/prod_shared"}}"#;

#[tokio::test]
async fn test_event_retrieved_directly_fetched_related_object_retains_context() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::new(|opts, url, _| {
        if url.contains("/v2/core/events/") {
            return (PRODUCT_UPDATED_EVENT.to_string(), 200, CaseInsensitiveArray::new());
        }

        let deleted = opts.method.as_deref() == Some("delete");

        (stripe::util::php_json::encode(&json!({"id": "prod_shared", "object": "product", "deleted": deleted}).into()), 200, CaseInsensitiveArray::new())
    });
    ApiRequestor::set_http_client(curl_client_stub.clone());

    let client = client(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
        "stripe_account": "acct_platform",
        "stripe_context": "ctx_platform",
    }));

    // Unlike testEventFetchedRelatedObjectRetainsContext, this event is
    // fetched directly by ID rather than parsed from a webhook payload.
    let event = client.request("get", "/v2/core/events/evt_123", empty(), ()).await.unwrap();
    assert!(event.is::<stripe::events::V1ProductUpdatedEvent>());
    let mut event = event.cast::<stripe::events::V1ProductUpdatedEvent>();

    let mut product = event.fetch_related_object().await.unwrap();
    product.delete((), ()).await.unwrap();

    let requests = curl_client_stub.calls();
    assert_eq!(3, requests.len());
    // Skip requests[0], the initial retrieval of the event itself, which
    // legitimately uses the client's own default account and context.
    for request in &requests[1..] {
        assert_eq!(format!("{}/v1/products/prod_shared", mock_url()), request.abs_url);
        assert!(contains(&request.opts.headers, "Authorization: Bearer sk_test_client"));
        assert!(contains(&request.opts.headers, "Stripe-Context: acct_child"));
        assert!(!contains(&request.opts.headers, "Stripe-Account: acct_platform"));
    }
}

#[tokio::test]
async fn test_event_retrieved_directly_fetched_related_object_does_not_inherit_global_stripe_account() {
    let _t = TestHelper::set_up();
    // Unlike testEventRetrievedDirectlyFetchedRelatedObjectRetainsContext above, this
    // covers the process-global Stripe account id, not the client's own stripe_account.
    // The event's refresh clears the carried-over Stripe-Account header so it doesn't
    // leak the client's own account onto the event's scoped context; this test confirms
    // that clearing isn't itself silently refilled by the global fallback.
    Stripe::set_account_id("acct_global");

    let curl_client_stub = CurlClientStub::new(|_opts, url, _| {
        if url.contains("/v2/core/events/") {
            return (PRODUCT_UPDATED_EVENT.to_string(), 200, CaseInsensitiveArray::new());
        }

        (r#"{"id":"prod_shared","object":"product"}"#.to_string(), 200, CaseInsensitiveArray::new())
    });
    ApiRequestor::set_http_client(curl_client_stub.clone());

    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url()}));

    let event = client.request("get", "/v2/core/events/evt_123", empty(), ()).await.unwrap();
    assert!(event.is::<stripe::events::V1ProductUpdatedEvent>());
    let mut event = event.cast::<stripe::events::V1ProductUpdatedEvent>();

    event.fetch_related_object().await.unwrap();

    let requests = curl_client_stub.calls();
    assert_eq!(2, requests.len());
    let request = &requests[1];
    assert_eq!(format!("{}/v1/products/prod_shared", mock_url()), request.abs_url);
    assert!(contains(&request.opts.headers, "Stripe-Context: acct_child"));
    for header in &request.opts.headers {
        assert!(!header.starts_with("Stripe-Account"));
    }
}

/// PHP swaps the generated subclass for an anonymous one "with the same shape
/// codegen produces"; here that is a notification class declared by the test.
static SINGLETON_NOTIFICATION: EventNotificationMeta = EventNotificationMeta {
    name: "class@anonymous",
    lookup_type: None,
    related_object_class: RelatedObjectClass::RelatedSingletonObject,
};

/// `RELATED_OBJECT_CLASS` is a class constant so that a notification for a
/// singleton resource can declare its related object has no id. Swap the
/// generated subclass for one with the same shape codegen produces and check
/// the base constructor picks it up.
#[test]
fn test_related_object_class_override_selects_singleton_object() {
    let _t = TestHelper::set_up();
    let json: Value = json!({
        "id": "evt_234",
        "object": "v2.core.event",
        "type": "v1.balance.available",
        "created": "2022-02-15T00:27:45.330Z",
        "livemode": false,
        "related_object": {
            "id": null,
            "type": "balance",
            "url": "/v1/balance",
        },
    })
    .into();
    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url()}));

    let notification = EventNotification::new(&SINGLETON_NOTIFICATION, &json, &client).unwrap();

    let related_object: &RelatedSingletonObject = match notification.any_related_object().unwrap() {
        AnyRelatedObject::Singleton(related_object) => related_object,
        AnyRelatedObject::Object(_) => panic!("expected a RelatedSingletonObject"),
    };
    assert_eq!(related_object.type_, "balance");
    assert_eq!(related_object.url, "/v1/balance");

    // the base class default is unaffected
    assert_eq!(RelatedObjectClass::RelatedObject, EventNotification::RELATED_OBJECT_CLASS);
}

#[test]
fn test_related_singleton_object_exposes_no_id() {
    let related = RelatedSingletonObject::new(
        &json!({
            "type": "balance",
            "url": "/v1/balance",
        })
        .into(),
    );

    assert_eq!(related.type_, "balance");
    assert_eq!(related.url, "/v1/balance");
    // An exhaustive destructuring: the struct has these two fields and no
    // others (no `id`), or this would not compile.
    let RelatedSingletonObject { type_: _, url: _ } = &related;
    let debug = format!("{related:?}");
    assert!(!debug.contains("id"), "{debug}");
    assert!(debug.find("type_").unwrap() < debug.find("url").unwrap());
}

#[tokio::test]
async fn test_parse_unknown_event_notification() {
    let _t = TestHelper::set_up();
    let json_event = json!({
        "id": "evt_234",
        "object": "v2.core.event",
        "type": "imaginary",
        "livemode": true,
        "created": "2022-02-15T00:27:45.330Z",
    });

    let event_data = stripe::util::php_json::encode(&json_event.into());
    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url(), "stripe_account": "acc_123"}));

    let sig_header = WebhookSignature::generate_signature_header(&event_data, WEBHOOK_SECRET, ());
    let event = client.parse_event_notification(&event_data, &sig_header, WEBHOOK_SECRET, Webhook::DEFAULT_TOLERANCE).unwrap();

    assert_eq!(event.id, "evt_234");
    assert_eq!(event.type_, "imaginary");
    assert!(event.context.is_none());
    assert_eq!(event.created, "2022-02-15T00:27:45.330Z");
    assert_eq!(Value::Bool(true), event.livemode);

    assert!(event.is::<UnknownEventNotification>());
    let event = event.downcast::<UnknownEventNotification>().unwrap();
    assert!(event.related_object().is_none());
    assert!(event.fetch_related_object().await.unwrap().is_none());
}

#[test]
fn test_event_notification_serialization_and_debug_output_omit_api_key() {
    let _t = TestHelper::set_up();
    let notification = parse_meter_event_notification("sk_test_notification_secret");

    for (label, output) in notification_serialized_and_debug_outputs(&notification) {
        assert!(!output.contains("sk_test_notification_secret"), "{label} contains the API key");
    }
    assert!(format!("{notification:?}").contains("evt_234"));
}

#[tokio::test]
async fn test_unserialized_event_notification_keeps_fields_but_cannot_make_requests() {
    let _t = TestHelper::set_up();
    let serialized = serde_json::to_string(&parse_meter_event_notification("sk_test_notification_secret")).unwrap();
    let restored: EventNotification = serde_json::from_str(&serialized).unwrap();

    assert!(restored.is::<V1BillingMeterErrorReportTriggeredEventNotification>());
    let restored = restored.downcast::<V1BillingMeterErrorReportTriggeredEventNotification>().unwrap();
    assert_eq!(restored.id, "evt_234");
    assert_eq!(restored.type_, "v1.billing.meter.error_report_triggered");
    assert_eq!("acct_123", restored.context.as_ref().unwrap().to_string());
    assert_eq!(restored.related_object().unwrap().url, "/v1/billing/meters/meter_123");

    let fetch_event = restored.fetch_event().await.map(|_| ());
    let fetch_related_object = restored.fetch_related_object().await.map(|_| ());
    for (method, result) in [("fetchEvent", fetch_event), ("fetchRelatedObject", fetch_related_object)] {
        match result {
            Ok(()) => panic!("{method} should throw on a restored notification"),
            Err(e) => {
                assert!(e.is_api(ApiErrorKind::Authentication), "{method}: {e:?}");
                assert!(e.message().contains("parseEventNotification()"));
            }
        }
    }
}

/// The port of `serializedAndDebugOutputs` for a client: PHP's
/// `serialize()`, `print_r()` and `var_dump()` become the serialized form
/// and the `Debug` / `debug_info()` renderings.
fn client_serialized_and_debug_outputs(client: &StripeClient) -> Vec<(&'static str, String)> {
    vec![
        ("serialize", format!("{:?}", client.serialize())),
        ("serialized form", format!("{:?}", client.to_serialized_form())),
        ("print_r", format!("{client:?}")),
        ("var_dump", format!("{client:#?}")),
        ("debug_info", stripe::util::php_json::encode(&client.debug_info())),
    ]
}

#[test]
fn test_client_serialization_and_debug_output_omit_api_key() {
    let _t = TestHelper::set_up();
    let client = StripeClient::new(json!({"api_key": "sk_test_1234567890abcdefghijklmn"})).unwrap();

    for (label, output) in client_serialized_and_debug_outputs(&client) {
        assert!(!output.contains("sk_test_1234567890abcdefghijklmn"), "{label} contains the API key");
    }
    assert!(format!("{client:?}").contains("sk_test_********************klmn"));
    assert!(client.to_serialized_form().get_api_key().is_none());
}

#[test]
fn test_unserializing_legacy_client_data_discards_api_key() {
    let _t = TestHelper::set_up();
    // Mirrors the default format older versions produced, before
    // BaseStripeClient defined __serialize().
    let mut config = BaseStripeClient::default_config();
    config.insert("api_key".into(), Value::from("sk_test_legacy_secret"));

    let restored = StripeClient::unserialize(Some(config), Some(RequestOptions::parse(empty(), false).unwrap()));

    assert!(restored.get_api_key().is_none());
    assert_eq!(BaseStripeClient::DEFAULT_API_BASE, restored.get_api_base());
}

#[test]
fn test_parse_event_notification_rejects_v1_payload() {
    let _t = TestHelper::set_up();
    let json_event = json!({
        "id": "evt_234",
        "object": "event",
        "type": "charge.succeeded",
        "data": {"object": {"id": "ch_123", "object": "charge"}},
    });

    let event_data = stripe::util::php_json::encode(&json_event.into());
    let client = client(json!({"api_key": "sk_test_client", "api_base": mock_url(), "stripe_account": "acc_123"}));

    let sig_header = WebhookSignature::generate_signature_header(&event_data, WEBHOOK_SECRET, ());

    match client.parse_event_notification(&event_data, &sig_header, WEBHOOK_SECRET, Webhook::DEFAULT_TOLERANCE) {
        Ok(_) => panic!("Expected UnexpectedValueException was not thrown"),
        Err(e) => {
            assert!(e.is_unexpected_value());
            assert!(e.message().contains("constructEvent"));
        }
    }
}

#[tokio::test]
async fn test_v2_overrides_preview_version_if_passed_in_raw_request_options() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(r#"{"object": "account"}"#, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }));
    let params = empty();
    client
        .raw_request(
            "post",
            "/v2/accounts/acct_123",
            params,
            json!({
                "stripe_version": "2222-22-22.preview-v2",
            }),
            None,
            None,
        )
        .await
        .unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/accounts/acct_123", mock_url()), call.abs_url);
    assert!(contains(&call.opts.headers, "Stripe-Version: 2222-22-22.preview-v2"));
}

#[tokio::test]
async fn test_v2_overrides_preview_version_if_passed_in_request_options() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning(METER_EVENT_SESSION, 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }));
    let meter_event_session = client.request("get", "/v2/billing/meter_event_session/bmes_123", empty(), json!({"stripe_version": "2222-22-22.preview-v2"})).await.unwrap();

    let call = curl_client_stub.once();
    assert_eq!(format!("{}/v2/billing/meter_event_session/bmes_123", mock_url()), call.abs_url);
    assert!(contains(&call.opts.headers, "Stripe-Version: 2222-22-22.preview-v2"));
    assert!(meter_event_session.is::<stripe::v2::billing::MeterEventSession>());
}

#[tokio::test]
async fn test_v1_and_v2_request() {
    let _t = TestHelper::set_up();
    let responses = Mutex::new(vec![r#"{"object": "billing.meter_event"}"#, METER_EVENT_SESSION]);
    let curl_client_stub = CurlClientStub::new(move |_, _, _| (responses.lock().unwrap().pop().unwrap().to_string(), 200, CaseInsensitiveArray::new()));

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "api_base": mock_url(),
    }));
    let meter_event_session = client.request("get", "/v2/billing/meter_event_session/bmes_123", empty(), empty()).await.unwrap();
    assert!(meter_event_session.is::<stripe::v2::billing::MeterEventSession>());

    let meter_event = client.request("get", "/v1/billing/meter_event/bmes_123", empty(), empty()).await.unwrap();
    assert!(meter_event.is::<stripe::billing::MeterEvent>());

    let calls = curl_client_stub.calls();
    assert_eq!(2, calls.len());
    assert!(contains(&calls[0].opts.headers, &format!("Stripe-Version: {}", api_version::CURRENT)));
    assert_eq!(format!("{}/v2/billing/meter_event_session/bmes_123", mock_url()), calls[0].abs_url);
    assert!(contains(&calls[1].opts.headers, &format!("Stripe-Version: {}", api_version::CURRENT)));
    assert_eq!(format!("{}/v1/billing/meter_event/bmes_123", mock_url()), calls[1].abs_url);
}

#[tokio::test]
async fn test_v2_request_with_empty_response() {
    let _t = TestHelper::set_up();
    let curl_client_stub = CurlClientStub::returning("{}", 200, &[]);

    ApiRequestor::set_http_client(curl_client_stub.clone());
    let client = client(json!({
        "api_key": "sk_test_client",
        "stripe_version": "2222-22-22.preview-v2",
        "api_base": mock_url(),
    }));

    let meter_event_stream = client.request("post", "/v2/billing/meter_event_stream", empty(), empty()).await.unwrap();

    assert_eq!(format!("{}/v2/billing/meter_event_stream", mock_url()), curl_client_stub.once().abs_url);
    assert!(meter_event_stream.is::<StripeObject>());
    assert_eq!("stripe::StripeObject", meter_event_stream.class_name());
}

#[test]
fn test_retries_is0_by_default() {
    let _t = TestHelper::set_up();
    let client = BaseStripeClient::new("sk_test_123").unwrap();
    assert_eq!(0, client.get_max_network_retries());
}

#[test]
fn test_client_reads_global_retries_if_none_provided() {
    let _t = TestHelper::set_up();
    Stripe::set_max_network_retries(2);
    let client = BaseStripeClient::new("sk_test_123").unwrap();

    assert_eq!(2, client.get_max_network_retries());
}

#[test]
fn test_client_prefers_local_config() {
    let _t = TestHelper::set_up();
    Stripe::set_max_network_retries(2);
    let client = client(json!({"max_network_retries": 3, "api_key": "sk_test_123"}));

    assert_eq!(3, client.get_max_network_retries());
}

#[test]
fn test_client_throws_for_null_retries_value() {
    let _t = TestHelper::set_up();
    let err = BaseStripeClient::new(json!({"max_network_retries": null, "stripe_api_key": "sk_test_123"})).unwrap_err();
    assert!(err.is_invalid_argument());
    let message = err.message();
    let at = message.find("max_network_retries").expect("message names max_network_retries");
    assert!(message[at..].contains("int"), "{message}");
}

fn parse_meter_event_notification(api_key: &str) -> EventNotification {
    let payload = stripe::util::php_json::encode(
        &json!({
            "id": "evt_234",
            "object": "v2.core.event",
            "type": "v1.billing.meter.error_report_triggered",
            "created": "2022-02-15T00:27:45.330Z",
            "context": "acct_123",
            "livemode": false,
            "related_object": {
                "id": "meter_123",
                "type": "billing.meter",
                "url": "/v1/billing/meters/meter_123",
            },
        })
        .into(),
    );
    let client = StripeClient::new(json!({"api_key": api_key, "api_base": mock_url()})).unwrap();
    let sig_header = WebhookSignature::generate_signature_header(&payload, WEBHOOK_SECRET, ());

    client.parse_event_notification(&payload, &sig_header, WEBHOOK_SECRET, Webhook::DEFAULT_TOLERANCE).unwrap()
}

/// The port of `serializedAndDebugOutputs` for a notification: PHP's
/// `serialize()` is the serde serialization (and the `serialize()` data it
/// writes), `print_r()` and `var_dump()` are the `Debug` renderings, of the
/// notification and of its typed form.
fn notification_serialized_and_debug_outputs(notification: &EventNotification) -> Vec<(&'static str, String)> {
    let typed = notification.clone().downcast::<V1BillingMeterErrorReportTriggeredEventNotification>().unwrap();
    vec![
        ("serialize", serde_json::to_string(notification).unwrap()),
        ("serialize (typed)", serde_json::to_string(&typed).unwrap()),
        ("serialize data", format!("{:?}", notification.serialize())),
        ("serialized form", format!("{:?}", notification.to_serialized_form())),
        ("print_r", format!("{notification:?}")),
        ("var_dump", format!("{notification:#?}")),
        ("print_r (typed)", format!("{typed:?}")),
    ]
}
