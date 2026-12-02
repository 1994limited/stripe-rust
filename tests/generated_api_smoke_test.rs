//! Smoke test of the generated API: a sample of the calls in
//! `tests/Stripe/GeneratedExamplesTest.php` (the whole file is transpiled
//! into `tests/generated_examples_test.rs`), plus a few calls through the
//! legacy resource-level API that file does not cover.

mod common;
use common::{TestHelper, mock_url};
use stripe::base_stripe_client::{DEFAULT_API_BASE, DEFAULT_METER_EVENTS_BASE};
use stripe::{
    AccountLink, Collection, Customer, CustomerBalanceTransaction, Invoice, PaymentIntent, Person, SearchResult, StripeClass, StripeClient, StripeObject, TaxId, apps, checkout, json, terminal,
    test_helpers, v2,
};

/// `setUpService`: `[$this->client, $this->v2Client]`.
fn clients() -> (StripeClient, StripeClient) {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url(), "files_base": mock_url()})).unwrap();
    let v2_client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();
    (client, v2_client)
}

// -- v1 services ---------------------------------------------------------------

#[tokio::test]
async fn test_account_links_post() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("post", "/v1/account_links");
    let result = client
        .v1()
        .account_links()
        .create(
            json!({
                "account": "acct_xxxxxxxxxxxxx",
                "refresh_url": "https://example.com/reauth",
                "return_url": "https://example.com/return",
                "type": "account_onboarding",
            }),
            (),
        )
        .await
        .unwrap();
    assert!(result.is::<AccountLink>());
}

#[tokio::test]
async fn test_customers_post() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("post", "/v1/customers");
    let result = client.v1().customers().create(json!({"description": "My First Test Customer (created for API docs at https://www.stripe.com/docs/api)"}), ()).await.unwrap();
    assert!(result.is::<Customer>());
}

#[tokio::test]
async fn test_customers_post2() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("post", "/v1/customers/cus_xxxxxxxxxxxxx");
    let result = client.v1().customers().update("cus_xxxxxxxxxxxxx", json!({"metadata": {"order_id": "6735"}}), ()).await.unwrap();
    assert!(result.is::<Customer>());
}

#[tokio::test]
async fn test_customers_get() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/customers");
    let result = client.v1().customers().all(json!({"limit": 3}), ()).await.unwrap();
    assert!(result.is::<Collection>());
    assert!(result.data()[0].as_object().unwrap().is::<Customer>());
}

#[tokio::test]
async fn test_customers_get3() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/customers/cus_xxxxxxxxxxxxx");
    let result = client.v1().customers().retrieve("cus_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<Customer>());
}

#[tokio::test]
async fn test_customers_search_get() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/customers/search");
    let result = client.v1().customers().search(json!({"query": "name:'fakename' AND metadata['foo']:'bar'"}), ()).await.unwrap();
    assert!(result.is::<SearchResult>());
    assert!(result.data()[0].as_object().unwrap().is::<Customer>());
}

#[tokio::test]
async fn test_customers_delete() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("delete", "/v1/customers/cus_xxxxxxxxxxxxx");
    let result = client.v1().customers().delete("cus_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<Customer>());
}

/// A nested namespace.
#[tokio::test]
async fn test_checkout_sessions_expire_post() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("post", "/v1/checkout/sessions/sess_xyz/expire");
    let result = client.v1().checkout().sessions().expire("sess_xyz", json!([]), ()).await.unwrap();
    assert!(result.is::<checkout::Session>());
}

#[tokio::test]
async fn test_terminal_readers_get2() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/terminal/readers/tmr_xxxxxxxxxxxxx");
    let result = client.v1().terminal().readers().retrieve("tmr_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<terminal::Reader>());
}

#[tokio::test]
async fn test_apps_secrets_find_get() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/apps/secrets/find");
    let result = client
        .v1()
        .apps()
        .secrets()
        .find(
            json!({
                "name": "sec_123",
                "scope": {"type": "account"},
            }),
            (),
        )
        .await
        .unwrap();
    assert!(result.is::<apps::Secret>());
}

