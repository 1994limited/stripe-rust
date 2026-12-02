//! Port of `tests/Stripe/Util/RequestOptionsTest.php`.

mod common;
use common::TestHelper;
use indexmap::IndexMap;
use stripe::{RequestOptions, Value, json};

fn headers(pairs: &[(&str, &str)]) -> IndexMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn test_parse_string() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse("foo", false).unwrap();
    assert_eq!(opts.api_key.as_deref(), Some("foo"));
    assert_eq!(opts.headers, headers(&[]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_string_strict() {
    let _t = TestHelper::set_up();
    let err = RequestOptions::parse("foo", true).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("Do not pass a string for request options."), "{}", err.message());
}

#[test]
fn test_parse_null() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse((), false).unwrap();
    assert!(opts.api_key.is_none());
    assert_eq!(opts.headers, headers(&[]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_array_empty() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse(json!([]), false).unwrap();
    assert!(opts.api_key.is_none());
    assert_eq!(opts.headers, headers(&[]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_array_with_api_key() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse(json!({"api_key": "foo"}), false).unwrap();
    assert_eq!(opts.api_key.as_deref(), Some("foo"));
    assert_eq!(opts.headers, headers(&[]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_array_with_idempotency_key() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse(json!({"idempotency_key": "foo"}), false).unwrap();
    assert!(opts.api_key.is_none());
    assert_eq!(opts.headers, headers(&[("Idempotency-Key", "foo")]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_array_with_api_key_and_idempotency_key() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse(json!({"api_key": "foo", "idempotency_key": "foo"}), false).unwrap();
    assert_eq!(opts.api_key.as_deref(), Some("foo"));
    assert_eq!(opts.headers, headers(&[("Idempotency-Key", "foo")]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_array_with_api_key_and_unexpected_keys() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse(json!({"api_key": "foo", "foo": "bar"}), false).unwrap();
    assert_eq!(opts.api_key.as_deref(), Some("foo"));
    assert_eq!(opts.headers, headers(&[]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_array_with_api_key_and_unexpected_keys_strict() {
    let _t = TestHelper::set_up();
    let err = RequestOptions::parse(json!({"api_key": "foo", "foo": "bar"}), true).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("Got unexpected keys in options array: foo"), "{}", err.message());
}

#[test]
fn test_parse_array_with_api_base() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse(json!({"api_base": "https://example.com"}), false).unwrap();
    assert!(opts.api_key.is_none());
    assert_eq!(opts.headers, headers(&[]));
    assert_eq!(opts.api_base.as_deref(), Some("https://example.com"));
}

#[test]
fn test_parse_wrong_type() {
    let _t = TestHelper::set_up();
    let err = RequestOptions::parse(Value::from(5), false).unwrap_err();
    assert!(err.is_invalid_argument());
}

#[test]
fn test_merge() {
    let _t = TestHelper::set_up();
    let base_opts = RequestOptions::parse(json!({"api_key": "foo", "idempotency_key": "foo"}), false).unwrap();
    let opts = base_opts.merge(json!({"idempotency_key": "bar"}), false).unwrap();
    assert_eq!(opts.api_key.as_deref(), Some("foo"));
    assert_eq!(opts.headers, headers(&[("Idempotency-Key", "bar")]));
    assert!(opts.api_base.is_none());
}

#[test]
fn test_parse_array_with_null_stripe_account_preserves_explicit_override() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::parse(json!({"stripe_account": null}), false).unwrap();
    assert_eq!(opts.headers, headers(&[("Stripe-Account", RequestOptions::STRIPE_ACCOUNT_UNSET)]));
}

#[test]
fn test_merge_null_stripe_account_overrides_previous_account() {
    let _t = TestHelper::set_up();
    let base_opts = RequestOptions::parse(json!({"stripe_account": "acct_A"}), false).unwrap();
    let opts = base_opts.merge(json!({"stripe_account": null}), false).unwrap();
    assert_eq!(opts.headers, headers(&[("Stripe-Account", RequestOptions::STRIPE_ACCOUNT_UNSET)]));
}

#[test]
fn test_discard_non_persistent_headers() {
    let _t = TestHelper::set_up();
    let mut opts = RequestOptions::parse(json!({"stripe_account": "foo", "stripe_context": "foo", "idempotency_key": "foo"}), false).unwrap();
    opts.discard_non_persistent_headers();
    assert_eq!(opts.headers, headers(&[("Stripe-Account", "foo"), ("Stripe-Context", "foo")]));
    // assertSame on a PHP array also compares key order.
    assert_eq!(opts.headers.keys().collect::<Vec<_>>(), ["Stripe-Account", "Stripe-Context"]);
}

#[test]
fn test_serialization_omits_api_key_without_changing_live_options() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::new(
        Some("serialization_test_secret".to_string()),
        headers(&[("Stripe-Account", "test_account"), ("Stripe-Version", "2020-08-27")]),
        Some("https://example.com".to_string()),
        Some(2),
    );

    // See porting notes: `serialize()`/`unserialize()` are the
    // `__serialize`/`__unserialize` hooks; JSON stands in for PHP's format.
    let data = opts.serialize();
    let serialized = stripe::util::php_json::encode(&data);
    assert!(!serialized.contains("serialization_test_secret"));
    assert!(serialized.contains(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
    let restored = RequestOptions::unserialize(&Value::from(serde_json::from_str::<serde_json::Value>(&serialized).unwrap()));

    assert_eq!(restored.api_key.as_deref(), Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
    assert_eq!(opts.headers, restored.headers);
    assert_eq!(opts.api_base, restored.api_base);
    assert_eq!(opts.max_network_retries, restored.max_network_retries);
    assert_eq!(restored, opts.to_serialized_form());
    assert_eq!(opts.api_key.as_deref(), Some("serialization_test_secret"));
    assert_eq!(opts.clone().api_key.as_deref(), Some("serialization_test_secret"));
    assert_eq!(RequestOptions::parse(&opts, false).unwrap().api_key.as_deref(), Some("serialization_test_secret"));
    assert_eq!(opts.merge(json!([]), false).unwrap().api_key.as_deref(), Some("serialization_test_secret"));
}

#[test]
fn test_unserialize_legacy_options_discards_api_key() {
    let _t = TestHelper::set_up();
    let legacy = Value::from(json!({
        "apiKey": "legacy_test_secret",
        "headers": {"Stripe-Account": "test_account"},
        "apiBase": "https://example.com",
        "maxNetworkRetries": 0,
    }));
    let restored = RequestOptions::unserialize(&legacy);

    assert_eq!(restored.api_key.as_deref(), Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
    assert_eq!(restored.headers, headers(&[("Stripe-Account", "test_account")]));
    assert_eq!(restored.api_base.as_deref(), Some("https://example.com"));
    assert_eq!(restored.max_network_retries, Some(0));
}

#[test]
fn test_unserialize_missing_options_uses_defaults() {
    let _t = TestHelper::set_up();
    let opts = RequestOptions::unserialize(&Value::from(json!([])));

    assert_eq!(opts.api_key.as_deref(), Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT));
    assert_eq!(opts.headers, headers(&[]));
    assert!(opts.api_base.is_none());
    assert!(opts.max_network_retries.is_none());
}

#[test]
fn test_debug_info() {
    let _t = TestHelper::set_up();
    // See porting notes: `print_r` output becomes `debug_info()` / `Debug`.
    let check = |api_key: &str, redacted: &str| {
        let opts = RequestOptions::parse(json!({"api_key": api_key}), false).unwrap();
        assert_eq!(opts.debug_info()["apiKey"], redacted);
        let debug = format!("{opts:?}");
        assert!(debug.contains(&format!("apiKey: \"{redacted}\"")), "{debug}");
        assert!(!debug.contains(api_key), "{debug}");
    };
    check("sk_test_1234567890abcdefghijklmn", "sk_test_********************klmn");
    check("sk_1234567890abcdefghijklmn", "sk_********************klmn");
    check("1234567890abcdefghijklmn", "********************klmn");

    let opts = RequestOptions::parse(json!([]), false).unwrap();
    assert_eq!(opts.debug_info()["apiKey"], "");
    assert!(format!("{opts:?}").contains("apiKey: \"\","));
}
