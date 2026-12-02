//! Port of `tests/Stripe/Util/UtilTest.php`.

mod common;
use common::TestHelper;
use stripe::util::{self, php_json};
use stripe::{Map, RequestOptions, Value, json};

fn v(j: serde_json::Value) -> Value {
    Value::from(j)
}

/// `Util::convertToStripeObject(['id' => 'cus_123', 'object' => 'customer'], null)`.
fn customer() -> Value {
    util::convert_to_stripe_object(v(json!({"id": "cus_123", "object": "customer"})), &RequestOptions::default(), "v1", false)
}

fn keys(value: &Value) -> Vec<&str> {
    value.as_map().expect("expected an associative array").keys().map(String::as_str).collect()
}

#[test]
fn test_is_list() {
    let _t = TestHelper::set_up();
    let list = v(json!([5, "nstaoush", []]));
    assert!(util::is_list(&list));

    // PHP: [5, 'nstaoush', [], 'bar' => 'baz']
    let notlist = v(json!({"0": 5, "1": "nstaoush", "2": [], "bar": "baz"}));
    assert!(!util::is_list(&notlist));
}

#[test]
fn test_that_php_has_value_semantics_for_arrays() {
    let _t = TestHelper::set_up();
    let original = v(json!({"php-arrays": "value-semantics"}));
    let mut derived = original.clone();
    derived.as_map_mut().unwrap().insert("php-arrays".into(), Value::from("reference-semantics"));

    assert_eq!(original["php-arrays"], "value-semantics");
}

#[test]
fn test_convert_stripe_object_to_array_includes_id() {
    let _t = TestHelper::set_up();
    let customer = customer();
    let customer = customer.as_object().unwrap();
    assert!(customer.is::<stripe::Customer>());
    assert!(customer.to_array().as_map().unwrap().contains_key("id"));
}

#[test]
fn test_utf8() {
    let _t = TestHelper::set_up();
    // UTF-8 string
    let x = "\u{e9}";
    assert_eq!(x.as_bytes(), b"\xc3\xa9");
    assert_eq!(util::utf8(x), x);
    assert_eq!(util::utf8_bytes(x.as_bytes()), x);

    // Latin-1 string
    let x = b"\xe9";
    assert_eq!(util::utf8_bytes(x).as_bytes(), b"\xc3\xa9");

    // "Not a string" has no counterpart: see the porting notes.
}

#[test]
fn test_objects_to_ids() {
    let _t = TestHelper::set_up();
    let mut params = Map::new();
    params.insert("foo".into(), Value::from("bar"));
    params.insert("customer".into(), customer());
    params.insert("null_value".into(), Value::Null);

    let result = util::objects_to_ids(&Value::Map(params), false);
    assert_eq!(result, v(json!({"foo": "bar", "customer": "cus_123"})));
    assert_eq!(keys(&result), ["foo", "customer"]);
    assert!(result["customer"].is_string());
}

#[test]
fn test_objects_to_ids_serialize_null_preserves_nulls() {
    let _t = TestHelper::set_up();
    let params = v(json!({"foo": "bar", "null_value": null}));

    let result = util::objects_to_ids(&params, true);
    assert!(result.as_map().unwrap().contains_key("null_value"));
    assert!(result["null_value"].is_null());
    assert_eq!(result["foo"], "bar");
}

#[test]
fn test_objects_to_ids_serialize_null_preserves_nested_nulls() {
    let _t = TestHelper::set_up();
    let params = v(json!({
        "metadata": {"key": "value", "to_delete": null},
        "name": "test",
    }));

    let result = util::objects_to_ids(&params, true);
    assert_eq!(result["name"], "test");
    assert_eq!(result["metadata"]["key"], "value");
    assert!(result["metadata"].as_map().unwrap().contains_key("to_delete"));
    assert!(result["metadata"]["to_delete"].is_null());
}

#[test]
fn test_objects_to_ids_default_strips_nulls() {
    let _t = TestHelper::set_up();
    // serializeEmpty=false: null values are stripped
    let params = v(json!({"foo": "bar", "null_value": null}));

    let result = util::objects_to_ids(&params, false);
    assert!(!result.as_map().unwrap().contains_key("null_value"));
    assert_eq!(result["foo"], "bar");
}

