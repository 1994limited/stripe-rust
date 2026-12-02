//! The generated typed field accessors (`customer.email()`,
//! `subscription.status()`, ...), exercised against the fixtures stripe-mock
//! serves and against hand-built objects for the cases stripe-mock does not
//! produce (unknown enum values, wrong JSON types, expanded unions).
//!
//! See also `typed_accessors_sweep_test.rs`, which calls every generated
//! accessor of every class.

mod common;
use common::TestHelper;
use std::str::FromStr;
use stripe::typed::{self, ApiEnum, ParseEnumError};
use stripe::{
    BankAccount, Card, CardFunding, Charge, Collection, Customer, CustomerTaxExempt, Discount, Event, EventType, Expandable, Invoice, InvoiceBillingReason, InvoiceCollectionMethod, InvoiceLineItem,
    InvoiceStatus, PaymentIntent, PaymentIntentCaptureMethod, PaymentIntentStatus, Plan, Price, StripeClass, StripeObject, Subscription, SubscriptionCollectionMethod, SubscriptionItem,
    SubscriptionStatus, Value, checkout, json,
};

// ---------------------------------------------------------------- stripe-mock fixtures

#[tokio::test]
async fn test_customer_from_stripe_mock() {
    let _t = TestHelper::set_up();
    let customer = Customer::retrieve("cus_123", ()).await.unwrap();

    // Scalars agree with the dynamic API and have the documented types.
    assert_eq!(customer.id(), Some("cus_123"));
    assert_eq!(customer.object_field(), Some("customer"));
    assert_eq!(customer.created(), Some(1234567890));
    assert_eq!(customer.created(), customer["created"].as_i64());
    assert_eq!(customer.livemode(), Some(false));
    assert_eq!(customer.delinquent(), Some(false));
    assert_eq!(customer.balance(), Some(0));
    assert_eq!(customer.currency(), Some("usd"));
    assert_eq!(customer.invoice_prefix(), customer["invoice_prefix"].as_str());
    assert!(customer.invoice_prefix().is_some());
    assert_eq!(customer.next_invoice_sequence(), Some(1));

    // `null` in the fixture.
    assert!(customer["email"].is_null());
    assert_eq!(customer.email(), None);
    assert_eq!(customer.name(), None);
    assert_eq!(customer.phone(), None);
    assert!(customer.default_source().is_none());
    assert!(customer.test_clock().is_none());
    // Absent from the fixture altogether.
    assert!(!customer.contains_key("subscriptions"));
    assert!(customer.subscriptions().is_none());
    assert!(customer.cash_balance().is_none());

    // Enum.
    assert_eq!(customer.tax_exempt(), Some(CustomerTaxExempt::None));
    assert_eq!(customer.tax_exempt().unwrap().as_str(), Customer::TAX_EXEMPT_NONE);

    // Lists and metadata, both empty here.
    assert!(customer.preferred_locales().is_empty());
    assert!(customer.metadata().is_empty());
    assert_eq!(customer.metadata().len(), 0);
    assert_eq!(customer.metadata().get("anything"), None);

    // Nested views.
    let address = customer.address().expect("address is an object in the fixture");
    assert_eq!(address.city(), None);
    assert_eq!(address.postal_code(), None);
    assert!(address.contains_key("city"), "views deref to the StripeObject");
    let settings = customer.invoice_settings().unwrap();
    assert!(settings.custom_fields().is_empty());
    assert!(settings.default_payment_method().is_none());
    assert_eq!(settings.footer(), None);
    let rendering = settings.rendering_options().unwrap();
    assert_eq!(rendering.amount_tax_display(), rendering["amount_tax_display"].as_str());
    // `{}` is the empty array of this object model (as in stripe-php).
    assert!(customer["shipping"].is_empty());
    assert!(customer.shipping().is_none());

    // A nested object of a generated class.
    let discount: &Discount = customer.discount().unwrap();
    assert!(discount.is::<Discount>());
    assert_eq!(discount.id(), customer["discount"]["id"].as_str());
    assert_eq!(discount.start(), customer["discount"]["start"].as_i64());
    assert!(discount.start().is_some());
    assert!(discount.customer().is_none());
    assert_eq!(discount.end(), None);
}

