//! Port of `tests/Stripe/ApiResourceTest.php`.

mod common;
use common::TestHelper;
use stripe::http_client::ReadBodyChunk;
use stripe::events::V1ProductUpdatedEvent;
use stripe::v2;
use stripe::{ApiErrorKind, ApiRequestor, ClassMeta, Customer, Opts, RequestOptions, Result, Stripe, StripeClass, StripeObject, Value, api_resource, json, stripe_class};

// Fake resource that calls GET /v1/coupons/{coupon} but using
// _requestStream to test the _requestStream interface.
static FOO_RESOURCE: ClassMeta = ClassMeta { name: "stripe::FooResource", object_name: Some("coupon"), parents: &["stripe::ApiResource", "stripe::StripeObject"], is_api_resource: true, ..ClassMeta::DEFAULT };
stripe_class!(FooResource, &FOO_RESOURCE);

impl FooResource {
    /// `use ApiOperations\Retrieve;`
    async fn retrieve(id: impl Into<Value>, opts: impl Into<Opts>) -> Result<Self> {
        api_resource::retrieve(Self::CLASS, id.into(), opts).await.map(Self::from_object)
    }

    async fn pdf(&mut self, read_body_chunk: ReadBodyChunk<'_>, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<&mut Self> {
        let url = api_resource::instance_url(&self.0)?;
        api_resource::instance_request_stream(&mut self.0, "get", &url, read_body_chunk, params.into(), opts, &[]).await?;

        Ok(self)
    }
}

/// `$this->clientMock->expects(self::never())->method('request')`: installs
/// the mocks without any expectation, so any request fails the test.
fn expect_no_requests(t: &TestHelper) {
    ApiRequestor::set_http_client(t.client_mock.clone());
    ApiRequestor::set_streaming_http_client(t.streaming_client_mock.clone());
}

fn assert_no_requests(t: &TestHelper) {
    assert_eq!(*t.client_mock.calls.lock().unwrap(), 0);
    assert_eq!(*t.streaming_client_mock.calls.lock().unwrap(), 0);
}

/// `unserialize(serialize($resource))`.
fn restore<T: StripeClass>(resource: T) -> T {
    T::from_object(resource.as_object().to_serialized_form())
}

