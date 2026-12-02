//! Port of `tests/Stripe/SourceTest.php`.

mod common;
use common::TestHelper;
use stripe::{Source, SourceTransaction, StripeClass, json};

const TEST_RESOURCE_ID: &str = "src_123";

#[tokio::test]
async fn test_is_retrievable() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/sources/{TEST_RESOURCE_ID}"));
    let resource = Source::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    assert!(resource.is::<Source>());
}

#[tokio::test]
async fn test_is_creatable() {
    let t = TestHelper::set_up();
    t.expects_request("post", "/v1/sources");
    let resource = Source::create(json!({"type": "card"}), ()).await.unwrap();
    assert!(resource.is::<Source>());
}

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = Source::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    resource.object_mut("metadata").unwrap().set("key", "value").unwrap();
    t.expects_request("post", &format!("/v1/sources/{}", resource["id"]));
    resource.save(()).await.unwrap();
    assert!(resource.is::<Source>());
}

#[tokio::test]
async fn test_is_updatable() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/sources/{TEST_RESOURCE_ID}"));
    let resource = Source::update(TEST_RESOURCE_ID, json!({"metadata": {"key": "value"}}), ()).await.unwrap();
    assert!(resource.is::<Source>());
}

#[tokio::test]
async fn test_can_save_card_expiry_date() {
    let t = TestHelper::set_up();
    let mut response = json!({
        "id": "src_foo",
        "object": "source",
        "card": {
            "exp_month": 8,
            "exp_year": 2019,
        },
    });
    let mut source = Source::construct_from(response.clone(), ());

    response["card"]["exp_month"] = json!(12);
    response["card"]["exp_year"] = json!(2022);
    t.stub_request(
        "POST",
        "/v1/sources/src_foo",
        Some(json!({"card": {"exp_month": 12, "exp_year": 2022}}).into()),
        None,
        false,
        response,
        200,
        None,
    );

    let card = source.object_mut("card").unwrap();
    card.set("exp_month", 12).unwrap();
    card.set("exp_year", 2022).unwrap();
    source.save(()).await.unwrap();

    assert_eq!(source["card"]["exp_month"], 12);
    assert_eq!(source["card"]["exp_year"], 2022);
}

#[tokio::test]
async fn test_is_detachable_when_attached() {
    let t = TestHelper::set_up();
    let mut resource = Source::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    resource.set("customer", "cus_123").unwrap();
    t.expects_request("delete", &format!("/v1/customers/cus_123/sources/{}", resource["id"]));
    resource.detach((), ()).await.unwrap();
    assert!(resource.is::<Source>());
}

#[tokio::test]
async fn test_is_not_detachable_when_unattached() {
    let _t = TestHelper::set_up();
    let mut resource = Source::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    let err = resource.detach((), ()).await.unwrap_err();
    assert!(err.is_unexpected_value(), "{err:?}");
}

#[tokio::test]
async fn test_can_list_source_transactions_deprecated() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/sources/{TEST_RESOURCE_ID}/source_transactions"));
    let resources = Source::all_source_transactions(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
    assert!(resources["data"][0].as_object().unwrap().is::<SourceTransaction>());
}

#[tokio::test]
async fn test_can_list_source_transactions() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/sources/{TEST_RESOURCE_ID}/source_transactions"));
    let resources = Source::all_source_transactions(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
    assert!(resources["data"][0].as_object().unwrap().is::<SourceTransaction>());
}

#[tokio::test]
async fn test_can_verify() {
    let t = TestHelper::set_up();
    let mut resource = Source::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.expects_request("post", &format!("/v1/sources/{}/verify", resource["id"]));
    resource.verify(json!({"values": [32, 45]}), ()).await.unwrap();
    assert!(resource.is::<Source>());
}
