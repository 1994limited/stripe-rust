# tests/Stripe/V2/SearchResultTest.php -> tests/v2_search_result_test.rs

Both PHP tests are ported.

- `testConvertsTaggedSearchResult`: `convertToStripeObject($resp, null, 'v2')` takes `&RequestOptions::default()` for the `null` options.
- `testAutoPagingReplaysOriginalPostBodyAcrossEmptyPages`: PHP subclasses `SearchResult` (`TestSearchResult`) to override the protected `_request` and record `[$method, $url, $params, $options, $apiMode]`. There is no subclassing here, so the requests are recorded one layer down by a `ClientInterface` implementation that also returns the canned pages: it asserts the same method, URL (now absolute, i.e. prefixed with the API base), body and API mode for both requests. The `$options === null` element of the PHP record has no counterpart at that layer and is not asserted. Because real requests are built, the test uses `TestHelper::set_up()` (for the API key and base) although the PHP test class does not use the `TestHelper` trait.
