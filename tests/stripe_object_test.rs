//! Port of `tests/Stripe/StripeObjectTest.php`.

mod common;
use common::{RecordingLogger, TestHelper};
use std::sync::Arc;
use stripe::util::CaseInsensitiveArray;
use stripe::util::php_json;
use stripe::{ApiResponse, Charge, ClassMeta, Customer, RequestOptions, Stripe, StripeClass, StripeObject, Value, json, stripe_class};

/// Test subclass that declares int64_string field encodings.
static STRIPE_OBJECT_WITH_INT64_FIELDS: ClassMeta = ClassMeta {
    name: "stripe::StripeObjectWithInt64Fields",
    parents: &["stripe::StripeObject"],
    field_encodings: Some(|| {
        json!({
            "amount": {"kind": "int64_string"},
        })
        .into()
    }),
    ..ClassMeta::DEFAULT
};
stripe_class!(StripeObjectWithInt64Fields, &STRIPE_OBJECT_WITH_INT64_FIELDS);

/// Test subclass with nested int64_string field encodings.
static STRIPE_OBJECT_WITH_NESTED_INT64_FIELDS: ClassMeta = ClassMeta {
    name: "stripe::StripeObjectWithNestedInt64Fields",
    parents: &["stripe::StripeObject"],
    field_encodings: Some(|| {
        json!({
            "details": {
                "kind": "object",
                "fields": {
                    "amount": {"kind": "int64_string"},
                },
            },
        })
        .into()
    }),
    ..ClassMeta::DEFAULT
};
stripe_class!(StripeObjectWithNestedInt64Fields, &STRIPE_OBJECT_WITH_NESTED_INT64_FIELDS);

