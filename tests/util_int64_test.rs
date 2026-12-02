//! Port of `tests/Stripe/Util/Int64Test.php`.

use stripe::util::Int64;
use stripe::{Value, json};

fn v(j: serde_json::Value) -> Value {
    Value::from(j)
}

fn int64_object_schema() -> Value {
    v(json!({"kind": "object", "fields": {"amount": {"kind": "int64_string"}}}))
}

fn request(params: impl Into<Value>, schema: impl Into<Value>) -> Value {
    Int64::coerce_request_params(params, &schema.into()).unwrap()
}

fn response(values: impl Into<Value>, encodings: impl Into<Value>) -> Value {
    Int64::coerce_response_values(values, &encodings.into())
}

// ——— coerceRequestParams ———

#[test]
fn test_coerce_request_params_returns_null_for_null_params() {
    assert!(request(Value::Null, int64_object_schema()).is_null());
}

#[test]
fn test_coerce_request_params_returns_params_when_schema_has_no_kind() {
    let params = v(json!({"amount": 42}));
    assert_eq!(request(params.clone(), json!([])), params);
    assert!(request(params, json!([]))["amount"].is_int());
}

#[test]
fn test_coerce_request_params_converts_int_to_string_for_int64_field() {
    assert_eq!(request(42, json!({"kind": "int64_string"})), "42");
}

#[test]
fn test_coerce_request_params_passes_through_string_for_int64_field() {
    assert_eq!(request("42", json!({"kind": "int64_string"})), "42");
}

#[test]
fn test_coerce_request_params_converts_object_fields_selectively() {
    let result = request(json!({"amount": 100, "currency": "usd"}), int64_object_schema());

    assert_eq!(result["amount"], "100");
    assert_eq!(result["currency"], "usd");
}

#[test]
fn test_coerce_request_params_leaves_unmatched_fields_alone() {
    let result = request(json!({"description": "test"}), int64_object_schema());

    assert_eq!(result["description"], "test");
}

#[test]
fn test_coerce_request_params_handles_array_of_int64() {
    let schema = json!({"kind": "array", "element": {"kind": "int64_string"}});
    let result = request(json!([1, 2, 3]), schema);

    assert_eq!(result, v(json!(["1", "2", "3"])));
}

#[test]
fn test_coerce_request_params_handles_array_of_objects() {
    let schema = json!({"kind": "array", "element": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}}});
    let params = json!([
        {"amount": 100, "currency": "usd"},
        {"amount": 200, "currency": "eur"},
    ]);
    let result = request(params, schema);

    assert_eq!(result[0]["amount"], "100");
    assert_eq!(result[0]["currency"], "usd");
    assert_eq!(result[1]["amount"], "200");
    assert_eq!(result[1]["currency"], "eur");
}

#[test]
fn test_coerce_request_params_handles_nested_objects() {
    let schema = json!({
        "kind": "object",
        "fields": {
            "outer": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}},
        },
    });
    let result = request(json!({"outer": {"amount": 500, "label": "test"}}), schema);

    assert_eq!(result["outer"]["amount"], "500");
    assert_eq!(result["outer"]["label"], "test");
}

#[test]
fn test_coerce_request_params_passes_through_non_array_for_object_schema() {
    assert_eq!(request("not-an-array", int64_object_schema()), "not-an-array");
}

#[test]
fn test_coerce_request_params_passes_through_non_array_for_array_schema() {
    let schema = json!({"kind": "array", "element": {"kind": "int64_string"}});
    assert_eq!(request("not-an-array", schema), "not-an-array");
}

#[test]
fn test_coerce_request_params_passes_through_for_unknown_kind() {
    let params = v(json!({"foo": "bar"}));
    assert_eq!(request(params.clone(), json!({"kind": "unknown_type"})), params);
}

// ——— coerceResponseValues ———

fn amount_encodings() -> Value {
    v(json!({"amount": {"kind": "int64_string"}}))
}

#[test]
fn test_coerce_response_values_returns_non_array_as_is() {
    assert_eq!(response("not-an-array", amount_encodings()), "not-an-array");
}

#[test]
fn test_coerce_response_values_converts_numeric_string_to_int() {
    let result = response(json!({"amount": "12345"}), amount_encodings());

    assert_eq!(result["amount"], 12345);
}

