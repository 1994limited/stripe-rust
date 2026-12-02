# tests/Stripe/Exception/OAuth/OAuthErrorExceptionTest.php -> tests/exception_oauth_oauth_error_exception_test.rs

All 4 PHP tests are ported with the same assertions.

- All tests: `getMockForAbstractClass(OAuthErrorException::class)` is an `ApiError` of kind `ApiErrorKind::OAuthUnknownOAuthError` (the abstract base class has no instances in either language).
