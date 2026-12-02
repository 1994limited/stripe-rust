mod common;
use common::TestHelper;
use stripe::{BaseStripeClient, StripeObject, Value, api_resource, json};

static CUSTOMER: stripe::ClassMeta =
    stripe::ClassMeta { name: "stripe::Customer", object_name: Some("customer"), parents: &["stripe::ApiResource", "stripe::StripeObject"], is_api_resource: true, ..stripe::ClassMeta::DEFAULT };

#[tokio::test]
async fn client_request_hits_stripe_mock() {
    let t = TestHelper::set_up();
    let client = BaseStripeClient::new(json!({"api_key": "sk_test_123", "api_base": common::mock_url()})).unwrap();
    t.expects_request("post", "/v1/customers");
    let obj = client.request("post", "/v1/customers", Value::from(json!({"email": "a@example.com", "metadata": {"k": "v"}})), ()).await.unwrap();
    assert!(obj["id"].is_string());
    assert_eq!(obj["object"], "customer");
}

#[tokio::test]
async fn static_api_retrieve_and_save() {
    let t = TestHelper::set_up();
    t.expects_request("get", "/v1/customers/cus_123");
    let mut c: StripeObject = api_resource::retrieve(&CUSTOMER, "cus_123".into(), ()).await.unwrap();
    assert_eq!(c.class_name(), "stripe::Customer");
    c.set("name", "Jenny").unwrap();
    t.expects_request("post", "/v1/customers/cus_123");
    api_resource::save(&mut c, ()).await.unwrap();
}

#[tokio::test]
async fn stub_and_error() {
    let t = TestHelper::set_up();
    t.stub_request("get", "/v1/customers/cus_x", None, None, false, json!({"error": {"message": "nope", "type": "invalid_request_error", "param": "id"}}), 404, None);
    let err = api_resource::retrieve(&CUSTOMER, "cus_x".into(), ()).await.unwrap_err();
    assert!(err.is_api(stripe::ApiErrorKind::InvalidRequest));
    assert_eq!(err.as_api().unwrap().get_stripe_param(), Some("id"));
    assert_eq!(err.message(), "nope");
}
