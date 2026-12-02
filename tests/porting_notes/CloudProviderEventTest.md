# tests/Stripe/CloudProviderEventTest.php -> tests/cloud_provider_event_test.rs

All 19 PHP tests are ported.

Throughout: the payloads built in `setUp()` are four helper functions returning the JSON string (`json_encode([...])` is `php_json::encode`). `expectException(UnexpectedValueException::class)` + `expectExceptionMessageMatches('/literal/')` is an assertion on the returned `Err` (`is_unexpected_value()` and `message().contains(literal)`). Notification fields are read as fields (`event.id`, `event.type_`, `event.livemode`); `assertFalse($event->livemode)` is `assert_eq!(event.livemode, false)` (the field is a `Value`). `parseEventNotification`'s optional `$tolerance` is passed explicitly as `Webhook::DEFAULT_TOLERANCE`.

- `testParseEventNotificationWithoutVerificationRawV2Passthrough`, `testParseEventNotificationValidSignature`: `assertInstanceOf(V2\Core\EventNotification::class, $event)` is the annotated type of the returned value (every notification is an `EventNotification`).
- `testEventGridMissingDataFieldThrows`, `testEventGridMissingDataFieldThrowsForEventNotification`: the case-insensitive regex `/Unrecognized event format/i` is a `contains` on the lower-cased message.
