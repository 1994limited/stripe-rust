//! Port of `tests/Stripe/EphemeralKeyTest.php`.

mod common;
use common::TestHelper;
use stripe::{EphemeralKey, json};

#[tokio::test]
async fn test_is_creatable() {
    let t = TestHelper::set_up();
    t.expects_request_with("post", "/v1/ephemeral_keys", None, Some(["Stripe-Version: 2017-05-25"].into()), false, None);
    let resource = EphemeralKey::create(json!({"customer": "cus_123"}), json!({"stripe_version": "2017-05-25"})).await.unwrap();
    assert!(resource.is::<EphemeralKey>());
}

#[tokio::test]
async fn test_is_not_creatable_without_an_explicit_api_version() {
    let _t = TestHelper::set_up();
    let err = EphemeralKey::create(json!({"customer": "cus_123"}), ()).await.unwrap_err();
    assert!(err.is_invalid_argument(), "{err:?}");
}

#[tokio::test]
async fn test_is_deletable() {
    let t = TestHelper::set_up();
    let mut key = EphemeralKey::create(json!({"customer": "cus_123"}), json!({"stripe_version": "2017-05-25"})).await.unwrap();
    t.expects_request("delete", &format!("/v1/ephemeral_keys/{}", key["id"]));
    let resource = key.delete((), ()).await.unwrap();
    assert!(resource.is::<EphemeralKey>());
}
