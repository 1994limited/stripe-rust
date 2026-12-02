//! Port of `tests/Stripe/DiscriminatedUnionTest.php`.
//!
//! Tests for discriminated union serialization.
//!
//! Stripe APIs use discriminated unions where a literal discriminator field
//! (e.g. `model`) selects which variant of a union type is being used.
//!
//! Request-side: users pass plain arrays; the discriminator is just a regular
//! key in the nested array.
//!
//! Response-side: the API returns an object whose fields include the
//! discriminator; it is deserialized into a `StripeObject`.

use stripe::util::util;
use stripe::{RequestOptions, StripeObject, Value, json};

/// `Util::convertToStripeObject($resp, null)`.
fn convert(resp: serde_json::Value) -> Value {
    util::convert_to_stripe_object(resp.into(), &RequestOptions::default(), "v1", false)
}

// ---------------------------------------------------------------------------
// Request-side: array params structure
// ---------------------------------------------------------------------------

/// Standalone union: the discriminated union value is a nested associative
/// array where one of the keys is the discriminator literal.
///
/// Example: setting a color with model = 'rgb' and component values.
#[test]
fn test_standalone_union_params_structure() {
    let params: Value = json!({
        "color": {
            "model": "rgb",
            "r": 255,
            "g": 128,
            "b": 0,
        },
        "name": "sunset",
    })
    .into();

    // The discriminator 'model' must be present in the nested array.
    assert!(params["color"].get("model").is_some());
    assert_eq!(params["color"]["model"], "rgb");

    // Variant-specific fields are siblings of the discriminator.
    assert_eq!(params["color"]["r"], 255);
    assert_eq!(params["color"]["g"], 128);
    assert_eq!(params["color"]["b"], 0);

    // The parent level has the wrapper key and other sibling fields.
    assert!(params.get("color").is_some());
    assert!(params.get("name").is_some());
    assert_eq!(params["name"], "sunset");
}

/// Inline union: the discriminator lives at the parent level and the
/// variant-specific fields are in a nested object keyed by the variant name.
///
/// Example: payment method type = 'card' with card-specific details.
#[test]
fn test_inline_union_params_structure() {
    let params: Value = json!({
        "type": "card",
        "card": {
            "number": "4242424242424242",
            "exp_month": 12,
            "exp_year": 2026,
            "cvc": "123",
        },
    })
    .into();

    // The discriminator is a sibling of the variant data.
    assert_eq!(params["type"], "card");

    // Variant fields are nested under their own key.
    assert!(params.get("card").is_some());
    assert_eq!(params["card"]["number"], "4242424242424242");
    assert_eq!(params["card"]["exp_month"], 12);
    assert_eq!(params["card"]["exp_year"], 2026);
    assert_eq!(params["card"]["cvc"], "123");
}

// ---------------------------------------------------------------------------
// Request encoding: discriminator survives form-encoding
// ---------------------------------------------------------------------------

/// Verifies that a discriminated union array encodes correctly to form
/// params. The discriminator and all variant fields must appear as nested
/// bracket-notation keys (e.g. color[model]=rgb&color[r]=255).
#[test]
fn test_standalone_union_encodes_to_form_params() {
    let params: Value = json!({
        "color": {
            "model": "rgb",
            "r": 255,
            "g": 128,
            "b": 0,
        },
    })
    .into();

    let encoded = util::encode_parameters(&params, "v1");

    // The discriminator must be present in the encoded output.
    assert!(encoded.contains("color[model]=rgb"), "{encoded}");

    // Variant fields must also be encoded with the same prefix.
    assert!(encoded.contains("color[r]=255"), "{encoded}");
    assert!(encoded.contains("color[g]=128"), "{encoded}");
    assert!(encoded.contains("color[b]=0"), "{encoded}");
}

/// Verifies that an inline-discriminated union encodes correctly.
/// The discriminator at the top level encodes as a plain key, while the
/// variant-specific nested object encodes with bracket notation.
#[test]
fn test_inline_union_encodes_to_form_params() {
    let params: Value = json!({
        "type": "card",
        "card": {
            "number": "4242424242424242",
            "exp_month": 12,
        },
    })
    .into();

    let encoded = util::encode_parameters(&params, "v1");

    // Top-level discriminator encodes as a plain key.
    assert!(encoded.contains("type=card"), "{encoded}");

    // Variant fields encode with bracket notation.
    assert!(encoded.contains("card[number]=4242424242424242"), "{encoded}");
    assert!(encoded.contains("card[exp_month]=12"), "{encoded}");
}