#[test]
fn test_objects_to_ids_serialize_null_with_api_resource() {
    let _t = TestHelper::set_up();
    // ApiResource replacement should still work with serializeEmpty
    let mut params = Map::new();
    params.insert("customer".into(), customer());
    params.insert("description".into(), Value::Null);

    let result = util::objects_to_ids(&Value::Map(params), true);
    assert_eq!(result["customer"], "cus_123");
    assert!(result.as_map().unwrap().contains_key("description"));
    assert!(result["description"].is_null());
}

#[test]
fn test_objects_to_ids_empty_assoc_array_becomes_object() {
    let _t = TestHelper::set_up();
    // When all values are stripped from an associative array,
    // the result should be an object (for correct JSON encoding
    // as {} instead of [])
    let params = v(json!({"metadata": {"only_null": null}}));

    let result = util::objects_to_ids(&params, false);
    // metadata's only value was null and got stripped; the result
    // for metadata should be an object (stdClass) not an empty array
    let metadata = result.get("metadata").unwrap();
    assert_eq!(metadata.as_object().expect("expected an object").class_name(), "stdClass");
    assert_eq!(php_json::encode(metadata), "{}");
    assert_eq!(php_json::encode(&result), r#"{"metadata":{}}"#);
}

#[test]
fn test_objects_to_ids_serialize_null_in_list() {
    let _t = TestHelper::set_up();
    // Lists should pass through serializeEmpty to nested elements
    let params = v(json!([{"key": null, "name": "test"}]));

    let result = util::objects_to_ids(&params, true);
    assert!(result[0].as_map().unwrap().contains_key("key"));
    assert!(result[0]["key"].is_null());
    assert_eq!(result[0]["name"], "test");
}

fn encode_parameters_fixture() -> Value {
    v(json!({
        "a": 3,
        "b": "+foo?",
        "c": "bar&baz",
        "d": {"a": "a", "b": "b"},
        "e": [0, 1],
        "f": "",

        // note the empty hash won't even show up in the request
        "g": [],
    }))
}

#[test]
fn test_encode_parameters() {
    let _t = TestHelper::set_up();
    assert_eq!(util::encode_parameters(&encode_parameters_fixture(), "v1"), "a=3&b=%2Bfoo%3F&c=bar%26baz&d[a]=a&d[b]=b&e[0]=0&e[1]=1&f=");
}

#[test]
fn test_encode_parameters_for_v2_api() {
    let _t = TestHelper::set_up();
    assert_eq!(util::encode_parameters(&encode_parameters_fixture(), "v2"), "a=3&b=%2Bfoo%3F&c=bar%26baz&d[a]=a&d[b]=b&e[0]=0&e[1]=1&f=");
}

#[test]
fn test_url_encode() {
    let _t = TestHelper::set_up();
    assert_eq!(util::url_encode("foo"), "foo");
    assert_eq!(util::url_encode("foo+"), "foo%2B");
    assert_eq!(util::url_encode("foo&"), "foo%26");
    assert_eq!(util::url_encode("foo[bar]"), "foo[bar]");
}

fn pairs(expected: serde_json::Value) -> Vec<(String, Value)> {
    expected.as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), Value::from(p[1].clone()))).collect()
}

#[test]
fn test_flatten_params() {
    let _t = TestHelper::set_up();
    let params = v(json!({
        "a": 3,
        "b": "+foo?",
        "c": "bar&baz",
        "d": {"a": "a", "b": "b"},
        "e": [0, 1],
        "f": [
            {"foo": "1", "ghi": "2"},
            {"foo": "3", "bar": "4"},
        ],
    }));

    assert_eq!(
        util::flatten_params(&params, None, "v1"),
        pairs(json!([
            ["a", 3],
            ["b", "+foo?"],
            ["c", "bar&baz"],
            ["d[a]", "a"],
            ["d[b]", "b"],
            ["e[0]", 0],
            ["e[1]", 1],
            ["f[0][foo]", "1"],
            ["f[0][ghi]", "2"],
            ["f[1][foo]", "3"],
            ["f[1][bar]", "4"],
        ]))
    );
}

#[test]
fn test_flatten_params_nested_arrays() {
    let _t = TestHelper::set_up();
    let params = v(json!({"a": [[1, 2], [3, 4]]}));

    assert_eq!(
        util::flatten_params(&params, None, "v1"),
        pairs(json!([
            ["a[0][0]", 1],
            ["a[0][1]", 2],
            ["a[1][0]", 3],
            ["a[1][1]", 4],
        ]))
    );
}