#[tokio::test]
async fn test_subscription_expandable_fields_from_stripe_mock() {
    let _t = TestHelper::set_up();

    // Not expanded: IDs.
    let sub = Subscription::retrieve("sub_123", ()).await.unwrap();
    let customer = sub.customer().expect("customer is always set");
    assert!(matches!(customer, Expandable::Id(_)));
    assert!(!customer.is_expanded());
    assert!(customer.object().is_none());
    assert_eq!(Some(customer.id()), sub["customer"].as_str());
    assert!(customer.id().starts_with("cus_"));
    // `null` in the fixture until it is expanded.
    assert!(sub["latest_invoice"].is_null());
    assert!(sub.latest_invoice().is_none());

    // Expanded: the objects, and the ID still reads the same way.
    let sub = Subscription::retrieve(json!({"id": "sub_123", "expand": ["customer", "latest_invoice"]}), ()).await.unwrap();
    let customer = sub.customer().unwrap();
    assert!(customer.is_expanded());
    let Expandable::Object(c) = customer else { panic!("customer was not expanded: {customer:?}") };
    assert!(c.is::<Customer>());
    assert_eq!(customer.id(), c.id().unwrap());
    assert!(customer.id().starts_with("cus_"));
    assert_eq!(customer.object().unwrap().tax_exempt(), Some(CustomerTaxExempt::None));
    assert_eq!(c.created(), Some(1234567890));
    let invoice: &Invoice = sub.latest_invoice().unwrap().object().expect("latest_invoice was expanded");
    assert!(invoice.is::<Invoice>());
    assert_eq!(invoice.id(), sub["latest_invoice"]["id"].as_str());
    assert_eq!(invoice.amount_due(), Some(1000));
    assert_eq!(sub.latest_invoice().unwrap().id(), invoice.id().unwrap());

    // The rest of the fixture.
    assert_eq!(sub.id(), Some("sub_123"));
    assert_eq!(sub.status().map(|s| s.as_str()), sub["status"].as_str());
    assert!(sub.status().is_some_and(|s| s != SubscriptionStatus::Unknown));
    assert_eq!(sub.collection_method(), Some(SubscriptionCollectionMethod::ChargeAutomatically));
    assert_eq!(sub.billing_cycle_anchor(), Some(1234567890));
    assert_eq!(sub.cancel_at_period_end(), sub["cancel_at_period_end"].as_bool());
    assert!(sub.cancel_at_period_end().is_some());
    assert_eq!(sub.currency(), Some("usd"));
    assert_eq!(sub.application_fee_percent(), None);
    assert!(sub.default_payment_method().is_none());
    assert!(sub.default_tax_rates().is_empty());
    assert!(sub.discounts().is_empty());
    let tax = sub.automatic_tax().unwrap();
    assert_eq!(tax.enabled(), Some(false));
    assert_eq!(tax.disabled_reason(), None);
    assert_eq!(tax.liability().and_then(|l| l.type_()), sub["automatic_tax"]["liability"]["type"].as_str());
    assert_eq!(sub.billing_mode().and_then(|m| m.type_()), Some("classic"));

    // A typed collection of typed items.
    let items: &Collection<SubscriptionItem> = sub.items().unwrap();
    assert_eq!(items.count(), 1);
    assert_eq!(items.str("url"), sub["items"]["url"].as_str());
    let item = items.first().unwrap();
    assert!(item.is::<SubscriptionItem>());
    assert_eq!(item.id(), sub["items"]["data"][0]["id"].as_str());
    assert_eq!(item.quantity(), sub["items"]["data"][0]["quantity"].as_i64());
    let price: &Price = item.price().unwrap();
    assert!(price.is::<Price>());
    assert_eq!(price.id(), sub["items"]["data"][0]["price"]["id"].as_str());
    assert_eq!(price.unit_amount(), sub["items"]["data"][0]["price"]["unit_amount"].as_i64());
    assert_eq!(price.recurring().and_then(|r| r.interval()), sub["items"]["data"][0]["price"]["recurring"]["interval"].as_str());
    assert!(price.product().is_some_and(|p| !p.id().is_empty()));
}