#[test]
fn test_coerce_response_values_leaves_non_numeric_string_alone() {
    let result = response(json!({"amount": "not-a-number"}), amount_encodings());

    assert_eq!(result["amount"], "not-a-number");
}

#[test]
fn test_coerce_response_values_leaves_non_int_fields_alone() {
    let result = response(json!({"amount": "100", "currency": "usd"}), amount_encodings());

    assert_eq!(result["amount"], 100);
    assert_eq!(result["currency"], "usd");
}

#[test]
fn test_coerce_response_values_skips_missing_fields() {
    let result = response(json!({"currency": "usd"}), amount_encodings());

    assert_eq!(result, v(json!({"currency": "usd"})));
}

#[test]
fn test_coerce_response_values_skips_encodings_with_no_kind() {
    let result = response(json!({"amount": "100"}), json!({"amount": []}));

    assert_eq!(result["amount"], "100");
}

#[test]
fn test_coerce_response_values_handles_array_of_int64() {
    let encodings = json!({"amounts": {"kind": "array", "element": {"kind": "int64_string"}}});
    let result = response(json!({"amounts": ["100", "200", "300"]}), encodings);

    assert_eq!(result["amounts"], v(json!([100, 200, 300])));
}

#[test]
fn test_coerce_response_values_handles_array_of_objects() {
    let encodings = json!({
        "line_items": {
            "kind": "array",
            "element": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}},
        },
    });
    let values = json!({
        "line_items": [
            {"amount": "100", "description": "Widget"},
            {"amount": "200", "description": "Gadget"},
        ],
    });
    let result = response(values, encodings);

    assert_eq!(result["line_items"][0]["amount"], 100);
    assert_eq!(result["line_items"][0]["description"], "Widget");
    assert_eq!(result["line_items"][1]["amount"], 200);
    assert_eq!(result["line_items"][1]["description"], "Gadget");
}

fn details_encodings() -> Value {
    v(json!({"details": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}}}))
}

#[test]
fn test_coerce_response_values_handles_nested_object() {
    let result = response(json!({"details": {"amount": "999", "label": "test"}}), details_encodings());

    assert_eq!(result["details"]["amount"], 999);
    assert_eq!(result["details"]["label"], "test");
}

#[test]
fn test_coerce_response_values_handles_non_array_value_for_array_encoding() {
    let encodings = json!({"amounts": {"kind": "array", "element": {"kind": "int64_string"}}});
    let result = response(json!({"amounts": "not-an-array"}), encodings);

    assert_eq!(result["amounts"], "not-an-array");
}

#[test]
fn test_coerce_response_values_handles_non_array_value_for_object_encoding() {
    let result = response(json!({"details": "not-an-array"}), details_encodings());

    assert_eq!(result["details"], "not-an-array");
}

#[test]
fn test_coerce_response_values_handles_negative_numbers() {
    let result = response(json!({"amount": "-500"}), amount_encodings());

    assert_eq!(result["amount"], -500);
}

#[test]
fn test_coerce_response_values_handles_zero() {
    let result = response(json!({"amount": "0"}), amount_encodings());

    assert_eq!(result["amount"], 0);
}

#[test]
fn test_coerce_request_params_handles_zero() {
    assert_eq!(request(0, json!({"kind": "int64_string"})), "0");
}

#[test]
fn test_coerce_request_params_handles_negative_int() {
    assert_eq!(request(-500, json!({"kind": "int64_string"})), "-500");
}

fn decimal(value: f64) -> Value {
    request(value, json!({"kind": "decimal_string"}))
}

#[test]
fn test_coerce_request_params_converts_float_to_string_for_decimal_field() {
    assert_eq!(decimal(3.14), "3.14");
}

#[test]
fn test_coerce_request_params_converts_int_to_string_for_decimal_field() {
    assert_eq!(request(42, json!({"kind": "decimal_string"})), "42");
}

#[test]
fn test_coerce_request_params_passes_through_string_for_decimal_field() {
    assert_eq!(request("3.14", json!({"kind": "decimal_string"})), "3.14");
}

