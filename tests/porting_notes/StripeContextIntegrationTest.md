# tests/Stripe/StripeContextIntegrationTest.php -> tests/stripe_context_integration_test.rs

All 17 PHP tests are ported.

A `Value` cannot hold a `StripeContext`: `Value::from(context)` is the context's string form (the `Stripe-Context` header value), which is all `RequestOptions::parse` needs. `['stripe_context' => $context]` is therefore a map built with `Value::from(&context)` (helper `context_opts`).

- `testStripeClientWithStringContext`: `getStripeContext()` returns `null|string|StripeContext`; here it is `Option<StripeContextSetting>` (`String(..)` or `Context(..)`), so `assertSame('a/b/c', ...)` compares with `StripeContextSetting::String("a/b/c")`.
- `testStripeClientWithContextObject`: a client that hands the `StripeContext` object back is configured with `ClientConfig::new(json!({...})).stripe_context(context)` instead of putting the object in the config array; the assertion on `getSegments()` is unchanged.
- `testRequestOptionsUnsetsContext`, `testRequestOptionsUnsetsStringContext`: `assertNotContains('Stripe-Context: ', $merged->headers)` only looks at header *values*; the port keeps that check and additionally asserts that the `Stripe-Context` key is gone.
- `testEventNotificationParsing`, `testEventNotificationEmptyContext`: `$notification->context` is an `Option<StripeContext>`; `assertInstanceOf(StripeContext::class, ...)` is `context.as_ref().unwrap()` bound as a `&StripeContext`, `(string) $context` is `to_string()`.
- `testEventNotificationNoContext`, `testEventNotificationNullContext`: `assertNull($notification->context)` is `context.is_none()`.
