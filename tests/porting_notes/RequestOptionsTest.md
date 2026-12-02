# tests/Stripe/Util/RequestOptionsTest.php -> tests/util_request_options_test.rs

All 19 PHP tests are ported. The following differ from the PHP test:

- `testSerializationOmitsApiKeyWithoutChangingLiveOptions`: PHP `serialize()`/`unserialize()` do not exist in Rust. The magic methods they call are ported as `RequestOptions::serialize()` (`__serialize`, returns the state map) and `RequestOptions::unserialize(&data)` (`__unserialize`); the test encodes the state map as JSON where PHP produces its native serialization string, and makes the same assertions on that string and on the restored object. `assertInstanceOf(RequestOptions::class, $restored)` is guaranteed by the return type. An extra assertion checks that `to_serialized_form()` (the round trip in one call, used by `StripeObject`) gives the same result.
- `testUnserializeLegacyOptionsDiscardsApiKey`: the hand-rewritten `O:8:"stdClass"` payload (pre-`__serialize` property layout) is the state map `{apiKey, headers, apiBase, maxNetworkRetries}` passed to `RequestOptions::unserialize`; same assertions.
- `testUnserializeMissingOptionsUsesDefaults`: `$opts->__unserialize([])` on an existing object is `RequestOptions::unserialize(&[])`, which returns the restored object instead of mutating one.
- `testDebugInfo`: `print_r($opts, true)` (which prints `__debugInfo()`) is `opts.debug_info()` plus the `Debug` output. `[apiKey] => <redacted>` is asserted as `debug_info()["apiKey"] == <redacted>` and as `apiKey: "<redacted>"` in `{:?}`; additionally the raw key must not appear in the `Debug` output.
