//! Port of `tests/Stripe/CloudProviderEventTest.php`.
//!
//! The PHP class does not use `TestHelper` (no global state, no HTTP), so
//! neither does this file. See `tests/porting_notes/CloudProviderEventTest.md`.

use stripe::events::UnknownEventNotification;
use stripe::v2::core::EventNotification;
use stripe::{Event, StripeClient, Value, Webhook, WebhookSignature, json};

fn encode(value: serde_json::Value) -> String {
    stripe::util::php_json::encode(&Value::from(value))
}

fn event_bridge_payload_v1() -> String {
    encode(json!({
        "version": "0",
        "id": "17e8dff5-d6cd-3770-ace9-aeac02b6ac3f",
        "detail-type": "customer.created",
        "source": "aws.partner/stripe.com/ed_123",
        "account": "506417113029",
        "time": "2024-03-07T18:27:56Z",
        "region": "us-west-2",
        "resources": [],
        "detail": {
            "id": "evt_test_123",
            "object": "event",
            "api_version": "2023-10-16",
            "created": 1709836076,
            "data": {"object": {"id": "cus_123", "object": "customer"}},
            "livemode": true,
            "pending_webhooks": 0,
            "request": {"id": "req_123", "idempotency_key": null},
            "type": "customer.created",
        },
    }))
}

fn event_grid_payload_v1() -> String {
    encode(json!({
        "specversion": "1.0",
        "type": "customer.created",
        "source": "/providers/stripe/ed_test_123",
        "id": "9aeb0fdf-c01e-0131-0922-9eb54906e209",
        "time": "2025-07-11T14:30:00Z",
        "subject": null,
        "dataContentType": "application/cloudevents+json",
        "data": {
            "id": "evt_test_456",
            "object": "event",
            "api_version": "2023-10-16",
            "created": 1709836076,
            "data": {"object": {"id": "cus_456", "object": "customer"}},
            "livemode": false,
            "pending_webhooks": 0,
            "request": {"id": "req_456", "idempotency_key": null},
            "type": "customer.created",
        },
    }))
}

fn event_bridge_payload_v2() -> String {
    encode(json!({
        "version": "0",
        "id": "17e8dff5-d6cd-3770-ace9-aeac02b6ac3f",
        "detail-type": "v2.imaginary.event",
        "source": "aws.partner/stripe.com/ed_123",
        "account": "506417113029",
        "time": "2024-03-07T18:27:56Z",
        "region": "us-west-2",
        "resources": [],
        "detail": {
            "id": "evt_234",
            "object": "v2.core.event",
            "type": "v2.imaginary.event",
            "created": "2022-02-15T00:27:45.330Z",
            "livemode": false,
        },
    }))
}

fn event_grid_payload_v2() -> String {
    encode(json!({
        "specversion": "1.0",
        "type": "v2.imaginary.event",
        "source": "/providers/stripe/ed_test_123",
        "id": "9aeb0fdf-c01e-0131-0922-9eb54906e209",
        "time": "2025-07-11T14:30:00Z",
        "subject": null,
        "dataContentType": "application/cloudevents+json",
        "data": {
            "id": "evt_234",
            "object": "v2.core.event",
            "type": "v2.imaginary.event",
            "created": "2022-02-15T00:27:45.330Z",
            "livemode": true,
        },
    }))
}

fn client() -> StripeClient {
    StripeClient::new("sk_test_fake").unwrap()
}

#[test]
fn test_event_bridge() {
    let client = client();
    let event = client.construct_event_without_verification(event_bridge_payload_v1()).unwrap();
    assert!(event.is::<Event>());
    assert_eq!(event["id"], "evt_test_123");
    assert_eq!(event["type"], "customer.created");
}

#[test]
fn test_event_grid() {
    let client = client();
    let event = client.construct_event_without_verification(event_grid_payload_v1()).unwrap();
    assert!(event.is::<Event>());
    assert_eq!(event["id"], "evt_test_456");
    assert_eq!(event["type"], "customer.created");
}

#[test]
fn test_invalid_json() {
    let client = client();
    let err = client.construct_event_without_verification("not valid json").unwrap_err();
    assert!(err.is_unexpected_value());
}

#[test]
fn test_raw_event_succeeds() {
    let raw_event = encode(json!({
        "id": "evt_test_123",
        "object": "event",
        "type": "customer.created",
    }));
    let client = client();
    let event = client.construct_event_without_verification(raw_event).unwrap();
    assert!(event.is::<Event>());
    assert_eq!(event["id"], "evt_test_123");
}

#[test]
fn test_unrecognized_format() {
    let client = client();
    let err = client.construct_event_without_verification(r#"{"foo":"bar"}"#).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().contains("Unrecognized event format"));
}

#[test]
fn test_construct_event_without_verification_rejects_v2_event() {
    let client = client();
    let err = client.construct_event_without_verification(event_bridge_payload_v2()).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().contains("parseEventNotification"));
}

// parseEventNotificationWithoutVerification tests

#[test]
fn test_parse_event_notification_without_verification_event_bridge() {
    let client = client();
    let event = client.parse_event_notification_without_verification(event_bridge_payload_v2()).unwrap();
    assert!(event.is::<UnknownEventNotification>());
    assert_eq!(event.id, "evt_234");
    assert_eq!(event.type_, "v2.imaginary.event");
    assert_eq!(event.livemode, false);
}