/// Nested resource operations.
#[tokio::test]
async fn test_accounts_persons_get() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/accounts/acct_xxxxxxxxxxxxx/persons");
    let result = client.v1().accounts().all_persons("acct_xxxxxxxxxxxxx", json!({"limit": 3}), ()).await.unwrap();
    assert!(result.is::<Collection>());
    assert!(result.data()[0].as_object().unwrap().is::<Person>());
}

#[tokio::test]
async fn test_customers_balance_transactions_get2() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/customers/cus_xxxxxxxxxxxxx/balance_transactions/cbtxn_xxxxxxxxxxxxx");
    let result = client.v1().customers().retrieve_balance_transaction("cus_xxxxxxxxxxxxx", "cbtxn_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<CustomerBalanceTransaction>());
}

#[tokio::test]
async fn test_customers_tax_ids_delete() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("delete", "/v1/customers/cus_xxxxxxxxxxxxx/tax_ids/txi_xxxxxxxxxxxxx");
    let result = client.v1().customers().delete_tax_id("cus_xxxxxxxxxxxxx", "txi_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<TaxId>());
}

/// Custom methods.
#[tokio::test]
async fn test_payment_intents_capture_post() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("post", "/v1/payment_intents/pi_xxxxxxxxxxxxx/capture");
    let result = client.v1().payment_intents().capture("pi_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<PaymentIntent>());
}

#[tokio::test]
async fn test_invoices_send_post() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("post", "/v1/invoices/in_xxxxxxxxxxxxx/send");
    let result = client.v1().invoices().send_invoice("in_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<Invoice>());
}

#[tokio::test]
async fn test_test_helpers_test_clocks_advance_post() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("post", "/v1/test_helpers/test_clocks/clock_xyz/advance");
    let result = client.v1().test_helpers().test_clocks().advance("clock_xyz", json!({"frozen_time": 142}), ()).await.unwrap();
    assert!(result.is::<test_helpers::TestClock>());
}

#[tokio::test]
async fn test_quotes_pdf_get() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request_stream("get", "/v1/quotes/qt_xxxxxxxxxxxxx/pdf", None, None, false, None);
    client.v1().quotes().pdf("qt_xxxxxxxxxxxxx", &mut |_chunk: &[u8]| {}, json!([]), ()).await.unwrap();
}

/// The root accessors (`$client->customers`) reach the same services.
#[tokio::test]
async fn test_customers_get3_via_root_accessors() {
    let t = TestHelper::set_up();
    let (client, _) = clients();
    t.expects_request("get", "/v1/customers/cus_xxxxxxxxxxxxx");
    let result = client.customers().retrieve("cus_xxxxxxxxxxxxx", json!([]), ()).await.unwrap();
    assert!(result.is::<Customer>());
}

// -- v2 services ---------------------------------------------------------------

#[tokio::test]
async fn test_v2_billing_meter_event_session_post() {
    let t = TestHelper::set_up();
    let (_, v2_client) = clients();
    t.stub_request(
        "post",
        "/v2/billing/meter_event_session",
        Some(json!([]).into()),
        None,
        false,
        json!({
            "object": "v2.billing.meter_event_session",
            "authentication_token": "authentication_token",
            "created": "1970-01-12T21:42:34.472Z",
            "expires_at": "1970-01-10T15:36:51.170Z",
            "id": "obj_123",
            "livemode": [],
        }),
        200,
        Some(DEFAULT_API_BASE),
    );
    let result = v2_client.v2().billing().meter_event_session().create(json!([]), ()).await.unwrap();
    assert!(result.is::<v2::billing::MeterEventSession>());
}

