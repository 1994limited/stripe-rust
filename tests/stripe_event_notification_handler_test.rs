//! Port of `tests/Stripe/StripeEventNotificationHandlerTest.php`.
//!
//! Callbacks are async closures in Rust (`Fn(notification, client) ->
//! impl Future<Output = HandlerResult>`); the PHP callbacks here do no I/O,
//! so each does its work and returns `ready(Ok(()))`. Variables a PHP
//! closure captures by reference (`use (&$called)`) are `Arc<Mutex<_>>`
//! cells ([`Shared`]). Differences are listed in
//! `tests/porting_notes/StripeEventNotificationHandlerTest.md`.

mod common;
use common::TestHelper;
use std::future::{Future, ready};
use std::sync::{Arc, Mutex};
use stripe::base_stripe_client::StripeContextSetting;
use stripe::events::{UnknownEventNotification, V1BillingMeterErrorReportTriggeredEventNotification, V1BillingMeterNoMeterFoundEventNotification};
use stripe::v2::core::EventNotification;
use stripe::{HandlerError, HandlerResult, StripeClient, StripeEventNotificationHandler, StripeEventNotificationHandlerWithoutVerification, UnhandledNotificationDetails, Value, WebhookSignature, json};

const WEBHOOK_SECRET: &str = "whsec_test_secret";

