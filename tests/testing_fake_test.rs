//! Tests for `stripe::testing::fake()`. No PHP counterpart.
//!
//! None of these tests take the `TestHelper` lock or touch process-wide
//! configuration: a fake is self-contained, so they run in parallel.

use std::error::Error as _;
use stripe::testing::{FakeResponse, fake};
use stripe::{Collection, Customer, StripeClient, StripeObject, Value, json};

async fn create_customer(stripe: &StripeClient, email: &str) -> stripe::Result<StripeObject> {
    stripe.request("post", "/v1/customers", json!({"email": email}).into(), ()).await
}

async fn get(stripe: &StripeClient, path: &str) -> stripe::Result<StripeObject> {
    stripe.request("get", path, Value::Null, ()).await
}

/// The message of the panic `f` ends with.
fn panic_message(f: impl FnOnce()) -> String {
    let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).expect_err("expected a panic");
    payload.downcast_ref::<String>().cloned().or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

fn block_on<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
}

#[tokio::test]
async fn responds_and_records() {
    let stripe = fake();
    stripe.respond("POST", "/v1/customers", json!({"id": "cus_1", "object": "customer", "email": "a@b.c"}));

    let customer = create_customer(&stripe.client(), "a@b.c").await.unwrap();
    assert!(customer.is::<Customer>());
    assert_eq!(customer.id(), Some("cus_1"));

    stripe.assert_sent(|req| req.method == "POST" && req.path == "/v1/customers" && req.params["email"] == "a@b.c");
    stripe.assert_sent(|req| req.is("post", "/v1/customers"));
    stripe.assert_not_sent(|req| req.method == "DELETE");
    stripe.assert_sent_count(1);

    let requests = stripe.requests();
    let req = &requests[0];
    assert_eq!(req.url, "https://api.stripe.com/v1/customers");
    assert_eq!(req.api_key.as_deref(), Some("sk_test_fake"));
    assert_eq!(req.header("authorization"), Some("Bearer sk_test_fake"));
    assert_eq!(req.header("content-type"), Some("application/x-www-form-urlencoded"));
    assert_eq!((req.stripe_account.as_deref(), req.idempotency_key.as_deref()), (None, None));
    assert!(req.stripe_version.is_some());
    assert_eq!(req.api_mode, "v1");
    assert!(!req.has_file);
}

#[tokio::test]
async fn records_request_options_and_redacts_the_key_in_debug() {
    let stripe = fake();
    stripe.respond("POST", "/v1/customers", json!({"id": "cus_1", "object": "customer"}));
    let client = stripe.client_with(json!({"api_key": "sk_test_abcdefgh12345678", "stripe_account": "acct_default"}));

    client.request("post", "/v1/customers", json!({"name": "Jenny"}).into(), json!({"idempotency_key": "key_1", "stripe_account": "acct_123"})).await.unwrap();

    let req = stripe.requests().remove(0);
    assert_eq!(req.api_key.as_deref(), Some("sk_test_abcdefgh12345678"));
    assert_eq!(req.stripe_account.as_deref(), Some("acct_123"));
    assert_eq!(req.idempotency_key.as_deref(), Some("key_1"));

    let debug = format!("{req:?} {stripe:?}");
    assert!(!debug.contains("abcdefgh1234"), "{debug}");
    assert!(debug.contains("5678") && debug.contains("acct_123") && debug.contains("key_1"), "{debug}");
}