#[tokio::test]
async fn test_v2_billing_meter_event_stream_post() {
    let t = TestHelper::set_up();
    let (_, v2_client) = clients();
    let params = json!({
        "events": [
            {
                "event_name": "event_name",
                "identifier": "identifier",
                "payload": {"key": "payload"},
                "timestamp": "1970-01-01T15:18:46.294Z",
            },
        ],
    });
    t.stub_request("post", "/v2/billing/meter_event_stream", Some(params.clone().into()), None, false, json!([]), 200, Some(DEFAULT_METER_EVENTS_BASE));
    v2_client.v2().billing().meter_event_stream().create(params, ()).await.unwrap();
}

#[tokio::test]
async fn test_v2_core_event_get() {
    let t = TestHelper::set_up();
    let (_, v2_client) = clients();
    t.stub_request(
        "get",
        "/v2/core/events",
        Some(json!([]).into()),
        None,
        false,
        json!({
            // PHP: `'data' => ['0' => [...]]`, which is a list.
            "data": [
                {
                    "object": "v2.core.event",
                    "created": "1970-01-12T21:42:34.472Z",
                    "id": "obj_123",
                    "livemode": [],
                    "type": "type",
                },
            ],
            "next_page_url": null,
            "previous_page_url": null,
        }),
        200,
        Some(DEFAULT_API_BASE),
    );
    let result = v2_client.v2().core().events().all(json!([]), ()).await.unwrap();
    assert!(result.is::<v2::Collection>());
    assert!(result.data()[0].as_object().unwrap().is::<v2::core::Event>());
}

#[tokio::test]
async fn test_v2_core_event_destination_delete() {
    let t = TestHelper::set_up();
    let (_, v2_client) = clients();
    t.stub_request(
        "delete",
        "/v2/core/event_destinations/id_123",
        Some(json!([]).into()),
        None,
        false,
        json!({
            "id": "abc_123",
            "object": "some.object.tag",
        }),
        200,
        Some(DEFAULT_API_BASE),
    );
    let result = v2_client.v2().core().event_destinations().delete("id_123", json!([]), ()).await.unwrap();
    assert!(result.is::<v2::DeletedObject>());
}

/// A service reached through another service (`ServiceNavigatorTrait`).
#[tokio::test]
async fn test_v2_core_accounts_person_get() {
    let t = TestHelper::set_up();
    let (_, v2_client) = clients();
    t.stub_request(
        "get",
        "/v2/core/accounts/account_id_123/persons/id_123",
        None,
        None,
        false,
        json!({"object": "v2.core.account_person", "id": "obj_123", "account": "account"}),
        200,
        Some(DEFAULT_API_BASE),
    );
    let result = v2_client.v2().core().accounts().persons().retrieve("account_id_123", "id_123", json!([]), ()).await.unwrap();
    assert!(result.is::<v2::core::AccountPerson>());
}

// -- the legacy resource-level API -----------------------------------------------

#[tokio::test]
async fn test_resource_static_methods() {
    let t = TestHelper::set_up();

    t.expects_request("post", "/v1/customers");
    let customer = Customer::create(json!({"description": "created by the smoke test"}), ()).await.unwrap();
    assert!(customer.is::<Customer>());
    assert_eq!("stripe::Customer", customer.class_name());

    t.expects_request("get", "/v1/customers/cus_123");
    let customer = Customer::retrieve("cus_123", ()).await.unwrap();
    assert!(customer.is::<Customer>());

    t.expects_request("get", "/v1/customers");
    let customers = Customer::all(json!({"limit": 3}), ()).await.unwrap();
    assert!(customers.is::<Collection>());
    assert!(customers.data()[0].as_object().unwrap().is::<Customer>());

    t.expects_request("get", "/v1/customers/search");
    let customers = Customer::search(json!({"query": "name:'fakename'"}), ()).await.unwrap();
    assert!(customers.is::<SearchResult>());

    t.expects_request("post", "/v1/customers/cus_123");
    let customer = Customer::update("cus_123", json!({"name": "name"}), ()).await.unwrap();
    assert!(customer.is::<Customer>());

    assert_eq!("/v1/customers", Customer::class_url().unwrap());
    assert_eq!("/v1/customers/cus_123", Customer::resource_url("cus_123").unwrap());
    assert_eq!("/v1/checkout/sessions", checkout::Session::class_url().unwrap());
    assert_eq!("none", Customer::TAX_EXEMPT_NONE);
    assert_eq!("customer", Customer::OBJECT_NAME);
}

