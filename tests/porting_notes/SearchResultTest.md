# tests/Stripe/SearchResultTest.php -> tests/search_result_test.rs

All 15 PHP tests are ported. `SearchResult::constructFrom` is
`<SearchResult>::construct_from` (untyped items). The following differ from
the PHP test:

- `testOffsetGetNumericIndex`: `$this->fixture[0]` is `fixture.offset_get(0)`, which returns the `InvalidArgumentException` as an `Err`.
- `testCanIterate`: `foreach ($searchResult as $item)` is `for item in &search_result`.
- `testSupportsIteratorToArray`: `iterator_to_array($searchResult)` is `search_result.into_iter().collect::<Vec<_>>()`.
- `testProvidesAutoPagingIterator`, `testAutoPagingIteratorReusesFilters`: the PHP generator is the async pager `auto_paging_iterator()`, pulled with `pager.next().await`.
- `testAutoPagingIteratorSupportsIteratorToArray`: `iterator_to_array($generator)` is `pager.to_array().await`.
- `testRestoredSearchResultAutoPagingUsesReattachedApiKey`: `unserialize(serialize($result))` is `result.to_serialized_form()`.