/// A variable captured by reference by a PHP closure.
#[derive(Default)]
struct Shared<T>(Arc<Mutex<T>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> Shared<T> {
    fn new(value: T) -> Self {
        Shared(Arc::new(Mutex::new(value)))
    }
    fn set(&self, value: T) {
        *self.0.lock().unwrap() = value;
    }
    fn get(&self) -> T
    where
        T: Clone,
    {
        self.0.lock().unwrap().clone()
    }
}

impl<T> Shared<Vec<T>> {
    fn push(&self, value: T) {
        self.0.lock().unwrap().push(value);
    }
}

/// `\RuntimeException`.
#[derive(Debug)]
struct RuntimeException(&'static str);

impl std::fmt::Display for RuntimeException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for RuntimeException {}

/// `setUpFixture()`.
struct Fixture {
    client: StripeClient,
    handler: StripeEventNotificationHandler,
    _t: TestHelper,
}

/// The default no-op fallback handler.
fn fallback_callback(_event: EventNotification, _client: StripeClient, _info: UnhandledNotificationDetails) -> impl Future<Output = HandlerResult> + Send + 'static {
    ready(Ok(()))
}

fn set_up_fixture() -> Fixture {
    let t = TestHelper::set_up();
    let client = StripeClient::new(json!({
        "api_key": "sk_test_123",
        "stripe_account": "acct_123",
        "stripe_context": "original_context_123",
    }))
    .unwrap();

    let handler = StripeEventNotificationHandler::new(&client, WEBHOOK_SECRET, fallback_callback).unwrap();

    Fixture { client, handler, _t: t }
}

/// `$this->client->getStripeContext()` as PHP sees it: `null` or the string.
fn stripe_context(client: &StripeClient) -> Option<String> {
    client.get_stripe_context().map(|context| match context {
        StripeContextSetting::String(s) => s,
        StripeContextSetting::Context(c) => panic!("expected a string context, got {c:?}"),
    })
}

fn generate_header(payload: &str) -> String {
    WebhookSignature::generate_signature_header(payload, WEBHOOK_SECRET, ())
}

fn encode(value: serde_json::Value) -> String {
    stripe::util::php_json::encode(&Value::from(value))
}

fn get_v1_billing_meter_payload() -> String {
    encode(json!({
        "id": "evt_123",
        "object": "v2.core.event",
        "type": "v1.billing.meter.error_report_triggered",
        "livemode": false,
        "created": "2022-02-15T00:27:45.330Z",
        "context": "event_context_456",
        "related_object": {
            "id": "mtr_123",
            "type": "billing.meter",
            "url": "/v1/billing/meters/mtr_123",
        },
    }))
}

fn get_v1_billing_meter_no_meter_found_payload() -> String {
    encode(json!({
        "id": "evt_456",
        "object": "v2.core.event",
        "type": "v1.billing.meter.no_meter_found",
        "livemode": false,
        "created": "2022-02-15T00:27:45.330Z",
        "context": null,
    }))
}

fn get_unknown_event_payload() -> String {
    encode(json!({
        "id": "evt_unknown",
        "object": "v2.core.event",
        "type": "llama.created",
        "livemode": false,
        "created": "2022-02-15T00:27:45.330Z",
        "context": "event_context_unknown",
        "related_object": {
            "id": "llama_123",
            "type": "llama",
            "url": "/v1/llamas/llama_123",
        },
    }))
}

#[tokio::test]
async fn test_routes_event_to_registered_handler() {
    let mut f = set_up_fixture();
    let callback_called = Shared::new(false);
    let received_event = Shared::new(None);

    let (called, received) = (callback_called.clone(), received_event.clone());
    let callback = move |event: V1BillingMeterErrorReportTriggeredEventNotification, _client| {
        called.set(true);
        received.set(Some(event));
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert!(callback_called.get());
    // The callback's parameter type is the `assertInstanceOf`.
    let received_event: V1BillingMeterErrorReportTriggeredEventNotification = received_event.get().unwrap();
    assert!(received_event.is::<V1BillingMeterErrorReportTriggeredEventNotification>());
}

#[tokio::test]
async fn test_routes_different_events_to_correct_handlers() {
    let mut f = set_up_fixture();
    let billing_handler_called = Shared::new(false);
    let billing_received_event = Shared::new(None);
    let no_meter_handler_called = Shared::new(false);
    let no_meter_received_event = Shared::new(None);

    let (called, received) = (billing_handler_called.clone(), billing_received_event.clone());
    let billing_handler = move |event: V1BillingMeterErrorReportTriggeredEventNotification, _client| {
        called.set(true);
        received.set(Some(event));
        ready(Ok(()))
    };

    let (called, received) = (no_meter_handler_called.clone(), no_meter_received_event.clone());
    let no_meter_handler = move |event: V1BillingMeterNoMeterFoundEventNotification, _client| {
        called.set(true);
        received.set(Some(event));
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(billing_handler).unwrap();
    f.handler.on_v1_billing_meter_no_meter_found(no_meter_handler).unwrap();

    let payload1 = get_v1_billing_meter_payload();
    let sig_header1 = generate_header(&payload1);
    f.handler.handle(&payload1, &sig_header1).await.unwrap();

    let payload2 = get_v1_billing_meter_no_meter_found_payload();
    let sig_header2 = generate_header(&payload2);
    f.handler.handle(&payload2, &sig_header2).await.unwrap();

    assert!(billing_handler_called.get());
    assert!(no_meter_handler_called.get());
    assert!(billing_received_event.get().unwrap().is::<V1BillingMeterErrorReportTriggeredEventNotification>());
    assert!(no_meter_received_event.get().unwrap().is::<V1BillingMeterNoMeterFoundEventNotification>());
}

#[tokio::test]
async fn test_handler_receives_correct_runtime_type() {
    let mut f = set_up_fixture();
    let received_event = Shared::new(None);
    let received_client = Shared::new(None);

    let (event_cell, client_cell) = (received_event.clone(), received_client.clone());
    let callback = move |event: V1BillingMeterErrorReportTriggeredEventNotification, client: StripeClient| {
        event_cell.set(Some(event));
        client_cell.set(Some(client));
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    let received_event = received_event.get().unwrap();
    assert!(received_event.is::<V1BillingMeterErrorReportTriggeredEventNotification>());
    assert_eq!(received_event.type_, "v1.billing.meter.error_report_triggered");
    assert_eq!(received_event.id, "evt_123");
    assert_eq!(received_event.related_object().unwrap().id, "mtr_123");
    let _received_client: StripeClient = received_client.get().unwrap();
}

#[tokio::test]
async fn test_cannot_register_handler_after_handling() {
    let mut f = set_up_fixture();

    f.handler.on_v1_billing_meter_error_report_triggered(|_event, _client| ready(Ok(()))).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    let err = f.handler.on_v1_billing_meter_no_meter_found(|_event, _client| ready(Ok(()))).unwrap_err();
    assert!(err.is_bad_method_call());
    assert!(err.message().contains("Cannot register new callbacks after an event has been handled"));
}

#[tokio::test]
async fn test_cannot_register_duplicate_handler() {
    let mut f = set_up_fixture();
    let callback1 = |_event, _client| ready(Ok(()));
    let callback2 = |_event, _client| ready(Ok(()));

    f.handler.on_v1_billing_meter_error_report_triggered(callback1).unwrap();

    let err = f.handler.on_v1_billing_meter_error_report_triggered(callback2).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains(r#"Callback for event type "v1.billing.meter.error_report_triggered" is already registered"#));
}

#[tokio::test]
async fn test_handler_uses_event_stripe_context() {
    let mut f = set_up_fixture();
    let received_context = Shared::new(None);
    let received_account = Shared::new(None);

    let (account, context) = (received_account.clone(), received_context.clone());
    let callback = move |_event, client: StripeClient| {
        account.set(client.get_stripe_account());
        context.set(client.get_stripe_context_header());
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert_eq!(Some("event_context_456".to_string()), received_context.get());
    assert_eq!(None, received_account.get());
}

#[tokio::test]
async fn test_stripe_context_restored_after_handler_success() {
    let mut f = set_up_fixture();
    let context_during_handler = Shared::new(None);

    let context = context_during_handler.clone();
    let callback = move |_event, client: StripeClient| {
        context.set(client.get_stripe_context_header());
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert_eq!(Some("event_context_456".to_string()), context_during_handler.get());
    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));
}

#[tokio::test]
async fn test_stripe_context_restored_after_handler_error() {
    let mut f = set_up_fixture();
    let context_during_handler = Shared::new(None);

    let context = context_during_handler.clone();
    let callback = move |_event, client: StripeClient| {
        context.set(client.get_stripe_context_header());

        ready(Err(HandlerError::from(RuntimeException("Handler error!"))))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);

    let err = f.handler.handle(&payload, &sig_header).await.unwrap_err();

    assert_eq!(Some("event_context_456".to_string()), context_during_handler.get());
    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));

    let err = err.downcast_ref::<RuntimeException>().expect("the callback's RuntimeException");
    assert_eq!("Handler error!", err.to_string());
}

#[tokio::test]
async fn test_stripe_context_set_to_null_when_event_has_no_context() {
    let mut f = set_up_fixture();
    let received_context = Shared::new(Some("not_set".to_string()));

    let context = received_context.clone();
    let callback = move |_event, client: StripeClient| {
        context.set(client.get_stripe_context_header());
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_no_meter_found(callback).unwrap();

    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));

    let payload = get_v1_billing_meter_no_meter_found_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert_eq!(None, received_context.get());
    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));
}

