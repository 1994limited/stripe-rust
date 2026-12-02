# tests/Stripe/CustomerTest.php -> tests/customer_test.rs

All 23 PHP tests are ported. The following differ from the PHP test:

- `testRetrieveSourceEncodesNestedId`: the data provider is a loop inside the one test. The ISO-8859-1 case `"card_\xe9"` is not a valid Rust `&str`, so the test passes the bytes through `util::utf8_bytes` (the port of `Util::utf8` for raw bytes) before the call; inside the library the `Util::utf8` step is the identity and only the URL-encoding (`card_%C3%A9`) is exercised.
