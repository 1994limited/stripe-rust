//! The service request API: `stripe::Request` (the builder a service method
//! returns), `IntoParams`, the `serde` support behind it and the check of
//! typed returns. These have no counterpart in stripe-php's suite.

mod common;
use common::{HeaderMatcher, TestHelper, mock_url};
use serde::Serialize;
use std::collections::BTreeMap;
use stripe::params::to_value;
use stripe::{Charge, Collection, Customer, FileParam, IntoParams, StripeClass, StripeClient, StripeContext, StripeObject, Value, json};

fn client() -> StripeClient {
    StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url()})).unwrap()
}

fn headers<const N: usize>(expected: [&str; N]) -> Option<HeaderMatcher> {
    Some(expected.into())
}

// -- typed returns -----------------------------------------------------------

#[tokio::test]
async fn typed_return_wraps_the_expected_class() {
    let t = TestHelper::set_up();
    t.stub_request("get", "/v1/customers/cus_123", None, None, false, json!({"id": "cus_123", "object": "customer"}), 200, None);
    let customer: Customer = client().customers().retrieve("cus_123").await.unwrap();
    assert!(customer.is::<Customer>());
    assert_eq!(customer.class_name(), "stripe::Customer");
    assert_eq!(customer["id"], "cus_123");
}

#[tokio::test]
async fn typed_return_reclasses_a_plain_object() {
    let t = TestHelper::set_up();
    // No `object`, and an `object` this library does not know.
    for body in [json!({"id": "cus_123", "name": "Jenny"}), json!({"id": "cus_123", "object": "customer_of_the_future", "name": "Jenny"})] {
        t.stub_request("get", "/v1/customers/cus_123", None, None, false, body, 200, None);
        let customer = client().customers().retrieve("cus_123").await.unwrap();
        assert!(customer.is::<Customer>());
        assert_eq!(customer.class_name(), "stripe::Customer");
        assert_eq!(customer["name"], "Jenny");
        // The response and the request options stay attached.
        assert_eq!(customer.get_last_response().unwrap().code, 200);
        assert_eq!(customer.opts().api_key.as_deref(), Some("sk_test_123"));
    }
}

#[tokio::test]
async fn typed_return_rejects_another_class() {
    let t = TestHelper::set_up();
    t.stub_request("get", "/v1/customers/cus_123", None, None, false, json!({"id": "ch_123", "object": "charge"}), 200, None);
    let err = client().customers().retrieve("cus_123").await.unwrap_err();
    assert!(err.is_unexpected_value(), "{err:?}");
    assert_eq!(err.message(), "Expected to receive `stripe::Customer` object from Stripe API. Instead received `stripe::Charge`.");

    // A list where one object is expected, too.
    t.stub_request("post", "/v1/customers", None, None, false, json!({"object": "list", "data": [], "has_more": false, "url": "/v1/customers"}), 200, None);
    let err = client().customers().create(json!({"name": "Jenny"})).await.unwrap_err();
    assert!(err.is_unexpected_value(), "{err:?}");
    assert_eq!(err.message(), "Expected to receive `stripe::Customer` object from Stripe API. Instead received `stripe::Collection`.");
}

#[tokio::test]
async fn polymorphic_return_accepts_any_class() {
    let t = TestHelper::set_up();
    // `@return \Stripe\BankAccount|\Stripe\Card` is a `StripeObject`.
    for (object, class) in [("card", "stripe::Card"), ("bank_account", "stripe::BankAccount")] {
        t.stub_request("get", "/v1/accounts/acct_123/external_accounts/ba_123", None, None, false, json!({"id": "ba_123", "object": object}), 200, None);
        let account: StripeObject = client().accounts().retrieve_external_account("acct_123", "ba_123").await.unwrap();
        assert_eq!(account.class_name(), class);
    }
}

