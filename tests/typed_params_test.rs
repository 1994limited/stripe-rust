//! Tests for the typed parameter structs (`stripe::params::*`). No PHP
//! counterpart: stripe-php's parameters are arrays. The examples of
//! stripe-php's `GeneratedExamplesTest` are covered, with typed parameters,
//! by `tests/generated_params_test.rs`; these are the awkward cases.

mod common;
use async_trait::async_trait;
use common::{TestHelper, mock_url};
use std::collections::BTreeMap;
use std::sync::Mutex;
use stripe::http_client::ReadBodyChunk;
use stripe::params::{self, IntOrRange, IntOrString, Nullable, Params, RangeQuery, to_value};
use stripe::service::abstract_service::{self, ServiceClient};
use stripe::testing::fake;
use stripe::util::util::encode_parameters;
use stripe::{FileParam, IntoParams, Opts, Result, StripeClient, StripeObject, Value, json};

/// The typed parameters as the `Value` that is sent.
fn value(typed: impl IntoParams) -> Value {
    typed.into_params().unwrap()
}

fn dynamic(json: serde_json::Value) -> Value {
    to_value(&json).unwrap()
}

/// The keys of a map `Value`, in order.
fn keys(v: &Value) -> Vec<&str> {
    v.as_map().unwrap().keys().map(String::as_str).collect()
}

#[test]
fn the_example_of_the_readme() {
    use params::subscriptions::{Create, CreateItems};
    let typed = Create::new().customer("cus_123").items([CreateItems::new().price("price_123")]).trial_period_days(14);
    assert_eq!(value(typed), dynamic(json!({"customer": "cus_123", "items": [{"price": "price_123"}], "trial_period_days": 14})));
}

#[test]
fn required_keys_are_constructor_arguments_and_optional_keys_are_omitted() {
    // tax_rates.create: display_name, inclusive and percentage are required.
    let typed = params::tax_rates::Create::new("VAT", false, 19.0);
    assert_eq!(value(typed.clone()), dynamic(json!({"display_name": "VAT", "inclusive": false, "percentage": 19.0})));
    let typed = typed.country("DE").active(true);
    // Keys are sent in the order stripe-php declares them, not the order of the calls.
    assert_eq!(keys(&value(typed.clone())), ["active", "country", "display_name", "inclusive", "percentage"]);
    assert_eq!(value(typed), dynamic(json!({"active": true, "country": "DE", "display_name": "VAT", "inclusive": false, "percentage": 19.0})));
    // A struct with nothing set is the empty array.
    assert_eq!(value(params::customers::Create::new()), dynamic(json!({})));
    assert_eq!(value(params::customers::Create::default()), Value::Array(vec![]));
}

#[test]
fn nullable_parameters_can_be_set_unset_or_left_alone() {
    use params::customers::Update;
    // Not set: not sent.
    let untouched = Update::new().name("Jenny");
    assert_eq!(value(untouched.clone()), dynamic(json!({"name": "Jenny"})));
    assert!(untouched.metadata.is_none());
    // Set.
    let set = Update::new().metadata([("plan", "pro")]).business_name("Rocket Rides");
    assert_eq!(value(set), dynamic(json!({"business_name": "Rocket Rides", "metadata": {"plan": "pro"}})));
    // Unset: sent as null, which the v1 encoding writes as an empty value,
    // exactly as `json!({"metadata": null})` is.
    let unset = Update::new().unset_metadata().unset_business_name().unset_address();
    assert_eq!(unset.metadata, Some(Nullable::Null));
    let sent = value(unset);
    assert_eq!(sent, dynamic(json!({"address": null, "business_name": null, "metadata": null})));
    assert_eq!(encode_parameters(&sent, "v1"), encode_parameters(&dynamic(json!({"address": null, "business_name": null, "metadata": null})), "v1"));
    assert_eq!(encode_parameters(&sent, "v1"), "address=&business_name=&metadata=");
    // A nullable list and a nullable nested object.
    let typed = params::subscriptions::Update::new().unset_default_tax_rates().unset_billing_thresholds();
    assert_eq!(value(typed), dynamic(json!({"billing_thresholds": null, "default_tax_rates": null})));
    // A single metadata key is unset with an empty string, as in stripe-php.
    assert_eq!(encode_parameters(&value(Update::new().metadata([("plan", "")])), "v1"), "metadata[plan]=");
}

