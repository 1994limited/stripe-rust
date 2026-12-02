//! Port of `tests/Stripe/CustomerTest.php`.

mod common;
use common::TestHelper;
use stripe::util;
use stripe::{Card, Customer, RequestOptions, StripeObject, TaxId, Value, json};

const TEST_RESOURCE_ID: &str = "cus_123";
const TEST_SOURCE_ID: &str = "ba_123";
const TEST_TAX_ID_ID: &str = "txi_123";
const TEST_CUSTOMER_BALANCE_TRANSACTION_ID: &str = "cbtxn_123";

/// `Util\Util::convertToStripeObject($values, null)`.
fn convert(values: impl Into<Value>) -> StripeObject {
    util::convert_to_stripe_object(values.into(), &RequestOptions::default(), "v1", false).into_object().unwrap()
}

#[tokio::test]
async fn test_is_listable() {
    let t = TestHelper::set_up();
    t.expects_request("get", "/v1/customers");
    let resources = Customer::all((), ()).await.unwrap();
    assert!(resources["data"].is_array());
    assert!(resources["data"][0].as_object().unwrap().is::<Customer>());
}

#[tokio::test]
async fn test_is_retrievable() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}"));
    let resource = Customer::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    assert!(resource.is::<Customer>());
}

#[tokio::test]
async fn test_is_creatable() {
    let t = TestHelper::set_up();
    t.expects_request("post", "/v1/customers");
    let resource = Customer::create((), ()).await.unwrap();
    assert!(resource.is::<Customer>());
}

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = Customer::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    resource.object_mut("metadata").unwrap().set("key", "value").unwrap();
    t.expects_request("post", &format!("/v1/customers/{}", resource["id"]));
    resource.save(()).await.unwrap();
    assert!(resource.is::<Customer>());
}

#[tokio::test]
async fn test_is_updatable() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/customers/{TEST_RESOURCE_ID}"));
    let resource = Customer::update(TEST_RESOURCE_ID, json!({"metadata": {"key": "value"}}), ()).await.unwrap();
    assert!(resource.is::<Customer>());
}

#[tokio::test]
async fn test_is_deletable() {
    let t = TestHelper::set_up();
    let mut resource = Customer::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.expects_request("delete", &format!("/v1/customers/{}", resource["id"]));
    resource.delete((), ()).await.unwrap();
    assert!(resource.is::<Customer>());
}

#[tokio::test]
async fn test_can_delete_discount() {
    let t = TestHelper::set_up();
    let mut customer = Customer::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.stub_request("delete", &format!("/v1/customers/{}/discount", customer["id"]), None, None, false, json!([]), 200, None);
    customer.delete_discount((), ()).await.unwrap();
    assert_eq!(*customer.prop("discount"), Value::Null);
}

#[tokio::test]
async fn test_can_create_source() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/customers/{TEST_RESOURCE_ID}/sources"));
    let _resource = Customer::create_source(TEST_RESOURCE_ID, json!({"source": "btok_123"}), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_retrieve_source() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}/sources/{TEST_SOURCE_ID}"));
    let _resource = Customer::retrieve_source(TEST_RESOURCE_ID, TEST_SOURCE_ID, (), ()).await.unwrap();
}

#[tokio::test]
async fn test_retrieve_source_encodes_nested_id() {
    // provideRetrieveSourceEncodesNestedIdCases
    let cases: [(&[u8], &str); 4] = [
        (b"card_123", "card_123"),
        // Unencoded, these would add a path segment or start a query string.
        (b"card/x", "card%2Fx"),
        (b"card?x=1", "card%3Fx%3D1"),
        // Converted to UTF-8 before encoding, as resourceUrl() does.
        (b"card_\xe9", "card_%C3%A9"),
    ];
    for (source_id, expected_segment) in cases {
        let t = TestHelper::set_up();
        t.stub_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}/sources/{expected_segment}"), None, None, false, json!({"id": "card_123", "object": "card"}), 200, None);
        Customer::retrieve_source(TEST_RESOURCE_ID, util::utf8_bytes(source_id), (), ()).await.unwrap();
    }
}

