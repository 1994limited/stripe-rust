//! Port of `tests/Stripe/TransferReversalTest.php`.

mod common;
use common::TestHelper;
use stripe::{Transfer, TransferReversal};

const TEST_RESOURCE_ID: &str = "trr_123";
const TEST_TRANSFER_ID: &str = "tr_123";

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = Transfer::retrieve_reversal(TEST_TRANSFER_ID, TEST_RESOURCE_ID, (), ()).await.unwrap();
    resource.object_mut("metadata").unwrap().set("key", "value").unwrap();
    t.expects_request("post", &format!("/v1/transfers/{}/reversals/{}", resource["transfer"], resource["id"]));
    resource.save(()).await.unwrap();
    assert!(resource.is::<TransferReversal>());
}