/// A PHP array literal whose values are not all plain JSON (e.g. it holds
/// `StripeObject`s).
fn array<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Map(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// Every API key held anywhere in the object tree: what a
/// `serialize($obj)` string would expose.
fn api_keys(obj: &StripeObject) -> Vec<Option<String>> {
    fn walk(v: &Value, out: &mut Vec<Option<String>>) {
        match v {
            Value::Object(o) => out.extend(api_keys(o)),
            Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            Value::Map(m) => m.values().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = vec![obj.opts().api_key.clone()];
    obj.values().into_iter().for_each(|v| walk(v, &mut out));
    obj.original_values().values().for_each(|v| walk(v, &mut out));
    out
}

/// `assertStringNotContainsString($secret, serialize($obj))`.
fn assert_serialized_form_does_not_contain(serialized: &StripeObject, secret: &str) {
    assert!(!api_keys(serialized).contains(&Some(secret.to_string())));
    assert!(!format!("{serialized:?} {:?}", serialized.opts()).contains(secret));
}

#[tokio::test]
async fn test_native_serialization_preserves_resource_state_without_api_keys() {
    let _t = TestHelper::set_up();
    let mut customer = Customer::construct_from(
        json!({
            "id": "test_customer",
            "object": "customer",
            "description": "original",
            "metadata": {"old": "value"},
        }),
        json!({
            "api_key": "serialization_test_secret",
            "stripe_account": "test_account",
            "api_base": "https://example.com",
            "max_network_retries": 2,
        }),
    );
    customer.set("description", "changed").unwrap();
    customer.set("metadata", json!({"new": "value"})).unwrap();
    customer.set("temporary", "removed").unwrap();
    customer.unset("temporary");
    customer.save_with_parent = true;
    let response = ApiResponse::new("{}", 200, CaseInsensitiveArray::from_pairs([("Request-Id", "test_request")]), json!([]).into());
    customer.set_last_response(response.clone());
    let parameters = customer.serialize_parameters(false).unwrap();
    assert_eq!(
        parameters,
        json!({
            "description": "changed",
            "metadata": {"old": "", "new": "value"},
        })
    );

    let metadata = customer.object("metadata").unwrap().clone();
    let mut restored = StripeObject::new();
    for object in [&metadata, &*customer] {
        // `$serialized = serialize($object); $restored = unserialize($serialized);`
        restored = object.to_serialized_form();
        assert_serialized_form_does_not_contain(&restored, "serialization_test_secret");
        assert_eq!(object.class_name(), restored.class_name());
        assert_eq!(object.to_array(), restored.to_array());
        assert_eq!(object.serialize_parameters(false).unwrap(), restored.serialize_parameters(false).unwrap());
        let opts = restored.opts();
        assert_eq!(opts.api_key.as_deref(), Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
        assert_eq!(object.opts().api_key.as_deref(), Some("serialization_test_secret"));
    }

    assert!(restored.prop("metadata").as_object().is_some_and(|m| m.is::<StripeObject>()));
    assert!(restored.save_with_parent);
    assert_eq!(restored.get_last_response(), Some(&response));
    assert_eq!(restored.object("metadata").unwrap().opts().api_key.as_deref(), Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
    // `_originalValues`, `_unsavedValues`, `_transientValues`, `_retrieveOptions`
    assert_eq!(Value::Map(customer.original_values().clone()), Value::Map(restored.original_values().clone()));
    assert_eq!(customer.unsaved_values().iter().collect::<Vec<_>>(), restored.unsaved_values().iter().collect::<Vec<_>>());
    assert_eq!(customer.unsaved_values().iter().collect::<Vec<_>>(), ["description", "metadata"]);
    assert_eq!(customer.transient_values().iter().collect::<Vec<_>>(), restored.transient_values().iter().collect::<Vec<_>>());
    assert_eq!(customer.transient_values().iter().collect::<Vec<_>>(), ["temporary"]);
    assert_eq!(customer.retrieve_options(), restored.retrieve_options());
    let opts = restored.opts();
    assert_eq!(opts.headers.iter().collect::<Vec<_>>(), [(&"Stripe-Account".to_string(), &"test_account".to_string())]);
    assert_eq!(opts.api_base.as_deref(), Some("https://example.com"));
    assert_eq!(opts.max_network_retries, Some(2));
}

#[tokio::test]
async fn test_reattach_api_key_preserves_nested_options() {
    let _t = TestHelper::set_up();
    let mut customer = Customer::construct_from(
        json!({
            "id": "test_customer", "object": "customer", "metadata": {"key": "value"},
        }),
        json!({"api_key": "producer_test_secret", "stripe_account": "parent_account"}),
    );
    customer
        .set(
            "nested",
            Customer::construct_from(
                json!({
                    "id": "nested_customer", "object": "customer",
                }),
                json!({"api_key": "nested_test_secret", "stripe_account": "nested_account", "stripe_version": "2020-08-27"}),
            ),
        )
        .unwrap();
    let mut restored = customer.to_serialized_form();
    restored.reattach_api_key("worker_test_secret").unwrap();
    for object in [&restored, restored.object("metadata").unwrap(), restored.object("nested").unwrap()] {
        assert_eq!(object.opts().api_key.as_deref(), Some("worker_test_secret"));
    }
    assert_eq!(restored.opts().headers["Stripe-Account"], "parent_account");
    assert_eq!(restored.object("nested").unwrap().opts().headers["Stripe-Account"], "nested_account");
    assert_eq!(restored.object("nested").unwrap().opts().headers["Stripe-Version"], "2020-08-27");
    assert_eq!(customer.opts().api_key.as_deref(), Some("producer_test_secret"));
    assert_serialized_form_does_not_contain(&restored.to_serialized_form(), "worker_test_secret");
    let again = restored.to_serialized_form();
    assert_eq!(again.opts().api_key.as_deref(), Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
}

#[tokio::test]
async fn test_reattach_api_key_rejects_invalid_keys() {
    let _t = TestHelper::set_up();
    // provideReattachApiKeyRejectsInvalidKeysCases
    let cases: [Value; 6] = [Value::Null, "".into(), " ".into(), "0".into(), 123.into(), RequestOptions::API_KEY_SERIALIZATION_CONSTANT.into()];
    for key in cases {
        let mut restored = StripeObject::new().to_serialized_form();
        let err = restored.reattach_api_key(key.clone()).unwrap_err();
        assert!(err.is_invalid_argument(), "{key:?}");
        // The rejected key was not attached.
        assert_eq!(restored.opts().api_key.as_deref(), Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
    }
}

#[tokio::test]
async fn test_reattach_api_key_rejects_normal_objects() {
    let _t = TestHelper::set_up();
    let err = StripeObject::new().reattach_api_key("test_secret").unwrap_err();
    assert!(err.is_invalid_argument());
}

#[tokio::test]
async fn test_reattach_api_key_rejects_repeated_reattachment() {
    let _t = TestHelper::set_up();
    let mut restored = StripeObject::new().to_serialized_form();
    restored.reattach_api_key("test_secret").unwrap();
    let err = restored.reattach_api_key("other_test_secret").unwrap_err();
    assert!(err.is_invalid_argument());
}

#[tokio::test]
async fn test_reattach_api_key_handles_cycles_and_attached_children() {
    let _t = TestHelper::set_up();
    let mut restored = StripeObject::new().to_serialized_form();
    let attached = StripeObject::with_id((), "child_test_secret").unwrap();
    let inner = restored.clone();
    restored.update_attributes(
        array([("self", inner.clone().into()), ("nested", Value::Array(vec![inner.into(), attached.into()]))]),
        restored.opts().clone(),
        false,
        "v1",
    );
    restored.reattach_api_key("test_secret").unwrap();
    assert_eq!(restored.opts().api_key.as_deref(), Some("test_secret"));
    assert_eq!(restored.object("self").unwrap().opts().api_key.as_deref(), Some("test_secret"));
    assert_eq!(restored["nested"][0].as_object().unwrap().opts().api_key.as_deref(), Some("test_secret"));
    assert_eq!(restored["nested"][1].as_object().unwrap().opts().api_key.as_deref(), Some("child_test_secret"));
}

#[tokio::test]
async fn test_array_accessors_semantics() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    s.set("foo", "a").unwrap();
    assert_eq!(s["foo"], "a");
    assert!(s.contains_key("foo"));
    s.unset("foo");
    assert!(!s.contains_key("foo"));
}

#[tokio::test]
async fn test_normal_accessors_semantics() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    s.set("foo", "a").unwrap();
    assert_eq!(*s.prop("foo"), "a");
    assert!(s.isset("foo"));
    s.set("foo", Value::Null).unwrap();
    assert!(!s.isset("foo"));
}

#[tokio::test]
async fn test_array_accessors_match_normal_accessors() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    s.set("foo", "a").unwrap();
    assert_eq!(s["foo"], "a");

    s.set("bar", "b").unwrap();
    assert_eq!(*s.prop("bar"), "b");
}

#[tokio::test]
async fn test_count() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    assert_eq!(s.count(), 0);

    s.set("key1", "value1").unwrap();
    assert_eq!(s.count(), 1);

    s.set("key2", "value2").unwrap();
    assert_eq!(s.count(), 2);

    s.unset("key1");
    assert_eq!(s.count(), 1);
}

#[tokio::test]
async fn test_keys() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    s.set("foo", "bar").unwrap();
    assert_eq!(s.keys(), ["foo"]);
}

#[tokio::test]
async fn test_values() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    s.set("foo", "bar").unwrap();
    assert_eq!(s.values(), [&Value::from("bar")]);
}

#[tokio::test]
async fn test_to_array() {
    let _t = TestHelper::set_up();
    let array = json!({
        "foo": "a",
        "list": [1, 2, 3],
        "null": null,
        "metadata": {
            "key": "value",
            "1": "one",
        },
    });
    let s = StripeObject::construct_from(array.clone(), ());

    let converted = s.to_array();

    assert!(converted.is_array());
    assert_eq!(converted, array);
}

#[tokio::test]
async fn test_to_array_recursive() {
    let _t = TestHelper::set_up();
    // deep nested associative array (when contained in an indexed array)
    // or StripeObject
    let nested_array = json!({"id": 7, "foo": "bar"});
    let nested = StripeObject::construct_from(nested_array.clone(), ());

    let obj = StripeObject::construct_from(
        array([
            ("id", 1.into()),
            // simple associative array that contains a StripeObject to help us
            // test deep recursion
            ("nested", array([("object", "list".into()), ("data", Value::Array(vec![nested.clone().into()]))])),
            ("list", Value::Array(vec![nested.into()])),
        ]),
        (),
    );

    let expected = json!({
        "id": 1,
        "nested": {"object": "list", "data": [nested_array]},
        "list": [nested_array],
    });

    assert_eq!(obj.to_array(), expected);
    // `to_array()` returns plain arrays all the way down.
    assert!(obj.to_array()["nested"]["data"][0].is_array());
    assert!(obj.to_array()["list"][0].is_array());
}

#[tokio::test]
async fn test_nonexistent_property() {
    let _t = TestHelper::set_up();
    let capture = Arc::new(RecordingLogger::default());
    Stripe::set_logger(Some(capture.clone()));

    let s = StripeObject::new();
    assert!(s.prop("nonexistent").is_null());

    let logged = capture.messages().join("\n");
    assert!(regex::Regex::new(r"Stripe Notice: Undefined property of stripe::StripeObject instance: nonexistent").unwrap().is_match(&logged), "{logged}");
}

#[tokio::test]
async fn test_property_does_not_exists() {
    let _t = TestHelper::set_up();
    let s = StripeObject::new();
    assert!(s["nonexistent"].is_null());
    assert!(s.get("nonexistent").is_none());
}

#[tokio::test]
async fn test_json_encode() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    s.set("foo", "a").unwrap();

    assert_eq!("{\"foo\":\"a\"}", php_json::encode(&s.json_serialize()));
}