#[tokio::test]
async fn test_invoice_from_stripe_mock() {
    let _t = TestHelper::set_up();
    let invoice = Invoice::retrieve("in_123", ()).await.unwrap();

    assert_eq!(invoice.id(), Some("in_123"));
    assert_eq!(invoice.account_country(), Some("US"));
    assert_eq!(invoice.amount_due(), Some(1000));
    assert_eq!(invoice.amount_paid(), Some(0));
    assert_eq!(invoice.attempted(), Some(false));
    assert_eq!(invoice.billing_reason(), Some(InvoiceBillingReason::Manual));
    assert_eq!(invoice.collection_method(), Some(InvoiceCollectionMethod::ChargeAutomatically));
    assert_eq!(invoice.status().map(InvoiceStatus::as_str), invoice["status"].as_str());
    assert_eq!(invoice.due_date(), Some(1234567890));
    assert_eq!(invoice.number(), None);
    assert!(invoice.customer().is_some_and(|c| c.id().starts_with("cus_") && !c.is_expanded()));
    assert!(invoice.default_payment_method().is_none());
    // `null` list, empty lists.
    assert!(invoice["custom_fields"].is_null());
    assert!(invoice.custom_fields().is_empty());
    assert!(invoice.customer_tax_ids().is_empty());
    assert!(invoice.discounts().is_empty());
    assert!(invoice.default_tax_rates().is_empty());
    assert!(invoice.account_tax_ids().is_empty());

    let tax = invoice.automatic_tax().unwrap();
    assert_eq!(tax.enabled(), Some(false));
    assert_eq!(tax.status(), None);
    assert_eq!(invoice.issuer().and_then(|i| i.type_()), Some("self"));
    assert_eq!(invoice.customer_address().and_then(|a| a.country()), None);
    let from = invoice.from_invoice().unwrap();
    assert_eq!(from.action(), Some("action"));
    assert_eq!(from.invoice().map(|i| i.id()), Some("invoice"));
    let parent = invoice.parent().unwrap();
    assert_eq!(parent.type_(), Some("quote_details"));
    assert_eq!(parent.quote_details().and_then(|q| q.quote()), invoice["parent"]["quote_details"]["quote"].as_str());

    let lines: &Collection<InvoiceLineItem> = invoice.lines().unwrap();
    assert_eq!(lines.str("url"), Some("/v1/invoices/in_123/lines"));
    assert_eq!(lines.count(), 1);
    let line = lines.iter().next().unwrap();
    assert!(line.is::<InvoiceLineItem>());
    assert_eq!(line.id(), invoice["lines"]["data"][0]["id"].as_str());
    assert_eq!(line.amount(), invoice["lines"]["data"][0]["amount"].as_i64());
    assert!(line.amount().is_some());
    assert_eq!(line.period().and_then(|p| p.start()), invoice["lines"]["data"][0]["period"]["start"].as_i64());
    assert!(line.period().and_then(|p| p.end()).is_some());
}

#[tokio::test]
async fn test_payment_intent_from_stripe_mock() {
    let _t = TestHelper::set_up();
    let intent = PaymentIntent::retrieve("pi_123", ()).await.unwrap();

    assert_eq!(intent.id(), Some("pi_123"));
    assert_eq!(intent.amount(), Some(1099));
    assert_eq!(intent.amount_received(), Some(0));
    assert_eq!(intent.currency(), Some("usd"));
    assert_eq!(intent.status(), Some(PaymentIntentStatus::RequiresPaymentMethod));
    assert_eq!(intent.capture_method(), Some(PaymentIntentCaptureMethod::Automatic));
    assert_eq!(intent.cancellation_reason(), None);
    assert!(intent.client_secret().is_some_and(|s| s.contains("_secret_")));
    assert_eq!(intent.payment_method_types(), ["card"]);
    assert!(intent.excluded_payment_method_types().is_empty());
    assert_eq!(intent.automatic_payment_methods().and_then(|a| a.enabled()), Some(true));
    assert_eq!(intent.processing().and_then(|p| p.type_()), Some("card"));
    assert!(intent.latest_charge().is_none());
    assert!(intent.customer().is_none());
    assert!(intent.metadata().is_empty());
    let config = intent.payment_method_configuration_details().unwrap();
    assert_eq!(config.id(), Some("obj_123"));
    assert_eq!(config.parent(), None);
    let error = intent.last_payment_error().unwrap();
    assert_eq!(error.type_(), Some("idempotency_error"));
    assert_eq!(error.message(), None);
    assert!(error.payment_method().is_none());

    // An expandable field inside a nested view; stripe-mock returns it expanded.
    let destination = intent.transfer_data().unwrap().destination().unwrap();
    assert!(destination.is_expanded());
    assert_eq!(Some(destination.id()), intent["transfer_data"]["destination"]["id"].as_str());
    assert!(destination.object().unwrap().is::<stripe::Account>());
}

#[tokio::test]
async fn test_checkout_session_from_stripe_mock() {
    let _t = TestHelper::set_up();
    let session = checkout::Session::retrieve("cs_123", ()).await.unwrap();

    assert_eq!(session.id(), Some("cs_123"));
    assert_eq!(session.object_field(), Some("checkout.session"));
    assert_eq!(session.mode(), Some(checkout::SessionMode::Payment));
    assert_eq!(session.payment_status(), Some(checkout::SessionPaymentStatus::Unpaid));
    assert_eq!(session.status().map(|s| s.as_str()), session["status"].as_str());
    assert_eq!(session.cancel_url(), Some("https://example.com/cancel"));
    assert_eq!(session.expires_at(), Some(1234567890));
    assert_eq!(session.amount_total(), None);
    assert_eq!(session.payment_method_types(), ["card"]);
    assert!(session.custom_fields().is_empty());
    assert!(session.discounts().is_empty());
    let intent = session.payment_intent().unwrap();
    assert!(intent.id().starts_with("pi_") && !intent.is_expanded());
    assert!(session.customer().is_none());
    let details = session.customer_details().unwrap();
    assert_eq!(details.email(), Some("example@example.com"));
    assert_eq!(details.tax_exempt(), Some("none"));
    assert_eq!(details.address().and_then(|a| a.city()), None);
    assert!(details.tax_ids().is_empty());
    let conversion = session.currency_conversion().unwrap();
    assert_eq!(conversion.source_currency(), Some("usd"));
    assert_eq!(conversion.amount_total(), session["currency_conversion"]["amount_total"].as_i64());
    assert!(conversion.fx_rate().is_some());
    assert_eq!(session.adaptive_pricing().and_then(|a| a.enabled()), Some(true));
    assert_eq!(session.automatic_tax().and_then(|a| a.enabled()), Some(false));

    // With the line items expanded.
    let session = checkout::Session::retrieve(json!({"id": "cs_123", "expand": ["line_items", "payment_intent"]}), ()).await.unwrap();
    let items = session.line_items().expect("line_items was expanded");
    assert!(items.count() >= 1);
    let item = items.first().unwrap();
    assert!(item.is::<stripe::LineItem>());
    assert_eq!(item.quantity(), session["line_items"]["data"][0]["quantity"].as_i64());
    assert_eq!(item.price().and_then(|p| p.id()), session["line_items"]["data"][0]["price"]["id"].as_str());
    let intent = session.payment_intent().unwrap();
    assert!(intent.object().is_some_and(|pi| pi.is::<PaymentIntent>() && pi.amount().is_some()));
}

