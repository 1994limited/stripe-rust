# tests/Stripe/StripeContextTest.php -> tests/stripe_context_test.rs

All 16 PHP tests are ported with the same assertions.

- `testDefaultConstructor`, `testConstructorWithNullSegments`: `new StripeContext()` is `StripeContext::new(())`, `new StripeContext(null)` is `StripeContext::new(None)`.
- `testPushNullThrowsException`: `push(null)` is `push(())`; PHP's SPL `\InvalidArgumentException` is `Error::InvalidArgument` (the port has a single invalid-argument error).
- `testPush`, `testPopWithSegments`, `testContextImmutability`: `assertNotSame` (object identity) is an address comparison; `push`/`pop` return new values by construction.