#[tokio::test]
async fn test_to_string() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    s.set("foo", "a").unwrap();

    let string = s.to_string();
    let expected = "stripe::StripeObject JSON: {\n    \"foo\": \"a\"\n}";
    assert_eq!(expected, string);
}

#[tokio::test]
async fn test_replace_new_nested_updatable() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();

    s.set("metadata", json!(["bar"])).unwrap();
    assert_eq!(*s.prop("metadata"), json!(["bar"]));
    s.set("metadata", json!(["baz", "qux"])).unwrap();
    assert_eq!(*s.prop("metadata"), json!(["baz", "qux"]));
}

#[tokio::test]
async fn test_set_permanent_attribute() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    let err = s.set("id", "abc_123").unwrap_err();
    assert!(err.is_invalid_argument());
}

#[tokio::test]
async fn test_set_empty_string_value() {
    let _t = TestHelper::set_up();
    let mut s = StripeObject::new();
    let err = s.set("foo", "").unwrap_err();
    assert!(err.is_invalid_argument());
}

#[tokio::test]
async fn test_serialize_parameters_on_empty_object() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(json!([]), ());
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!([]));
}

#[tokio::test]
async fn test_serialize_parameters_on_new_object_with_sub_object() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::new();
    obj.set("metadata", json!({"foo": "bar"})).unwrap();
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!({"metadata": {"foo": "bar"}}));
}

