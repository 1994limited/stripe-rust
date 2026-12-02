//! Tests against the real Stripe API, in test mode.
//!
//! Every test is `#[ignore]`d and also skips itself unless
//! `STRIPE_LIVE_TEST_KEY` holds a test-mode secret key (`sk_test_...`, which
//! is also what a sandbox key looks like, or a restricted `rk_test_...`).
//! A live-mode key is refused. Run them with:
//!
//! ```bash
//! STRIPE_LIVE_TEST_KEY=sk_test_... cargo test --test live_test -- --ignored
//! ```
//!
//! Each test deletes or cancels what it creates, also when it fails.

use futures_util::FutureExt;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use stripe::{Customer, PaymentIntent, StripeClient, Webhook, json};

type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

const KEY_VAR: &str = "STRIPE_LIVE_TEST_KEY";

/// Whether `key` can only touch test-mode (or sandbox) data.
fn is_test_mode_key(key: &str) -> bool {
    key.starts_with("sk_test_") || key.starts_with("rk_test_")
}

/// The client for the live suite; `None` (skip) when no key is configured.
///
/// # Panics
///
/// If the key is not a test-mode key: these tests create and delete data.
fn live_client() -> Option<StripeClient> {
    let key = match std::env::var(KEY_VAR) {
        Ok(key) if !key.trim().is_empty() => key.trim().to_string(),
        _ => {
            eprintln!("skipped: set {KEY_VAR} to a test-mode secret key to run the live suite");
            return None;
        }
    };
    assert!(is_test_mode_key(&key), "{KEY_VAR} must be a test-mode key (sk_test_... or rk_test_...); refusing to run the live suite with anything else");
    Some(StripeClient::new(json!({"api_key": key, "max_network_retries": 2})).expect("a valid client configuration"))
}

/// What a test created, to be removed when it ends.
#[derive(Default)]
struct Created {
    subscriptions: Vec<String>,
    payment_intents: Vec<String>,
    customers: Vec<String>,
    products: Vec<String>,
}

#[derive(Clone, Default)]
struct Cleanup(Arc<Mutex<Created>>);

impl Cleanup {
    fn subscription(&self, id: &str) {
        self.0.lock().unwrap().subscriptions.push(id.to_string());
    }
    fn payment_intent(&self, id: &str) {
        self.0.lock().unwrap().payment_intents.push(id.to_string());
    }
    fn customer(&self, id: &str) {
        self.0.lock().unwrap().customers.push(id.to_string());
    }
    fn product(&self, id: &str) {
        self.0.lock().unwrap().products.push(id.to_string());
    }

    /// Best effort, in dependency order. Something already gone
    /// (`resource_missing`) or already finished is fine; anything else is
    /// reported.
    async fn run(&self, stripe: &StripeClient) {
        let created = std::mem::take(&mut *self.0.lock().unwrap());
        let report = |what: &str, id: &str, e: stripe::Error| {
            if !e.is_resource_missing() {
                eprintln!("cleanup: could not remove {what} {id}: {e} ({:?})", e.code());
            }
        };
        for id in &created.subscriptions {
            if let Err(e) = stripe.subscriptions().cancel(id).await {
                report("subscription", id, e);
            }
        }
        for id in &created.payment_intents {
            // Only an unfinished PaymentIntent can be cancelled; a succeeded
            // one is left as the record of a (test-mode) payment.
            if let Err(e) = stripe.payment_intents().cancel(id, ()).await {
                if e.code() != Some("payment_intent_unexpected_state") {
                    report("payment intent", id, e);
                }
            }
        }
        for id in &created.customers {
            if let Err(e) = stripe.customers().delete(id).await {
                report("customer", id, e);
            }
        }
        for id in &created.products {
            // A product with prices cannot be deleted; archive it instead.
            if stripe.products().delete(id).await.is_err() {
                if let Err(e) = stripe.products().update(id, json!({"active": false})).await {
                    report("product", id, e);
                }
            }
        }
    }
}