#[test]
fn a_required_nullable_parameter_takes_an_option() {
    use params::billing_portal::configurations as c;
    let reasons = c::CreateFeaturesSubscriptionCancelCancellationReason::new(true, Some(["too_expensive", "other"]));
    assert_eq!(value(reasons), dynamic(json!({"enabled": true, "options": ["too_expensive", "other"]})));
    let none = c::CreateFeaturesSubscriptionCancelCancellationReason::new(true, None::<Vec<String>>);
    assert_eq!(value(none), dynamic(json!({"enabled": true, "options": null})));
}

#[test]
fn unions_convert_from_each_member() {
    // int|string
    let tiers = [params::prices::CreateTiers::new(1000).unit_amount(500), params::prices::CreateTiers::new("inf").unit_amount(400)];
    assert_eq!(tiers[0].up_to, IntOrString::Int(1000));
    let price = params::prices::Create::new("usd").tiers(tiers).tiers_mode("graduated").billing_scheme(params::prices::PriceBillingScheme::Tiered);
    assert_eq!(
        value(price),
        dynamic(json!({"billing_scheme": "tiered", "currency": "usd", "tiers": [{"unit_amount": 500, "up_to": 1000}, {"unit_amount": 400, "up_to": "inf"}], "tiers_mode": "graduated"}))
    );
    // bool|string
    use params::payment_intents::Confirm;
    assert_eq!(value(Confirm::new().off_session(true)), dynamic(json!({"off_session": true})));
    assert_eq!(value(Confirm::new().off_session("recurring")), dynamic(json!({"off_session": "recurring"})));
    // array{gt?, gte?, lt?, lte?}|int
    use params::customers::List;
    assert_eq!(value(List::new().created(1700000000)), dynamic(json!({"created": 1700000000})));
    assert_eq!(value(List::new().created(1700000000_i64)), dynamic(json!({"created": 1700000000})));
    assert_eq!(value(List::new().created(RangeQuery::new().gte(1).lt(5))), dynamic(json!({"created": {"gte": 1, "lt": 5}})));
    assert_eq!(List::new().created(7).created, Some(IntOrRange::Int(7)));
    // A generated union of an object and a string.
    use params::plans::{Create, CreateProduct, CreateProductOrString};
    let by_id = Create::new("usd", "month").product("prod_123");
    assert!(matches!(by_id.product, Some(CreateProductOrString::String(ref id)) if id == "prod_123"));
    assert_eq!(value(by_id), dynamic(json!({"currency": "usd", "interval": "month", "product": "prod_123"})));
    let inline = Create::new("usd", params::plans::PlanInterval::Month).product(CreateProduct::new("Gold").active(true));
    assert_eq!(value(inline), dynamic(json!({"currency": "usd", "interval": "month", "product": {"active": true, "name": "Gold"}})));
    // A generated union of several objects and a string.
    use params::accounts::{CreateExternalAccount, CreateExternalAccountExternalAccountBankAccount as BankAccount, CreateExternalAccountExternalAccountToken as Token};
    assert_eq!(value(CreateExternalAccount::new("btok_123")), dynamic(json!({"external_account": "btok_123"})));
    assert_eq!(
        value(CreateExternalAccount::new(BankAccount::new("bank_account", "000123456789", "US").currency("usd"))),
        dynamic(json!({"external_account": {"object": "bank_account", "account_number": "000123456789", "country": "US", "currency": "usd"}}))
    );
    assert_eq!(value(CreateExternalAccount::new(Token::new("card", "tok_123"))), dynamic(json!({"external_account": {"object": "card", "token": "tok_123"}})));
}

