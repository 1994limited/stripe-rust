# tests/Stripe/ApiResourceTest.php -> tests/api_resource_test.rs

All 13 PHP tests are ported. Throughout, `unserialize(serialize($resource))`
is `resource.to_serialized_form()` (the test helper `restore`), and
`$this->clientMock->expects(self::never())->method('request')` installs the
`TestHelper` mocks without expectations (any request panics) and asserts
their call counters are zero afterwards. The following differ from the PHP
test:

- `FooResource` (test class): `class FooResource extends ApiResource { use Retrieve; const OBJECT_NAME = 'coupon'; }` is a local `ClassMeta` static + `stripe_class!` with `retrieve`/`pdf` written over `api_resource::retrieve` / `api_resource::instance_request_stream`.
- `testRestoredStreamingResourceRequiresReattachment`: `createMock(CurlClient::class)` with `expects(self::never())->method('requestStream')` is the expectation-less `TestHelper` streaming mock.
- `testRequestorRejectsSerializationPlaceholder`: the data provider (`[false], [true]`) is a loop inside one test, with a fresh `TestHelper` per case.
- `testRestoredEventRequiresReattachment`, `testReattachedEventFetchesRelatedObject`: no difference beyond the `serialize` mapping (`Events\V1ProductUpdatedEvent` is `stripe::events::V1ProductUpdatedEvent`).
- `testReattachedV2SearchResultPaginates`: the PHP generator is the async pager `auto_paging_iterator()`, pulled with `pager.next().await`.
- `testRestoredResourceRefreshUsesReattachedApiKey`: the data provider (`[null], ['different_global_test_secret']`) is a loop with a fresh `TestHelper` per case; `assertSame($customer, $customer->refresh())` checks that the returned `&mut Customer` points at the same object; `assertStringNotContainsString('per_call_test_secret', serialize($customer))` checks that no object in the serialized form's tree holds the secret (there is no serialized string).
- `testRequestStreaming`: `json_decode($body, true)` is `serde_json::from_slice`.