#[test]
fn test_coerce_request_params_formats_small_float_without_exponent_for_decimal_field() {
    assert_eq!(decimal(0.00001), "0.00001");
    assert_eq!(decimal(1.5e-5), "0.000015");
    assert_eq!(decimal(-2.5e-7), "-0.00000025");
}

#[test]
fn test_coerce_request_params_formats_large_float_without_exponent_for_decimal_field() {
    assert_eq!(decimal(1e14), "100000000000000");
    assert_eq!(decimal(1e15), "1000000000000000");
    assert_eq!(decimal(1.5e19), "15000000000000000000");
}

#[test]
fn test_coerce_request_params_keeps_all_digits_of_large_float_for_decimal_field() {
    // PHP's string cast rounds these to 1.2345678901234E+14 and 1.2345678901235E+20.
    assert_eq!(decimal(123456789012345.0), "123456789012345");
    assert_eq!(decimal(1.2345678901234567e20), "123456789012345670000");
}

#[test]
fn test_coerce_request_params_leaves_fixed_point_float_unchanged_for_decimal_field() {
    assert_eq!(decimal(0.1), "0.1");
    assert_eq!(decimal(99999999999999.0), "99999999999999");
    assert_eq!(decimal(3.0), "3");
}

#[test]
fn test_coerce_request_params_leaves_non_finite_float_unchanged_for_decimal_field() {
    assert_eq!(decimal(f64::NAN), "NAN");
    assert_eq!(decimal(f64::INFINITY), "INF");
    assert_eq!(decimal(f64::NEG_INFINITY), "-INF");
}

#[test]
fn test_coerce_request_params_formats_array_of_floats_without_exponent_for_decimal_field() {
    let schema = json!({"kind": "array", "element": {"kind": "decimal_string"}});
    assert_eq!(request(Value::Array(vec![Value::from(0.00001), Value::from(1e15)]), schema), v(json!(["0.00001", "1000000000000000"])));
}

#[test]
fn test_coerce_request_params_nullable_returns_null_for_null_value() {
    let schema = json!({"kind": "nullable", "inner": {"kind": "int64_string"}});
    assert!(request(Value::Null, schema).is_null());
}

#[test]
fn test_coerce_request_params_nullable_recurses_into_inner_schema() {
    let schema = json!({"kind": "nullable", "inner": {"kind": "int64_string"}});
    assert_eq!(request(100, schema), "100");
}

#[test]
fn test_coerce_request_params_nullable_with_object_inner() {
    let schema = json!({
        "kind": "nullable",
        "inner": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}},
    });
    let result = request(json!({"amount": 500, "currency": "usd"}), schema);

    assert_eq!(result["amount"], "500");
    assert_eq!(result["currency"], "usd");
}

fn transfer_fee_union() -> serde_json::Value {
    json!({
        "kind": "discriminatedUnion",
        "discriminator": "type",
        "variants": {
            "transfer": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}},
            "fee": {"kind": "object", "fields": {"fee_amount": {"kind": "int64_string"}}},
        },
    })
}

#[test]
fn test_coerce_request_params_discriminated_union_selects_matching_variant() {
    let result = request(json!({"type": "transfer", "amount": 200, "currency": "usd"}), transfer_fee_union());

    assert_eq!(result["amount"], "200");
    assert_eq!(result["currency"], "usd");
    assert_eq!(result["type"], "transfer");
}

#[test]
fn test_coerce_request_params_discriminated_union_uses_correct_variant() {
    let result = request(json!({"type": "fee", "fee_amount": 50, "currency": "usd"}), transfer_fee_union());

    assert_eq!(result["fee_amount"], "50");
    assert_eq!(result["currency"], "usd");
}

#[test]
fn test_coerce_request_params_discriminated_union_passes_through_for_unknown_variant() {
    let result = request(json!({"type": "unknown", "amount": 100}), discriminated_union_schema());

    assert_eq!(result["amount"], 100);
}

#[test]
fn test_coerce_request_params_discriminated_union_throws_for_missing_discriminator() {
    // Skipping coercion here would send `amount` as a raw JSON number
    // rather than the int64_string the wire format expects.
    let err = Int64::coerce_request_params(json!({"amount": 100}), &discriminated_union_schema()).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("discriminator `type`"), "{}", err.message());
}