#[test]
fn into_class_follows_the_same_three_rules() {
    use stripe::request::into_class;

    let customer = StripeObject::from(Customer::construct_from(json!({"id": "cus_123", "object": "customer"}), ()));
    assert!(into_class::<Customer>(customer.clone()).is_ok());
    assert!(into_class::<StripeObject>(customer.clone()).unwrap().is::<Customer>());

    let plain = StripeObject::construct_from(json!({"id": "cus_123"}), "sk_test_456");
    let reclassed = into_class::<Customer>(plain).unwrap();
    assert_eq!(reclassed.class_name(), "stripe::Customer");
    assert_eq!(reclassed.opts().api_key.as_deref(), Some("sk_test_456"));

    let err = into_class::<Charge>(customer).unwrap_err();
    assert!(err.is_unexpected_value());
    assert_eq!(err.message(), "Expected to receive `stripe::Charge` object from Stripe API. Instead received `stripe::Customer`.");
}

// -- the builder -------------------------------------------------------------

#[tokio::test]
async fn builder_methods_set_headers_and_options() {
    let t = TestHelper::set_up();
    t.stub_request(
        "post",
        "/v1/customers/cus_123",
        Some(json!({"name": "Jenny"}).into()),
        headers([
            "Idempotency-Key: key_123",
            "Stripe-Account: acct_123",
            "Stripe-Version: 2020-01-01",
            "Stripe-Context: ctx_123",
            "X-Custom: yes",
            "Authorization: Bearer sk_test_other",
        ]),
        false,
        json!({"id": "cus_123", "object": "customer"}),
        200,
        Some("https://other.example"),
    );
    let customer = client()
        .customers()
        .update("cus_123", json!({"name": "Jenny"}))
        .idempotency_key("key_123")
        .stripe_account("acct_123")
        .stripe_version("2020-01-01")
        .stripe_context("ctx_123")
        .header("X-Custom", "yes")
        .api_key("sk_test_other")
        .api_base("https://other.example")
        .max_network_retries(0)
        .await
        .unwrap();
    assert_eq!(customer["id"], "cus_123");
    // As with `$opts`, the per-request key and persistent headers stay on the object.
    assert_eq!(customer.opts().api_key.as_deref(), Some("sk_test_other"));
    assert_eq!(customer.opts().headers.get("Stripe-Account").map(String::as_str), Some("acct_123"));
    assert!(!customer.opts().headers.contains_key("Idempotency-Key"));
}

#[tokio::test]
async fn stripe_context_accepts_a_context_object() {
    let t = TestHelper::set_up();
    t.stub_request("get", "/v1/customers/cus_123", None, headers(["Stripe-Context: a/b"]), false, json!({"id": "cus_123", "object": "customer"}), 200, None);
    client().customers().retrieve("cus_123").stripe_context(StripeContext::parse("a/b")).await.unwrap();
}

#[tokio::test]
async fn options_merge_with_the_builder_methods() {
    let t = TestHelper::set_up();
    let expected = || headers(["Idempotency-Key: key_2", "Stripe-Account: acct_123", "Stripe-Version: 2020-01-01"]);
    let body = json!({"id": "cus_123", "object": "customer"});

    // Whatever comes last wins; the rest is kept.
    t.stub_request("delete", "/v1/customers/cus_123", None, expected(), false, body.clone(), 200, None);
    client().customers().delete("cus_123").idempotency_key("key_1").stripe_version("2020-01-01").options(json!({"stripe_account": "acct_123", "idempotency_key": "key_2"})).await.unwrap();

    t.stub_request("delete", "/v1/customers/cus_123", None, expected(), false, body.clone(), 200, None);
    client().customers().delete("cus_123").options(json!({"stripe_account": "acct_123", "idempotency_key": "key_1", "stripe_version": "2020-01-01"})).idempotency_key("key_2").await.unwrap();

    // A `RequestOptions` is accepted as well.
    t.stub_request("delete", "/v1/customers/cus_123", None, expected(), false, body, 200, None);
    let options = stripe::RequestOptions::parse(json!({"stripe_account": "acct_123", "idempotency_key": "key_2", "stripe_version": "2020-01-01"}), true).unwrap();
    client().customers().delete("cus_123").options(options).await.unwrap();
}