/// Runs `body` with a live client, then removes what it registered with the
/// [`Cleanup`], whether it returned an error, panicked or passed.
async fn live<F, Fut>(body: F)
where
    F: FnOnce(StripeClient, Cleanup) -> Fut,
    Fut: Future<Output = TestResult>,
{
    let Some(stripe) = live_client() else { return };
    let cleanup = Cleanup::default();
    let outcome = AssertUnwindSafe(body(stripe.clone(), cleanup.clone())).catch_unwind().await;
    cleanup.run(&stripe).await;
    match outcome {
        Ok(result) => result.unwrap_or_else(|e| panic!("{e}")),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// A name that identifies data left behind by this suite, should cleanup
/// ever fail.
fn label(test: &str) -> String {
    format!("stripe-rust live test: {test}")
}

fn unique(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    format!("{prefix}-{nanos}-{}", std::process::id())
}

/// A customer with the test card `payment_method` attached and set as the
/// default for invoices. Returns the customer and the attached payment
/// method's ID.
async fn customer_with_card(stripe: &StripeClient, cleanup: &Cleanup, test: &str, payment_method: &str) -> stripe::Result<(Customer, String)> {
    let customer = stripe.customers().create(json!({"description": label(test), "email": "live-test@example.com"})).await?;
    let customer_id = customer.id().expect("a customer has an id").to_string();
    cleanup.customer(&customer_id);

    let attached = stripe.payment_methods().attach(payment_method, json!({"customer": customer_id})).await?;
    let payment_method_id = attached.id().expect("a payment method has an id").to_string();
    let customer = stripe.customers().update(&customer_id, json!({"invoice_settings": {"default_payment_method": payment_method_id}})).await?;
    Ok((customer, payment_method_id))
}

/// A product with a monthly recurring price. Returns the price ID.
async fn monthly_price(stripe: &StripeClient, cleanup: &Cleanup, test: &str) -> stripe::Result<String> {
    let product = stripe.products().create(json!({"name": label(test)})).await?;
    let product_id = product.id().expect("a product has an id").to_string();
    cleanup.product(&product_id);

    let price = stripe.prices().create(json!({"product": product_id, "currency": "usd", "unit_amount": 1500, "recurring": {"interval": "month"}})).await?;
    assert_eq!(price["recurring"]["interval"], "month");
    Ok(price.id().expect("a price has an id").to_string())
}

/// Creates and confirms a card PaymentIntent for `customer`.
async fn pay(stripe: &StripeClient, cleanup: &Cleanup, test: &str, customer: &str, payment_method: &str, amount: i64) -> stripe::Result<PaymentIntent> {
    let intent = stripe
        .payment_intents()
        .create(json!({"amount": amount, "currency": "usd", "customer": customer, "payment_method": payment_method, "payment_method_types": ["card"], "description": label(test)}))
        .await?;
    let id = intent.id().expect("a payment intent has an id").to_string();
    cleanup.payment_intent(&id);
    assert_eq!(intent["status"], "requires_confirmation");

    stripe.payment_intents().confirm(&id, ()).await
}

#[test]
fn only_test_mode_keys_are_accepted() {
    assert!(is_test_mode_key("sk_test_123") && is_test_mode_key("rk_test_123"));
    for key in ["sk_live_123", "rk_live_123", "pk_test_123", "pk_live_123", "sk_123", ""] {
        assert!(!is_test_mode_key(key), "{key}");
    }
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn customer_create_retrieve_update_delete() {
    live(|stripe, cleanup| async move {
        let created = stripe.customers().create(json!({"email": "jenny.rosen@example.com", "description": label("customer crud"), "metadata": {"plan": "pro"}})).await?;
        let id = created.id().expect("a customer has an id").to_string();
        cleanup.customer(&id);
        assert!(id.starts_with("cus_"), "{id}");
        assert_eq!(created["email"], "jenny.rosen@example.com");
        assert_eq!(created["metadata"]["plan"], "pro");
        assert_eq!(created["livemode"], false);

        let mut customer = stripe.customers().retrieve(&id).await?;
        assert_eq!(customer.id(), Some(id.as_str()));
        assert_eq!(customer["email"], "jenny.rosen@example.com");

        let updated = stripe.customers().update(&id, json!({"name": "Jenny Rosen", "metadata": {"plan": "team"}})).await?;
        assert_eq!(updated["name"], "Jenny Rosen");
        assert_eq!(updated["metadata"]["plan"], "team");

        // The object belongs to the client that fetched it: `save` and
        // `refresh` need no process-wide configuration.
        customer.set("description", label("customer crud, saved"))?;
        customer.save(()).await?;
        assert_eq!(customer["description"], label("customer crud, saved").as_str());
        customer.refresh().await?;
        assert_eq!(customer["name"], "Jenny Rosen");

        let deleted = stripe.customers().delete(&id).await?;
        assert!(deleted.is_deleted());
        assert_eq!(deleted.id(), Some(id.as_str()));

        // Stripe keeps answering for a deleted customer, flagged as deleted.
        assert!(stripe.customers().retrieve(&id).await?.is_deleted());
        let missing = stripe.customers().retrieve("cus_stripe_rust_does_not_exist").await.unwrap_err();
        assert!(missing.is_resource_missing() && missing.is_invalid_request(), "{missing:?}");
        assert_eq!(missing.status(), Some(404));
        assert!(missing.request_id().is_some_and(|id| id.starts_with("req_")), "{missing:?}");
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn attach_a_card_and_confirm_a_payment_intent() {
    live(|stripe, cleanup| async move {
        let test = "payment intent";
        let (customer, payment_method) = customer_with_card(&stripe, &cleanup, test, "pm_card_visa").await?;
        let customer_id = customer.id().expect("a customer has an id");
        assert!(payment_method.starts_with("pm_"), "{payment_method}");
        assert_eq!(customer["invoice_settings"]["default_payment_method"], payment_method.as_str());

        let attached = stripe.payment_methods().retrieve(&payment_method).await?;
        assert_eq!(attached["customer"], customer_id);
        assert_eq!(attached["card"]["brand"], "visa");

        let intent = pay(&stripe, &cleanup, test, customer_id, &payment_method, 2000).await?;
        assert_eq!(intent["status"], "succeeded");
        assert_eq!(intent["amount_received"], 2000);
        assert_eq!(intent["customer"], customer_id);
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn subscription_with_expanded_latest_invoice() {
    live(|stripe, cleanup| async move {
        let test = "subscription";
        let price = monthly_price(&stripe, &cleanup, test).await?;
        let (customer, _) = customer_with_card(&stripe, &cleanup, test, "pm_card_visa").await?;
        let customer_id = customer.id().expect("a customer has an id");

        // At the API version this library pins, an invoice no longer has a
        // `payment_intent` field (removed in 2025-03-31.basil): its payments
        // are the `payments` list, which is only included when expanded, and
        // each payment names its PaymentIntent.
        let subscription = stripe.subscriptions().create(json!({"customer": customer_id, "items": [{"price": price}]})).expand(["latest_invoice.payments"]).await?;
        let subscription_id = subscription.id().expect("a subscription has an id").to_string();
        cleanup.subscription(&subscription_id);
        assert_eq!(subscription["status"], "active");
        assert_eq!(subscription["items"]["data"][0]["price"]["id"], price.as_str());

        // Expanded: an object, not an ID.
        let invoice = subscription.object("latest_invoice").expect("latest_invoice is expanded into an invoice object");
        assert!(invoice.is::<stripe::Invoice>(), "{}", invoice.class_name());
        assert_eq!(invoice["status"], "paid");
        assert_eq!(invoice["amount_paid"], 1500);
        assert_eq!(invoice["customer"], customer_id);

        let payment = &invoice["payments"]["data"][0];
        assert_eq!(payment["status"], "paid", "{payment:?}");
        let intent_id = payment["payment"]["payment_intent"].as_str().expect("the invoice payment names its PaymentIntent").to_string();
        let intent = stripe.payment_intents().retrieve(&intent_id).await?;
        assert_eq!(intent["status"], "succeeded");
        assert_eq!(intent["amount"], 1500);

        // Without the expansion the same field is the invoice's ID.
        let plain = stripe.subscriptions().retrieve(&subscription_id).await?;
        assert_eq!(plain["latest_invoice"], invoice.id().expect("an invoice has an id"));

        let cancelled = stripe.subscriptions().cancel(&subscription_id).await?;
        assert_eq!(cancelled["status"], "canceled");
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn invoices_list_with_auto_paging() {
    live(|stripe, cleanup| async move {
        let test = "invoice paging";
        let price = monthly_price(&stripe, &cleanup, test).await?;
        let (customer, _) = customer_with_card(&stripe, &cleanup, test, "pm_card_visa").await?;
        let customer_id = customer.id().expect("a customer has an id").to_string();

        // Three subscriptions: three invoices.
        let mut expected = Vec::new();
        for _ in 0..3 {
            let subscription = stripe.subscriptions().create(json!({"customer": customer_id, "items": [{"price": price}]})).await?;
            cleanup.subscription(subscription.id().expect("a subscription has an id"));
            expected.push(subscription["latest_invoice"].as_str().expect("an invoice id").to_string());
        }

        // One invoice per page, so that auto-paging has to fetch every page.
        let first_page = stripe.invoices().list(json!({"customer": customer_id, "limit": 1})).await?;
        assert_eq!(first_page.count(), 1);
        assert_eq!(first_page["has_more"], true);

        let mut seen = Vec::new();
        let mut invoices = first_page.auto_paging_iterator();
        while let Some(invoice) = invoices.next().await? {
            assert_eq!(invoice["customer"], customer_id.as_str());
            seen.push(invoice.id().expect("an invoice has an id").to_string());
        }
        // Newest first.
        expected.reverse();
        assert_eq!(seen, expected);

        // The second page, asked for explicitly.
        let mut first_page = first_page;
        let second_page = first_page.next_page((), ()).await?;
        assert_eq!(second_page.first().and_then(|invoice| invoice.id()), Some(expected[1].as_str()));
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn refund_a_payment() {
    live(|stripe, cleanup| async move {
        let test = "refund";
        let (customer, payment_method) = customer_with_card(&stripe, &cleanup, test, "pm_card_visa").await?;
        let intent = pay(&stripe, &cleanup, test, customer.id().expect("a customer has an id"), &payment_method, 2000).await?;
        let intent_id = intent.id().expect("a payment intent has an id");
        assert_eq!(intent["status"], "succeeded");

        let partial = stripe.refunds().create(json!({"payment_intent": intent_id, "amount": 500, "reason": "requested_by_customer"})).await?;
        assert_eq!(partial["status"], "succeeded");
        assert_eq!(partial["amount"], 500);
        assert_eq!(partial["payment_intent"], intent_id);

        // Without an amount: the remainder.
        let rest = stripe.refunds().create(json!({"payment_intent": intent_id})).await?;
        assert_eq!(rest["amount"], 1500);
        assert_eq!(stripe.refunds().retrieve(rest.id().expect("a refund has an id")).await?["status"], "succeeded");

        // Nothing is left to refund.
        let again = stripe.refunds().create(json!({"payment_intent": intent_id})).await.unwrap_err();
        assert!(again.is_invalid_request(), "{again:?}");
        assert_eq!(again.code(), Some("charge_already_refunded"));
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn a_declined_card_is_a_card_error() {
    live(|stripe, cleanup| async move {
        let customer = stripe.customers().create(json!({"description": label("declined card")})).await?;
        let customer_id = customer.id().expect("a customer has an id").to_string();
        cleanup.customer(&customer_id);

        let declined = stripe
            .payment_intents()
            .create(json!({"amount": 2000, "currency": "usd", "customer": customer_id, "payment_method": "pm_card_chargeDeclined", "payment_method_types": ["card"], "confirm": true, "description": label("declined card")}))
            .await
            .unwrap_err();
        // The declined attempt still created a PaymentIntent.
        if let Some(id) = declined.error_object().and_then(|error| error["payment_intent"]["id"].as_str()) {
            cleanup.payment_intent(id);
        }

        assert!(declined.is_card_error(), "{declined:?}");
        assert_eq!(declined.status(), Some(402));
        assert_eq!(declined.code(), Some("card_declined"));
        assert_eq!(declined.decline_code(), Some("generic_decline"));
        assert!(declined.request_id().is_some_and(|id| id.starts_with("req_")), "{declined:?}");
        assert!(!declined.is_retryable() && !declined.is_invalid_request());
        // One line, the issuer-facing message, no request ID or stack trace.
        assert_eq!(declined.to_string(), "Your card was declined.");
        assert_eq!(declined.error_object().expect("an error object")["type"], "card_error");
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn an_idempotency_key_replays_the_first_response() {
    live(|stripe, cleanup| async move {
        let key = unique("stripe-rust-live");
        let params = json!({"description": label("idempotency"), "email": "idempotent@example.com"});

        let first = stripe.customers().create(&params).idempotency_key(key.as_str()).await?;
        let id = first.id().expect("a customer has an id").to_string();
        cleanup.customer(&id);
        let replayed = |customer: &Customer| customer.get_last_response().and_then(|r| r.headers.get("Idempotent-Replayed")).map(str::to_string);
        assert_eq!(replayed(&first), None);

        // Same key, same parameters: the same object, not a second customer.
        let second = stripe.customers().create(&params).idempotency_key(key.as_str()).await?;
        cleanup.customer(second.id().expect("a customer has an id"));
        assert_eq!(second.id(), Some(id.as_str()));
        assert_eq!(second["created"], first["created"]);
        assert_eq!(replayed(&second).as_deref(), Some("true"));

        // Same key, other parameters: refused.
        let conflict = stripe.customers().create(json!({"description": label("idempotency, other parameters")})).idempotency_key(key.as_str()).await.unwrap_err();
        assert!(conflict.is_idempotency_error(), "{conflict:?}");
        assert_eq!(conflict.status(), Some(400));
        assert!(!conflict.is_retryable());
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "talks to the live Stripe API; needs STRIPE_LIVE_TEST_KEY"]
async fn webhook_signature_round_trip() {
    live(|stripe, cleanup| async move {
        // A real object as the event's payload.
        let customer = stripe.customers().create(json!({"description": label("webhook")})).await?;
        let customer_id = customer.id().expect("a customer has an id").to_string();
        cleanup.customer(&customer_id);

        let payload = serde_json::to_string(&json!({
            "id": "evt_stripe_rust_live_test",
            "object": "event",
            "type": "customer.created",
            "livemode": false,
            "data": {"object": customer.to_array().to_json()},
        }))?;

        // The signature Stripe would send, computed here: HMAC-SHA256 of
        // "<timestamp>.<payload>" with the endpoint's secret.
        let secret = "whsec_stripe_rust_live_test";
        let timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
        let sign = |secret: &str, payload: &str| {
            let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
            mac.update(format!("{timestamp}.{payload}").as_bytes());
            format!("t={timestamp},v1={}", hex::encode(mac.finalize().into_bytes()))
        };
        let header = sign(secret, &payload);

        let event = Webhook::construct_event(&payload, &header, secret, Webhook::DEFAULT_TOLERANCE)?;
        assert!(event.is::<stripe::Event>(), "{}", event.class_name());
        assert_eq!(event["type"], "customer.created");
        let object = event["data"]["object"].as_object().expect("the event carries the customer");
        assert!(object.is::<Customer>());
        assert_eq!(object.id(), Some(customer_id.as_str()));
        // The library's own signer agrees with the local computation.
        assert_eq!(stripe::WebhookSignature::generate_signature_header(&payload, secret, timestamp as i64), header);

        // A tampered payload, another secret and a stale timestamp all fail.
        let tampered = payload.replace(&customer_id, "cus_someone_else");
        for (payload, header, secret) in [(tampered.as_str(), header.as_str(), secret), (payload.as_str(), header.as_str(), "whsec_other"), (payload.as_str(), sign("whsec_other", &payload).as_str(), secret)] {
            let e = Webhook::construct_event(payload, header, secret, Webhook::DEFAULT_TOLERANCE).unwrap_err();
            assert!(e.is_signature_verification(), "{e:?}");
        }
        let stale = {
            let old = timestamp - 3600;
            let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
            mac.update(format!("{old}.{payload}").as_bytes());
            format!("t={old},v1={}", hex::encode(mac.finalize().into_bytes()))
        };
        assert!(Webhook::construct_event(&payload, &stale, secret, Webhook::DEFAULT_TOLERANCE).unwrap_err().is_signature_verification());
        Ok(())
    })
    .await;
}
