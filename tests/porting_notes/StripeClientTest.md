# tests/Stripe/StripeClientTest.php -> tests/stripe_client_test.rs

All 5 PHP tests are ported.

- `testExposesPropertiesForServices*`: the magic properties are typed accessor methods, so `assertInstanceOf` is checked by the compiler; the tests additionally check the dynamic lookup (`get_service(name)`).
- `testListMethod*` (3 tests): the PHPUnit partial mock of `CurlClient::executeRequestWithRetries` is a `ReqwestClient`-backed stub that lets the real client build each request and answers with the canned responses (same approach as `tests/base_stripe_client_test.rs`). `withConsecutive([..., $url], ...)` is an assertion on the recorded absolute URLs after the calls; `$opts[CURLOPT_HTTPHEADER]` is the `headers` of the built `ReqwestOptions`. `foreach ($list->autoPagingIterator() as $item)` is `while let Some(item) = pager.next().await?`.