#[test]
fn test_coerce_request_params_discriminated_union_lists_variants_when_it_throws() {
    let err = Int64::coerce_request_params(json!({"amount": 100}), &discriminated_union_schema()).unwrap_err();
    assert!(err.message().contains("one of: transfer."), "{}", err.message());
}

/// The PHP list `[123, true, 1.5, [], null]`.
fn non_string_discriminators() -> Vec<Value> {
    vec![Value::from(123), Value::from(true), Value::from(1.5), Value::Array(vec![]), Value::Null]
}

#[test]
fn test_coerce_request_params_discriminated_union_throws_for_non_string_discriminator() {
    // A discriminator that is present but not a string is the same failure
    // as one that is absent: there is no key to look a variant schema up by.
    for discriminator in non_string_discriminators() {
        let mut params = stripe::Map::new();
        params.insert("type".into(), discriminator.clone());
        params.insert("amount".into(), Value::from(100));

        match Int64::coerce_request_params(params, &discriminated_union_schema()) {
            Ok(_) => panic!("expected discriminator {discriminator:?} to be rejected"),
            Err(e) => {
                assert!(e.is_invalid_argument());
                assert!(e.message().contains("discriminator `type`"), "{}", e.message());
            }
        }
    }
}

fn discriminated_union_schema() -> Value {
    v(json!({
        "kind": "discriminatedUnion",
        "discriminator": "type",
        "variants": {
            "transfer": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}},
        },
    }))
}

#[test]
fn test_coerce_request_params_discriminated_union_passes_through_non_array() {
    let schema = json!({
        "kind": "discriminatedUnion",
        "discriminator": "type",
        "variants": {
            "transfer": {"kind": "object", "fields": []},
        },
    });
    assert_eq!(request("not-an-array", schema), "not-an-array");
}

// ——— coerceResponseValues — nullable ———

#[test]
fn test_coerce_response_values_nullable_skips_null_value() {
    let encodings = json!({"amount": {"kind": "nullable", "inner": {"kind": "int64_string"}}});
    let result = response(json!({"amount": null}), encodings);

    assert!(result.get("amount").unwrap().is_null());
}

#[test]
fn test_coerce_response_values_nullable_recurses_for_non_null() {
    let encodings = json!({"amount": {"kind": "nullable", "inner": {"kind": "int64_string"}}});
    let result = response(json!({"amount": "999"}), encodings);

    assert_eq!(result["amount"], 999);
}

#[test]
fn test_coerce_response_values_nullable_with_object_inner() {
    let encodings = json!({
        "details": {
            "kind": "nullable",
            "inner": {"kind": "object", "fields": {"amount": {"kind": "int64_string"}}},
        },
    });
    let result = response(json!({"details": {"amount": "300", "label": "test"}}), encodings);

    assert_eq!(result["details"]["amount"], 300);
    assert_eq!(result["details"]["label"], "test");
}

// ——— coerceResponseValues — discriminatedUnion ———

#[test]
fn test_coerce_response_values_discriminated_union_selects_matching_variant() {
    let encodings = json!({"adjustment": transfer_fee_union()});
    let result = response(json!({"adjustment": {"type": "transfer", "amount": "750", "currency": "usd"}}), encodings);

    assert_eq!(result["adjustment"]["amount"], 750);
    assert_eq!(result["adjustment"]["currency"], "usd");
    assert_eq!(result["adjustment"]["type"], "transfer");
}

#[test]
fn test_coerce_response_values_discriminated_union_uses_correct_variant() {
    let encodings = json!({"adjustment": transfer_fee_union()});
    let result = response(json!({"adjustment": {"type": "fee", "fee_amount": "25", "currency": "usd"}}), encodings);

    assert_eq!(result["adjustment"]["fee_amount"], 25);
    assert_eq!(result["adjustment"]["currency"], "usd");
}

fn adjustment_encodings() -> Value {
    let mut encodings = stripe::Map::new();
    encodings.insert("adjustment".into(), discriminated_union_schema());
    Value::Map(encodings)
}

