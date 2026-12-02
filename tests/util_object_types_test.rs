//! Port of `tests/Stripe/Util/ObjectTypesTest.php`.

mod common;
use common::TestHelper;
use stripe::generated::object_types;
use stripe::{Charge, StripeClass, checkout};

#[test]
fn test_mapping() {
    let _t = TestHelper::set_up();
    assert!(std::ptr::eq(object_types::mapping("charge").unwrap(), Charge::CLASS));
    assert!(std::ptr::eq(object_types::mapping("checkout.session").unwrap(), checkout::Session::CLASS));
    assert_eq!(object_types::mapping("charge").unwrap().name, "stripe::Charge");
    assert_eq!(object_types::mapping("checkout.session").unwrap().name, "stripe::checkout::Session");
}
