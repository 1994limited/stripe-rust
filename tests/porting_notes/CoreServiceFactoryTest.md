# tests/Stripe/Service/CoreServiceFactoryTest.php -> tests/service_core_service_factory_test.rs

Both PHP tests are ported.

- `testExposesPropertiesForServices`: the magic properties are typed accessor methods (`$factory->coupons` is `factory.coupons()`), so `assertInstanceOf` is checked by the compiler; the test additionally checks the dynamic lookup (`get_service("coupons")`, the port of `__get`/`getService`) returns the same classes.
- `testMultipleCallsReturnSameInstance`: stripe-php lazily creates one service object per factory. Here a service is a cheap handle (a clone of the `Arc`-backed client) created on each access, so `assertSame` is `assert_eq!`: two handles are equal when they are the same service of the same client instance. The test also checks the same service of a different client instance is not equal.
