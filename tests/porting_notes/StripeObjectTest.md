# tests/Stripe/StripeObjectTest.php -> tests/stripe_object_test.rs

All 52 PHP tests are ported. Throughout, `$obj->foo` is `obj.prop("foo")`,
`$obj['foo']` is `obj["foo"]`, and the reflected protected properties are the
public accessors `opts()`, `retrieve_options()`, `original_values()`,
`unsaved_values()`, `transient_values()`. The following differ from the PHP
test:

- `testNativeSerializationPreservesResourceStateWithoutApiKeys`: PHP `unserialize(serialize($obj))` is `obj.to_serialized_form()` (a copy with `strip_api_keys_for_serialization()` applied); there is no serialized string, so `assertStringNotContainsString($secret, $serialized)` checks that no object in the restored tree (values and original values) holds the secret and that its `Debug` output does not contain it. `get_object_vars($response) === get_object_vars(...)` is `ApiResponse` equality.
- `testReattachApiKeyPreservesNestedOptions`: same mapping of `serialize`/`unserialize`; `assertStringNotContainsString('worker_test_secret', serialize($restored))` is the same tree check on `restored.to_serialized_form()`.
- `testReattachApiKeyRejectsInvalidKeys`: the data provider is a loop; the non-string cases (`null`, `123`) are passed as `Value::Null` / `Value::Int` (`reattach_api_key` takes `impl Into<Value>` for this reason).
- `testReattachApiKeyRejectsNormalObjects`, `testReattachApiKeyRejectsRepeatedReattachment`: `unserialize(serialize(new StripeObject()))` is `StripeObject::new().to_serialized_form()`.
- `testReattachApiKeyHandlesCyclesAndAttachedChildren`: a `StripeObject` owns its values, so an object cannot contain itself; `['self' => $restored, 'nested' => [$restored, $attached]]` is built from copies of the restored object (written with `update_attributes` instead of the reflected `_values`). Asserts the same outcome: every restored object in the tree gets the new key, the already-attached child keeps its own.
- `testArrayAccessorsSemantics`: `isset($s['foo'])` (`offsetExists`) is `s.contains_key("foo")`.
- `testNonexistentProperty`: the `error_log` ini capture is a recording `LoggerInterface` installed with `Stripe::set_logger`; the class name in the message reads `stripe::StripeObject` (PORTING.md naming) instead of `Stripe\StripeObject`.
- `testJsonEncode`: `json_encode($s)` is `php_json::encode(&s.json_serialize())`.
- `testToString`: `(string) $s` is `s.to_string()`; the class name reads `stripe::StripeObject`.
- `testSerializeParametersOnArrayOfHashes`: `$first = $obj->foo[0]` (an object handle) is a mutable borrow of the element inside the object.
- `testSerializeParametersOnSetApiResource`: `assertSame(['customer' => $customer], $serialized)` compares object identity in PHP; values are owned here, so the test asserts that `customer` is the only key and that it holds a `Customer` object equal to the original (not an ID or array).
- `testSerializeParametersRaisesExceotionOnOtherEmbeddedApiResources`: the class name in the message reads `stripe::Customer`.
- `testDeepCopy`, `testDeepCopyMaintainClass`: the reflected protected `deepCopy` is the public `StripeObject::deep_copy(&Value)`; `assertNotSame` on objects / options is pointer inequality.
- `testConstructorIdPassing`: `new StripeObject($id)` is `StripeObject::with_id(id, ())`.
- `testRefreshFromCoerces*Int64ResponseValues`: the anonymous-ish test subclasses with `fieldEncodings()` are local `ClassMeta` statics with a `field_encodings` function, wrapped with `stripe_class!`.
