//! Port of `tests/Stripe/Exception/SignatureVerificationExceptionTest.php`.

mod common;
use common::TestHelper;
use stripe::SignatureVerificationError;

#[test]
fn test_getters() {
    let _t = TestHelper::set_up();
    let e = SignatureVerificationError::factory("message", Some("payload"), Some("sig_header"));
    assert_eq!(e.get_message(), "message");
    assert_eq!(e.get_http_body(), Some("payload"));
    assert_eq!(e.get_sig_header(), Some("sig_header"));
}
