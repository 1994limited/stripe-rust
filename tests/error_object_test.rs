//! Port of `tests/Stripe/ErrorObjectTest.php`.

mod common;
use common::TestHelper;
use stripe::{ErrorObject, StripeClass, json};

#[test]
fn test_default_values() {
    let _t = TestHelper::set_up();
    let error = ErrorObject::construct_from(json!([]), ());

    for key in ["charge", "code", "decline_code", "doc_url", "message", "param", "payment_intent", "payment_method", "setup_intent", "source", "type"] {
        // Defined (reading it logs no "undefined property" notice) and null.
        assert!(error.contains_key(key), "{key}");
        assert!(error.prop(key).is_null(), "{key}");
    }
}

#[test]
fn test_network_advice_code() {
    let _t = TestHelper::set_up();
    let error = ErrorObject::construct_from(json!({"type": "card_error", "network_advice_code": "02"}), ());

    assert_eq!(*error.prop("network_advice_code"), "02");
}
