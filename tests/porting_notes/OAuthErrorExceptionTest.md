# tests/Stripe/Exception/OAuth/OAuthErrorExceptionTest.php -> tests/exception_oauth_oauth_error_exception_test.rs

All 4 PHP tests are ported with the same assertions.

- `testToString`: `(string) $e` is `e.to_php_string()` (stripe-php's `__toString()` format); `Display` is the message on one line, which the test also asserts.

- All tests: `getMockForAbstractClass(OAuthErrorException::class)` is an `ApiError` of kind `ApiErrorKind::OAuthUnknownOAuthError` (the abstract base class has no instances in either language).
