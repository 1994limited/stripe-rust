# tests/Stripe/V2/CollectionTest.php -> tests/v2_collection_test.rs

All 10 PHP tests are ported. `Collection::constructFrom($values, $opts, 'v2')`
is `<v2::Collection>::construct_from_with_api_mode(values, opts, "v2")`. The
following differ from the PHP test:

- `testOffsetGetNumericIndex`: `$this->fixture[0]` is `fixture.offset_get(0)`, which returns the `InvalidArgumentException` as an `Err`.
- `testCanIterate`, `testCanIterateBackwards`: `foreach` is `for item in &collection`; `getReverseIterator()` is `get_reverse_iterator()`.
- `testSupportsIteratorToArray`: `iterator_to_array($collection)` is `collection.into_iter().collect::<Vec<_>>()`.
- `testAutoPagingIteratorSupportsOnePage`, `...TwoPages`: the PHP generator is the async pager `auto_paging_iterator()`, pulled with `pager.next().await`.
- `testAutoPagingIteratorSupportsIteratorToArray`: `iterator_to_array($generator)` is `pager.to_array().await`.
- `testForwardsRequestOpts`: the PHPUnit partial mock of `CurlClient::executeRequestWithRetries` (asserting on `$opts[CURLOPT_HTTPHEADER]`, two consecutive canned responses, `expects(self::exactly(2))`) is a `ClientInterface` implementation in the test file that asserts the same two headers on every request, returns the same two bodies in order and counts calls. The mock sits at the `ClientInterface::request` boundary instead of inside the curl client.
- `testRestoredCollectionAutoPagingUsesReattachedApiKey`: `unserialize(serialize($this->fixture))` is `fixture.to_serialized_form()`.
