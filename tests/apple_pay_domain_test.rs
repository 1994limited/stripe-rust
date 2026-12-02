//! Port of `tests/Stripe/ApplePayDomainTest.php`.

mod common;
use common::TestHelper;
use stripe::{ApplePayDomain, json};

const TEST_RESOURCE_ID: &str = "apwc_123";

#[tokio::test]
async fn test_is_listable() {
    let t = TestHelper::set_up();
    t.expects_request("get", "/v1/apple_pay/domains");
    let resources = ApplePayDomain::all((), ()).await.unwrap();
    assert!(resources["data"].is_array());
    assert!(resources["data"][0].as_object().unwrap().is::<ApplePayDomain>());
}

#[tokio::test]
async fn test_is_retrievable() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/apple_pay/domains/{TEST_RESOURCE_ID}"));
    let resource = ApplePayDomain::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    assert!(resource.is::<ApplePayDomain>());
}

#[tokio::test]
async fn test_is_creatable() {
    let t = TestHelper::set_up();
    t.expects_request("post", "/v1/apple_pay/domains");
    let resource = ApplePayDomain::create(json!({"domain_name": "domain"}), ()).await.unwrap();
    assert!(resource.is::<ApplePayDomain>());
}

#[tokio::test]
async fn test_is_deletable() {
    let t = TestHelper::set_up();
    let mut resource = ApplePayDomain::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.expects_request("delete", &format!("/v1/apple_pay/domains/{}", resource["id"]));
    resource.delete((), ()).await.unwrap();
    assert!(resource.is::<ApplePayDomain>());
}