#[test]
fn nested_lists_of_structs() {
    use params::checkout::sessions as s;
    let typed = s::Create::new()
        .mode(s::SessionMode::Payment)
        .success_url("https://example.com/ok")
        .line_items([
            s::CreateLineItems::new().price("price_1").quantity(2),
            s::CreateLineItems::new()
                .quantity(1)
                .price_data(s::CreateLineItemsPriceData::new("usd").unit_amount(1500).product_data(s::CreateLineItemsPriceDataProductData::new("T-shirt").images(["https://example.com/t.png"]))),
        ])
        .allowed_payment_method_types(vec![String::from("card"), String::from("sepa_debit")]);
    assert_eq!(
        value(typed),
        dynamic(json!({
            "allowed_payment_method_types": ["card", "sepa_debit"],
            "line_items": [
                {"price": "price_1", "quantity": 2},
                {"price_data": {"currency": "usd", "product_data": {"images": ["https://example.com/t.png"], "name": "T-shirt"}, "unit_amount": 1500}, "quantity": 1},
            ],
            "mode": "payment",
            "success_url": "https://example.com/ok",
        }))
    );
    // An empty list is sent as an empty list.
    assert_eq!(value(s::Create::new().line_items(Vec::<s::CreateLineItems>::new())), dynamic(json!({"line_items": []})));
}

#[test]
fn structurally_identical_shapes_share_one_type_under_both_names() {
    use params::subscriptions::{Create, CreateItems, Update, UpdateItemsPriceData};
    // `price_data` of an item is the same shape for create and update.
    let price_data = UpdateItemsPriceData::new("usd", "prod_123", params::subscriptions::CreateItemsPriceDataRecurring::new("month"));
    let create = Create::new().items([CreateItems::new().price_data(price_data.clone())]);
    let update = Update::new().items([params::subscriptions::UpdateItems::new().id("si_1").price_data(price_data)]);
    assert_eq!(value(create)["items"][0]["price_data"], value(update)["items"][0]["price_data"]);
}

#[test]
fn metadata_takes_any_iterator_of_pairs() {
    use params::customers::Create;
    let expected = dynamic(json!({"metadata": {"a": "1", "b": "2"}}));
    assert_eq!(value(Create::new().metadata([("a", "1"), ("b", "2")])), expected);
    assert_eq!(value(Create::new().metadata(vec![(String::from("a"), String::from("1")), (String::from("b"), String::from("2"))])), expected);
    assert_eq!(value(Create::new().metadata(BTreeMap::from([("a", "1"), ("b", "2")]))), expected);
    assert_eq!(value(Create::new().metadata(params::StringMap::<String>::from_iter([("a".to_string(), "1".to_string()), ("b".to_string(), "2".to_string())]))), expected);
    // Insertion order is kept.
    let typed = Create::new().metadata([("z", "1"), ("a", "2")]);
    assert_eq!(keys(&value(typed)["metadata"]), ["z", "a"]);
    // v2 metadata: a null value removes the key.
    let v2 = params::v2::core::event_destinations::Update::new().metadata([("keep", Some("1")), ("drop", None)]);
    assert_eq!(value(v2), dynamic(json!({"metadata": {"keep": "1", "drop": null}})));
    // Maps of objects.
    let coupon = params::coupons::Create::new().currency_options([("eur", params::coupons::CreateCurrencyOptions::new(500))]);
    assert_eq!(value(coupon), dynamic(json!({"currency_options": {"eur": {"amount_off": 500}}})));
}

#[tokio::test]
async fn expand_on_params_and_on_the_request() {
    let stripe = fake();
    stripe.respond("GET", "/v1/customers/cus_1", json!({"id": "cus_1", "object": "customer"}));
    stripe.respond("POST", "/v1/customers", json!({"id": "cus_1", "object": "customer"}));
    let client = stripe.client();

    let typed = params::customers::Create::new().email("jenny@example.com").expand(["default_source", "tax"]);
    assert_eq!(typed.expand.as_deref(), Some(&["default_source".to_string(), "tax".to_string()][..]));
    client.customers().create(typed).await.unwrap();
    // A method without a parameters argument takes them with `.params(...)`.
    client.customers().retrieve("cus_1").params(params::customers::Retrieve::new().expand(vec![String::from("subscriptions")])).await.unwrap();

    let requests = stripe.requests();
    assert_eq!(requests[0].params, dynamic(json!({"email": "jenny@example.com", "expand": ["default_source", "tax"]})));
    assert_eq!(requests[1].params, dynamic(json!({"expand": ["subscriptions"]})));
}

