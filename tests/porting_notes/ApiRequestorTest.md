# tests/Stripe/ApiRequestorTest.php -> tests/api_requestor_test.rs

58 of the 59 PHP tests are ported; 1 is blocked on code that is not ported yet (see the end).

Throughout: reflection on private methods (`_encodeObjects`, `_defaultHeaders`, `_isDisabled`, `_detectAIAgent`, `_maybeEmitStripeNotice`, `validatePath`, `assertNoHeaderInjection`) is a direct call of the public Rust function. `putenv()` is `std::env::set_var` / `remove_var` (restored by a guard). `$this->clientMock->expects(self::never())->method('request')` installs the `TestHelper` mock without expectations (any request panics) and asserts its call counter is zero. `try { ...; self::fail() } catch (FooException $e) {...} catch (\Exception $e) { self::fail('Unexpected exception') }` is an assertion on the `ApiErrorKind` of the returned `Err`. The user agent reads `RustBindings` / `lang: rust` instead of `PhpBindings` / `php`.

- `testEncodeObjects`: `new Customer('abcd')` is `Customer::new_instance("abcd", ())`. The "Encodes latin-1 -> UTF-8" case feeds PHP a byte string that is not valid UTF-8; a Rust `String` cannot hold one, so the conversion happens where bytes enter (`util::utf8_bytes(b"\xe9")`) and the test asserts that the encoded value is the UTF-8 bytes `\xc3\xa9`.
- `testHttpClientInjection`: `CurlClient` is `ReqwestClient`; `assertSame` on the two objects is pointer equality of the two `Arc`s. `httpClient()` is public in Rust, so no reflection.
- `testDefaultHeaders`: `json_decode` of the header is `serde_json::from_str`. The test clears the global app info it set (PHP leaves it set for the rest of the run).
- `testDefaultHeadersIncludeTelemetryIdWhenTelemetryEnabled`, `...OmitTelemetryIdWhenTelemetryDisabled`, `...OmitPlatformWhenTelemetryDisabled`, `...IncludePlatformWhenTelemetryEnabled`: `try/finally` restoring the telemetry flag (and `TelemetryId::reset()`) is a drop guard. `platform` is built from `/proc/sys/kernel/{ostype,osrelease}` and the target architecture instead of `php_uname()`; there is no `disable_functions` ini setting, so the `(disabled)` value is never produced.
- `testIsDisabled`: ported as is against `ApiRequestor::is_disabled`, although nothing in the Rust library calls it (no `ini_get('disable_functions')`).
- `testRaises*ErrorOn4xx`, `testRaisesOAuth*Error`, `testRaisesV2Error`, `testV2CallsFallBackToV1Errors`: `compatAssertIsArray($e->getJsonBody())` is `get_json_body().unwrap().is_array()`; `$e->getError()->type` is `get_error().unwrap()["type"]`.
- `testEmitsWarningWhenStripeNoticeHeaderPresent`, `testNoWarningWhenStripeNoticeHeaderAbsent`: `createMock(ClientInterface)` returning a canned response is `TestHelper::stub_request_raw` (which also checks method and URL). `expectWarning` / `set_error_handler` is the warning list `TestHelper::warnings()`.
- `testStripeNoticeTellsHumansHowToSuppressNotices`, `testSuppressesStripeNoticesForHumans`, `testDoesNotSuppressStripeNoticesForOtherValues`, `testDoesNotSuppressStripeNoticesForAIAgents`: `captureStripeNoticeWarning` reads the warning from `TestHelper::warnings()`; the injected `$getEnv` returns `None` where PHP's returns `false`. Data providers are loops inside one test.
- `testAssertOriginRelativePathRejectsHostilePaths`: the `null` and `42` cases cannot be written (`validate_path` takes a `&str`; PHP rejects them with its `is_string` check). In their place the list has `/v1/customers:80/leak`, which covers the `parse_url()` "scheme or authority" branch that no PHP case reaches.
- `testAutoPagingIteratorRejectsHostileNextPageUrlWithoutIssuingRequest`: the `foreach` over the generator is two `pager.next().await` calls: the first yields the element of `data`, the second is the `InvalidArgument` error.
- `testAssertOriginRelativePathRejectsDotSegments`, `testRequestRejectsDotSegmentPathWithoutIssuingRequest`, `testServiceRetrieveRejectsDotIdWithoutIssuingRequest`, `testLegacyRetrieveRejectsDotIdWithoutIssuingRequest`: data providers are loops inside one test (with a fresh `TestHelper` per case where a mock is installed).
- `testAssertNoHeaderInjectionAcceptsOrdinaryHeaders`: header values are strings in Rust, so the non-string value `42` is passed as `"42"`.
- `testAssertNoHeaderInjectionRejectsControlCharacters`: `var_export($header, true)` in the failure message is `{header:?}`.

Not ported, blocked: `BaseStripeClient::parseEventNotification()` and the event-notification classes (`Stripe\V2\Core\EventNotification`, `Stripe\Events\*EventNotification`) do not exist in the Rust crate yet.

- `testFetchRelatedObjectRejectsHostileUrlWithoutIssuingRequest`
