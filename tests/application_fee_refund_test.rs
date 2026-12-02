//! Port of `tests/Stripe/ApplicationFeeRefundTest.php`.

mod common;
use common::TestHelper;
use stripe::{ApplicationFee, ApplicationFeeRefund};

const TEST_RESOURCE_ID: &str = "fr_123";
const TEST_FEE_ID: &str = "fee_123";

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = ApplicationFee::retrieve_refund(TEST_FEE_ID, TEST_RESOURCE_ID, (), ()).await.unwrap();
    resource.object_mut("metadata").unwrap().set("key", "value").unwrap();
    t.expects_request("post", &format!("/v1/application_fees/{}/refunds/{}", resource["fee"], resource["id"]));
    resource.save(()).await.unwrap();
    assert!(resource.is::<ApplicationFeeRefund>());
}
