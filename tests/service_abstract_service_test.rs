//! Port of `tests/Stripe/Service/AbstractServiceTest.php`.
//!
//! `AbstractService`'s protected methods are the free functions of
//! `stripe::service::abstract_service`, and the PHPUnit mock of
//! `StripeClientInterface` is a hand-written [`ServiceClient`]. Differences
//! are listed in `tests/porting_notes/AbstractServiceTest.md`.

mod common;
use async_trait::async_trait;
use common::mock_url;
use std::sync::Mutex;
use stripe::http_client::ReadBodyChunk;
use stripe::service::CouponService;
use stripe::service::abstract_service::{self, ServiceClient};
use stripe::{ApiErrorKind, Collection, Opts, Result, SearchResult, StripeClass, StripeClient, StripeObject, Value, json};

/// `setUpMockService`: testing with `CouponService`, because testing
/// abstract classes is hard in PHP :/
fn service() -> CouponService {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url()})).unwrap();
    CouponService::new(&client)
}

/// `$this->formatParamsReflector->invoke(null, $params, $apiMode)`.
fn format_params(params: serde_json::Value, api_mode: &str) -> Value {
    abstract_service::format_params(params.into(), api_mode)
}

/// One recorded call on the mocked client: `[method name, $method, $path, $params]`.
type Call = (&'static str, String, String, Value);

/// `$this->createMock(\Stripe\StripeClientInterface::class)` with
/// `willReturn(...)`: records every call and returns an empty object, list
/// or search result.
#[derive(Default)]
struct MockClient {
    calls: Mutex<Vec<Call>>,
}

impl MockClient {
    fn record(&self, name: &'static str, method: &str, path: &str, params: Value) {
        self.calls.lock().unwrap().push((name, method.to_string(), path.to_string(), params));
    }

    /// `expects(self::once())->method($name)`: the single call made on the
    /// mock, which must be to `$name`.
    fn once(&self, name: &str) -> Call {
        let calls = self.calls.lock().unwrap();
        assert_eq!(1, calls.len(), "expected exactly one call on the mocked client");
        assert_eq!(name, calls[0].0);
        calls[0].clone()
    }
}

#[async_trait]
impl ServiceClient for MockClient {
    async fn request(&self, method: &str, path: &str, params: Value, _opts: Opts) -> Result<StripeObject> {
        self.record("request", method, path, params);
        Ok(StripeObject::construct_from(json!([]), ()))
    }
    async fn request_stream(&self, method: &str, path: &str, _read_body_chunk: ReadBodyChunk<'_>, params: Value, _opts: Opts) -> Result<()> {
        self.record("requestStream", method, path, params);
        Ok(())
    }
    async fn request_collection(&self, method: &str, path: &str, params: Value, _opts: Opts) -> Result<StripeObject> {
        self.record("requestCollection", method, path, params);
        Ok(<Collection>::construct_from(json!({"data": []}), ()).into())
    }
    async fn request_search_result(&self, method: &str, path: &str, params: Value, _opts: Opts) -> Result<StripeObject> {
        self.record("requestSearchResult", method, path, params);
        Ok(<SearchResult>::construct_from(json!({"data": []}), ()).into_object())
    }
}

/// Concrete subclass that exposes protected methods for testing.
struct ConcreteTestService<'a> {
    client: &'a dyn ServiceClient,
}

impl ConcreteTestService<'_> {
    async fn public_request(&self, method: &str, path: &str, params: serde_json::Value, opts: serde_json::Value, schemas: Option<serde_json::Value>) -> Result<StripeObject> {
        let schemas = schemas.map(Value::from);
        abstract_service::request(self.client, method, path, params.into(), opts.into(), schemas.as_ref()).await
    }

    async fn public_request_collection(&self, method: &str, path: &str, params: serde_json::Value, opts: serde_json::Value, schemas: Option<serde_json::Value>) -> Result<StripeObject> {
        let schemas = schemas.map(Value::from);
        abstract_service::request_collection(self.client, method, path, params.into(), opts.into(), schemas.as_ref()).await
    }

    async fn public_request_search_result(&self, method: &str, path: &str, params: serde_json::Value, opts: serde_json::Value, schemas: Option<serde_json::Value>) -> Result<StripeObject> {
        let schemas = schemas.map(Value::from);
        abstract_service::request_search_result(self.client, method, path, params.into(), opts.into(), schemas.as_ref()).await
    }
}

#[tokio::test]
async fn test_null_gets_empty_stringified() {
    let err = service().update("id", json!({"doesnotexist": null}), ()).await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::InvalidRequest), "{err:?}");
}

#[tokio::test]
async fn test_retrieve_throws_if_id_null_is_null() {
    // An ID is a `&str` and cannot be null; an absent ID is the empty string.
    let id: Option<&str> = None;
    let err = service().retrieve(id.unwrap_or_default(), (), ()).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!("The resource ID cannot be null or whitespace.", err.message());
}

#[tokio::test]
async fn test_retrieve_throws_if_id_null_is_empty() {
    let err = service().retrieve("", (), ()).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!("The resource ID cannot be null or whitespace.", err.message());
}

#[tokio::test]
async fn test_retrieve_throws_if_id_null_is_whitespace() {
    let err = service().retrieve(" ", (), ()).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!("The resource ID cannot be null or whitespace.", err.message());
}