#[tokio::test]
async fn test_serialize_parameters_on_basic_object() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(json!({"foo": null}), ());
    obj.update_attributes(json!({"foo": "bar"}), (), true, "v1");
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!({"foo": "bar"}));
}

#[tokio::test]
async fn test_serialize_parameters_on_more_complex_object() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(
        array([(
            "foo",
            StripeObject::construct_from(
                json!({
                    "bar": null,
                    "baz": null,
                }),
                (),
            )
            .into(),
        )]),
        (),
    );
    obj.object_mut("foo").unwrap().set("bar", "newbar").unwrap();
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!({"foo": {"bar": "newbar"}}));
}

#[tokio::test]
async fn test_serialize_parameters_on_array() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(
        json!({
            "foo": null,
        }),
        (),
    );
    obj.set("foo", json!(["new-value"])).unwrap();
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!({"foo": ["new-value"]}));
}

#[tokio::test]
async fn test_serialize_parameters_on_array_that_shortens() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(
        json!({
            "foo": ["0-index", "1-index", "2-index"],
        }),
        (),
    );
    obj.set("foo", json!(["new-value"])).unwrap();
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!({"foo": ["new-value"]}));
}

#[tokio::test]
async fn test_serialize_parameters_on_array_that_lengthens() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(
        json!({
            "foo": ["0-index", "1-index", "2-index"],
        }),
        (),
    );
    obj.set("foo", vec!["new-value"; 4]).unwrap();
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!({"foo": vec!["new-value"; 4]}));
}

#[tokio::test]
async fn test_serialize_parameters_on_array_of_hashes() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(json!({"foo": null}), ());
    obj.set("foo", vec![StripeObject::construct_from(json!({"bar": null}), ())]).unwrap();

    let first = obj.get_mut("foo").unwrap().as_array_mut().unwrap()[0].as_object_mut().unwrap();
    first.set("bar", "baz").unwrap();
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!({"foo": [{"bar": "baz"}]}));
}