#[tokio::test]
async fn test_event_from_stripe_mock() {
    let _t = TestHelper::set_up();
    let event = Event::retrieve("evt_123", ()).await.unwrap();

    assert_eq!(event.id(), Some("evt_123"));
    assert_eq!(event.object_field(), Some("event"));
    assert_eq!(event.type_(), Some(EventType::PlanCreated));
    assert_eq!(event.type_().unwrap().as_str(), Event::TYPE_PLAN_CREATED);
    assert_eq!(event.created(), Some(1234567890));
    assert_eq!(event.livemode(), Some(false));
    assert_eq!(event.pending_webhooks(), Some(0));
    assert_eq!(event.api_version(), None);
    assert!(event.account().is_none());
    let request = event.request().unwrap();
    assert_eq!(request.id(), None);
    assert_eq!(request.idempotency_key(), None);

    // `data.object` is the API resource the event is about; its key collides
    // with `StripeObject::object(key)`, hence `object_field()`.
    let data = event.data().unwrap();
    let object: &StripeObject = data.object_field().unwrap();
    assert!(object.is::<Plan>());
    let plan = typed::downcast::<Plan>(object).unwrap();
    assert_eq!(plan.id(), event["data"]["object"]["id"].as_str());
    assert_eq!(plan.interval().map(|i| i.as_str()), event["data"]["object"]["interval"].as_str());
    assert!(typed::downcast::<Customer>(object).is_none());
    assert!(data.previous_attributes().is_none());
}

// ---------------------------------------------------------------- hand-built objects

#[test]
fn test_readme_example() {
    let sub = Subscription::construct_from(
        json!({
            "id": "sub_123",
            "object": "subscription",
            "status": "past_due",
            "created": 1700000000,
            "cancel_at_period_end": false,
            "customer": "cus_123",
            "metadata": {"plan": "pro"},
            "automatic_tax": {"enabled": true, "liability": {"type": "self"}},
            "items": {"object": "list", "data": [{"id": "si_1", "object": "subscription_item", "quantity": 2}]},
        }),
        (),
    );

    assert_eq!(sub.id(), Some("sub_123"));
    assert_eq!(sub.created(), Some(1700000000));
    assert_eq!(sub.cancel_at_period_end(), Some(false));
    assert_eq!(sub.status(), Some(SubscriptionStatus::PastDue));
    assert_eq!(sub.metadata().get("plan"), Some("pro"));
    assert_eq!(sub.description(), None);

    let tax = sub.automatic_tax().unwrap();
    assert_eq!(tax.enabled(), Some(true));
    assert_eq!(tax.liability().and_then(|l| l.type_()), Some("self"));

    let quantities: Vec<_> = sub.items().unwrap().iter().map(|item| item.quantity()).collect();
    assert_eq!(quantities, [Some(2)]);

    let customer = sub.customer().unwrap();
    assert_eq!(customer.id(), "cus_123");
    assert!(matches!(customer, Expandable::Id(_)));
    assert!(customer.object().is_none());
}