#[test]
fn test_coerce_response_values_discriminated_union_passes_through_for_unknown_variant() {
    let result = response(json!({"adjustment": {"type": "unknown", "amount": "100"}}), adjustment_encodings());

    assert_eq!(result["adjustment"]["amount"], "100");
}

#[test]
fn test_coerce_response_values_discriminated_union_passes_through_for_missing_discriminator() {
    let result = response(json!({"adjustment": {"amount": "100"}}), adjustment_encodings());

    assert_eq!(result["adjustment"]["amount"], "100");
}

#[test]
fn test_coerce_response_values_discriminated_union_passes_through_for_non_string_discriminator() {
    // The request side throws here, because encoding without knowing the
    // variant loses precision silently. Decoding has nothing to lose: the
    // value is already a string on the wire, so an unusable discriminator
    // just means we hand back what the API sent.
    for bad in non_string_discriminators() {
        let mut adjustment = stripe::Map::new();
        adjustment.insert("type".into(), bad.clone());
        adjustment.insert("amount".into(), Value::from("100"));
        let mut values = stripe::Map::new();
        values.insert("adjustment".into(), Value::Map(adjustment));
        let result = response(values, adjustment_encodings());

        assert_eq!(result["adjustment"]["amount"], "100");
        assert_eq!(result["adjustment"].get("type"), Some(&bad));
    }
}

#[test]
fn test_coerce_response_values_discriminated_union_passes_through_non_array_value() {
    let encodings = json!({
        "adjustment": {
            "kind": "discriminatedUnion",
            "discriminator": "type",
            "variants": {
                "transfer": {"kind": "object", "fields": []},
            },
        },
    });
    let result = response(json!({"adjustment": "not-an-array"}), encodings);

    assert_eq!(result["adjustment"], "not-an-array");
}

// ——— generated schema shapes ———
//
// The schemas below are copied verbatim out of generated code rather than
// written by hand, so that a future rename of a schema key fails here
// instead of silently skipping coercion.

#[test]
fn test_coerce_request_params_handles_generated_array_schema() {
    // From Service/V2/Billing/IntentService: create().
    let schema = json!({
        "kind": "object",
        "fields": {
            "actions": {
                "kind": "array",
                "element": {
                    "kind": "object",
                    "fields": {
                        "apply": {
                            "kind": "object",
                            "fields": {
                                "invoice_discount_rule": {
                                    "kind": "object",
                                    "fields": {
                                        "percent_off": {
                                            "kind": "object",
                                            "fields": {
                                                "percent_off": {
                                                    "kind": "decimal_string",
                                                },
                                            },
                                        },
                                    },
                                },
                            },
                        },
                    },
                },
            },
        },
    });
    let params = json!({
        "actions": [
            {"apply": {"invoice_discount_rule": {"percent_off": {"percent_off": 12.5}}}},
        ],
    });
    let result = request(params, schema);

    assert_eq!(result["actions"][0]["apply"]["invoice_discount_rule"]["percent_off"]["percent_off"], "12.5");
}

#[test]
fn test_coerce_response_values_handles_generated_array_schema() {
    // From V2/Commerce/ProductCatalogImport: fieldEncodings().
    let encodings = json!({
        "status_details": {
            "kind": "object",
            "fields": {
                "succeeded_with_errors": {
                    "kind": "object",
                    "fields": {
                        "error_count": {"kind": "int64_string"},
                        "samples": {
                            "kind": "array",
                            "element": {
                                "kind": "object",
                                "fields": {
                                    "row": {"kind": "int64_string"},
                                },
                            },
                        },
                        "success_count": {"kind": "int64_string"},
                    },
                },
            },
        },
    });
    let values = json!({
        "status_details": {
            "succeeded_with_errors": {
                "error_count": "2",
                "samples": [
                    {"row": "7", "field": "price"},
                    {"row": "9", "field": "sku"},
                ],
                "success_count": "98",
            },
        },
    });
    let result = response(values, encodings);
    let details = &result["status_details"]["succeeded_with_errors"];

    assert_eq!(details["error_count"], 2);
    assert_eq!(details["success_count"], 98);
    assert_eq!(details["samples"][0]["row"], 7);
    assert_eq!(details["samples"][1]["row"], 9);
    assert_eq!(details["samples"][0]["field"], "price");
}
