//! Port of `tests/Stripe/StripeTest.php`.

mod common;
use common::TestHelper;
use stripe::Stripe;

/// The `@before`/`@after` hooks: saves and restores `Stripe::$caBundlePath`.
struct RestoreCaBundlePath(Option<String>);
impl Drop for RestoreCaBundlePath {
    fn drop(&mut self) {
        Stripe::set_ca_bundle_path(self.0.take());
    }
}

#[test]
fn test_ca_bundle_path_accessors() {
    let _t = TestHelper::set_up();
    let _orig = RestoreCaBundlePath(Stripe::get_ca_bundle_path());

    Stripe::set_ca_bundle_path("path/to/ca/bundle");
    assert_eq!(Stripe::get_ca_bundle_path().as_deref(), Some("path/to/ca/bundle"));
}