#[tokio::test]
async fn patterns() {
    let stripe = fake();
    stripe
        .respond("GET", "/v1/customers/*", json!({"id": "cus_any", "object": "customer"}))
        .respond("GET", "/v1/customers/*/sources/card_*", json!({"id": "card_1", "object": "card"}))
        .respond("*", "/v1/invoices/**", json!({"id": "in_1", "object": "invoice"}))
        .respond("GET", "https://files.stripe.com/**", json!({"id": "file_1", "object": "file"}));
    let client = stripe.client();

    assert_eq!(get(&client, "/v1/customers/cus_1").await.unwrap().id(), Some("cus_any"));
    // The query string is not part of the match.
    assert_eq!(get(&client, "/v1/customers/cus_1?expand[]=sources").await.unwrap().id(), Some("cus_any"));
    assert_eq!(stripe.requests()[1].query.as_deref(), Some("expand[]=sources"));
    assert_eq!(get(&client, "/v1/customers/cus_1/sources/card_9").await.unwrap().id(), Some("card_1"));
    assert_eq!(get(&client, "/v1/invoices/in_1/lines").await.unwrap().id(), Some("in_1"));
    assert_eq!(client.request("post", "/v1/invoices/in_1/pay", Value::Null, ()).await.unwrap().id(), Some("in_1"));
    assert_eq!(client.request("get", "/v1/files/file_1", Value::Null, json!({"api_base": "https://files.stripe.com"})).await.unwrap().id(), Some("file_1"));
}

/// `*` is exactly one segment; the method must match.
#[test]
fn patterns_that_do_not_match() {
    for (method, path) in [("get", "/v1/customers"), ("get", "/v1/customers/cus_1/sources"), ("get", "/v1/customers/cus_1/sources/ba_1"), ("delete", "/v1/customers/cus_1"), ("get", "/v1/files/file_1")] {
        let stripe = fake();
        stripe.respond("GET", "/v1/customers/*", json!({})).respond("GET", "/v1/customers/*/sources/card_*", json!({})).respond("GET", "https://files.stripe.com/**", json!({}));
        let client = stripe.client();
        let message = panic_message(move || {
            block_on(async { client.request(method, path, Value::Null, ()).await }).ok();
            std::mem::forget(stripe);
        });
        assert!(message.contains("stray request"), "{method} {path}: {message}");
    }
}

#[tokio::test]
async fn errors_are_real_api_errors() {
    let stripe = fake();
    stripe
        .on("POST", "/v1/payment_intents")
        .error(402, json!({"type": "card_error", "code": "card_declined", "decline_code": "insufficient_funds", "message": "Your card has insufficient funds."}))
        .on("GET", "/v1/customers/*")
        .respond_with(404, json!({"error": {"type": "invalid_request_error", "code": "resource_missing", "message": "No such customer: 'cus_x'"}}))
        .on("GET", "/v1/balance")
        .reply(429)
        .on("POST", "/v1/refunds")
        .fail_connection()
        .on("GET", "/v1/garbled")
        .reply(FakeResponse::raw(200, "<html>"))
        .on("GET", "/v1/busy")
        .reply(FakeResponse::error(409, json!({"message": "lock timeout"})).header("Stripe-Should-Retry", "false"));
    let client = stripe.client();

    let declined = client.request("post", "/v1/payment_intents", Value::Null, ()).await.unwrap_err();
    assert!(declined.is_card_error());
    assert_eq!(declined.decline_code(), Some("insufficient_funds"));
    assert_eq!(declined.to_string(), "Your card has insufficient funds.");
    assert_eq!(declined.request_id(), Some("req_fake_1"));

    let missing = get(&client, "/v1/customers/cus_x").await.unwrap_err();
    assert!(missing.is_resource_missing() && missing.status() == Some(404));

    let limited = get(&client, "/v1/balance").await.unwrap_err();
    assert!(limited.is_rate_limited() && limited.is_retryable());

    let offline = client.request("post", "/v1/refunds", Value::Null, ()).await.unwrap_err();
    assert!(offline.is_connection_error() && offline.is_retryable() && offline.source().is_some());

    assert!(get(&client, "/v1/garbled").await.unwrap_err().is_unexpected_value());
    assert!(!get(&client, "/v1/busy").await.unwrap_err().is_retryable());
    stripe.assert_sent_count(6);
}