#[test]
fn test_enums() {
    // Known values.
    for (raw, status) in [
        ("active", SubscriptionStatus::Active),
        ("canceled", SubscriptionStatus::Canceled),
        ("incomplete", SubscriptionStatus::Incomplete),
        ("incomplete_expired", SubscriptionStatus::IncompleteExpired),
        ("past_due", SubscriptionStatus::PastDue),
        ("paused", SubscriptionStatus::Paused),
        ("trialing", SubscriptionStatus::Trialing),
        ("unpaid", SubscriptionStatus::Unpaid),
    ] {
        let sub = Subscription::construct_from(json!({"status": raw}), ());
        assert_eq!(sub.status(), Some(status));
        assert_eq!(status.as_str(), raw);
        assert_eq!(status.to_string(), raw);
        assert_eq!(SubscriptionStatus::from_str(raw), Ok(status));
        assert_eq!(SubscriptionStatus::try_from(raw), Ok(status));
        assert_eq!(raw.parse::<SubscriptionStatus>(), Ok(status));
        assert_eq!(SubscriptionStatus::from_api(raw), status);
    }
    // The existing string constants are still there and agree.
    assert_eq!(SubscriptionStatus::PastDue.as_str(), Subscription::STATUS_PAST_DUE);
    assert_eq!(SubscriptionCollectionMethod::SendInvoice.as_str(), Subscription::COLLECTION_METHOD_SEND_INVOICE);

    // A value added to the API later: `Unknown`, never an error or a panic,
    // and the raw string is still readable.
    let sub = Subscription::construct_from(json!({"status": "hibernating", "collection_method": "barter"}), ());
    assert_eq!(sub.status(), Some(SubscriptionStatus::Unknown));
    assert_eq!(sub.collection_method(), Some(SubscriptionCollectionMethod::Unknown));
    assert_eq!(sub.str("status"), Some("hibernating"));
    assert_eq!(SubscriptionStatus::Unknown.as_str(), "unknown");
    assert_eq!(SubscriptionStatus::Unknown.to_string(), "unknown");
    assert_eq!(SubscriptionStatus::from_api("hibernating"), SubscriptionStatus::Unknown);
    // The strict conversions reject it.
    let err: ParseEnumError = SubscriptionStatus::from_str("hibernating").unwrap_err();
    assert_eq!(err, ParseEnumError { enum_name: "SubscriptionStatus", value: "hibernating".to_string() });
    assert_eq!(err.to_string(), "unknown SubscriptionStatus value: \"hibernating\"");
    assert!(SubscriptionStatus::try_from("hibernating").is_err());
    assert!(SubscriptionStatus::from_str("unknown").is_err());
    assert!(SubscriptionStatus::from_str("Active").is_err(), "matching is case-sensitive, like the API");
    assert!(SubscriptionStatus::from_str("").is_err());

    // Absent, null and non-string values are `None`, not `Unknown`.
    assert_eq!(Subscription::construct_from(json!({}), ()).status(), None);
    assert_eq!(Subscription::construct_from(json!({"status": null}), ()).status(), None);
    assert_eq!(Subscription::construct_from(json!({"status": 3}), ()).status(), None);
    assert_eq!(Subscription::construct_from(json!({"status": ["active"]}), ()).status(), None);

    // Where the API itself has an `unknown` value it keeps a variant of its own.
    let card = Card::construct_from(json!({"funding": "unknown"}), ());
    assert_eq!(card.funding(), Some(CardFunding::UnknownValue));
    assert_eq!(CardFunding::UnknownValue.as_str(), Card::FUNDING_UNKNOWN);
    assert_eq!(CardFunding::from_str("unknown"), Ok(CardFunding::UnknownValue));
    assert_eq!(Card::construct_from(json!({"funding": "barter"}), ()).funding(), Some(CardFunding::Unknown));

    // Values with dots; enums are `Copy`, `Eq` and `Hash`.
    let event = Event::construct_from(json!({"type": "customer.subscription.updated"}), ());
    assert_eq!(event.type_(), Some(EventType::CustomerSubscriptionUpdated));
    let seen: std::collections::HashSet<EventType> = [EventType::InvoicePaid, EventType::InvoicePaid, EventType::ChargeFailed].into_iter().collect();
    assert_eq!(seen.len(), 2);
    assert_eq!(format!("{:?}", EventType::InvoicePaid), "InvoicePaid");
}

