# tests/Stripe/StripeEventNotificationHandlerTest.php -> tests/stripe_event_notification_handler_test.rs

All 40 PHP tests are ported.

Throughout:

- Callbacks are async in Rust: `Fn(notification, client) -> impl Future<Output = HandlerResult>` (`HandlerResult<bool>` for `preHandle`), so that a callback can await API calls. The PHP callbacks here do no I/O, so each port does its work synchronously and returns `ready(Ok(()))`. A registered callback receives the typed notification (`on_v1_billing_meter_error_report_triggered` takes `Fn(V1BillingMeterErrorReportTriggeredEventNotification, StripeClient)`); the fallback and `pre_handle` receive the base `EventNotification`.
- A PHP closure capturing by reference (`use (&$called, &$receivedEvent)`) captures clones of `Arc<Mutex<_>>` cells (the local `Shared<T>`); the assertions read the cells after `handle()`.
- `setUpFixture()` is `set_up_fixture()`, called first in every test; it returns the `TestHelper` guard, the client and the handler (`$this->client`, `$this->handler`). The registration methods take `&mut self`, `handle()` takes `&self`.
- `handle()` is `async` and returns `HandlerResult` (`Result<(), Box<dyn Error + Send + Sync>>`): a library failure is a boxed `stripe::Error`, a failure of a callback is the callback's own error.
- `assertInstanceOf(Events\X::class, $event)` is `event.is::<X>()` (for a registered callback it is also the closure's parameter type). `assertInstanceOf(StripeClient::class, $client)` and `assertInstanceOf(UnhandledNotificationDetails::class, $info)` are the static types of the received values.
- `$client->getStripeContext()` is an `Option<StripeContextSetting>`; the helper `stripe_context()` gives PHP's `null|string` view of it.
- `WebhookTest::generateHeader(['payload' => ..., 'secret' => ...])` is `WebhookSignature::generate_signature_header(payload, secret, ())`, which builds the same `t=<now>,v1=<signature>` header.
- `expectException` + `compatExpectExceptionMessageMatches('/literal/')` is an assertion on the returned `Err`: its kind, and `message().contains(literal)`.

Per test:

- `testStripeContextRestoredAfterHandlerError`, `testPreHandleThrowingPropagatesAndPreventsHandler`: `throw new \RuntimeException(...)` is `Err(RuntimeException(...))`, a local error type; `expectException(\RuntimeException::class)` + message is `err.downcast_ref::<RuntimeException>()` + `to_string()`. The `try { ... } finally { assertions }` block is the assertions placed after the awaited `handle()`.
- `testFallbackAcceptsTheDocumentedNotificationType`: PHP checks at call time that a fallback typed `(EventNotification, StripeClient, UnhandledNotificationDetails)` accepts both a known and an unknown notification. In Rust that signature is the only one the fallback can have (checked at compile time); the test annotates the closure parameters explicitly and keeps all the runtime assertions.
- `testValidatesWebhookSignature`: `expectException(SignatureVerificationException::class)` is `err.downcast_ref::<stripe::Error>().unwrap().is_signature_verification()`.
- `testRegisteredEventTypesEmpty`, `...Single`, `...MultipleAlphabetized`: `getRegisteredHandlers()` returns a `Vec<String>`.
- `testWithoutVerificationHandleAcceptsOnlyThePayload`: PHP uses `ReflectionMethod` to assert that `handle` has exactly one parameter named `payload`. There is no reflection, and a Rust call with an extra argument does not compile, so the guarantee is the signature itself: the test passes `handle` where a function of exactly (handler, payload) is required, then calls it. The parameter name cannot be asserted.
- `testWithoutVerificationStaticFactory`, `testWithoutVerificationClientFactory`: `assertInstanceOf(StripeEventNotificationHandlerWithoutVerification::class, $handler)` is the annotated type of the returned value.
- `testConstructorRejectsEmptySecret`: the constructor returns `Result`; the test asserts on its `Err`.
- `testCannotRegisterDuplicatePreHandle`: PHP only expects the exception class; so does the port (`is_invalid_argument()`).
