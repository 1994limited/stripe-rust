//! Port of `tests/Stripe/OAuthErrorObjectTest.php`.

mod common;
use common::TestHelper;
use stripe::{OAuthErrorObject, StripeClass, json};

#[test]
fn test_default_values() {
    let _t = TestHelper::set_up();
    let error = OAuthErrorObject::construct_from(json!([]), ());

    for key in ["error", "error_description"] {
        assert!(error.contains_key(key), "{key}");
        assert!(error.prop(key).is_null(), "{key}");
    }
}