#[test]
fn test_parse_event_notification_without_verification_event_grid() {
    let client = client();
    let event = client.parse_event_notification_without_verification(event_grid_payload_v2()).unwrap();
    assert!(event.is::<UnknownEventNotification>());
    assert_eq!(event.id, "evt_234");
    assert_eq!(event.type_, "v2.imaginary.event");
    assert_eq!(event.livemode, true);
}

#[test]
fn test_parse_event_notification_without_verification_rejects_v1_event() {
    let client = client();
    let err = client.parse_event_notification_without_verification(event_bridge_payload_v1()).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().contains("constructEvent"));
}

#[test]
fn test_parse_event_notification_without_verification_invalid_json_throws() {
    let client = client();
    let err = client.parse_event_notification_without_verification("not valid json").unwrap_err();
    assert!(err.is_unexpected_value());
}

#[test]
fn test_parse_event_notification_without_verification_unrecognized_format_throws() {
    let client = client();
    let err = client.parse_event_notification_without_verification(encode(json!({"foo": "bar"}))).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().contains("Unrecognized event format"));
}

#[test]
fn test_parse_event_notification_without_verification_raw_v2_passthrough() {
    let raw_v2_payload = encode(json!({
        "id": "evt_234",
        "object": "v2.core.event",
        "type": "v2.imaginary.event",
        "created": "2022-02-15T00:27:45.330Z",
        "livemode": false,
    }));
    let client = client();
    let event: EventNotification = client.parse_event_notification_without_verification(raw_v2_payload).unwrap();
    assert_eq!(event.id, "evt_234");
}

#[test]
fn test_construct_event_without_verification_via_webhook_static() {
    let event = Webhook::construct_event_without_verification(event_bridge_payload_v1()).unwrap();
    assert!(event.is::<Event>());
    assert_eq!(event["id"], "evt_test_123");
    assert_eq!(event["type"], "customer.created");
}

// parseEventNotification tests

#[test]
fn test_parse_event_notification_valid_signature() {
    let secret = "whsec_test_secret";
    let payload = encode(json!({
        "id": "evt_234",
        "object": "v2.core.event",
        "type": "v2.imaginary.event",
        "created": "2022-02-15T00:27:45.330Z",
        "livemode": false,
    }));
    let sig_header = WebhookSignature::generate_signature_header(&payload, secret, ());

    let client = client();
    let event: EventNotification = client.parse_event_notification(&payload, &sig_header, secret, Webhook::DEFAULT_TOLERANCE).unwrap();

    assert_eq!(event.id, "evt_234");
    assert_eq!(event.type_, "v2.imaginary.event");
    assert_eq!(event.livemode, false);
}

#[test]
fn test_parse_event_notification_rejects_v1_payload() {
    let secret = "whsec_test_secret";
    let payload = encode(json!({
        "id": "evt_test_webhook",
        "object": "event",
        "data": {"object": {"id": "rdr_123", "object": "terminal.reader"}},
    }));
    let sig_header = WebhookSignature::generate_signature_header(&payload, secret, ());

    let client = client();
    let err = client.parse_event_notification(&payload, &sig_header, secret, Webhook::DEFAULT_TOLERANCE).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().contains("constructEvent"));
}

#[test]
fn test_parse_event_notification_bad_signature_throws() {
    let secret = "whsec_test_secret";
    let payload = encode(json!({
        "id": "evt_234",
        "object": "v2.core.event",
        "type": "v2.imaginary.event",
        "created": "2022-02-15T00:27:45.330Z",
        "livemode": false,
    }));
    let bad_sig_header = "t=12345,v1=bad_signature";

    let client = client();
    let err = client.parse_event_notification(&payload, bad_sig_header, secret, Webhook::DEFAULT_TOLERANCE).unwrap_err();
    assert!(err.is_signature_verification());
}

#[test]
fn test_event_grid_missing_data_field_throws() {
    let payload = encode(json!({
        "specversion": "1.0",
        "type": "customer.created",
        "source": "/providers/stripe/ed_test_123",
        "id": "test-missing-data",
    }));
    let client = client();
    let err = client.construct_event_without_verification(payload).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().to_lowercase().contains("unrecognized event format"));
}

#[test]
fn test_event_grid_missing_data_field_throws_for_event_notification() {
    let payload = encode(json!({
        "specversion": "1.0",
        "type": "v2.imaginary.event",
        "source": "/providers/stripe/ed_test_123",
        "id": "test-missing-data",
    }));
    let client = client();
    let err = client.parse_event_notification_without_verification(payload).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().to_lowercase().contains("unrecognized event format"));
}

#[test]
fn test_unexpected_object_type_throws() {
    // The inner payload (inside an EventGrid envelope) has an object type
    // that is neither 'event' nor 'v2.core.event'.
    let payload = encode(json!({
        "specversion": "1.0",
        "type": "customer.created",
        "source": "/providers/stripe/ed_test_123",
        "id": "9aeb0fdf-c01e-0131-0922-9eb54906e209",
        "data": {
            "object": "customer",
            "type": "customer.created",
            "id": "cus_123",
        },
    }));
    let client = client();
    let err = client.parse_event_notification_without_verification(payload).unwrap_err();
    assert!(err.is_unexpected_value());
    assert!(err.message().contains("Unexpected object type"));
}
