//! Port of `tests/Stripe/CapabilityTest.php`.

mod common;
use common::TestHelper;
use stripe::{Account, Capability, json};

const TEST_ACCOUNT_ID: &str = "acct_123";
const TEST_RESOURCE_ID: &str = "acap_123";

#[tokio::test]
async fn test_has_correct_url() {
    let _t = TestHelper::set_up();
    let resource = Account::retrieve_capability(TEST_ACCOUNT_ID, TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert_eq!(format!("/v1/accounts/{TEST_ACCOUNT_ID}/capabilities/{TEST_RESOURCE_ID}"), resource.instance_url().unwrap());
}

#[tokio::test]
async fn test_is_not_directly_retrievable() {
    let _t = TestHelper::set_up();
    let err = Capability::retrieve(TEST_RESOURCE_ID, ()).await.unwrap_err();
    assert!(err.is_bad_method_call(), "{err:?}");
}

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = Account::retrieve_capability(TEST_ACCOUNT_ID, TEST_RESOURCE_ID, (), ()).await.unwrap();
    resource.set("requested", true).unwrap();
    t.expects_request("post", &format!("/v1/accounts/{TEST_ACCOUNT_ID}/capabilities/{TEST_RESOURCE_ID}"));
    resource.save(()).await.unwrap();
    assert!(resource.is::<Capability>());
}

#[tokio::test]
async fn test_is_not_directly_updatable() {
    let _t = TestHelper::set_up();
    let err = Capability::update(TEST_RESOURCE_ID, json!({"requested": true}), ()).await.unwrap_err();
    assert!(err.is_bad_method_call(), "{err:?}");
}