#[tokio::test]
async fn test_client_with_no_context_temporarily_gets_event_context() {
    let _f = set_up_fixture();
    let context_during_handler = Shared::new(Some("not_set".to_string()));

    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let mut handler = StripeEventNotificationHandler::new(&client, WEBHOOK_SECRET, fallback_callback).unwrap();

    let context = context_during_handler.clone();
    let callback = move |_event, received_client: StripeClient| {
        context.set(received_client.get_stripe_context_header());
        ready(Ok(()))
    };

    handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    // Client initially has no context
    assert_eq!(None, stripe_context(&client));

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    // During handler, context was set to event's context
    assert_eq!(Some("event_context_456".to_string()), context_during_handler.get());

    // After handler, context is restored to null
    assert_eq!(None, stripe_context(&client));
}

/// What a recording fallback callback received.
#[derive(Clone, Default)]
struct Unhandled {
    on_unhandled_called: Shared<bool>,
    received_event: Shared<Option<EventNotification>>,
    received_client: Shared<Option<StripeClient>>,
    received_info: Shared<Option<UnhandledNotificationDetails>>,
}

impl Unhandled {
    /// `static function ($event, $client, $info) use (&$onUnhandledCalled, &$receivedEvent, &$receivedClient, &$receivedInfo) {...}`
    fn callback(&self) -> impl Fn(EventNotification, StripeClient, UnhandledNotificationDetails) -> std::future::Ready<HandlerResult> + Send + Sync + 'static {
        let this = self.clone();
        move |event, client, info| {
            this.on_unhandled_called.set(true);
            this.received_event.set(Some(event));
            this.received_client.set(Some(client));
            this.received_info.set(Some(info));
            ready(Ok(()))
        }
    }
}