#[tokio::test]
async fn options_are_parsed_strictly() {
    let _t = TestHelper::set_up();
    let err = client().customers().retrieve("cus_123").options(json!({"stripe_acount": "acct_123"})).await.unwrap_err();
    assert!(err.is_invalid_argument(), "{err:?}");
    assert_eq!(err.message(), "Got unexpected keys in options array: stripe_acount");

    let err = client().customers().retrieve("cus_123").options("sk_test_456").await.unwrap_err();
    assert!(err.is_invalid_argument(), "{err:?}");
    assert!(err.message().starts_with("Do not pass a string for request options."), "{}", err.message());
}

#[tokio::test]
async fn expand_and_params_combine_in_any_order() {
    let t = TestHelper::set_up();
    let body = json!({"id": "cus_123", "object": "customer"});

    t.stub_request("get", "/v1/customers/cus_123", Some(json!({"expand": ["subscriptions", "default_source"]}).into()), None, false, body.clone(), 200, None);
    client().customers().retrieve("cus_123").expand(["subscriptions"]).expand(vec![String::from("default_source")]).await.unwrap();

    // `.params` replaces the parameters; `expand` is added to them.
    t.stub_request("get", "/v1/customers/cus_123", Some(json!({"expand": ["tax", "subscriptions"]}).into()), None, false, body.clone(), 200, None);
    client().customers().retrieve("cus_123").expand(["subscriptions"]).params(json!({"ignored": true})).params(json!({"expand": ["tax"]})).await.unwrap();

    t.stub_request("post", "/v1/customers/cus_123", Some(json!({"name": "Jenny", "expand": ["subscriptions"]}).into()), None, false, body, 200, None);
    client().customers().update("cus_123", json!({"name": "Jenny"})).expand(["subscriptions"]).await.unwrap();

    let err = client().customers().retrieve("cus_123").params("not a map").expand(["subscriptions"]).await.unwrap_err();
    assert!(err.is_invalid_argument(), "{err:?}");
}

#[tokio::test]
async fn list_keeps_its_params_as_filters() {
    let t = TestHelper::set_up();
    t.stub_request("get", "/v1/customers", Some(json!({"limit": 2}).into()), None, false, json!({"object": "list", "data": [{"id": "cus_1", "object": "customer"}], "has_more": false, "url": "/v1/customers"}), 200, None);
    let page: Collection<Customer> = client().customers().list(json!({"limit": 2})).await.unwrap();
    assert_eq!(page.get_filters(), &Value::from(json!({"limit": 2})));
    assert_eq!(page.iter().next().unwrap().id(), Some("cus_1"));
}

#[tokio::test]
async fn nothing_is_sent_until_the_request_is_awaited_and_errors_surface_there() {
    let _t = TestHelper::set_up();
    // No expectation is set: building the request must not send anything.
    let request = client().customers().retrieve(" ");
    let err = request.await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!(err.message(), "The resource ID cannot be null or whitespace.");

    // Parameters that do not serialize.
    let mut bad = BTreeMap::new();
    bad.insert(vec![1], "tuple keys are not strings");
    let err = client().customers().create(bad).await.unwrap_err();
    assert!(err.is_invalid_argument(), "{err:?}");
}

#[test]
fn the_future_is_send_and_static() {
    fn assert_send<T: Send + 'static>(_: T) {}
    use std::future::IntoFuture;
    let client = client();
    assert_send(client.customers().retrieve("cus_123").into_future());
    assert_send(client.customers().list(()).into_future());
    assert_send(client.customers().create(json!({"name": "Jenny"})));
}

