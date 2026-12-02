# tests/Stripe/WebhookTest.php -> tests/webhook_test.rs

All 26 PHP tests are ported with the same assertions.

- All tests: PHP's optional arguments are spelled out: `Webhook::constructEvent(..., $tolerance = DEFAULT_TOLERANCE)` takes `Webhook::DEFAULT_TOLERANCE`, `WebhookSignature::verifyHeader(..., $tolerance = null)` takes `None`, `generateSignatureHeader(..., $timestamp = null)` takes `()`.
- `testInvalidPayloadMetadataFallsBackToExistingMessage`: one header contains the byte `\xFF`, which a Rust `&str` cannot hold; payloads and headers are accepted as bytes (`impl AsRef<[u8]>`) and the test builds its headers as `Vec<u8>`.
- `testBlankSecretRejected`: the data provider's 8 cases are looped over inside the one test.
- `testNullSecretRejected`: the `null` secret is `()`.
