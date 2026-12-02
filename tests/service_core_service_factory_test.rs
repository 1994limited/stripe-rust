//! Port of `tests/Stripe/Service/CoreServiceFactoryTest.php`.

mod common;
use common::mock_url;
use stripe::service::issuing::IssuingServiceFactory;
use stripe::service::{CoreServiceFactory, CouponService};
use stripe::{StripeClient, json};

/// `setUpService`.
fn fixture() -> (StripeClient, CoreServiceFactory) {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url()})).unwrap();
    let service_factory = CoreServiceFactory::new(&client);
    (client, service_factory)
}

#[test]
fn test_exposes_properties_for_services() {
    let (_client, service_factory) = fixture();
    // The accessors are statically typed...
    let _: CouponService = service_factory.coupons();
    let _: IssuingServiceFactory = service_factory.issuing();
    // ...and the dynamic lookup (`__get`) returns the same classes.
    assert!(service_factory.get_service("coupons").unwrap().is::<CouponService>());
    assert!(service_factory.get_service("issuing").unwrap().is::<IssuingServiceFactory>());
}

#[test]
fn test_multiple_calls_return_same_instance() {
    let (client, service_factory) = fixture();
    let service = service_factory.coupons();
    assert_eq!(service, service_factory.coupons());

    // The same service of another client instance is a different instance.
    let other_client = StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url()})).unwrap();
    assert_ne!(service, CoreServiceFactory::new(&other_client).coupons());
    assert_eq!(service, CouponService::new(&client));
}