#[tokio::test]
async fn test_resource_instance_methods() {
    let t = TestHelper::set_up();

    t.expects_request("get", "/v1/customers/cus_123");
    let mut customer = Customer::retrieve("cus_123", ()).await.unwrap();
    assert_eq!("/v1/customers/cus_123", customer.instance_url().unwrap());

    customer.set("name", "value").unwrap();
    t.expects_request("post", "/v1/customers/cus_123");
    customer.save(()).await.unwrap();
    assert!(customer.is::<Customer>());

    t.expects_request("get", "/v1/customers/cus_123");
    customer.refresh().await.unwrap();

    t.expects_request("delete", "/v1/customers/cus_123/discount");
    customer.delete_discount((), ()).await.unwrap();
    assert!(customer["discount"].is_null());

    t.expects_request("delete", "/v1/customers/cus_123");
    customer.delete((), ()).await.unwrap();
    assert!(customer.is::<Customer>());

    // A custom method that refreshes the instance.
    t.expects_request("get", "/v1/payment_intents/pi_123");
    let mut intent = PaymentIntent::retrieve("pi_123", ()).await.unwrap();
    t.expects_request("post", "/v1/payment_intents/pi_123/capture");
    let captured: &mut PaymentIntent = intent.capture((), ()).await.unwrap();
    assert!(captured.is::<PaymentIntent>());
}

#[tokio::test]
async fn test_resource_nested_resources() {
    let t = TestHelper::set_up();

    t.expects_request("post", "/v1/customers/cus_123/balance_transactions");
    let txn = Customer::create_balance_transaction("cus_123", json!({"amount": 1234, "currency": "usd"}), ()).await.unwrap();
    assert!(txn.is::<CustomerBalanceTransaction>());

    t.expects_request("get", "/v1/customers/cus_123/tax_ids");
    let tax_ids = Customer::all_tax_ids("cus_123", (), ()).await.unwrap();
    assert!(tax_ids.is::<Collection>());

    // A nested resource addresses itself through its parent.
    let person = Person::construct_from(json!({"id": "person_123", "object": "person", "account": "acct_123"}), ());
    assert_eq!("/v1/accounts/acct_123/persons/person_123", person.instance_url().unwrap());
    let err = Person::retrieve("person_123", ()).await.unwrap_err();
    assert!(err.is_bad_method_call());
}

#[tokio::test]
async fn test_event_fetch_related_object() {
    let t = TestHelper::set_up();
    let event: StripeObject = stripe::util::convert_to_stripe_object(
        json!({
            "id": "evt_123",
            "object": "v2.core.event",
            "type": "v1.billing.meter.created",
            "context": "acct_ctx",
            "related_object": {"id": "mtr_123", "type": "billing.meter", "url": "/v1/billing/meters/mtr_123"},
        })
        .into(),
        &stripe::RequestOptions::parse(json!({"api_key": "sk_test_123"}), false).unwrap(),
        "v2",
        false,
    )
    .into_object()
    .unwrap();
    assert_eq!("stripe::events::V1BillingMeterCreatedEvent", event.class_name());
    assert!(event.is::<v2::core::Event>());

    let mut event: stripe::events::V1BillingMeterCreatedEvent = event.cast();
    t.stub_request(
        "get",
        "/v1/billing/meters/mtr_123",
        None,
        Some(vec!["Stripe-Context: acct_ctx", "Stripe-Request-Trigger: event=evt_123"].into()),
        false,
        json!({"id": "mtr_123", "object": "billing.meter"}),
        200,
        None,
    );
    let meter = event.fetch_related_object().await.unwrap();
    assert!(meter.is::<stripe::billing::Meter>());
    assert_eq!(Some("mtr_123"), meter.id());
}
