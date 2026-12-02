# tests/Stripe/Exception/ApiErrorExceptionTest.php -> tests/exception_api_error_exception_test.rs

All 4 PHP tests are ported.

- All tests: `getMockForAbstractClass(ApiErrorException::class)` is an `ApiError` of kind `ApiErrorKind::UnknownApiError` (the abstract base class has no instances in either language). `$headers` is a `CaseInsensitiveArray`.
- `testGetMessageIncludesRequestId`: `getMessage()` is `e.get_message()` (the message with its `[request id]` prefix, as in PHP) and the assertion on it is unchanged. The Rust-facing `e.message()` / `Error::message()` return the message alone, with the request ID available as `request_id()`; the test asserts both forms.
- `testToString`: `(string) $e` is `e.to_php_string()`, and the three `contains` assertions are made on it unchanged. PHP's string form ends with the parent exception's class, message and stack trace; `to_php_string()` ends with `stripe::ApiError(<kind>): <message>`, then `Stack trace:` and the empty PHP trace `#0 {main}` (errors no longer capture a `std::backtrace::Backtrace`). `Display` (`e.to_string()`) is not the PHP string: it is the message on one line (`message` here), which the test also asserts.