#[tokio::test]
async fn test_serialize_parameters_does_not_include_unchanged_values() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(
        json!({
            "foo": null,
        }),
        (),
    );
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!([]));
}

#[tokio::test]
async fn test_serialize_parameters_on_unchanged_array() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(
        json!({
            "foo": ["0-index", "1-index", "2-index"],
        }),
        (),
    );
    obj.set("foo", json!(["0-index", "1-index", "2-index"])).unwrap();
    assert_eq!(obj.serialize_parameters(false).unwrap(), json!([]));
}

#[tokio::test]
async fn test_serialize_parameters_with_stripe_object() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(json!([]), ());
    obj.set("metadata", StripeObject::construct_from(json!({"foo": "bar"}), ())).unwrap();

    let serialized = obj.serialize_parameters(false).unwrap();
    assert_eq!(serialized["metadata"], json!({"foo": "bar"}));
}

#[tokio::test]
async fn test_serialize_parameters_on_replaced_stripe_object() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(array([("source", StripeObject::construct_from(json!({"bar": "foo"}), ()).into())]), ());
    obj.set("source", StripeObject::construct_from(json!({"baz": "foo"}), ())).unwrap();

    let serialized = obj.serialize_parameters(false).unwrap();
    assert_eq!(serialized["source"], json!({"baz": "foo"}));
}

#[tokio::test]
async fn test_serialize_parameters_on_replaced_stripe_object_which_is_metadata() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(array([("metadata", StripeObject::construct_from(json!({"bar": "foo"}), ()).into())]), ());
    obj.set("metadata", StripeObject::construct_from(json!({"baz": "foo"}), ())).unwrap();

    let serialized = obj.serialize_parameters(false).unwrap();
    assert_eq!(serialized["metadata"], json!({"bar": "", "baz": "foo"}));
}

#[tokio::test]
async fn test_serialize_parameters_on_array_of_stripe_objects() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(json!([]), ());
    obj.set("metadata", vec![StripeObject::construct_from(json!({"foo": "bar"}), ())]).unwrap();

    let serialized = obj.serialize_parameters(false).unwrap();
    assert_eq!(serialized["metadata"], json!([{"foo": "bar"}]));
}

#[tokio::test]
async fn test_serialize_parameters_on_set_api_resource() {
    let _t = TestHelper::set_up();
    let customer = Customer::construct_from(json!({"id": "cus_123"}), ());
    let mut obj = StripeObject::construct_from(json!([]), ());

    // the key here is that the property is set explicitly (and therefore
    // marked as unsaved), which is why it gets included below
    obj.set("customer", &customer).unwrap();

    let serialized = obj.serialize_parameters(false).unwrap();
    // assertSame(['customer' => $customer], $serialized)
    let serialized = serialized.as_map().unwrap();
    assert_eq!(serialized.keys().collect::<Vec<_>>(), ["customer"]);
    let serialized_customer = serialized["customer"].as_object().expect("the Customer object itself");
    assert!(serialized_customer.is::<Customer>());
    assert_eq!(serialized_customer, &*customer);
}

#[tokio::test]
async fn test_serialize_parameters_on_not_set_api_resource() {
    let _t = TestHelper::set_up();
    let customer = Customer::construct_from(json!({"id": "cus_123"}), ());
    let obj = StripeObject::construct_from(array([("customer", customer.into())]), ());

    let serialized = obj.serialize_parameters(false).unwrap();
    assert_eq!(serialized, json!([]));
}

#[tokio::test]
async fn test_serialize_parameters_on_api_resource_flagged_with_save_with_parent() {
    let _t = TestHelper::set_up();
    let mut customer = Customer::construct_from(json!({"id": "cus_123"}), ());
    customer.save_with_parent = true;

    let obj = StripeObject::construct_from(array([("customer", customer.into())]), ());

    let serialized = obj.serialize_parameters(false).unwrap();
    assert_eq!(serialized, json!({"customer": []}));
}