#[test]
fn enums_have_variants_and_accept_any_string() {
    use params::subscriptions::{Create, SubscriptionCollectionMethod as Method};
    let by_variant = Create::new().collection_method(Method::SendInvoice);
    let by_str = Create::new().collection_method("send_invoice");
    let by_string = Create::new().collection_method(String::from("send_invoice"));
    assert_eq!(by_str.collection_method, Some(Method::SendInvoice));
    assert_eq!(by_string.collection_method, Some(Method::SendInvoice));
    assert_eq!(value(by_variant), dynamic(json!({"collection_method": "send_invoice"})));
    // A value newer than the library.
    let newer = Create::new().collection_method("carrier_pigeon");
    assert_eq!(newer.collection_method, Some(Method::Other("carrier_pigeon".to_string())));
    assert_eq!(newer.collection_method.as_ref().unwrap().as_str(), "carrier_pigeon");
    assert_eq!(Method::from("carrier_pigeon").to_string(), "carrier_pigeon");
    assert_eq!(value(newer), dynamic(json!({"collection_method": "carrier_pigeon"})));
    // List filters take values the constants do not cover ("all").
    assert_eq!(value(params::subscriptions::List::new().status("all")), dynamic(json!({"status": "all"})));
    assert_eq!(value(params::subscriptions::List::new().status(params::subscriptions::SubscriptionStatus::PastDue)), dynamic(json!({"status": "past_due"})));
    assert_eq!(serde_json::to_string(&Method::ChargeAutomatically).unwrap(), "\"charge_automatically\"");
}

#[tokio::test]
async fn file_upload() {
    let t = TestHelper::set_up();
    let path = format!("{}/tests/data/test.png", env!("CARGO_MANIFEST_DIR"));
    let typed = params::files::Create::new(FileParam::new(&path), params::files::FilePurpose::DisputeEvidence).file_link_data(params::files::CreateFileLinkData::new(true).metadata([("k", "v")]));
    // The file survives the conversion as a file, not as its path.
    let sent = value(typed.clone());
    assert!(matches!(&sent["file"], Value::File(f) if f.path.to_string_lossy() == path));
    assert_eq!(sent["purpose"], "dispute_evidence");
    assert_eq!(sent["file_link_data"], dynamic(json!({"create": true, "metadata": {"k": "v"}})));
    assert_eq!(keys(&sent), ["file", "file_link_data", "purpose"]);

    let client = StripeClient::new(json!({"api_key": "sk_test_123", "files_base": mock_url()})).unwrap();
    t.expects_request_with("post", "/v1/files", None, Some(["Content-Type: multipart/form-data"].into()), true, Some(&mock_url()));
    let file = client.files().create(typed).await.unwrap();
    assert!(file.is::<stripe::File>());
}

/// A `ServiceClient` that records the parameters it is asked to send.
#[derive(Default)]
struct Recorder(Mutex<Vec<Value>>);

#[async_trait]
impl ServiceClient for Recorder {
    async fn request(&self, _method: &str, _path: &str, params: Value, _opts: Opts) -> Result<StripeObject> {
        self.0.lock().unwrap().push(params);
        Ok(StripeObject::default())
    }
    async fn request_stream(&self, _method: &str, _path: &str, _read_body_chunk: ReadBodyChunk<'_>, _params: Value, _opts: Opts) -> Result<()> {
        unreachable!()
    }
    async fn request_collection(&self, _method: &str, _path: &str, _params: Value, _opts: Opts) -> Result<StripeObject> {
        unreachable!()
    }
    async fn request_search_result(&self, _method: &str, _path: &str, _params: Value, _opts: Opts) -> Result<StripeObject> {
        unreachable!()
    }
}