#[tokio::test]
async fn sequences_answer_in_order_then_fall_through() {
    let stripe = fake();
    stripe
        .on("GET", "/v1/customers")
        .sequence([
            json!({"object": "list", "url": "/v1/customers", "has_more": true, "data": [{"id": "cus_1", "object": "customer"}]}),
            json!({"object": "list", "url": "/v1/customers", "has_more": false, "data": [{"id": "cus_2", "object": "customer"}]}),
        ])
        .on("POST", "/v1/charges")
        .sequence([FakeResponse::connection_error(), FakeResponse::from(503), json!({"id": "ch_1", "object": "charge"}).into()])
        // The fallback once the sequence above has run out.
        .on("POST", "/v1/charges")
        .error(400, json!({"message": "already charged"}));
    let client = stripe.client();

    // Auto-paging walks the sequence through the fake.
    let first: Collection<Customer> = client.request_collection("get", "/v1/customers", json!({"limit": 1}).into(), ()).await.unwrap().cast();
    let ids: Vec<String> = first.into_auto_paging_iterator().to_array().await.unwrap().iter().map(|c| c.id().unwrap().to_string()).collect();
    assert_eq!(ids, ["cus_1", "cus_2"]);
    stripe.assert_sent(|req| req.path == "/v1/customers" && req.params["starting_after"] == "cus_1" && req.params["limit"] == 1);

    let charge = || client.request("post", "/v1/charges", Value::Null, ());
    assert!(charge().await.unwrap_err().is_connection_error());
    assert_eq!(charge().await.unwrap_err().status(), Some(503));
    assert_eq!(charge().await.unwrap().id(), Some("ch_1"));
    assert_eq!(charge().await.unwrap_err().to_string(), "already charged");
}

#[tokio::test]
async fn responses_can_depend_on_the_request() {
    let stripe = fake();
    stripe.on("POST", "/v1/customers").respond_using(|req| match req.params["email"].as_str() {
        Some(email) => json!({"id": "cus_1", "object": "customer", "email": email}).into(),
        None => FakeResponse::error(400, json!({"type": "invalid_request_error", "param": "email", "message": "Missing required param: email."})),
    });
    let client = stripe.client();

    assert_eq!(create_customer(&client, "a@b.c").await.unwrap()["email"], "a@b.c");
    let e = client.request("post", "/v1/customers", Value::Null, ()).await.unwrap_err();
    assert!(e.is_invalid_request());
    assert_eq!(e.param(), Some("email"));
}

#[tokio::test]
async fn objects_from_the_fake_stay_on_the_fake() {
    let stripe = fake();
    stripe.respond("GET", "/v1/customers/cus_1", json!({"id": "cus_1", "object": "customer", "name": "Jenny"})).respond("POST", "/v1/customers/cus_1", json!({"id": "cus_1", "object": "customer", "name": "Jane"}));

    let mut customer: Customer = get(&stripe.client(), "/v1/customers/cus_1").await.unwrap().cast();
    customer.set("name", "Jane").unwrap();
    customer.save(()).await.unwrap();
    customer.refresh().await.unwrap();

    stripe.assert_sent(|req| req.method == "POST" && req.params["name"] == "Jane");
    stripe.assert_sent_count(3);
    assert!(stripe.requests().iter().all(|req| req.api_key.as_deref() == Some("sk_test_fake")));
}

#[tokio::test]
async fn streaming_requests_are_faked_too() {
    let stripe = fake();
    stripe.on("GET", "/v1/quotes/qt_1/pdf").reply(FakeResponse::raw(200, "%PDF-1.4")).on("GET", "/v1/quotes/qt_2/pdf").error(404, json!({"code": "resource_missing", "message": "No such quote"}));
    let client = stripe.client();

    let mut pdf = Vec::new();
    client.request_stream("get", "/v1/quotes/qt_1/pdf", &mut |chunk: &[u8]| pdf.extend_from_slice(chunk), Value::Null, ()).await.unwrap();
    assert_eq!(pdf, b"%PDF-1.4");

    let e = client.request_stream("get", "/v1/quotes/qt_2/pdf", &mut |_: &[u8]| {}, Value::Null, ()).await.unwrap_err();
    assert!(e.is_resource_missing());
}