/// Verifies that flattenParams produces the correct key-value pairs for a
/// discriminated union, preserving both discriminator and variant fields.
#[test]
fn test_flatten_params_preserves_discriminator() {
    let params: Value = json!({
        "color": {
            "model": "rgb",
            "r": 255,
            "g": 0,
            "b": 0,
        },
    })
    .into();

    let flat = util::flatten_params(&params, None, "v1");

    // Build a map of key => value from the flattened list for easy lookup.
    let mut flat_map = stripe::Map::new();
    for (key, value) in flat {
        flat_map.insert(key, value);
    }

    assert!(flat_map.contains_key("color[model]"));
    assert_eq!(flat_map["color[model]"], "rgb");
    assert_eq!(flat_map["color[r]"], 255);
    assert_eq!(flat_map["color[g]"], 0);
    assert_eq!(flat_map["color[b]"], 0);
}

// ---------------------------------------------------------------------------
// Response-side: StripeObject deserialization
// ---------------------------------------------------------------------------

/// Verifies that a discriminated union value returned by the API is
/// correctly deserialized into a StripeObject whose fields — including the
/// discriminator — are accessible.
#[test]
fn test_response_deserialization_standalone_union() {
    let obj = convert(json!({"model": "rgb", "r": 255, "g": 128, "b": 0}));

    let obj = obj.as_object().expect("a StripeObject");
    assert!(obj.is::<StripeObject>());
    assert_eq!(*obj.prop("model"), "rgb");
    assert_eq!(*obj.prop("r"), 255);
    assert_eq!(*obj.prop("g"), 128);
    assert_eq!(*obj.prop("b"), 0);
}

/// Verifies array-syntax access works the same as property access for
/// discriminated union response objects.
#[test]
fn test_response_deserialization_array_access() {
    let obj = convert(json!({"model": "rgb", "r": 255, "g": 128, "b": 0}));

    let obj = obj.as_object().expect("a StripeObject");
    assert!(obj.is::<StripeObject>());
    assert_eq!(obj["model"], "rgb");
    assert_eq!(obj["r"], 255);
}

/// Verifies that an inline-discriminated union response is deserialized
/// correctly: the discriminator and all variant-specific fields are
/// accessible on the parent object.
#[test]
fn test_response_deserialization_inline_union() {
    let obj = convert(json!({
        "id": "pm_123",
        "object": "payment_method",
        "type": "card",
        "card": {
            "brand": "visa",
            "last4": "4242",
            "exp_month": 12,
            "exp_year": 2026,
        },
    }));

    let obj = obj.as_object().expect("a StripeObject");
    assert!(obj.is::<StripeObject>());
    // Discriminator is directly accessible.
    assert_eq!(*obj.prop("type"), "card");

    // Nested variant data is deserialized into a StripeObject.
    let card = obj.prop("card").as_object().expect("a StripeObject");
    assert!(card.is::<StripeObject>());
    assert_eq!(*card.prop("brand"), "visa");
    assert_eq!(*card.prop("last4"), "4242");
    assert_eq!(*card.prop("exp_month"), 12);
    assert_eq!(*card.prop("exp_year"), 2026);
}

/// Verifies that a response with multiple discriminated union variants
/// at different levels is fully deserialized.
#[test]
fn test_response_deserialization_nested_union() {
    let obj = convert(json!({
        "name": "sunset",
        "color": {
            "model": "rgb",
            "r": 255,
            "g": 128,
            "b": 0,
        },
    }));

    let obj = obj.as_object().expect("a StripeObject");
    assert!(obj.is::<StripeObject>());
    assert_eq!(*obj.prop("name"), "sunset");

    // Nested discriminated union is also a StripeObject.
    let color = obj.prop("color").as_object().expect("a StripeObject");
    assert!(color.is::<StripeObject>());
    assert_eq!(*color.prop("model"), "rgb");
    assert_eq!(*color.prop("r"), 255);
    assert_eq!(*color.prop("g"), 128);
    assert_eq!(*color.prop("b"), 0);
}

// ---------------------------------------------------------------------------
// Round-trip: serialized request includes discriminator
// ---------------------------------------------------------------------------

/// Verifies that when params containing a discriminated union are passed
/// through objectsToIds (the pre-encoding step), the discriminator and
/// variant fields are preserved intact.
#[test]
fn test_objects_to_ids_preserves_discriminator_fields() {
    let params: Value = json!({
        "color": {
            "model": "rgb",
            "r": 255,
            "g": 128,
            "b": 0,
        },
        "name": "sunset",
    })
    .into();

    let result = util::objects_to_ids(&params, false);

    assert!(result.get("color").is_some());
    assert!(result["color"].get("model").is_some());
    assert_eq!(result["color"]["model"], "rgb");
    assert_eq!(result["color"]["r"], 255);
    assert_eq!(result["name"], "sunset");
}