#[tokio::test]
async fn test_can_update_source() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/customers/{TEST_RESOURCE_ID}/sources/{TEST_SOURCE_ID}"));
    let resource = Customer::update_source(TEST_RESOURCE_ID, TEST_SOURCE_ID, json!({"name": "name"}), ()).await.unwrap();
    // stripe-mock returns a Card on this method and not a bank account
    assert!(resource.is::<Card>());
}

#[tokio::test]
async fn test_can_delete_source() {
    let t = TestHelper::set_up();
    t.expects_request("delete", &format!("/v1/customers/{TEST_RESOURCE_ID}/sources/{TEST_SOURCE_ID}"));
    let _resource = Customer::delete_source(TEST_RESOURCE_ID, TEST_SOURCE_ID, (), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_list_sources() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}/sources"));
    let resources = Customer::all_sources(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
}

#[test]
fn test_serialize_source_string() {
    let _t = TestHelper::set_up();
    let mut obj = convert(json!({"object": "customer"}));
    obj.set("source", "tok_visa").unwrap();

    let expected = json!({"source": "tok_visa"});
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_source_map() {
    let _t = TestHelper::set_up();
    let mut obj = convert(json!({"object": "customer"}));
    obj.set(
        "source",
        json!({
            "object": "card",
            "number": "4242424242424242",
            "exp_month": 12,
            "exp_year": 2032,
        }),
    )
    .unwrap();

    let expected = json!({
        "source": {
            "object": "card",
            "number": "4242424242424242",
            "exp_month": 12,
            "exp_year": 2032,
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[tokio::test]
async fn test_can_create_tax_id() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/customers/{TEST_RESOURCE_ID}/tax_ids"));
    let _resource = Customer::create_tax_id(TEST_RESOURCE_ID, json!({"type": TaxId::TYPE_EU_VAT, "value": "11111"}), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_retrieve_tax_id() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}/tax_ids/{TEST_TAX_ID_ID}"));
    let _resource = Customer::retrieve_tax_id(TEST_RESOURCE_ID, TEST_TAX_ID_ID, (), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_delete_tax_id() {
    let t = TestHelper::set_up();
    t.expects_request("delete", &format!("/v1/customers/{TEST_RESOURCE_ID}/tax_ids/{TEST_TAX_ID_ID}"));
    let _resource = Customer::delete_tax_id(TEST_RESOURCE_ID, TEST_TAX_ID_ID, (), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_list_tax_ids() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}/tax_ids"));
    let resources = Customer::all_tax_ids(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
}

#[tokio::test]
async fn test_can_create_balance_transaction() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/customers/{TEST_RESOURCE_ID}/balance_transactions"));
    let _resource = Customer::create_balance_transaction(TEST_RESOURCE_ID, json!({"amount": 1234, "currency": "usd"}), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_retrieve_balance_transaction() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}/balance_transactions/{TEST_CUSTOMER_BALANCE_TRANSACTION_ID}"));
    let _resource = Customer::retrieve_balance_transaction(TEST_RESOURCE_ID, TEST_CUSTOMER_BALANCE_TRANSACTION_ID, (), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_update_balance_transaction() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/customers/{TEST_RESOURCE_ID}/balance_transactions/{TEST_CUSTOMER_BALANCE_TRANSACTION_ID}"));
    let _resource = Customer::update_balance_transaction(TEST_RESOURCE_ID, TEST_CUSTOMER_BALANCE_TRANSACTION_ID, json!({"description": "new"}), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_list_customer_balance_transactions() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/customers/{TEST_RESOURCE_ID}/balance_transactions"));
    let resources = Customer::all_balance_transactions(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
}
