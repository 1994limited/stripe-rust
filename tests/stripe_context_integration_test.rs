//! Port of `tests/Stripe/StripeContextIntegrationTest.php`.
//!
//! A `StripeContext` placed in a `Value` (request options, client config)
//! is its string form; a client that should hand the object back is built
//! with `ClientConfig::stripe_context`. See
//! `tests/porting_notes/StripeContextIntegrationTest.md`.

use indexmap::IndexMap;
use stripe::base_stripe_client::{ClientConfig, StripeContextSetting};
use stripe::v2::core::EventNotification;
use stripe::{Map, RequestOptions, StripeClient, StripeContext, Value, json};

/// `['stripe_context' => $context]`.
fn context_opts(context: impl Into<Value>) -> Value {
    let mut opts = Map::new();
    opts.insert("stripe_context".into(), context.into());
    Value::Map(opts)
}

#[test]
fn test_request_options_with_string_context() {
    let options = RequestOptions::parse(json!({"stripe_context": "a/b/c"}), false).unwrap();
    assert_eq!("a/b/c", options.headers["Stripe-Context"]);
}

#[test]
fn test_request_options_with_context_object() {
    let context = StripeContext::new(["a", "b", "c"]);
    let options = RequestOptions::parse(context_opts(&context), false).unwrap();
    assert_eq!("a/b/c", options.headers["Stripe-Context"]);
}

#[test]
fn test_request_options_with_null_context() {
    let options = RequestOptions::parse(json!({"stripe_context": null}), false).unwrap();
    assert!(!options.headers.contains_key("Stripe-Context"));
}

#[test]
fn test_stripe_client_with_string_context() {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "stripe_context": "a/b/c"})).unwrap();
    assert_eq!(Some(StripeContextSetting::String("a/b/c".to_string())), client.get_stripe_context());
}

#[test]
fn test_stripe_client_with_context_object() {
    let context = StripeContext::new(["a", "b", "c"]);
    let client = StripeClient::new(ClientConfig::new(json!({"api_key": "sk_test_123"})).stripe_context(context)).unwrap();
    assert_eq!(["a", "b", "c"], client.get_stripe_context().unwrap().as_context().unwrap().get_segments());
}

#[test]
fn test_stripe_client_with_null_context() {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "stripe_context": null})).unwrap();
    assert!(client.get_stripe_context().is_none());
}

#[test]
fn test_stripe_client_rejects_invalid_context() {
    let err = StripeClient::new(json!({"api_key": "sk_test_123", "stripe_context": 123})).unwrap_err();
    assert!(err.is_invalid_argument());
}

#[test]
fn test_event_notification_parsing() {
    let payload = r#"{"id":"evt_123","type":"test.event","created":"2023-01-01T00:00:00Z","livemode":false,"context":"a/b/c"}"#;
    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let notification = EventNotification::from_json(payload, &client).unwrap();

    let context: &StripeContext = notification.context.as_ref().unwrap();
    assert_eq!(["a", "b", "c"], context.get_segments());
    assert_eq!("a/b/c", context.to_string());
}

#[test]
fn test_event_notification_no_context() {
    let payload = r#"{"id":"evt_123","type":"test.event","created":"2023-01-01T00:00:00Z","livemode":false}"#;
    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let notification = EventNotification::from_json(payload, &client).unwrap();

    assert!(notification.context.is_none());
}

#[test]
fn test_event_notification_empty_context() {
    let payload = r#"{"id":"evt_123","type":"test.event","created":"2023-01-01T00:00:00Z","livemode":false,"context":""}"#;
    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let notification = EventNotification::from_json(payload, &client).unwrap();

    let context: &StripeContext = notification.context.as_ref().unwrap();
    assert!(context.get_segments().is_empty());
    assert_eq!("", context.to_string());
}

#[test]
fn test_event_notification_null_context() {
    let payload = r#"{"id":"evt_123","type":"test.event","created":"2023-01-01T00:00:00Z","livemode":false,"context":null}"#;
    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let notification = EventNotification::from_json(payload, &client).unwrap();

    assert!(notification.context.is_none());
}

#[test]
fn test_context_builder_pattern() {
    // Test the builder pattern works well with StripeContext
    let base_context = StripeContext::parse("workspace_123");

    let options = RequestOptions::parse(context_opts(base_context.push("account_456").unwrap()), false).unwrap();

    assert_eq!("workspace_123/account_456", options.headers["Stripe-Context"]);
}

#[test]
fn test_context_compatibility() {
    // Test that both string and StripeContext work equivalently
    let string_options = RequestOptions::parse(json!({"stripe_context": "a/b/c"}), false).unwrap();

    let context = StripeContext::new(["a", "b", "c"]);
    let context_options = RequestOptions::parse(context_opts(context), false).unwrap();

    assert_eq!(string_options.headers["Stripe-Context"], context_options.headers["Stripe-Context"]);
}

#[test]
fn test_request_options_merge_with_context() {
    let base_options = RequestOptions::new(Some("sk_test_123".to_string()), IndexMap::new(), None, None);
    let context_options = RequestOptions::parse(json!({"stripe_context": "workspace_123"}), false).unwrap();

    let merged = base_options.merge(context_options, false).unwrap();

    assert_eq!("workspace_123", merged.headers["Stripe-Context"]);
}

#[test]
fn test_request_options_merge_with_stripe_context() {
    let base_options = RequestOptions::new(Some("sk_test_123".to_string()), IndexMap::new(), None, None);
    let context_options = RequestOptions::parse(context_opts(StripeContext::new(["workspace", "123"])), false).unwrap();

    let merged = base_options.merge(context_options, false).unwrap();

    assert_eq!("workspace/123", merged.headers["Stripe-Context"]);
}

#[test]
fn test_request_options_unsets_context() {
    let base_options = RequestOptions::parse(context_opts(StripeContext::new(["client", "context"])), false).unwrap();
    let req_opts = RequestOptions::parse(context_opts(StripeContext::new(())), false).unwrap();

    let merged = base_options.merge(req_opts, false).unwrap();

    assert!(!merged.headers.values().any(|v| v == "Stripe-Context: "));
    assert!(!merged.headers.contains_key("Stripe-Context"));
}

#[test]
fn test_request_options_unsets_string_context() {
    let base_options = RequestOptions::parse(json!({"stripe_context": "some_context"}), false).unwrap();
    let req_opts = RequestOptions::parse(context_opts(StripeContext::new(())), false).unwrap();

    let merged = base_options.merge(req_opts, false).unwrap();

    assert!(!merged.headers.values().any(|v| v == "Stripe-Context: "));
    assert!(!merged.headers.contains_key("Stripe-Context"));
}