/// `assertStringNotContainsString($secret, serialize($obj))`.
fn assert_serialized_form_does_not_contain(obj: &StripeObject, secret: &str) {
    fn api_keys(obj: &StripeObject, out: &mut Vec<Option<String>>) {
        fn walk(v: &Value, out: &mut Vec<Option<String>>) {
            match v {
                Value::Object(o) => api_keys(o, out),
                Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
                Value::Map(m) => m.values().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        out.push(obj.opts().api_key.clone());
        obj.values().into_iter().for_each(|v| walk(v, out));
        obj.original_values().values().for_each(|v| walk(v, out));
    }
    let serialized = obj.to_serialized_form();
    let mut keys = vec![];
    api_keys(&serialized, &mut keys);
    assert!(!keys.contains(&Some(secret.to_string())));
    assert!(!format!("{serialized:?} {:?}", serialized.opts()).contains(secret));
}

#[tokio::test]
async fn test_restored_resource_requires_authentication() {
    let t = TestHelper::set_up();
    Stripe::set_api_key(());
    let mut customer = restore(Customer::construct_from(json!({"id": "test_customer", "object": "customer"}), "serialization_test_secret"));
    expect_no_requests(&t);

    let err = customer.refresh().await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
    assert_no_requests(&t);
}

#[tokio::test]
async fn test_restored_resource_rejects_per_call_api_key() {
    let t = TestHelper::set_up();
    let mut customer = restore(Customer::construct_from(json!({"id": "test_customer", "object": "customer"}), "producer_test_secret"));
    Stripe::set_api_key("global_test_secret");
    expect_no_requests(&t);

    let err = customer.delete((), json!({"api_key": "per_call_test_secret"})).await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
    assert!(err.message().contains("reattachApiKey"), "{}", err.message());
    assert_no_requests(&t);
}

#[tokio::test]
async fn test_restored_streaming_resource_requires_reattachment() {
    let t = TestHelper::set_up();
    let mut resource = restore(FooResource::new_instance("coupon_id", "producer_test_secret").unwrap());
    expect_no_requests(&t);

    let err = resource.pdf(&mut |_chunk| {}, (), json!({"api_key": "per_call_test_secret"})).await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
    assert!(err.message().contains("reattachApiKey"), "{}", err.message());
    assert_no_requests(&t);
}

#[tokio::test]
async fn test_requestor_rejects_serialization_placeholder() {
    // provideRequestorRejectsSerializationPlaceholderCases
    for streaming in [false, true] {
        let t = TestHelper::set_up();
        expect_no_requests(&t);
        let requestor = ApiRequestor::new(Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT.to_string()), None, None);

        let err = if streaming {
            requestor.request_stream("get", "/v1/customers/cus_123", &mut |_chunk| {}, None, None, "v1", &[], None).await.unwrap_err()
        } else {
            requestor.request("get", "/v1/customers/cus_123", None, None, "v1", &[], None).await.map(|_| ()).unwrap_err()
        };
        assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
        assert!(err.message().contains("reattachApiKey"), "{}", err.message());
        assert_no_requests(&t);
    }
}

#[tokio::test]
async fn test_restored_event_requires_reattachment() {
    let t = TestHelper::set_up();
    let event = V1ProductUpdatedEvent::construct_from(
        json!({
            "id": "evt_123", "object": "v2.core.event", "context": "acct_child",
            "related_object": {"id": "prod_123", "type": "product", "url": "/v1/products/prod_123"},
        }),
        "producer_test_secret",
    );
    let mut restored = restore(event);
    expect_no_requests(&t);

    let err = restored.fetch_related_object().await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
    assert!(err.message().contains("reattachApiKey"), "{}", err.message());
    assert_no_requests(&t);
}

#[tokio::test]
async fn test_reattached_v2_search_result_paginates() {
    let t = TestHelper::set_up();
    let mut result = <v2::SearchResult>::construct_from_with_api_mode(
        json!({
            "object": "v2.search_result", "data": [{"id": "one"}],
            "next_page_url": "/v2/widgets/search?page=2", "total_count": 2,
        }),
        json!({"api_key": "producer_test_secret", "stripe_context": "acct_child"}),
        "v2",
    );
    result.set_filters(json!({"query": "widgets"}));
    let mut restored = restore(result);
    restored.reattach_api_key("worker_test_secret").unwrap();
    t.stub_request(
        "POST",
        "/v2/widgets/search?page=2",
        Some(json!({"query": "widgets"}).into()),
        Some(["Authorization: Bearer worker_test_secret", "Stripe-Context: acct_child"].into()),
        false,
        json!({
            "object": "v2.search_result", "data": [{"id": "two"}],
            "next_page_url": null, "total_count": 2,
        }),
        200,
        None,
    );
    let mut ids = vec![];
    let mut pager = restored.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        ids.push(item["id"].to_string());
    }
    assert_eq!(ids, ["one", "two"]);
}

#[tokio::test]
async fn test_reattached_event_fetches_related_object() {
    let t = TestHelper::set_up();
    let event = V1ProductUpdatedEvent::construct_from(
        json!({
            "id": "evt_123", "object": "v2.core.event", "context": "acct_child",
            "related_object": {"id": "prod_123", "type": "product", "url": "/v1/products/prod_123"},
        }),
        "producer_test_secret",
    );
    let mut restored = restore(event);
    restored.reattach_api_key("worker_test_secret").unwrap();
    t.stub_request(
        "GET",
        "/v1/products/prod_123",
        Some(json!([]).into()),
        Some(["Authorization: Bearer worker_test_secret", "Stripe-Context: acct_child", "Stripe-Request-Trigger: event=evt_123"].into()),
        false,
        json!({"id": "prod_123", "object": "product"}),
        200,
        None,
    );
    assert_eq!(*restored.fetch_related_object().await.unwrap().prop("id"), "prod_123");
}

