# tests/Stripe/Service/AbstractServiceTest.php -> tests/service_abstract_service_test.rs

All 15 PHP tests are ported. `AbstractService`'s protected methods are the
free functions of `stripe::service::abstract_service`; the generated services
return a `stripe::Request` builder that prepares its parameters with the same
code when it is awaited.

- `testRetrieveThrowsIfIdNullIsNull`: an ID is a `&str` and cannot be `null`. The test passes an absent ID (`None::<&str>`) as the empty string and asserts the same `InvalidArgumentException` message.
- `testFormatParams*`: the reflected private static `formatParams` is the public `abstract_service::format_params`.
- `testRequest*` (6 tests): the PHPUnit mock of `StripeClientInterface` is a hand-written implementation of `abstract_service::ServiceClient` (the trait `BaseStripeClient` implements for services) that records its calls; `expects(self::once())->method(...)->with(...)` is an assertion on the single recorded call. `ConcreteTestService` calls the `abstract_service::request*` functions with that client.