#[test]
fn debug_shows_neither_keys_nor_parameter_values() {
    let request = client().customers().create(json!({"email": "secret@example.com"})).api_key("sk_test_verysecretkey").header("X-Token", "tok_secret").idempotency_key("key_123");
    let debug = format!("{request:?}");
    assert!(debug.contains("\"/v1/customers\"") && debug.contains("email") && debug.contains("key_123"), "{debug}");
    assert!(debug.contains("tkey"), "the key's last four characters are shown: {debug}");
    for secret in ["sk_test_verysecretkey", "verysecret", "secret@example.com", "tok_secret", "sk_test_123"] {
        assert!(!debug.contains(secret), "{secret} in {debug}");
    }
}

// -- parameters --------------------------------------------------------------

#[derive(Serialize)]
struct CreateCustomer<'a> {
    email: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    balance: i64,
    phone: Option<&'a str>,
    metadata: BTreeMap<&'a str, &'a str>,
    preferred_locales: Vec<&'a str>,
}

#[tokio::test]
async fn params_can_be_any_serializable_value() {
    let t = TestHelper::set_up();
    let typed = CreateCustomer { email: "jenny@example.com", name: None, balance: -5, phone: None, metadata: BTreeMap::from([("plan", "pro")]), preferred_locales: vec!["en", "fr"] };
    let dynamic = json!({"email": "jenny@example.com", "balance": -5, "phone": null, "metadata": {"plan": "pro"}, "preferred_locales": ["en", "fr"]});
    assert_eq!((&typed).into_params().unwrap(), Value::from(dynamic.clone()));

    // On the wire a `None` that is not skipped unsets the field, like PHP's null.
    let sent = json!({"email": "jenny@example.com", "balance": -5, "phone": "", "metadata": {"plan": "pro"}, "preferred_locales": ["en", "fr"]});
    let body = json!({"id": "cus_123", "object": "customer"});
    t.stub_request("post", "/v1/customers", Some(sent.clone().into()), None, false, body.clone(), 200, None);
    client().customers().create(&typed).await.unwrap();
    t.stub_request("post", "/v1/customers", Some(sent.clone().into()), None, false, body.clone(), 200, None);
    client().customers().create(dynamic.clone()).await.unwrap();
    t.stub_request("post", "/v1/customers", Some(sent.clone().into()), None, false, body.clone(), 200, None);
    client().customers().create(Some(Value::from(dynamic))).await.unwrap();

    // `()` and `None` are "no parameters".
    assert!(().into_params().unwrap().is_null());
    assert!(None::<Value>.into_params().unwrap().is_null());
    t.stub_request("post", "/v1/customers", Some(json!([]).into()), None, false, body, 200, None);
    client().customers().create(()).await.unwrap();
}

#[tokio::test]
async fn schema_coercion_sees_integers_and_floats_as_given() {
    let t = TestHelper::set_up();
    // `relationship.percent_ownership` is a decimal string on the wire.
    #[derive(Serialize)]
    struct Relationship<N> {
        percent_ownership: N,
    }
    #[derive(Serialize)]
    struct CreatePerson<N> {
        relationship: Relationship<N>,
    }
    let v2 = StripeClient::new("sk_test_123").unwrap();
    let base = Some(stripe::base_stripe_client::DEFAULT_API_BASE);
    let body = json!({"id": "person_123", "object": "v2.core.account_person"});

    t.stub_request("post", "/v2/core/accounts/acct_123/persons", Some(json!({"relationship": {"percent_ownership": "25.5"}}).into()), None, false, body.clone(), 200, base);
    v2.v2().core().accounts().persons().create("acct_123", CreatePerson { relationship: Relationship { percent_ownership: 25.5 } }).await.unwrap();

    t.stub_request("post", "/v2/core/accounts/acct_123/persons", Some(json!({"relationship": {"percent_ownership": "25"}}).into()), None, false, body.clone(), 200, base);
    v2.v2().core().accounts().persons().create("acct_123", CreatePerson { relationship: Relationship { percent_ownership: 25u8 } }).await.unwrap();

    // v2: a null stays null (v1 sends an empty string instead).
    t.stub_request("post", "/v2/core/accounts/acct_123/persons", Some(json!({"relationship": {"percent_ownership": null}}).into()), None, false, body, 200, base);
    v2.v2().core().accounts().persons().create("acct_123", CreatePerson { relationship: Relationship { percent_ownership: None::<f64> } }).await.unwrap();
}

