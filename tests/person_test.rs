//! Port of `tests/Stripe/PersonTest.php`.

mod common;
use common::TestHelper;
use stripe::{Account, Person, json};

const TEST_ACCOUNT_ID: &str = "acct_123";
const TEST_RESOURCE_ID: &str = "person_123";

#[tokio::test]
async fn test_has_correct_url() {
    let _t = TestHelper::set_up();
    let resource = Account::retrieve_person(TEST_ACCOUNT_ID, TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert_eq!(format!("/v1/accounts/{TEST_ACCOUNT_ID}/persons/{TEST_RESOURCE_ID}"), resource.instance_url().unwrap());
}

#[tokio::test]
async fn test_is_not_directly_retrievable() {
    let _t = TestHelper::set_up();
    let err = Person::retrieve(TEST_RESOURCE_ID, ()).await.unwrap_err();
    assert!(err.is_bad_method_call(), "{err:?}");
}

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = Account::retrieve_person(TEST_ACCOUNT_ID, TEST_RESOURCE_ID, (), ()).await.unwrap();
    resource.set("first_name", "value").unwrap();
    t.expects_request("post", &format!("/v1/accounts/{TEST_ACCOUNT_ID}/persons/{TEST_RESOURCE_ID}"));
    resource.save(()).await.unwrap();
    assert_eq!("stripe::Person", resource.class_name());
}

#[tokio::test]
async fn test_is_not_directly_updatable() {
    let _t = TestHelper::set_up();
    let err = Person::update(TEST_RESOURCE_ID, json!({"first_name": ["John"]}), ()).await.unwrap_err();
    assert!(err.is_bad_method_call(), "{err:?}");
}

#[tokio::test]
async fn test_is_deletable() {
    let t = TestHelper::set_up();
    let mut resource = Account::retrieve_person(TEST_ACCOUNT_ID, TEST_RESOURCE_ID, (), ()).await.unwrap();
    t.expects_request("delete", &format!("/v1/accounts/{TEST_ACCOUNT_ID}/persons/{TEST_RESOURCE_ID}"));
    resource.delete((), ()).await.unwrap();
    assert_eq!("stripe::Person", resource.class_name());
}