#[tokio::test]
async fn test_restored_resource_refresh_uses_reattached_api_key() {
    // provideRestoredResourceRefreshUsesReattachedApiKeyCases
    for global_api_key in [None, Some("different_global_test_secret")] {
        let t = TestHelper::set_up();
        let mut customer = restored_customer();
        Stripe::set_api_key(global_api_key);
        t.stub_request(
            "GET",
            "/v1/customers/test_customer",
            Some(json!([]).into()),
            Some(["Authorization: Bearer per_call_test_secret", "Stripe-Account: test_account"].into()),
            false,
            json!({"id": "test_customer", "object": "customer", "description": "refreshed"}),
            200,
            None,
        );

        let this: *const Customer = &customer;
        let returned: *const Customer = customer.refresh().await.unwrap();
        assert!(std::ptr::eq(this, returned));
        assert_eq!(*customer.prop("description"), "refreshed");
        assert_eq!(Stripe::get_api_key().as_deref(), global_api_key);
        assert_serialized_form_does_not_contain(&customer, "per_call_test_secret");
    }
}

#[tokio::test]
async fn test_restored_resource_save_uses_per_call_api_key() {
    let t = TestHelper::set_up();
    let mut customer = restored_customer();
    Stripe::set_api_key(());
    customer.set("description", "changed").unwrap();
    t.stub_request(
        "POST",
        "/v1/customers/test_customer",
        Some(json!({"description": "changed"}).into()),
        Some(["Authorization: Bearer per_call_test_secret", "Stripe-Account: test_account"].into()),
        false,
        json!({"id": "test_customer", "object": "customer", "description": "changed"}),
        200,
        None,
    );

    customer.save(json!({"api_key": "per_call_test_secret"})).await.unwrap();
}

#[tokio::test]
async fn test_restored_resource_delete_uses_per_call_api_key() {
    let t = TestHelper::set_up();
    let mut customer = restored_customer();
    Stripe::set_api_key(());
    t.stub_request(
        "DELETE",
        "/v1/customers/test_customer",
        Some(json!([]).into()),
        Some(["Authorization: Bearer per_call_test_secret", "Stripe-Account: test_account"].into()),
        false,
        json!({"id": "test_customer", "object": "customer", "deleted": true}),
        200,
        None,
    );

    customer.delete((), json!({"api_key": "per_call_test_secret"})).await.unwrap();
    assert!(customer.is_deleted());
}

#[tokio::test]
async fn test_restored_resource_rejects_global_fallback() {
    let t = TestHelper::set_up();
    let mut customer = restore(Customer::construct_from(json!({"id": "test_customer", "object": "customer"}), "serialization_test_secret"));
    Stripe::set_api_key("global_test_secret");
    expect_no_requests(&t);

    let err = customer.refresh().await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
    assert!(err.message().contains("reattachApiKey"), "{}", err.message());
    assert_no_requests(&t);
}

#[tokio::test]
async fn test_explicit_per_call_key_overrides_resource_key() {
    let t = TestHelper::set_up();
    Stripe::set_api_key(());
    let mut customer = Customer::construct_from(json!({"id": "test_customer", "object": "customer"}), "resource_test_secret");
    customer.set("description", "changed").unwrap();
    t.stub_request(
        "POST",
        "/v1/customers/test_customer",
        Some(json!({"description": "changed"}).into()),
        Some(["Authorization: Bearer per_call_test_secret"].into()),
        false,
        json!({
            "id": "test_customer",
            "object": "customer",
            "description": "changed",
        }),
        200,
        None,
    );

    customer.save(json!({"api_key": "per_call_test_secret"})).await.unwrap();
}

fn restored_customer() -> Customer {
    let mut customer = restore(Customer::construct_from(
        json!({"id": "test_customer", "object": "customer"}),
        json!({
            "api_key": "serialization_test_secret",
            "stripe_account": "test_account",
        }),
    ));
    customer.reattach_api_key("per_call_test_secret").unwrap();

    customer
}

#[tokio::test]
async fn test_request_streaming() {
    let _t = TestHelper::set_up();
    let mut foo = FooResource::retrieve("foo", ()).await.unwrap();
    let mut body = Vec::new();
    let mut read_body_chunk = |chunk: &[u8]| {
        body.extend_from_slice(chunk);
    };

    foo.pdf(&mut read_body_chunk, (), ()).await.unwrap();

    let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(parsed["object"], "coupon");
}