// -- serde -------------------------------------------------------------------

#[test]
fn to_value_is_lossless() {
    // Numbers keep their kind, maps their order.
    let v = to_value(&json!({"z": 1, "a": 1.0, "big": u64::MAX, "neg": -3, "list": [1, "two", null, true], "empty": {}})).unwrap();
    assert!(matches!(v["z"], Value::Int(1)));
    assert!(matches!(v["a"], Value::Float(f) if f == 1.0));
    assert!(matches!(v["big"], Value::Float(_)));
    assert!(matches!(v["neg"], Value::Int(-3)));
    assert_eq!(v.as_map().unwrap().keys().collect::<Vec<_>>(), ["z", "a", "big", "neg", "list", "empty"]);
    assert!(matches!(&v["empty"], Value::Map(m) if m.is_empty()));
    // Exactly what `Value::from(serde_json::Value)` gives.
    assert_eq!(v, Value::from(json!({"z": 1, "a": 1.0, "big": u64::MAX, "neg": -3, "list": [1, "two", null, true], "empty": {}})));

    // A `Value` comes out as it went in, files and objects included.
    let file = FileParam::new("/tmp/does-not-need-to-exist.png").with_mime_type("image/png").with_posted_filename("logo.png");
    let customer = Customer::construct_from(json!({"id": "cus_123", "object": "customer", "metadata": {"a": "b"}}), json!({"api_key": "sk_test_456", "stripe_account": "acct_123"}));
    let mut map = stripe::Map::new();
    map.insert("file".into(), Value::File(file.clone()));
    map.insert("customer".into(), Value::from(&customer));
    map.insert("nested".into(), Value::Array(vec![Value::File(file.clone()), Value::from(1), Value::from(1.5)]));
    let original = Value::Map(map);
    let copy = to_value(&original).unwrap();
    assert_eq!(copy, original);
    assert!(matches!(&copy["file"], Value::File(f) if *f == file));
    assert!(matches!(&copy["nested"][0], Value::File(f) if *f == file));
    let object = copy["customer"].as_object().unwrap();
    assert!(object.is::<Customer>());
    assert_eq!(object.opts(), customer.opts());
    assert!(object.object("metadata").unwrap().opts().api_key.is_some());

    // A typed wrapper passed as the parameters themselves stays an object.
    assert!(matches!((&customer).into_params().unwrap(), Value::Object(o) if o.is::<Customer>()));
}

#[tokio::test]
async fn files_and_objects_in_params_reach_the_request() {
    let t = TestHelper::set_up();
    let customer = Customer::construct_from(json!({"id": "cus_123", "object": "customer"}), ());
    let mut params = stripe::Map::new();
    params.insert("customer".into(), Value::from(&customer));
    // An API resource in the parameters is sent as its ID, as before.
    t.stub_request("post", "/v1/payment_intents", Some(json!({"customer": "cus_123"}).into()), None, false, json!({"id": "pi_123", "object": "payment_intent"}), 200, None);
    client().payment_intents().create(Value::Map(params)).await.unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("upload.txt");
    std::fs::write(&path, "hello").unwrap();
    let mut params = stripe::Map::new();
    params.insert("purpose".into(), Value::from("dispute_evidence"));
    params.insert("file".into(), Value::File(FileParam::new(&path)));
    let files_client = StripeClient::new(json!({"api_key": "sk_test_123", "files_base": mock_url()})).unwrap();
    t.stub_request("post", "/v1/files", None, None, true, json!({"id": "file_123", "object": "file"}), 200, None);
    let file = files_client.files().create(Value::Map(params)).await.unwrap();
    assert!(file.is::<stripe::File>());
}