#[tokio::test]
async fn test_unknown_event_routes_to_on_unhandled() {
    let f = set_up_fixture();
    let unhandled = Unhandled::default();

    let handler = StripeEventNotificationHandler::new(&f.client, WEBHOOK_SECRET, unhandled.callback()).unwrap();

    let payload = get_unknown_event_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    assert!(unhandled.on_unhandled_called.get());
    let received_event = unhandled.received_event.get().unwrap();
    assert!(received_event.is::<UnknownEventNotification>());
    assert_eq!(received_event.type_, "llama.created");
    let _received_client: StripeClient = unhandled.received_client.get().unwrap();
    let received_info: UnhandledNotificationDetails = unhandled.received_info.get().unwrap();
    assert!(!received_info.is_known_event_type);
}

#[tokio::test]
async fn test_known_unregistered_event_routes_to_on_unhandled() {
    let f = set_up_fixture();
    let unhandled = Unhandled::default();

    let handler = StripeEventNotificationHandler::new(&f.client, WEBHOOK_SECRET, unhandled.callback()).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    assert!(unhandled.on_unhandled_called.get());
    let received_event = unhandled.received_event.get().unwrap();
    assert!(received_event.is::<V1BillingMeterErrorReportTriggeredEventNotification>());
    assert_eq!(received_event.type_, "v1.billing.meter.error_report_triggered");
    let _received_client: StripeClient = unhandled.received_client.get().unwrap();
    let received_info: UnhandledNotificationDetails = unhandled.received_info.get().unwrap();
    assert!(received_info.is_known_event_type);
}

#[tokio::test]
async fn test_fallback_accepts_the_documented_notification_type() {
    let f = set_up_fixture();
    let received = Shared::new(Vec::new());

    // typed exactly as the documented callable signature: the fallback
    // receives the base `EventNotification`, whatever its class.
    let cell = received.clone();
    let fallback_callback = move |event: EventNotification, _client: StripeClient, info: UnhandledNotificationDetails| {
        cell.push((event, info));
        ready(Ok(()))
    };

    let handler = StripeEventNotificationHandler::new(&f.client, WEBHOOK_SECRET, fallback_callback).unwrap();

    let known_payload = get_v1_billing_meter_payload();
    handler.handle(&known_payload, generate_header(&known_payload)).await.unwrap();

    let unknown_payload = get_unknown_event_payload();
    handler.handle(&unknown_payload, generate_header(&unknown_payload)).await.unwrap();

    let received = received.get();
    assert_eq!(2, received.len());

    // a type this SDK knows about arrives as its specific subclass...
    assert!(received[0].0.is::<V1BillingMeterErrorReportTriggeredEventNotification>());
    assert!(received[0].1.is_known_event_type);

    // ...and one it doesn't arrives as UnknownEventNotification
    assert!(received[1].0.is::<UnknownEventNotification>());
    assert!(!received[1].1.is_known_event_type);
}

#[tokio::test]
async fn test_registered_event_does_not_call_on_unhandled() {
    let f = set_up_fixture();
    let callback_called = Shared::new(false);
    let on_unhandled_called = Shared::new(false);

    let called = callback_called.clone();
    let callback = move |_event, _client| {
        called.set(true);
        ready(Ok(()))
    };

    let called = on_unhandled_called.clone();
    let fallback_callback = move |_event, _client, _info| {
        called.set(true);
        ready(Ok(()))
    };

    let mut handler = StripeEventNotificationHandler::new(&f.client, WEBHOOK_SECRET, fallback_callback).unwrap();
    handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    assert!(callback_called.get());
    assert!(!on_unhandled_called.get());
}

#[tokio::test]
async fn test_handler_client_retains_configuration() {
    let _f = set_up_fixture();
    let api_key = "sk_test_custom_key";
    let original_context = "original_context_xyz";

    let client = StripeClient::new(json!({
        "api_key": api_key,
        "stripe_context": original_context,
    }))
    .unwrap();

    let received_api_key = Shared::new(None);
    let received_context = Shared::new(None);

    let mut handler = StripeEventNotificationHandler::new(&client, WEBHOOK_SECRET, fallback_callback).unwrap();

    let (key_cell, context_cell) = (received_api_key.clone(), received_context.clone());
    let callback = move |_event, received_client: StripeClient| {
        key_cell.set(received_client.get_api_key());
        context_cell.set(received_client.get_stripe_context_header());
        ready(Ok(()))
    };

    handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    assert_eq!(Some(api_key.to_string()), received_api_key.get());
    assert_eq!(Some("event_context_456".to_string()), received_context.get());
    assert_eq!(Some(original_context.to_string()), stripe_context(&client));
}