#[test]
fn test_format_params() {
    let result = format_params(json!({"foo": null}), "v1");
    assert!(result["foo"] == "");
    assert!(!result["foo"].is_null());

    let result = format_params(json!({"foo": {"bar": null, "baz": 1, "nest": {"triplynestednull": null, "triplynestednonnull": 1}}}), "v1");
    assert!(result["foo"]["bar"] == "");
    assert!(!result["foo"]["bar"].is_null());
    assert!(result["foo"]["baz"] == Value::from(1));
    assert!(result["foo"]["nest"]["triplynestednull"] == "");
    assert!(result["foo"]["nest"]["triplynestednonnull"] == Value::from(1));

    let result = format_params(json!({"foo": ["zero", null, null, "three"], "toplevelnull": null, "toplevelnonnull": 4}), "v1");
    assert!(result["foo"][0] == "zero");
    assert!(result["foo"][1] == "");
    assert!(result["foo"][2] == "");
    assert!(result["foo"][3] == "three");
    assert!(result["toplevelnull"] == "");
    assert!(result["toplevelnonnull"] == Value::from(4));
}

#[test]
fn test_format_params_v1_converts_null_to_empty_string() {
    // v1 behavior: null → '' (unchanged from previous behavior)
    let result = format_params(json!({"foo": null}), "v1");
    assert_eq!(result["foo"], "");
}

#[test]
fn test_format_params_v2_preserves_null() {
    // v2 behavior: null values are preserved for JSON encoding
    let result = format_params(json!({"foo": null}), "v2");
    assert!(result.get("foo").is_some());
    assert!(result["foo"].is_null());
}

#[test]
fn test_format_params_v2_preserves_nested_null() {
    let result = format_params(
        json!({
            "name": "test",
            "description": null,
            "nested": {"inner": null, "value": 42},
        }),
        "v2",
    );
    assert_eq!(result["name"], "test");
    assert!(result["description"].is_null());
    assert!(result["nested"]["inner"].is_null());
    assert_eq!(result["nested"]["value"], Value::from(42));
}

#[test]
fn test_format_params_v2_null_params_returns_null() {
    let result = abstract_service::format_params(Value::Null, "v2");
    assert!(result.is_null());
}

#[tokio::test]
async fn test_request_preserves_null_for_v2_path() {
    let mock_client = MockClient::default();

    let service = ConcreteTestService { client: &mock_client };
    service
        .public_request(
            "post",
            "/v2/test/resource",
            json!({
                "name": "test",
                "description": null,
            }),
            json!([]),
            None,
        )
        .await
        .unwrap();

    let (_, method, path, captured_params) = mock_client.once("request");
    assert_eq!("post", method);
    assert_eq!("/v2/test/resource", path);
    assert_eq!(captured_params["name"], "test");
    assert!(captured_params.get("description").is_some());
    assert!(captured_params["description"].is_null());
}

#[tokio::test]
async fn test_request_converts_null_to_empty_string_for_v1_path() {
    let mock_client = MockClient::default();

    let service = ConcreteTestService { client: &mock_client };
    service
        .public_request(
            "post",
            "/v1/test/resource",
            json!({
                "name": "test",
                "description": null,
            }),
            json!([]),
            None,
        )
        .await
        .unwrap();

    let (_, method, path, captured_params) = mock_client.once("request");
    assert_eq!("post", method);
    assert_eq!("/v1/test/resource", path);
    assert_eq!(captured_params["name"], "test");
    assert_eq!(captured_params["description"], "");
}

#[tokio::test]
async fn test_request_coerces_int64_params_when_schema_provided() {
    let mock_client = MockClient::default();

    let service = ConcreteTestService { client: &mock_client };
    let schemas = json!({
        "request_schema": {
            "kind": "object",
            "fields": {
                "amount": {"kind": "int64_string"},
            },
        },
    });
    service.public_request("post", "/v2/test", json!({"amount": 100, "currency": "usd"}), json!([]), Some(schemas)).await.unwrap();

    let (_, method, path, captured_params) = mock_client.once("request");
    assert_eq!("post", method);
    assert_eq!("/v2/test", path);
    assert_eq!(captured_params["amount"], "100");
    assert_eq!(captured_params["currency"], "usd");
}

#[tokio::test]
async fn test_request_does_not_coerce_without_schema() {
    let mock_client = MockClient::default();

    let service = ConcreteTestService { client: &mock_client };
    service.public_request("post", "/v2/test", json!({"amount": 100}), json!([]), None).await.unwrap();

    let (_, _, _, captured_params) = mock_client.once("request");
    assert_eq!(captured_params["amount"], Value::from(100));
}

#[tokio::test]
async fn test_request_collection_coerces_int64_params() {
    let mock_client = MockClient::default();

    let service = ConcreteTestService { client: &mock_client };
    let schemas = json!({
        "request_schema": {
            "kind": "object",
            "fields": {
                "limit": {"kind": "int64_string"},
            },
        },
    });
    service.public_request_collection("get", "/v2/test", json!({"limit": 50}), json!([]), Some(schemas)).await.unwrap();

    let (_, _, _, captured_params) = mock_client.once("requestCollection");
    assert_eq!(captured_params["limit"], "50");
}

#[tokio::test]
async fn test_request_search_result_coerces_int64_params() {
    let mock_client = MockClient::default();

    let service = ConcreteTestService { client: &mock_client };
    let schemas = json!({
        "request_schema": {
            "kind": "object",
            "fields": {
                "amount_gte": {"kind": "int64_string"},
            },
        },
    });
    service.public_request_search_result("get", "/v2/test", json!({"amount_gte": 1000}), json!([]), Some(schemas)).await.unwrap();

    let (_, _, _, captured_params) = mock_client.once("requestSearchResult");
    assert_eq!(captured_params["amount_gte"], "1000");
}