#[tokio::test]
async fn test_serialize_parameters_raises_exceotion_on_other_embedded_api_resources() {
    let _t = TestHelper::set_up();
    // This customer doesn't have an ID and therefore the library doesn't know
    // what to do with it and throws an InvalidArgumentException because it's
    // probably not what the user expected to happen.
    let customer = Customer::construct_from(json!([]), ());

    let mut obj = StripeObject::construct_from(json!([]), ());
    obj.set("customer", customer).unwrap();

    match obj.serialize_parameters(false) {
        Ok(_) => panic!("Did not raise error"),
        Err(e) if e.is_invalid_argument() => {
            assert_eq!(
                "Cannot save property `customer` containing an API resource of type stripe::Customer. \
                 It doesn't appear to be persisted and is not marked as `saveWithParent`.",
                e.message()
            );
        }
        Err(e) => panic!("Unexpected exception: {e:?}"),
    }
}

#[tokio::test]
async fn test_serialize_parameters_force() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(
        array([
            ("id", "id".into()),
            (
                "metadata",
                StripeObject::construct_from(
                    json!({
                        "bar": "foo",
                    }),
                    (),
                )
                .into(),
            ),
        ]),
        (),
    );

    let serialized = obj.serialize_parameters(true).unwrap();
    assert_eq!(serialized, json!({"id": "id", "metadata": {"bar": "foo"}}));
}

#[tokio::test]
async fn test_dirty() {
    let _t = TestHelper::set_up();
    let mut obj = StripeObject::construct_from(
        array([
            ("id", "id".into()),
            (
                "metadata",
                StripeObject::construct_from(
                    json!({
                        "bar": "foo",
                    }),
                    (),
                )
                .into(),
            ),
        ]),
        (),
    );

    // note that `$force` and `dirty()` are for different things, but are
    // functionally equivalent
    obj.dirty();

    let serialized = obj.serialize_parameters(false).unwrap();
    assert_eq!(serialized, json!({"id": "id", "metadata": {"bar": "foo"}}));
}

#[tokio::test]
async fn test_deep_copy() {
    let _t = TestHelper::set_up();
    let opts = json!({
        "api_base": Stripe::api_base(),
        "api_key": "apikey",
    });
    let values = array([
        ("id", 1.into()),
        ("name", "Stripe".into()),
        ("arr", Value::Array(vec![StripeObject::construct_from(json!({"id": "index0"}), opts.clone()).into(), "index1".into(), 2.into()])),
        ("map", array([("0", StripeObject::construct_from(json!({"id": "index0"}), opts.clone()).into()), ("1", "index1".into()), ("2", 2.into())])),
    ]);

    let copy_values = StripeObject::deep_copy(&values);

    // we can't compare the hashes directly because they have embedded
    // objects which are different from each other
    assert_eq!(values["id"], copy_values["id"]);
    assert_eq!(values["name"], copy_values["name"]);
    assert_eq!(values["arr"].len(), copy_values["arr"].len());

    // internal values of the copied StripeObject should be the same,
    // but the object itself should be new (hence the assertNotSame)
    let (original, copy) = (values["arr"][0].as_object().unwrap(), copy_values["arr"][0].as_object().unwrap());
    assert_eq!(original["id"], copy["id"]);
    assert!(!std::ptr::eq(original, copy));

    // likewise, the Util\RequestOptions instance in _opts should have
    // copied values but be a new instance
    assert_eq!(original.opts().api_key.as_deref(), Some("apikey"));
    assert_eq!(original.opts().api_key, copy.opts().api_key);
    assert!(!std::ptr::eq(original.opts(), copy.opts()));

    // scalars however, can be compared
    assert_eq!(values["arr"][1], copy_values["arr"][1]);
    assert_eq!(values["arr"][2], copy_values["arr"][2]);

    // and a similar story with the hash
    let (original, copy) = (values["map"]["0"].as_object().unwrap(), copy_values["map"]["0"].as_object().unwrap());
    assert_eq!(original["id"], copy["id"]);
    assert!(!std::ptr::eq(original, copy));
    assert_eq!(original.opts().api_key.as_deref(), Some("apikey"));
    assert_eq!(original.opts().api_key, copy.opts().api_key);
    assert!(!std::ptr::eq(original.opts(), copy.opts()));
    assert_eq!(values["map"]["1"], copy_values["map"]["1"]);
    assert_eq!(values["map"]["2"], copy_values["map"]["2"]);
}

