# tests/Stripe/CollectionTest.php -> tests/collection_test.rs

All 20 PHP tests are ported. `Collection::constructFrom` is
`<Collection>::construct_from` (untyped items, i.e. `Collection<StripeObject>`).
The following differ from the PHP test:

- `testOffsetGetNumericIndex`: `$this->fixture[0]` is `fixture.offset_get(0)`, which returns the `InvalidArgumentException` as an `Err` (Rust's `Index` cannot fail, so `Collection` has no integer `Index` at all).
- `testCanIterate`, `testCanIterateBackwards`: `foreach ($collection as $item)` is `for item in &collection` (`IntoIterator`, items are `&T`); `getReverseIterator()` is `get_reverse_iterator()`.
- `testSupportsIteratorToArray`: `iterator_to_array($collection)` is `collection.into_iter().collect::<Vec<_>>()`.
- `testProvidesAutoPagingIterator`, `testProvidesAutoPagingIteratorThatSupportsBackwardsPagination`, `testRestoredCollection*`: the PHP generator is the async pager `auto_paging_iterator()`, pulled with `pager.next().await` (`Ok(None)` ends the iteration).
- `testAutoPagingIteratorSupportsIteratorToArray`: `iterator_to_array($generator)` is `pager.to_array().await`.
- `testRestoredCollectionAutoPagingUsesReattachedApiKey`: `unserialize(serialize($collection))` is `collection.to_serialized_form()`; the PHPUnit mock with `->with(...)`/`->willReturnCallback(...)`/`expects(self::exactly(2))` is a small `ClientInterface` implementation in the test file making the same assertions on every request and counting calls.
- `testRestoredCollectionBackwardsAutoPagingUsesReattachedApiKey`: same `serialize` mapping.
