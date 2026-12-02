# tests/Stripe/StripeTelemetryTest.php -> tests/stripe_telemetry_test.rs

All 4 PHP tests are ported.

- All tests: the PHPUnit mock of `ClientInterface` (`getMockBuilder(...)->setMethods(['request'])` with a `self::callback` argument matcher that captures the headers and `willReturn(...)`) is the local `HeaderCapturingClient`, a hand-written `ClientInterface` doing the same capture and returning the same canned response. `ApiRequestor::setHttpClient(null)` is `ApiRequestor::reset_http_clients()`.
- `testTelemetrySetIfEnabledGlobalInterface`: `new Customer('cus_xyz')` is `Customer::new_instance("cus_xyz", ())`.
