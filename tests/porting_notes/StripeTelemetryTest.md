# tests/Stripe/StripeTelemetryTest.php -> tests/stripe_telemetry_test.rs

All 4 PHP tests are ported.

- All tests: the PHPUnit mock of `ClientInterface` (`getMockBuilder(...)->setMethods(['request'])` with a `self::callback` argument matcher that captures the headers and `willReturn(...)`) is the local `HeaderCapturingClient`, a hand-written `ClientInterface` doing the same capture and returning the same canned response. `ApiRequestor::setHttpClient(null)` is `ApiRequestor::reset_http_clients()`.
- `testTelemetrySetIfEnabledGlobalInterface`: `new Customer('cus_xyz')` is `Customer::new_instance("cus_xyz", ())`.
- `testTelemetrySetIfEnabledStripeClient` and its root-accessor twin: the stub answers `customers.create` with a customer (`{"id": "cus_123", "object": "customer"}`) instead of the canned list. A service method checks the class of what it returns, so a list where a `Customer` is expected is an `UnexpectedValue` error here; PHP returns the `Collection` unchecked. The assertions are unchanged.
