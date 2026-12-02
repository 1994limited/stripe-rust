//! Port of `tests/Stripe/CardTest.php`.

mod common;
use common::TestHelper;
use stripe::{Card, Map, RequestOptions, StripeClass, Value, json};

const TEST_RESOURCE_ID: &str = "card_123";

/// Because of the wildcard nature of sources, stripe-mock cannot currently
/// reliably return sources of a given type, so we create a fixture manually.
fn create_fixture(params: impl Into<Value>) -> Card {
    // if (empty($params)) { $params['customer'] = 'cus_123'; }
    let mut values = match params.into() {
        Value::Map(m) if !m.is_empty() => m,
        _ => Map::from_iter([("customer".to_string(), Value::from("cus_123"))]),
    };
    let base: Value = json!({
        "id": TEST_RESOURCE_ID,
        "object": "card",
        "metadata": [],
    })
    .into();
    // array_merge($params, $base)
    values.extend(base.as_map().unwrap().clone());

    Card::construct_from(values, RequestOptions::default())
}

#[test]
fn test_has_correct_url_for_customer() {
    let _t = TestHelper::set_up();
    let resource = create_fixture(json!({"customer": "cus_123"}));
    assert_eq!(format!("/v1/customers/cus_123/sources/{TEST_RESOURCE_ID}"), resource.instance_url().unwrap());
}

#[test]
fn test_has_correct_url_for_account() {
    let _t = TestHelper::set_up();
    let resource = create_fixture(json!({"account": "acct_123"}));
    assert_eq!(format!("/v1/accounts/acct_123/external_accounts/{TEST_RESOURCE_ID}"), resource.instance_url().unwrap());
}

#[tokio::test]
async fn test_is_not_directly_retrievable() {
    let _t = TestHelper::set_up();
    let err = Card::retrieve(TEST_RESOURCE_ID, ()).await.unwrap_err();
    assert!(err.is_bad_method_call(), "{err:?}");
}

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = create_fixture(());
    resource.object_mut("metadata").unwrap().set("key", "value").unwrap();
    t.expects_request("post", &format!("/v1/customers/cus_123/sources/{TEST_RESOURCE_ID}"));
    resource.save(()).await.unwrap();
    assert_eq!("stripe::Card", resource.class_name());
}

#[tokio::test]
async fn test_is_not_directly_updatable() {
    let _t = TestHelper::set_up();
    let err = Card::update(TEST_RESOURCE_ID, json!({"metadata": {"key": "value"}}), ()).await.unwrap_err();
    assert!(err.is_bad_method_call(), "{err:?}");
}

#[tokio::test]
async fn test_is_deletable() {
    let t = TestHelper::set_up();
    let mut resource = create_fixture(());
    t.expects_request("delete", &format!("/v1/customers/cus_123/sources/{TEST_RESOURCE_ID}"));
    resource.delete((), ()).await.unwrap();
    assert_eq!("stripe::Card", resource.class_name());
}