#[test]
fn stray_requests_fail_the_test_with_a_clear_message() {
    let message = panic_message(|| {
        let stripe = fake();
        stripe.respond("GET", "/v1/customers/*", json!({}));
        stripe.on("GET", "/v1/charges").sequence([json!({})]);
        let client = stripe.client();
        block_on(async {
            get(&client, "/v1/charges").await.unwrap();
            client.request("post", "/v1/charges", json!({"amount": 100}).into(), ()).await.ok();
        });
    });
    assert!(message.starts_with("stray request to the Stripe fake: POST /v1/charges {\"amount\":100}"), "{message}");
    assert!(message.contains("not sent to the network"), "{message}");
    assert!(message.contains("GET /v1/customers/*"), "{message}");
    assert!(message.contains("GET /v1/charges (sequence, exhausted)"), "{message}");
    assert!(message.contains(r#"fake.respond("POST", "/v1/charges", json!({...}))"#), "{message}");

    let message = panic_message(|| {
        let stripe = fake();
        block_on(get(&stripe.client(), "/v1/balance")).ok();
    });
    assert!(message.contains("No responses are registered."), "{message}");
}

/// A stray request on another task panics there; dropping the fake reports
/// it on the test's own thread.
#[test]
fn stray_requests_on_other_tasks_fail_when_the_fake_is_dropped() {
    let message = panic_message(|| {
        let stripe = fake();
        let client = stripe.client();
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).build().unwrap();
        let joined = runtime.block_on(async { tokio::spawn(async move { get(&client, "/v1/balance").await.map(|_| ()) }).await });
        assert!(joined.unwrap_err().is_panic());
        // The request was recorded all the same.
        assert_eq!(stripe.requests().len(), 1);
        drop(stripe);
    });
    assert!(message.starts_with("stray request to the Stripe fake: GET /v1/balance"), "{message}");
}

#[test]
fn assertions_explain_what_was_sent() {
    let sent = || {
        let stripe = fake();
        stripe.respond("POST", "/v1/customers", json!({"id": "cus_1", "object": "customer"}));
        block_on(create_customer(&stripe.client(), "a@b.c")).unwrap();
        stripe
    };

    let message = panic_message(|| {
        sent().assert_sent(|req| req.method == "DELETE");
    });
    assert!(message.contains("none was. 1 request(s) were sent:\n  POST /v1/customers {\"email\":\"a@b.c\"}"), "{message}");

    let message = panic_message(|| {
        sent().assert_nothing_sent();
    });
    assert!(message.contains("expected no requests") && message.contains("POST /v1/customers"), "{message}");

    let message = panic_message(|| {
        sent().assert_sent_count(2);
    });
    assert!(message.contains("expected 2 request(s)"), "{message}");

    let message = panic_message(|| {
        sent().assert_not_sent(|req| req.path == "/v1/customers");
    });
    assert!(message.contains("but this one was: POST /v1/customers"), "{message}");

    let message = panic_message(|| {
        fake().assert_sent(|_| true);
    });
    assert!(message.contains("No requests were sent."), "{message}");

    fake().assert_nothing_sent().assert_sent_count(0);
    let stripe = sent();
    stripe.clear_requests();
    stripe.assert_nothing_sent();
}

/// The fake reads nothing process-wide: two fakes side by side, each with
/// its own clients, never see each other's requests.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fakes_are_isolated_from_each_other() {
    let mut tasks = Vec::new();
    for i in 0..8 {
        tasks.push(tokio::spawn(async move {
            let stripe = fake();
            stripe.respond("POST", "/v1/customers", json!({"id": format!("cus_{i}"), "object": "customer"}));
            let client = stripe.client_with(json!({"api_key": format!("sk_test_tenant_{i}")}));
            for _ in 0..10 {
                assert_eq!(create_customer(&client, "a@b.c").await.unwrap().id(), Some(format!("cus_{i}").as_str()));
                tokio::task::yield_now().await;
            }
            stripe.assert_sent_count(10);
            assert!(stripe.requests().iter().all(|req| req.api_key.as_deref() == Some(format!("sk_test_tenant_{i}").as_str())));
        }));
    }
    for task in tasks {
        task.await.unwrap();
    }
}
