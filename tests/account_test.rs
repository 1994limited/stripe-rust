//! Port of `tests/Stripe/AccountTest.php`.

mod common;
use common::TestHelper;
use stripe::util;
use stripe::{Account, BankAccount, Capability, LoginLink, Map, Person, RequestOptions, Stripe, StripeObject, Value, json};

const TEST_RESOURCE_ID: &str = "acct_123";
const TEST_CAPABILITY_ID: &str = "acap_123";
const TEST_EXTERNALACCOUNT_ID: &str = "ba_123";
const TEST_PERSON_ID: &str = "person_123";

/// `Util\Util::convertToStripeObject($values, null)`.
fn convert(values: impl Into<Value>) -> StripeObject {
    util::convert_to_stripe_object(values.into(), &RequestOptions::default(), "v1", false).into_object().unwrap()
}

/// A PHP array literal that holds objects (`json!` cannot).
fn map<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Map(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<Map>())
}

/// The account fixture of the `additional_owners` tests:
///
/// ```php
/// Util\Util::convertToStripeObject([
///     'object' => 'account',
///     'legal_entity' => [
///         'additional_owners' => [
///             StripeObject::constructFrom(['first_name' => 'Joe']),
///             StripeObject::constructFrom(['first_name' => 'Jane']),
///         ],
///     ],
/// ], null);
/// ```
fn account_with_additional_owners() -> StripeObject {
    let owners = vec![StripeObject::construct_from(json!({"first_name": "Joe"}), ()), StripeObject::construct_from(json!({"first_name": "Jane"}), ())];
    convert(map([("object", "account".into()), ("legal_entity", map([("additional_owners", owners.into())]))]))
}

/// The account fixture of the `individual` tests:
///
/// ```php
/// Util\Util::convertToStripeObject([
///     'object' => 'account',
///     'individual' => Util\Util::convertToStripeObject([
///         'object' => 'person',
///         'first_name' => 'Jenny',
///     ], null),
/// ], null);
/// ```
fn account_with_individual() -> StripeObject {
    let individual = convert(json!({"object": "person", "first_name": "Jenny"}));
    convert(map([("object", "account".into()), ("individual", individual.into())]))
}

/// `$obj['legal_entity']->additional_owners`, by reference.
fn additional_owners(obj: &mut StripeObject) -> &mut Value {
    obj.object_mut("legal_entity").unwrap().get_mut("additional_owners").unwrap()
}

#[tokio::test]
async fn test_is_listable() {
    let t = TestHelper::set_up();
    t.expects_request("get", "/v1/accounts");
    let resources = Account::all((), ()).await.unwrap();
    assert!(resources["data"].is_array());
    assert!(resources["data"][0].as_object().unwrap().is::<Account>());
}

#[tokio::test]
async fn test_is_retrievable() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/accounts/{TEST_RESOURCE_ID}"));
    let resource = Account::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    assert!(resource.is::<Account>());
}

#[tokio::test]
async fn test_is_retrievable_without_id() {
    let t = TestHelper::set_up();
    t.expects_request("get", "/v1/account");
    let resource = Account::retrieve((), ()).await.unwrap();
    assert!(resource.is::<Account>());
}

#[tokio::test]
async fn test_is_creatable() {
    let t = TestHelper::set_up();
    t.expects_request("post", "/v1/accounts");
    let resource = Account::create(json!({"type": "custom"}), ()).await.unwrap();
    assert!(resource.is::<Account>());
}

#[tokio::test]
async fn test_is_saveable() {
    let t = TestHelper::set_up();
    let mut resource = Account::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    resource.object_mut("metadata").unwrap().set("key", "value").unwrap();
    t.expects_request("post", &format!("/v1/accounts/{}", resource["id"]));
    resource.save(()).await.unwrap();
    assert!(resource.is::<Account>());
}