#[test]
fn test_absent_and_wrong_typed_fields_are_none() {
    // Nothing at all.
    let c = Customer::construct_from(json!({}), ());
    assert_eq!(c.id(), None);
    assert_eq!(c.email(), None);
    assert_eq!(c.created(), None);
    assert_eq!(c.livemode(), None);
    assert_eq!(c.tax_exempt(), None);
    assert!(c.address().is_none());
    assert!(c.discount().is_none());
    assert!(c.default_source().is_none());
    assert!(c.subscriptions().is_none());
    assert!(c.preferred_locales().is_empty());
    assert!(c.metadata().is_empty());
    assert_eq!(c.metadata().iter().count(), 0);

    // Every field holds the wrong JSON type.
    let c = Customer::construct_from(
        json!({
            "email": 42,
            "created": "yesterday",
            "balance": 1.5,
            "livemode": "false",
            "delinquent": 0,
            "tax_exempt": true,
            "address": "1 Main St",
            "discount": ["not", "an", "object"],
            "default_source": 7,
            "test_clock": [],
            "subscriptions": "none",
            "preferred_locales": {"0": "en"},
            "metadata": "nope",
            "invoice_settings": {"custom_fields": {"name": "x"}, "default_payment_method": false, "footer": [], "rendering_options": 3},
        }),
        (),
    );
    assert_eq!(c.email(), None);
    assert_eq!(c.created(), None);
    assert_eq!(c.balance(), None);
    assert_eq!(c.livemode(), None);
    assert_eq!(c.delinquent(), None);
    assert_eq!(c.tax_exempt(), None);
    assert!(c.address().is_none());
    assert!(c.discount().is_none());
    assert!(c.default_source().is_none());
    assert!(c.test_clock().is_none());
    assert!(c.subscriptions().is_none());
    assert!(c.preferred_locales().is_empty());
    assert!(c.metadata().is_empty());
    let settings = c.invoice_settings().unwrap();
    assert!(settings.custom_fields().is_empty());
    assert!(settings.default_payment_method().is_none());
    assert_eq!(settings.footer(), None);
    assert!(settings.rendering_options().is_none());
    // The dynamic API still shows what is there.
    assert_eq!(c["email"], 42);

    // Lists with elements of the wrong type: those elements are skipped.
    let c = Customer::construct_from(json!({"preferred_locales": ["en", 7, null, "fr", {"a": 1}, ["de"]]}), ());
    assert_eq!(c.preferred_locales(), ["en", "fr"]);
    let i = Invoice::construct_from(json!({"discounts": ["di_1", 5, {"id": "di_2", "object": "discount"}, null, [1]]}), ());
    let ids: Vec<&str> = i.discounts().iter().map(|d| d.id()).collect();
    assert_eq!(ids, ["di_1", "di_2"]);

    // Floats accept JSON integers; integers do not accept floats.
    let s = Subscription::construct_from(json!({"application_fee_percent": 10, "created": 1.5}), ());
    assert_eq!(s.application_fee_percent(), Some(10.0));
    assert_eq!(s.created(), None);
    let s = Subscription::construct_from(json!({"application_fee_percent": 12.5}), ());
    assert_eq!(s.application_fee_percent(), Some(12.5));

    // An expanded object without an `id`: `id()` is "" rather than a panic.
    let s = Subscription::construct_from(json!({"customer": {"object": "customer", "email": "a@b.c"}}), ());
    let customer = s.customer().unwrap();
    assert_eq!(customer.id(), "");
    assert_eq!(customer.object().and_then(|c| c.email()), Some("a@b.c"));
}

#[test]
fn test_lists() {
    let invoice = Invoice::construct_from(
        json!({
            "custom_fields": [{"name": "PO", "value": "1234"}, {"name": "Dept", "value": "R&D"}],
            "account_tax_ids": ["txi_1", {"id": "txi_2", "object": "tax_id", "value": "DE123"}],
            "default_tax_rates": [{"id": "txr_1", "object": "tax_rate", "percentage": 19.0, "inclusive": true}],
            "discounts": ["di_1"],
        }),
        (),
    );
    // A list of nested views.
    let fields: Vec<(Option<&str>, Option<&str>)> = invoice.custom_fields().iter().map(|f| (f.name(), f.value())).collect();
    assert_eq!(fields, [(Some("PO"), Some("1234")), (Some("Dept"), Some("R&D"))]);
    // A list of expandable references.
    let tax_ids = invoice.account_tax_ids();
    assert_eq!(tax_ids.len(), 2);
    assert_eq!(tax_ids[0].id(), "txi_1");
    assert!(tax_ids[0].object().is_none());
    assert_eq!(tax_ids[1].id(), "txi_2");
    assert_eq!(tax_ids[1].object().and_then(|t| t.value()), Some("DE123"));
    // A list of objects of a generated class.
    let rates = invoice.default_tax_rates();
    assert_eq!(rates.len(), 1);
    assert!(rates[0].is::<stripe::TaxRate>());
    assert_eq!(rates[0].percentage(), Some(19.0));
    assert_eq!(rates[0].inclusive(), Some(true));
    assert_eq!(invoice.discounts().first().map(|d| d.id()), Some("di_1"));

    // Strings and integers.
    let intent = PaymentIntent::construct_from(json!({"payment_method_types": ["card", "sepa_debit"]}), ());
    assert_eq!(intent.payment_method_types(), ["card", "sepa_debit"]);
    assert!(intent.payment_method_types().contains(&"sepa_debit"));
    let schedule = stripe::Account::construct_from(json!({"settings": {"payouts": {"schedule": {"monthly_payout_days": [1, 15], "weekly_payout_days": ["monday"]}}}}), ());
    let s = schedule.settings().unwrap().payouts().unwrap().schedule().unwrap();
    assert_eq!(s.monthly_payout_days(), [1, 15]);
    assert_eq!(s.weekly_payout_days(), ["monday"]);
}

