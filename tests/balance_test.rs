//! Port of `tests/Stripe/BalanceTest.php`.

mod common;
use common::TestHelper;
use stripe::Balance;

#[tokio::test]
async fn test_is_retrievable() {
    let t = TestHelper::set_up();
    t.expects_request("get", "/v1/balance");
    let resource = Balance::retrieve(()).await.unwrap();
    assert!(resource.is::<Balance>());
}
