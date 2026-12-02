# tests/Stripe/Util/UtilTest.php -> tests/util_util_test.rs

All 16 PHP tests are ported. The following differ from the PHP test:

- `testIsList`: the mixed PHP array `[5, 'nstaoush', [], 'bar' => 'baz']` is the map `{"0": 5, "1": "nstaoush", "2": [], "bar": "baz"}`.
- `testThatPHPHasValueSemanticsForArrays`: asserts the same thing about `Value` (a cloned map is independent of the original).
- `testUtf8`: a Rust `&str` is always valid UTF-8, so the Latin-1 case (`"\xe9"`) goes through `util::utf8_bytes(&[u8])`, the byte-string form of `Util::utf8`. The "not a string" case (`Util::utf8(true) === true`) cannot be written: the parameter type only admits strings.
- `testObjectsToIdsEmptyAssocArrayBecomesObject`: `assertInstanceOf(\stdClass::class, ...)` is an object whose class name is `stdClass` (`util::STD_CLASS`, the marker `objects_to_ids` returns for PHP's `(object) []`); `json_encode(...) === '{}'` is `php_json::encode(...) == "{}"`. An extra assertion checks the whole result encodes as `{"metadata":{}}`.
- `testFlattenParams`, `testFlattenParamsNestedArrays`: the list of `[key, value]` pairs is a `Vec<(String, Value)>`.