#[tokio::test]
async fn test_on_unhandled_receives_correct_info_for_unknown() {
    let f = set_up_fixture();
    let received_info = Shared::new(None);

    let cell = received_info.clone();
    let fallback_callback = move |_event, _client, info| {
        cell.set(Some(info));
        ready(Ok(()))
    };

    let handler = StripeEventNotificationHandler::new(&f.client, WEBHOOK_SECRET, fallback_callback).unwrap();

    let payload = get_unknown_event_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    let received_info: UnhandledNotificationDetails = received_info.get().unwrap();
    assert!(!received_info.is_known_event_type);
}

#[tokio::test]
async fn test_on_unhandled_receives_correct_info_for_known_unregistered() {
    let f = set_up_fixture();
    let received_info = Shared::new(None);

    let cell = received_info.clone();
    let fallback_callback = move |_event, _client, info| {
        cell.set(Some(info));
        ready(Ok(()))
    };

    let handler = StripeEventNotificationHandler::new(&f.client, WEBHOOK_SECRET, fallback_callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    let received_info: UnhandledNotificationDetails = received_info.get().unwrap();
    assert!(received_info.is_known_event_type);
}

#[tokio::test]
async fn test_validates_webhook_signature() {
    let f = set_up_fixture();

    let payload = get_v1_billing_meter_payload();
    let err = f.handler.handle(&payload, "invalid_signature").await.unwrap_err();
    assert!(err.downcast_ref::<stripe::Error>().expect("a stripe::Error").is_signature_verification());
}

#[tokio::test]
async fn test_registered_event_types_empty() {
    let f = set_up_fixture();
    let types = f.handler.get_registered_handlers();

    assert_eq!(Vec::<String>::new(), types);
}

#[tokio::test]
async fn test_registered_event_types_single() {
    let mut f = set_up_fixture();

    f.handler.on_v1_billing_meter_error_report_triggered(|_event, _client| ready(Ok(()))).unwrap();

    let types = f.handler.get_registered_handlers();

    assert_eq!(vec!["v1.billing.meter.error_report_triggered"], types);
}

#[tokio::test]
async fn test_registered_event_types_multiple_alphabetized() {
    let mut f = set_up_fixture();

    // Register in non-alphabetical order
    f.handler.on_v1_billing_meter_no_meter_found(|_event, _client| ready(Ok(()))).unwrap();
    f.handler.on_v1_billing_meter_error_report_triggered(|_event, _client| ready(Ok(()))).unwrap();

    let types = f.handler.get_registered_handlers();

    let expected = vec!["v1.billing.meter.error_report_triggered", "v1.billing.meter.no_meter_found"];

    assert_eq!(expected, types);
}

#[tokio::test]
async fn test_without_verification_routes_event_to_handler() {
    let f = set_up_fixture();
    let callback_called = Shared::new(false);
    let received_event = Shared::new(None);

    let mut handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, fallback_callback);

    let (called, received) = (callback_called.clone(), received_event.clone());
    let callback = move |event: V1BillingMeterErrorReportTriggeredEventNotification, _client| {
        called.set(true);
        received.set(Some(event));
        ready(Ok(()))
    };

    handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    handler.handle(&payload).await.unwrap();

    assert!(callback_called.get());
    assert!(received_event.get().unwrap().is::<V1BillingMeterErrorReportTriggeredEventNotification>());
}

#[tokio::test]
async fn test_without_verification_fallback_for_unregistered_event() {
    let f = set_up_fixture();
    let unhandled = Unhandled::default();

    let handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, unhandled.callback());

    let payload = get_v1_billing_meter_payload();
    handler.handle(&payload).await.unwrap();

    assert!(unhandled.on_unhandled_called.get());
    let received_info: UnhandledNotificationDetails = unhandled.received_info.get().unwrap();
    assert!(received_info.is_known_event_type);
}

#[tokio::test]
async fn test_without_verification_unknown_event_type() {
    let f = set_up_fixture();
    let unhandled = Unhandled::default();

    let handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, unhandled.callback());

    let payload = get_unknown_event_payload();
    handler.handle(&payload).await.unwrap();

    assert!(unhandled.on_unhandled_called.get());
    assert!(unhandled.received_event.get().unwrap().is::<UnknownEventNotification>());
    let received_info: UnhandledNotificationDetails = unhandled.received_info.get().unwrap();
    assert!(!received_info.is_known_event_type);
}