#[tokio::test]
async fn v2_int64_fields_are_integers_that_the_service_layer_writes_as_strings() {
    use params::v2::core::accounts as a;
    // `estimated_worker_count` is an `int` in stripe-php: an `i64` here.
    let typed = a::Create::new().identity(a::CreateIdentity::new().business_details(a::CreateIdentityBusinessDetails::new().estimated_worker_count(9_007_199_254_740_993)));
    let sent = value(typed.clone());
    assert_eq!(sent["identity"]["business_details"]["estimated_worker_count"], Value::Int(9_007_199_254_740_993));
    assert_eq!(sent, dynamic(json!({"identity": {"business_details": {"estimated_worker_count": 9_007_199_254_740_993_i64}}})));

    // With a request schema that marks the field as an int64 string, the
    // service layer coerces typed parameters like any others.
    let schemas: Value = json!({"request_schema": {"kind": "object", "fields": {"identity": {"kind": "object", "fields": {"business_details": {"kind": "object", "fields": {"estimated_worker_count": {"kind": "int64_string"}}}}}}}}).into();
    let recorder = Recorder::default();
    abstract_service::request(&recorder, "post", "/v2/core/accounts", typed.into_value(), ().into(), Some(&schemas)).await.unwrap();
    let recorded = recorder.0.lock().unwrap();
    assert_eq!(recorded[0]["identity"]["business_details"]["estimated_worker_count"], "9007199254740993");

    // A v2 service method accepts the typed struct (sent as JSON).
    let stripe = fake();
    stripe.respond("POST", "/v2/core/accounts", json!({"id": "acct_1", "object": "v2.core.account"}));
    stripe.client().v2().core().accounts().create(a::Create::new().contact_email("jenny@example.com").include(["identity"])).await.unwrap();
    assert_eq!(stripe.requests()[0].params, dynamic(json!({"contact_email": "jenny@example.com", "include": ["identity"]})));
    assert_eq!(stripe.requests()[0].api_mode, "v2");
}

#[test]
fn fields_typed_as_value_take_json() {
    // v2 amounts are documented as `\Stripe\StripeObject`: a `Value`.
    use params::v2::money_management::outbound_payments as p;
    let typed = p::Create::new(json!({"value": 1000, "currency": "usd"}), p::CreateFrom::new("usd", "fa_123"), p::CreateTo::new("acct_123"));
    assert_eq!(value(typed), dynamic(json!({"amount": {"value": 1000, "currency": "usd"}, "from": {"currency": "usd", "financial_account": "fa_123"}, "to": {"recipient": "acct_123"}})));
}

#[tokio::test]
async fn a_typed_struct_converts_into_a_value_and_json_is_still_accepted() {
    let typed = params::customers::Create::new().email("jenny@example.com").balance(-500);
    // Inspect and change dynamically.
    let mut dynamic_params = Value::from(typed.clone());
    assert_eq!(dynamic_params, typed.to_value());
    assert_eq!(dynamic_params["email"], "jenny@example.com");
    dynamic_params.as_map_mut().unwrap().insert("not_in_this_library_yet".into(), Value::from(true));

    let stripe = fake();
    stripe.respond("POST", "/v1/customers", json!({"id": "cus_1", "object": "customer"}));
    let client = stripe.client();
    client.customers().create(typed.clone()).await.unwrap();
    client.customers().create(&typed).await.unwrap();
    client.customers().create(dynamic_params).await.unwrap();
    client.customers().create(json!({"balance": -500, "email": "jenny@example.com"})).await.unwrap();
    let requests = stripe.requests();
    assert_eq!(requests[0].params, requests[3].params);
    assert_eq!(requests[1].params, requests[3].params);
    assert_eq!(keys(&requests[2].params), ["balance", "email", "not_in_this_library_yet"]);

    // Clone, Debug and (without required keys) Default.
    assert!(format!("{typed:?}").contains("jenny@example.com"));
    assert_eq!(serde_json::to_value(&typed).unwrap(), json!({"balance": -500, "email": "jenny@example.com"}));
}