#[tokio::test]
async fn test_deep_copy_maintain_class() {
    let _t = TestHelper::set_up();
    let charge = Charge::construct_from(json!({"id": 1}), ());
    let copy_charge = StripeObject::deep_copy(&Value::from(&charge));
    assert_eq!(charge.class_name(), copy_charge.as_object().unwrap().class_name());
    assert!(copy_charge.as_object().unwrap().is::<Charge>());
}

#[tokio::test]
async fn test_is_deleted() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(json!([]), ());
    assert!(!obj.is_deleted());

    let obj = StripeObject::construct_from(json!({"deleted": false}), ());
    assert!(!obj.is_deleted());

    let obj = StripeObject::construct_from(json!({"deleted": true}), ());
    assert!(obj.is_deleted());
}

#[tokio::test]
async fn test_constructor_id_passing() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::with_id(json!({"id": "id_foo", "other": "bar"}), ()).unwrap();
    assert_eq!(*obj.prop("id"), "id_foo");
    assert_eq!(*obj.retrieve_options(), json!({"other": "bar"}));

    let obj = StripeObject::with_id("id_foo", ()).unwrap();
    assert_eq!(*obj.prop("id"), "id_foo");
    assert_eq!(*obj.retrieve_options(), json!([]));

    let obj = StripeObject::with_id(json!({"id": "id_foo"}), ()).unwrap();
    assert_eq!(*obj.prop("id"), "id_foo");
    assert_eq!(*obj.retrieve_options(), json!([]));

    let obj = StripeObject::with_id(json!({"id": {"foo": "bar"}}), ()).unwrap();
    assert_eq!(*obj.prop("id"), json!({"foo": "bar"}));
    assert_eq!(*obj.retrieve_options(), json!([]));
}

#[tokio::test]
async fn test_construct_from_id_passing() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(json!({"inner": {"id": {"foo": "bar"}}}), ());

    assert_eq!(obj["inner"].as_object().unwrap().prop("id").as_object().unwrap().to_array(), json!({"foo": "bar"}));
    assert_eq!(*obj.retrieve_options(), json!([]));
}

#[tokio::test]
async fn test_deserialize_empty_metadata() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(
        json!({
            "metadata": [],
        }),
        (),
    );

    assert!(obj.prop("metadata").as_object().is_some_and(|m| m.is::<StripeObject>()));
}

#[tokio::test]
async fn test_deserialize_metadata_with_key_named_metadata() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(
        json!({
            "metadata": {"metadata": "value"},
        }),
        (),
    );

    assert!(obj.prop("metadata").as_object().is_some_and(|m| m.is::<StripeObject>()));
    let inner = obj.prop("metadata").as_object().unwrap();
    assert_eq!(*inner.prop("metadata"), "value");
}

#[tokio::test]
async fn test_deserialize_empty_previous_attributes() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(
        json!({
            "data": {
                "previous_attributes": [],
            },
        }),
        (),
    );

    assert!(obj.prop("data").as_object().unwrap().prop("previous_attributes").as_object().is_some_and(|m| m.is::<StripeObject>()));
}

#[tokio::test]
async fn test_refresh_from_coerces_int64_response_values() {
    let _t = TestHelper::set_up();
    let obj = StripeObjectWithInt64Fields::construct_from(
        json!({
            "id": "obj_123",
            "amount": "12345",
            "currency": "usd",
        }),
        (),
    );

    assert_eq!(obj["amount"], 12345);
    assert_eq!(obj["currency"], "usd");
}

#[tokio::test]
async fn test_refresh_from_coerces_nested_int64_response_values() {
    let _t = TestHelper::set_up();
    let obj = StripeObjectWithNestedInt64Fields::construct_from(
        json!({
            "id": "obj_123",
            "details": {"amount": "999", "label": "test"},
        }),
        (),
    );

    assert_eq!(obj["details"]["amount"], 999);
    assert_eq!(obj["details"]["label"], "test");
}

#[tokio::test]
async fn test_refresh_from_skips_coercion_when_no_field_encodings() {
    let _t = TestHelper::set_up();
    let obj = StripeObject::construct_from(
        json!({
            "id": "obj_123",
            "amount": "12345",
        }),
        (),
    );

    // Without fieldEncodings(), string values stay as strings
    assert_eq!(obj["amount"], "12345");
}