#[tokio::test]
async fn test_is_updatable() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/accounts/{TEST_RESOURCE_ID}"));
    let resource = Account::update(TEST_RESOURCE_ID, json!({"metadata": {"key": "value"}}), ()).await.unwrap();
    assert!(resource.is::<Account>());
}

#[tokio::test]
async fn test_is_deletable() {
    let t = TestHelper::set_up();
    let mut resource = Account::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.expects_request("delete", &format!("/v1/accounts/{}", resource["id"]));
    resource.delete((), ()).await.unwrap();
    assert!(resource.is::<Account>());
}

#[tokio::test]
async fn test_is_rejectable() {
    let t = TestHelper::set_up();
    let mut account = Account::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.expects_request("post", &format!("/v1/accounts/{}/reject", account["id"]));
    let account_ptr: *const Account = &account;
    let resource = account.reject(json!({"reason": "fraud_other"}), ()).await.unwrap();
    assert!(resource.is::<Account>());
    assert!(std::ptr::eq(resource, account_ptr));
}

#[tokio::test]
async fn test_is_deauthorizable() {
    let t = TestHelper::set_up();
    let resource = Account::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.stub_request(
        "post",
        "/oauth/deauthorize",
        Some(map([("client_id", Stripe::get_client_id().into()), ("stripe_user_id", resource["id"].clone())])),
        None,
        false,
        map([("stripe_user_id", resource["id"].clone())]),
        200,
        Some(&Stripe::connect_base()),
    );
    resource.deauthorize((), ()).await.unwrap();
}

#[tokio::test]
async fn test_persons() {
    let t = TestHelper::set_up();
    let account = Account::retrieve(TEST_RESOURCE_ID, ()).await.unwrap();
    t.expects_request("get", &format!("/v1/accounts/{}/persons", account["id"]));
    let persons = Account::all_persons(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(persons["data"].is_array());
    assert!(persons["data"][0].as_object().unwrap().is::<Person>());
}

#[tokio::test]
async fn test_can_retrieve_capability() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/accounts/{TEST_RESOURCE_ID}/capabilities/{TEST_CAPABILITY_ID}"));
    let resource = Account::retrieve_capability(TEST_RESOURCE_ID, TEST_CAPABILITY_ID, (), ()).await.unwrap();
    assert!(resource.is::<Capability>());
}

#[tokio::test]
async fn test_can_update_capability() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/accounts/{TEST_RESOURCE_ID}/capabilities/{TEST_CAPABILITY_ID}"));
    let resource = Account::update_capability(TEST_RESOURCE_ID, TEST_CAPABILITY_ID, json!({"requested": true}), ()).await.unwrap();
    assert!(resource.is::<Capability>());
}

#[tokio::test]
async fn test_can_list_capabilities() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/accounts/{TEST_RESOURCE_ID}/capabilities"));
    let resources = Account::all_capabilities(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
}

#[tokio::test]
async fn test_can_create_external_account() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/accounts/{TEST_RESOURCE_ID}/external_accounts"));
    let resource = Account::create_external_account(TEST_RESOURCE_ID, json!({"external_account": "btok_123"}), ()).await.unwrap();
    assert!(resource.is::<BankAccount>());
}

#[tokio::test]
async fn test_can_retrieve_external_account() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/accounts/{TEST_RESOURCE_ID}/external_accounts/{TEST_EXTERNALACCOUNT_ID}"));
    let resource = Account::retrieve_external_account(TEST_RESOURCE_ID, TEST_EXTERNALACCOUNT_ID, (), ()).await.unwrap();
    assert!(resource.is::<BankAccount>());
}

#[tokio::test]
async fn test_can_update_external_account() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/accounts/{TEST_RESOURCE_ID}/external_accounts/{TEST_EXTERNALACCOUNT_ID}"));
    let resource = Account::update_external_account(TEST_RESOURCE_ID, TEST_EXTERNALACCOUNT_ID, json!({"name": "name"}), ()).await.unwrap();
    assert!(resource.is::<BankAccount>());
}