#[tokio::test]
async fn test_without_verification_context_propagation() {
    let f = set_up_fixture();
    let received_context = Shared::new(None);

    let mut handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, fallback_callback);

    let context = received_context.clone();
    let callback = move |_event, client: StripeClient| {
        context.set(client.get_stripe_context_header());
        ready(Ok(()))
    };

    handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    handler.handle(&payload).await.unwrap();

    assert_eq!(Some("event_context_456".to_string()), received_context.get());
}

#[tokio::test]
async fn test_without_verification_handle_accepts_only_the_payload() {
    let f = set_up_fixture();
    // The two handlers are siblings rather than parent and child, so this one
    // declares no signature parameter at all. In Rust the guarantee is the
    // method's signature itself: `handle` is usable as a function of the
    // handler and one argument, the payload.
    fn accepts_only_the_payload<'a, Fut: Future<Output = HandlerResult>>(handle: impl Fn(&'a StripeEventNotificationHandlerWithoutVerification, &'a str) -> Fut) -> impl Fn(&'a StripeEventNotificationHandlerWithoutVerification, &'a str) -> Fut {
        handle
    }
    let handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, fallback_callback);
    let payload = get_v1_billing_meter_payload();

    let handle = accepts_only_the_payload(|handler, payload| handler.handle(payload));
    handle(&handler, &payload).await.unwrap();
}

#[tokio::test]
async fn test_without_verification_static_factory() {
    let f = set_up_fixture();

    // The return type is the `assertInstanceOf`.
    let _handler: StripeEventNotificationHandlerWithoutVerification = StripeEventNotificationHandler::without_verification(&f.client, fallback_callback);
}

#[tokio::test]
async fn test_without_verification_client_factory() {
    let f = set_up_fixture();

    // The return type is the `assertInstanceOf`.
    let _handler: StripeEventNotificationHandlerWithoutVerification = f.client.notification_handler_without_verification(fallback_callback);
}

#[tokio::test]
async fn test_constructor_rejects_empty_secret() {
    let f = set_up_fixture();

    let err = StripeEventNotificationHandler::new(&f.client, "", fallback_callback).err().expect("Expected InvalidArgumentException was not thrown");
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("webhookSecret must be a non-empty string"));
}

