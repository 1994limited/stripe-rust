# tests/Stripe/BaseStripeClientTest.php -> tests/base_stripe_client_test.rs

60 of the 68 PHP tests are ported; 8 are blocked on code that is not ported yet (see the end).

Throughout:

- `$this->curlClientStub` (a `CurlClient` whose `executeRequestWithRetries` is mocked) is the local `CurlClientStub`: it runs `ReqwestClient`'s own request construction (`construct_url_and_body` + `construct_request_options`) and hands the result to a callback instead of sending it. The `CURLOPT_*` array is `ReqwestOptions`: `CURLOPT_HTTPHEADER` is `opts.headers`, `CURLOPT_POSTFIELDS` is `opts.body`, and `CURLOPT_HTTPGET` / `CURLOPT_POST` / `CURLOPT_CUSTOMREQUEST` are `opts.method` (`"get"`, `"post"`, `"delete"`). `->with(..., $absUrl[, $retries])` and `expects(self::once())` are assertions on the recorded call(s) after the request.
- `$this->optsReflector->getValue($obj)` is `obj.opts()`.
- `expectException` + `expectExceptionMessage` is an assertion on the returned `Err`: its kind, and `message().contains(...)` (PHPUnit also matches substrings).
- `[]` for `$params` / `$opts` is `Value::Array(vec![])` (helper `empty()`).
- The user agent reads `RustBindings` instead of `PhpBindings`; class names in messages read `stripe::Charge` instead of `Stripe\Charge`.

Per test:

- `testSearchDispatchesOnce`, `testSearchPropagatesErrorWithoutAnotherDispatch`: PHP mocks `BaseStripeClient::request` itself; a Rust method cannot be mocked, so the single dispatch is observed one level down, at the HTTP client (`TestHelper::stub_request` with the expected path, body and `Stripe-Account` header, call counter equal to 1). The client therefore needs an API key, and the canned "result" is a `search_result` / `v2.search_result` response body (a 400 error body for the error test). The private `V2\SearchResult::$filters` is read with `get_filters()`. The data provider is a loop inside one test.
- `testCtorDoesNotThrowWhenNoParams`: `new BaseStripeClient()` is `BaseStripeClient::new(())`.
- `testCtorAcceptsStripeClientClass`: a `StripeContext` object is given with `ClientConfig::new(()).stripe_context(...)` (a `Value` cannot hold one); `assertInstanceOf(StripeContext::class, ...)` is `get_stripe_context().unwrap().is_context()`.
- `testCtorAcceptsStripeClientString`: `getStripeContext()` is an `Option<StripeContextSetting>`; the string case is `StripeContextSetting::String`.
- `testClientMaxNetworkRetriesReachStreamingCurlClient`: the mocked `executeStreamingRequestWithRetries` is the same `CurlClientStub`, installed as the streaming client.
- `testRequestWithOptsInParamsWarns`: PHPUnit turns the warning into an exception, so the PHP request never happens and the two assertions after it are dead code. Here the warning is recorded (`TestHelper::warnings()`, asserted to be exactly the expected message), the request is stubbed, and the trailing `Stripe-Account` assertion runs too.
- `testJsonRawRequestGetWithURLParams`: `assertArrayNotHasKey(CURLOPT_POST / CURLOPT_POSTFIELDS, $opts)` is `opts.method != "post"` and `opts.body == RequestBody::None`.
- `testRawRequestUsageTelemetry`: the private static `ApiRequestor::$requestTelemetry` is read with `ApiRequestor::request_telemetry()`.
- `testJsonRawRequestPost`: `deserialize()` returns a `Value` (PHP returns whatever `convertToStripeObject` gives); properties are read by index.
- `testReqOverridesClientContext`, `testV2GetRequestUnsetContext`, `testV2GetRequestOverwritesContext`: the client's `StripeContext` is given with `ClientConfig::stripe_context`; a per-request `'stripe_context' => new StripeContext(...)` is `Value::from(context)` (its string form) in the options map.
- `testSetClientAppInfo`, `testSetClientAppInfoOnlyName`, `testClientAppInfoFallsBackToGlobal`, `testClientAppInfoOverridesGlobal`: the PHP helper `assertAppInfo` never checks its `$ua_dict` argument (`strpos($element, 'X-Stripe-Client-User-Agent')` is `0`, which is falsy, for the header it looks for, and the expected JSON contains a space the real header does not). The port checks the `User-Agent` header as PHP does and additionally compares the `application` entry of `X-Stripe-Client-User-Agent` with the app info (for the global fallback that is the four-key array `Stripe::setAppInfo()` stores). The tests clear the AI-agent environment variables first, because the exact `User-Agent` comparison would otherwise fail when the suite is run by a coding agent (`AIAgent/<name>` is appended), and reset the global app info afterwards.
- `testEventRetrievedDirectlyFetchedRelatedObjectRetainsContext`, `testEventRetrievedDirectlyFetchedRelatedObjectDoesNotInheritGlobalStripeAccount`: `assertInstanceOf(V1ProductUpdatedEvent::class, $event)` followed by calling the subclass method is `event.is::<V1ProductUpdatedEvent>()` and `event.cast::<V1ProductUpdatedEvent>()`.
- `testClientSerializationAndDebugOutputOmitApiKey`: there is no `serialize()`, `print_r()` or `var_dump()`. The outputs checked for the key are the `Debug` rendering of `client.serialize()` (the port of `__serialize`) and of `client.to_serialized_form()`, `{:?}` and `{:#?}` of the client, and the JSON of `client.debug_info()` (the port of `__debugInfo`). `unserialize(serialize($client))` is `client.to_serialized_form()`.
- `testUnserializingLegacyClientDataDiscardsApiKey`: PHP hand-builds a legacy `O:...` serialization string with the key in `config`. The port passes the same two properties (a config holding the key, default request options) to `StripeClient::unserialize` (the port of `__unserialize`); `assertInstanceOf(StripeClient::class, ...)` is the static return type.
- `testClientThrowsForNullRetriesValue`: the regex `/max_network_retries.*int/` is a `find` + `contains` on the message.

Not ported, blocked: `BaseStripeClient::parseEventNotification()` and the event-notification classes (`Stripe\V2\Core\EventNotification`, `Stripe\Events\*EventNotification`, `Stripe\RelatedObject`, `Stripe\RelatedSingletonObject`) do not exist in the Rust crate yet.

- `testParseEventNotification`
- `testEventFetchedRelatedObjectRetainsContext`
- `testRelatedObjectClassOverrideSelectsSingletonObject`
- `testRelatedSingletonObjectExposesNoId`
- `testParseUnknownEventNotification`
- `testEventNotificationSerializationAndDebugOutputOmitApiKey`
- `testUnserializedEventNotificationKeepsFieldsButCannotMakeRequests`
- `testParseEventNotificationRejectsV1Payload`