#[tokio::test]
async fn test_can_delete_external_account() {
    let t = TestHelper::set_up();
    t.expects_request("delete", &format!("/v1/accounts/{TEST_RESOURCE_ID}/external_accounts/{TEST_EXTERNALACCOUNT_ID}"));
    let _resource = Account::delete_external_account(TEST_RESOURCE_ID, TEST_EXTERNALACCOUNT_ID, (), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_list_external_accounts() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/accounts/{TEST_RESOURCE_ID}/external_accounts"));
    let resources = Account::all_external_accounts(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
}

#[tokio::test]
async fn test_can_create_login_link() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/accounts/{TEST_RESOURCE_ID}/login_links"));
    let resource = Account::create_login_link(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resource.is::<LoginLink>());
}

#[tokio::test]
async fn test_can_create_person() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/accounts/{TEST_RESOURCE_ID}/persons"));
    let resource = Account::create_person(TEST_RESOURCE_ID, json!({"dob": {"day": 1, "month": 1, "year": 1980}}), ()).await.unwrap();
    assert!(resource.is::<Person>());
}

#[tokio::test]
async fn test_can_retrieve_person() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/accounts/{TEST_RESOURCE_ID}/persons/{TEST_PERSON_ID}"));
    let resource = Account::retrieve_person(TEST_RESOURCE_ID, TEST_PERSON_ID, (), ()).await.unwrap();
    assert!(resource.is::<Person>());
}

#[tokio::test]
async fn test_can_update_person() {
    let t = TestHelper::set_up();
    t.expects_request("post", &format!("/v1/accounts/{TEST_RESOURCE_ID}/persons/{TEST_PERSON_ID}"));
    let resource = Account::update_person(TEST_RESOURCE_ID, TEST_PERSON_ID, json!({"first_name": "First name"}), ()).await.unwrap();
    assert!(resource.is::<Person>());
}

#[tokio::test]
async fn test_can_delete_person() {
    let t = TestHelper::set_up();
    t.expects_request("delete", &format!("/v1/accounts/{TEST_RESOURCE_ID}/persons/{TEST_PERSON_ID}"));
    let resource = Account::delete_person(TEST_RESOURCE_ID, TEST_PERSON_ID, (), ()).await.unwrap();
    assert!(resource.is::<Person>());
}

#[tokio::test]
async fn test_can_list_persons() {
    let t = TestHelper::set_up();
    t.expects_request("get", &format!("/v1/accounts/{TEST_RESOURCE_ID}/persons"));
    let resources = Account::all_persons(TEST_RESOURCE_ID, (), ()).await.unwrap();
    assert!(resources["data"].is_array());
}