#[test]
fn objects_serialize_as_their_attributes_without_credentials() {
    let customer = Customer::construct_from(json!({"id": "cus_123", "object": "customer", "balance": 0, "metadata": {}, "sources": {"object": "list", "data": [{"id": "card_1", "object": "card"}]}}), json!({"api_key": "sk_test_456", "stripe_account": "acct_123"}));
    let json = serde_json::to_value(&customer).unwrap();
    assert_eq!(json, json!({"id": "cus_123", "object": "customer", "balance": 0, "metadata": {}, "sources": {"object": "list", "data": [{"id": "card_1", "object": "card"}]}}));
    let text = serde_json::to_string(&customer).unwrap();
    assert!(!text.contains("sk_test_456") && !text.contains("acct_123"), "{text}");

    // The same for a plain object, a `Value` holding one, and a list.
    assert_eq!(serde_json::to_value(customer.as_object()).unwrap(), json);
    assert_eq!(serde_json::to_value(Value::from(&customer)).unwrap(), json);
    let list: Collection<Customer> = Collection::construct_from(json!({"object": "list", "data": [{"id": "cus_123", "object": "customer"}]}), "sk_test_456");
    assert_eq!(serde_json::to_string(&list).unwrap(), r#"{"object":"list","data":[{"id":"cus_123","object":"customer"}]}"#);

    // A file is its path for an ordinary serializer.
    assert_eq!(serde_json::to_value(Value::File(FileParam::new("/tmp/a.png"))).unwrap(), json!("/tmp/a.png"));
}

#[test]
fn values_and_objects_deserialize() {
    let text = r#"{"id": "cus_123", "object": "customer", "balance": 12, "ratio": 0.5, "metadata": {}, "sources": {"object": "list", "data": [{"id": "card_1", "object": "card"}]}}"#;

    // A `Value` is plain data.
    let value: Value = serde_json::from_str(text).unwrap();
    assert!(matches!(&value, Value::Map(_)));
    assert!(matches!(value["balance"], Value::Int(12)));
    assert!(matches!(value["ratio"], Value::Float(_)));
    assert!(matches!(&value["sources"], Value::Map(_)));
    assert_eq!(value.as_map().unwrap().keys().next().unwrap(), "id");

    // A `StripeObject` gets its classes back, all the way down, and no key.
    let object: StripeObject = serde_json::from_str(text).unwrap();
    assert!(object.is::<Customer>());
    assert!(object.object("sources").unwrap().is::<Collection>());
    assert!(object["sources"]["data"][0].as_object().unwrap().is::<stripe::Card>());
    assert_eq!(object.opts().api_key, None);
    assert_eq!(object, Customer::construct_from(Value::from(serde_json::from_str::<serde_json::Value>(text).unwrap()), ()).into_object());

    let plain: StripeObject = serde_json::from_str(r#"{"foo": "bar"}"#).unwrap();
    assert_eq!(plain.class_name(), "stripe::StripeObject");
    assert!(serde_json::from_str::<StripeObject>("[1, 2]").is_err());

    // Typed wrappers check the class the way service methods do.
    let customer: Customer = serde_json::from_str(text).unwrap();
    assert_eq!(customer["balance"], 12);
    let reclassed: Customer = serde_json::from_str(r#"{"id": "cus_123"}"#).unwrap();
    assert!(reclassed.is::<Customer>());
    let err = serde_json::from_str::<Charge>(text).unwrap_err();
    assert!(err.to_string().contains("Expected to receive `stripe::Charge`"), "{err}");

    // Serialize then deserialize gives the object back (without its key).
    let original = Customer::construct_from(Value::from(serde_json::from_str::<serde_json::Value>(text).unwrap()), "sk_test_456");
    let back: Customer = serde_json::from_str(&serde_json::to_string(&original).unwrap()).unwrap();
    assert_eq!(back, original);
    assert_eq!(back.opts().api_key, None);
}