#[tokio::test]
async fn test_handler_still_runs_with_no_pre_handle_registered() {
    let mut f = set_up_fixture();
    let callback_called = Shared::new(false);

    let called = callback_called.clone();
    let callback = move |_event, _client| {
        called.set(true);
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert!(callback_called.get());
}

#[tokio::test]
async fn test_pre_handle_returning_true_runs_first_then_handler() {
    let mut f = set_up_fixture();
    let order = Shared::new(Vec::new());

    let cell = order.clone();
    f.handler
        .pre_handle(move |_event, _client| {
            cell.push("preHandle");

            ready(Ok(true))
        })
        .unwrap();

    let cell = order.clone();
    let callback = move |_event, _client| {
        cell.push("handler");
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert_eq!(vec!["preHandle", "handler"], order.get());
}

#[tokio::test]
async fn test_pre_handle_returning_false_prevents_registered_handler() {
    let mut f = set_up_fixture();
    let handler_called = Shared::new(false);

    f.handler.pre_handle(|_event, _client| ready(Ok(false))).unwrap();

    let called = handler_called.clone();
    let callback = move |_event, _client| {
        called.set(true);
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert!(!handler_called.get());
}

#[tokio::test]
async fn test_pre_handle_returning_false_prevents_fallback() {
    let f = set_up_fixture();
    let fallback_called = Shared::new(false);

    let called = fallback_called.clone();
    let fallback_callback = move |_event, _client, _info| {
        called.set(true);
        ready(Ok(()))
    };

    let mut handler = StripeEventNotificationHandler::new(&f.client, WEBHOOK_SECRET, fallback_callback).unwrap();
    handler.pre_handle(|_event, _client| ready(Ok(false))).unwrap();

    let payload = get_unknown_event_payload();
    let sig_header = generate_header(&payload);
    handler.handle(&payload, &sig_header).await.unwrap();

    assert!(!fallback_called.get());
}

#[tokio::test]
async fn test_pre_handle_receives_context_scoped_client_and_handler_client_is_unmutated() {
    let mut f = set_up_fixture();
    let pre_handle_context = Shared::new(Some("not_set".to_string()));

    let context = pre_handle_context.clone();
    f.handler
        .pre_handle(move |_event, client: StripeClient| {
            context.set(client.get_stripe_context_header());

            ready(Ok(true))
        })
        .unwrap();

    f.handler.on_v1_billing_meter_error_report_triggered(|_event, _client| ready(Ok(()))).unwrap();

    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    assert_eq!(Some("event_context_456".to_string()), pre_handle_context.get());
    assert_eq!(Some("original_context_123".to_string()), stripe_context(&f.client));
}

#[tokio::test]
async fn test_pre_handle_throwing_propagates_and_prevents_handler() {
    let mut f = set_up_fixture();
    let handler_called = Shared::new(false);

    f.handler.pre_handle(|_event, _client| ready(Err(HandlerError::from(RuntimeException("preHandle error!"))))).unwrap();

    let called = handler_called.clone();
    let callback = move |_event, _client| {
        called.set(true);
        ready(Ok(()))
    };

    f.handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);

    let err = f.handler.handle(&payload, &sig_header).await.unwrap_err();

    assert!(!handler_called.get());

    let err = err.downcast_ref::<RuntimeException>().expect("the callback's RuntimeException");
    assert_eq!("preHandle error!", err.to_string());
}

#[tokio::test]
async fn test_cannot_register_pre_handle_after_handling() {
    let mut f = set_up_fixture();
    let payload = get_v1_billing_meter_payload();
    let sig_header = generate_header(&payload);
    f.handler.handle(&payload, &sig_header).await.unwrap();

    let err = f.handler.pre_handle(|_event, _client| ready(Ok(true))).unwrap_err();
    assert!(err.is_bad_method_call());
    assert!(err.message().contains("Cannot register new callbacks after an event has been handled"));
}

#[tokio::test]
async fn test_cannot_register_duplicate_pre_handle() {
    let mut f = set_up_fixture();
    f.handler.pre_handle(|_event, _client| ready(Ok(true))).unwrap();

    let err = f.handler.pre_handle(|_event, _client| ready(Ok(true))).unwrap_err();
    assert!(err.is_invalid_argument());
}

#[tokio::test]
async fn test_without_verification_pre_handle_returning_false_prevents_handler() {
    let f = set_up_fixture();
    let handler_called = Shared::new(false);

    let mut handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, fallback_callback);

    handler.pre_handle(|_event, _client| ready(Ok(false))).unwrap();

    let called = handler_called.clone();
    let callback = move |_event, _client| {
        called.set(true);
        ready(Ok(()))
    };

    handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    handler.handle(&payload).await.unwrap();

    assert!(!handler_called.get());
}

#[tokio::test]
async fn test_without_verification_pre_handle_returning_false_prevents_fallback() {
    let f = set_up_fixture();
    let fallback_called = Shared::new(false);

    let called = fallback_called.clone();
    let fallback_callback = move |_event, _client, _info| {
        called.set(true);
        ready(Ok(()))
    };

    let mut handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, fallback_callback);

    handler.pre_handle(|_event, _client| ready(Ok(false))).unwrap();

    let payload = get_unknown_event_payload();
    handler.handle(&payload).await.unwrap();

    assert!(!fallback_called.get());
}

#[tokio::test]
async fn test_without_verification_pre_handle_returning_true_runs_handler() {
    let f = set_up_fixture();
    let order = Shared::new(Vec::new());

    let mut handler = StripeEventNotificationHandlerWithoutVerification::new(&f.client, fallback_callback);

    let cell = order.clone();
    handler
        .pre_handle(move |_event, _client| {
            cell.push("preHandle");

            ready(Ok(true))
        })
        .unwrap();

    let cell = order.clone();
    let callback = move |_event, _client| {
        cell.push("handler");
        ready(Ok(()))
    };

    handler.on_v1_billing_meter_error_report_triggered(callback).unwrap();

    let payload = get_v1_billing_meter_payload();
    handler.handle(&payload).await.unwrap();

    assert_eq!(vec!["preHandle", "handler"], order.get());
}