// TODO (MAJOR): Remove legal_entity/additional_owners logic.
#[test]
fn test_serialize_new_additional_owners() {
    let _t = TestHelper::set_up();
    let mut obj = convert(map([("object", "account".into()), ("legal_entity", StripeObject::construct_from(json!([]), ()).into())]));
    assert!(obj.is::<Account>());
    obj.object_mut("legal_entity").unwrap().set("additional_owners", json!([{"first_name": "Joe"}, {"first_name": "Jane"}])).unwrap();

    let expected = json!({
        "legal_entity": {
            "additional_owners": [
                {"first_name": "Joe"},
                {"first_name": "Jane"},
            ],
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_add_additional_owners() {
    let _t = TestHelper::set_up();
    let mut obj = account_with_additional_owners();
    // $obj['legal_entity']->additional_owners[2] = ['first_name' => 'Andrew'];
    additional_owners(&mut obj).as_array_mut().unwrap().push(json!({"first_name": "Andrew"}).into());

    let expected = json!({
        "legal_entity": {
            "additional_owners": {
                "2": {"first_name": "Andrew"},
            },
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_partially_changed_additional_owners() {
    let _t = TestHelper::set_up();
    let mut obj = account_with_additional_owners();
    additional_owners(&mut obj).as_array_mut().unwrap()[1].as_object_mut().unwrap().set("first_name", "Stripe").unwrap();

    let expected = json!({
        "legal_entity": {
            "additional_owners": {
                "1": {"first_name": "Stripe"},
            },
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_unchanged_additional_owners() {
    let _t = TestHelper::set_up();
    let obj = account_with_additional_owners();

    let expected = json!({
        "legal_entity": {
            "additional_owners": [],
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_unset_additional_owners() {
    let _t = TestHelper::set_up();
    let mut obj = account_with_additional_owners();
    obj.object_mut("legal_entity").unwrap().set("additional_owners", ()).unwrap();

    // Note that the empty string that we send for this one has a special
    // meaning for the server, which interprets it as an array unset.
    let expected = json!({
        "legal_entity": {
            "additional_owners": "",
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_additional_owners_deleted_item() {
    let _t = TestHelper::set_up();
    let mut obj = account_with_additional_owners();
    // unset($obj['legal_entity']->additional_owners[0]): the PHP array keeps
    // its remaining key, [1 => Jane].
    let owners = additional_owners(&mut obj);
    let jane = owners.as_array_mut().unwrap().remove(1);
    *owners = map([("1", jane)]);

    let err = obj.serialize_parameters(false).unwrap_err();
    assert!(err.is_invalid_argument(), "{err:?}");
}

#[test]
fn test_serialize_external_account_string() {
    let _t = TestHelper::set_up();
    let mut obj = convert(json!({"object": "account"}));
    obj.set("external_account", "btok_123").unwrap();

    let expected = json!({"external_account": "btok_123"});
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_external_account_hash() {
    let _t = TestHelper::set_up();
    let mut obj = convert(json!({"object": "account"}));
    obj.set(
        "external_account",
        json!({
            "object": "bank_account",
            "routing_number": "110000000",
            "account_number": "000123456789",
            "country": "US",
            "currency": "usd",
        }),
    )
    .unwrap();

    let expected = json!({
        "external_account": {
            "object": "bank_account",
            "routing_number": "110000000",
            "account_number": "000123456789",
            "country": "US",
            "currency": "usd",
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_bank_account_string() {
    let _t = TestHelper::set_up();
    let mut obj = convert(json!({"object": "account"}));
    obj.set("bank_account", "btok_123").unwrap();

    let expected = json!({"bank_account": "btok_123"});
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_bank_account_hash() {
    let _t = TestHelper::set_up();
    let mut obj = convert(json!({"object": "account"}));
    obj.set(
        "bank_account",
        json!({
            "object": "bank_account",
            "routing_number": "110000000",
            "account_number": "000123456789",
            "country": "US",
            "currency": "usd",
        }),
    )
    .unwrap();

    let expected = json!({
        "bank_account": {
            "object": "bank_account",
            "routing_number": "110000000",
            "account_number": "000123456789",
            "country": "US",
            "currency": "usd",
        },
    });
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_new_individual() {
    let _t = TestHelper::set_up();
    let mut obj = convert(json!({"object": "account"}));
    obj.set("individual", json!({"first_name": "Jane"})).unwrap();

    let expected = json!({"individual": {"first_name": "Jane"}});
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_partially_changed_individual() {
    let _t = TestHelper::set_up();
    let mut obj = account_with_individual();
    obj.set("individual", json!({"first_name": "Jane"})).unwrap();

    let expected = json!({"individual": {"first_name": "Jane"}});
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_unchanged_individual() {
    let _t = TestHelper::set_up();
    let obj = account_with_individual();

    let expected = json!({"individual": []});
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}

#[test]
fn test_serialize_unset_individual() {
    let _t = TestHelper::set_up();
    let mut obj = account_with_individual();
    obj.set("individual", ()).unwrap();

    let expected = json!({"individual": ""});
    assert_eq!(expected, obj.serialize_parameters(false).unwrap());
}
