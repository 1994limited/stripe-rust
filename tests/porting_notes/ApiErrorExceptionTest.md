# tests/Stripe/Exception/ApiErrorExceptionTest.php -> tests/exception_api_error_exception_test.rs

All 4 PHP tests are ported.

- All tests: `getMockForAbstractClass(ApiErrorException::class)` is an `ApiError` of kind `ApiErrorKind::UnknownApiError` (the abstract base class has no instances in either language). `$headers` is a `CaseInsensitiveArray`.
- `testToString`: `(string) $e` is `e.to_string()`. PHP's string form ends with the parent exception's class, message and stack trace; the Rust `Display` ends with `stripe::ApiError(<kind>): <message>`, then `Stack trace:` and the `std::backtrace::Backtrace` captured when the error was created (which reads `disabled backtrace` unless `RUST_BACKTRACE` is set). The three `contains` assertions are unchanged.