#[test]
fn test_metadata() {
    let c = Customer::construct_from(json!({"metadata": {"plan": "gold", "seats": "3", "": "empty key", "note": ""}}), ());
    let md = c.metadata();
    assert_eq!(md.len(), 4);
    assert!(!md.is_empty());
    assert_eq!(md.get("plan"), Some("gold"));
    assert_eq!(md.get("seats"), Some("3"));
    assert_eq!(md.get("note"), Some(""));
    assert_eq!(md.get("missing"), None);
    assert!(md.contains_key("plan") && !md.contains_key("Plan"));
    // API order, as `(&str, &str)` pairs.
    let pairs: Vec<(&str, &str)> = md.iter().collect();
    assert_eq!(pairs, [("plan", "gold"), ("seats", "3"), ("", "empty key"), ("note", "")]);
    assert_eq!(md.keys().collect::<Vec<_>>(), ["plan", "seats", "", "note"]);
    assert_eq!(md.values().collect::<Vec<_>>(), ["gold", "3", "empty key", ""]);
    let mut n = 0;
    for (k, v) in md {
        assert_eq!(c["metadata"][k], v);
        n += 1;
    }
    for (k, v) in &md {
        assert_eq!(md.get(k), Some(v));
        n += 1;
    }
    assert_eq!(n, 8);
    let map: std::collections::BTreeMap<&str, &str> = md.into_iter().collect();
    assert_eq!(map["plan"], "gold");
    assert_eq!(format!("{md:?}"), r#"{"plan": "gold", "seats": "3", "": "empty key", "note": ""}"#);
    // The values borrow from the object, not from the view.
    let plan: &str = { c.metadata().get("plan").unwrap() };
    assert_eq!(plan, "gold");

    // Metadata on a nested view and on a list element.
    let s = checkout::Session::construct_from(json!({"invoice_creation": {"invoice_data": {"metadata": {"order": "42"}}}}), ());
    assert_eq!(s.invoice_creation().unwrap().invoice_data().unwrap().metadata().get("order"), Some("42"));

    // Non-string values cannot come from the API; they are skipped.
    let c = Customer::construct_from(json!({"metadata": {"a": "1", "b": 2, "c": null, "d": "4"}}), ());
    assert_eq!(c.metadata().iter().collect::<Vec<_>>(), [("a", "1"), ("d", "4")]);
    assert_eq!(c.metadata().len(), 2);
    assert_eq!(c.metadata().get("b"), None);

    // A metadata update is visible through the accessor.
    let mut c = Customer::construct_from(json!({"metadata": {"a": "1"}}), ());
    c.object_mut("metadata").unwrap().set("a", "2").unwrap();
    assert_eq!(c.metadata().get("a"), Some("2"));
}

#[test]
fn test_expandable_union_of_classes() {
    // `null|string|Account|BankAccount|Card|Source`.
    let c = Customer::construct_from(json!({"default_source": "card_1"}), ());
    let source = c.default_source().unwrap();
    assert_eq!(source.id(), "card_1");
    assert!(source.object().is_none());
    assert!(source.downcast::<Card>().is_none());

    let c = Customer::construct_from(json!({"default_source": {"id": "card_1", "object": "card", "last4": "4242", "funding": "credit"}}), ());
    let source: Expandable<'_, StripeObject> = c.default_source().unwrap();
    assert_eq!(source.id(), "card_1");
    assert!(source.object().unwrap().is::<Card>());
    let card = source.downcast::<Card>().unwrap();
    assert_eq!(card.last4(), Some("4242"));
    assert_eq!(card.funding(), Some(CardFunding::Credit));
    assert!(source.downcast::<BankAccount>().is_none());
    assert!(source.downcast::<StripeObject>().is_some());

    // A typed collection of a union of classes is a `Collection<StripeObject>`.
    let c = Customer::construct_from(
        json!({"sources": {"object": "list", "url": "/v1/customers/cus_1/sources", "data": [{"id": "card_1", "object": "card"}, {"id": "ba_1", "object": "bank_account"}]}}),
        (),
    );
    let sources = c.sources().unwrap();
    let kinds: Vec<(Option<&str>, bool)> = sources.iter().map(|s| (s.id(), s.is::<Card>())).collect();
    assert_eq!(kinds, [(Some("card_1"), true), (Some("ba_1"), false)]);

    // `Expandable` is `Copy` and its borrows outlive the value itself.
    let charge = Charge::construct_from(json!({"customer": {"id": "cus_9", "object": "customer", "email": "x@y.z"}, "payment_intent": "pi_9"}), ());
    let (id, email) = {
        let customer = charge.customer().unwrap();
        let copy = customer;
        (customer.id(), copy.object().and_then(|c| c.email()))
    };
    assert_eq!((id, email), ("cus_9", Some("x@y.z")));
    assert_eq!(format!("{:?}", charge.payment_intent().unwrap()), r#"Id("pi_9")"#);
}

#[test]
fn test_name_clash_rules() {
    // Rust keywords get a trailing underscore.
    let event = Event::construct_from(json!({"type": "invoice.paid"}), ());
    assert_eq!(event.type_(), Some(EventType::InvoicePaid));

    // `object` is `StripeObject::object(key)`; the property is `object_field()`.
    let c = Customer::construct_from(json!({"id": "cus_1", "object": "customer", "address": {"city": "Paris"}}), ());
    assert_eq!(c.object_field(), Some("customer"));
    assert_eq!(c.object("address").and_then(|a| a.str("city")), Some("Paris"));
    // `id()` is `StripeObject::id()`, on classes and on nested views alike.
    assert_eq!(c.id(), Some("cus_1"));
    let intent = PaymentIntent::construct_from(json!({"payment_method_configuration_details": {"id": "pmc_1", "parent": "pmc_0"}}), ());
    assert_eq!(intent.payment_method_configuration_details().unwrap().id(), Some("pmc_1"));

    // `count` is `StripeObject::count()` (the number of attributes).
    let charge = Charge::construct_from(json!({"payment_method_details": {"card": {"installments": {"plan": {"count": 3, "interval": "month", "type": "fixed_count"}}}}}), ());
    let plan = charge.payment_method_details().unwrap().card().unwrap().installments().unwrap().plan().unwrap();
    assert_eq!(plan.count_field(), Some(3));
    assert_eq!(plan.count(), 3);
    assert_eq!(plan.interval(), Some("month"));
    assert_eq!(plan.type_(), Some("fixed_count"));

    // `from` would shadow `From::from`.
    let transfer = stripe::v2::money_management::InboundTransfer::construct_from(json!({"from": {"debited": {"value": 100, "currency": "usd"}}}), ());
    assert_eq!(transfer.from_field().and_then(|f| f.debited()).and_then(|d| typed::int(d, "value")), Some(100));

    // Operations with the same stem as a property are untouched: `capture`
    // is still the API call, `captured` the field.
    let charge = Charge::construct_from(json!({"captured": true, "refunded": false}), ());
    assert_eq!(charge.captured(), Some(true));
    assert_eq!(charge.refunded(), Some(false));
}

#[test]
fn test_inherited_properties() {
    // The PHP event classes extend `V2\Core\Event`; the Rust wrappers get its accessors.
    let event = stripe::events::V1BillingMeterNoMeterFoundEvent::construct_from(
        json!({
            "id": "evt_1",
            "object": "v2.core.event",
            "type": "v1.billing.meter.no_meter_found",
            "created": "2026-01-01T00:00:00.000Z",
            "context": null,
            "data": {"developer_message_summary": "summary", "validation_start": 1, "validation_end": 2, "reason": {"error_count": 1, "error_types": [{"code": "meter_event_no_customer_defined", "error_count": 1, "sample_errors": []}]}},
        }),
        (),
    );
    assert_eq!(event.id(), Some("evt_1"));
    assert_eq!(event.type_(), Some("v1.billing.meter.no_meter_found"));
    assert_eq!(event.created(), Some("2026-01-01T00:00:00.000Z"));
    assert_eq!(event.context(), None);
    let data = event.data().unwrap();
    assert_eq!(data.developer_message_summary(), Some("summary"));
    assert_eq!(data.validation_end(), Some(2));
    let reason = data.reason().unwrap();
    assert_eq!(reason.error_count(), Some(1));
    assert_eq!(reason.error_types().first().and_then(|t| t.code()), Some("meter_event_no_customer_defined"));
}

#[test]
fn test_views_are_borrowed_and_unchecked() {
    let c = Customer::construct_from(json!({"address": {"city": "Oslo", "extra": "kept"}, "discount": {"id": "obj_1", "object": "customer"}}), ());
    // A view is the same object, not a copy.
    let address = c.address().unwrap();
    assert!(std::ptr::eq(address as &StripeObject, c.object("address").unwrap()));
    assert_eq!(address.city(), Some("Oslo"));
    assert_eq!(address.str("extra"), Some("kept"));
    assert_eq!(format!("{address:?}"), format!("{:?}", c.object("address").unwrap()));
    // A lens over an object of another class reads what is there and nothing else.
    let discount = c.discount().unwrap();
    assert!(!discount.is::<Discount>());
    assert_eq!(discount.id(), Some("obj_1"));
    assert_eq!(discount.start(), None);
    // `typed::downcast` is the checked alternative.
    assert!(typed::downcast::<Discount>(c.object("discount").unwrap()).is_none());
    assert!(typed::downcast::<Customer>(c.object("discount").unwrap()).is_some());

    // The helpers behind the accessors are usable by key as well.
    assert_eq!(typed::str(c.address().unwrap(), "city"), Some("Oslo"));
    assert_eq!(typed::int(&c, "created"), None);
    let v: Option<&Value> = typed::value(&c, "address");
    assert!(v.is_some_and(Value::is_object));
}
