//! Port of `Stripe\Util\Int64`.
//!
//! Handles coercion for V2 API fields with special wire encoding.
//!
//! V2 API fields may require coercion between native types and their wire
//! representations (e.g. `int64_string`, `decimal_string`), and may be
//! wrapped in `nullable` or `discriminatedUnion` schemas.

use crate::error::{Error, Result};
use crate::value::{Map, Value};

/// Namespace struct mirroring the PHP class: `Int64::coerce_request_params`
/// and `Int64::coerce_response_values` are the same functions as the free
/// functions of this module.
pub struct Int64;

impl Int64 {
    /// See [`coerce_request_params`].
    pub fn coerce_request_params(params: impl Into<Value>, schema: &Value) -> Result<Value> {
        coerce_request_params(params.into(), schema)
    }

    /// See [`coerce_response_values`].
    pub fn coerce_response_values(values: impl Into<Value>, encodings: &Value) -> Value {
        coerce_response_values(values.into(), encodings)
    }
}

/// PHP `isset($schema[$key])`: the key exists and is not null.
fn isset<'a>(schema: &'a Value, key: &str) -> Option<&'a Value> {
    schema.get(key).filter(|v| !v.is_null())
}

fn kind_of(schema: &Value) -> Option<&str> {
    // A non-string kind never equals one of the known kinds.
    isset(schema, "kind").map(|k| k.as_str().unwrap_or(""))
}

/// The `(key, schema)` pairs of a PHP array used as a schema table.
fn schema_entries(table: &Value) -> Vec<(String, &Value)> {
    match table {
        Value::Map(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => vec![],
    }
}

/// Coerce outbound request params according to the field's wire schema.
///
/// `schema` looks like
/// `{"kind": "object", "fields": {"amount": {"kind": "int64_string"}}}`.
///
/// Fails with `Error::InvalidArgument` when a polymorphic
/// (`discriminatedUnion`) parameter has a missing or non-string
/// discriminator.
pub fn coerce_request_params(params: Value, schema: &Value) -> Result<Value> {
    if params.is_null() {
        return Ok(Value::Null);
    }

    let Some(kind) = kind_of(schema) else {
        return Ok(params);
    };

    match kind {
        "int64_string" => Ok(match params {
            Value::Int(i) => Value::String(i.to_string()),
            other => other,
        }),
        "decimal_string" => Ok(match params {
            Value::Float(f) => Value::String(float_to_decimal_string(f)),
            Value::Int(i) => Value::String(i.to_string()),
            other => other,
        }),
        "nullable" if isset(schema, "inner").is_some() => coerce_request_params(params, &schema["inner"]),
        "discriminatedUnion" if isset(schema, "discriminator").is_some() && isset(schema, "variants").is_some() => {
            if !params.is_array() {
                return Ok(params);
            }
            let discriminator = schema["discriminator"].to_php_string();
            let variants = &schema["variants"];

            // A discriminator that is absent, or present but not a string, is
            // equally unusable: either way there is no way to pick a variant
            // schema. Skipping coercion silently sends int64_string fields as
            // raw JSON numbers, which the API rejects or truncates, so fail
            // here rather than send a wrong amount.
            let discriminator_value = match array_get(&params, &discriminator) {
                Some(Value::String(s)) => s.clone(),
                _ => {
                    let names: Vec<String> = schema_entries(variants).into_iter().map(|(k, _)| k).collect();
                    return Err(Error::invalid_argument(format!(
                        "Missing or invalid discriminator `{discriminator}` for a polymorphic \
                         parameter. Stripe uses this field to determine the shape of the value, so we \
                         cannot encode the request without it. Provide `{discriminator}` with \
                         one of: {}.",
                        names.join(", ")
                    )));
                }
            };

            // An unrecognized discriminator passes through untouched: we
            // support sending undocumented params when the caller uses the
            // right shape.
            match array_get(variants, &discriminator_value) {
                Some(variant) => coerce_request_params(params, variant),
                None => Ok(params),
            }
        }
        "array" if isset(schema, "element").is_some() => {
            let element = &schema["element"];
            match params {
                Value::Array(a) => Ok(Value::Array(a.into_iter().map(|v| coerce_request_params(v, element)).collect::<Result<_>>()?)),
                Value::Map(m) => {
                    let mut result = Map::with_capacity(m.len());
                    for (k, v) in m {
                        result.insert(k, coerce_request_params(v, element)?);
                    }
                    Ok(Value::Map(result))
                }
                other => Ok(other),
            }
        }
        "object" if isset(schema, "fields").is_some() => match params {
            Value::Map(mut result) => {
                for (field, field_schema) in schema_entries(&schema["fields"]) {
                    if let Some(slot) = result.get_mut(&field) {
                        let current = std::mem::take(slot);
                        *slot = coerce_request_params(current, field_schema)?;
                    }
                }
                Ok(Value::Map(result))
            }
            Value::Array(mut result) => {
                // A PHP list only has integer keys.
                for (field, field_schema) in schema_entries(&schema["fields"]) {
                    if let Some(slot) = field.parse::<usize>().ok().and_then(|i| result.get_mut(i)) {
                        let current = std::mem::take(slot);
                        *slot = coerce_request_params(current, field_schema)?;
                    }
                }
                Ok(Value::Array(result))
            }
            other => Ok(other),
        },
        _ => Ok(params),
    }
}

/// `$array[$key]` on a PHP array value (map or list), `None` when absent.
fn array_get<'a>(array: &'a Value, key: &str) -> Option<&'a Value> {
    match array {
        Value::Map(m) => m.get(key),
        Value::Array(a) => key.parse::<usize>().ok().and_then(|i| a.get(i)),
        _ => None,
    }
}

fn array_get_mut<'a>(array: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    match array {
        Value::Map(m) => m.get_mut(key),
        Value::Array(a) => key.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
        _ => None,
    }
}

/// `int64_string` decoding of one value: numeric strings become ints.
fn decode_int64(value: &mut Value) {
    if let Value::String(s) = value {
        if let Some(i) = php_numeric_string_to_int(s) {
            *value = Value::Int(i);
        }
    }
}

/// Coerce inbound response values: convert JSON strings to ints where the
/// field encodings indicate an `int64_string` field.
///
/// `encodings` looks like
/// `{"amount": {"kind": "int64_string"}, "nested": {"kind": "object", "fields": {...}}}`.
pub fn coerce_response_values(mut values: Value, encodings: &Value) -> Value {
    if !values.is_array() {
        return values;
    }

    for (field, encoding) in schema_entries(encodings) {
        coerce_response_field(&mut values, &field, encoding);
    }

    values
}

fn coerce_response_field(values: &mut Value, field: &str, encoding: &Value) {
    let Some(value) = array_get_mut(values, field) else {
        return;
    };
    let Some(kind) = kind_of(encoding) else {
        return;
    };

    match kind {
        "int64_string" => decode_int64(value),
        "nullable" if isset(encoding, "inner").is_some() => {
            if !value.is_null() {
                coerce_response_field(values, field, &encoding["inner"]);
            }
        }
        "discriminatedUnion" if isset(encoding, "discriminator").is_some() && isset(encoding, "variants").is_some() => {
            let discriminator = encoding["discriminator"].to_php_string();
            if !value.is_array() {
                return;
            }
            let variant = match array_get(value, &discriminator) {
                Some(Value::String(d)) => array_get(&encoding["variants"], d),
                _ => None,
            };
            if let Some(variant) = variant {
                coerce_response_field(values, field, variant);
            }
        }
        "array" if isset(encoding, "element").is_some() => {
            let element = &encoding["element"];
            let Some(element_kind) = kind_of(element) else {
                return;
            };
            let items: Vec<&mut Value> = match value {
                Value::Array(a) => a.iter_mut().collect(),
                Value::Map(m) => m.values_mut().collect(),
                _ => return,
            };
            for item in items {
                if element_kind == "int64_string" {
                    decode_int64(item);
                } else if element_kind == "object" && isset(element, "fields").is_some() && item.is_array() {
                    *item = coerce_response_values(std::mem::take(item), &element["fields"]);
                }
            }
        }
        "object" if isset(encoding, "fields").is_some() => {
            if value.is_array() {
                *value = coerce_response_values(std::mem::take(value), &encoding["fields"]);
            }
        }
        _ => {}
    }
}

const PHP_WHITESPACE: [char; 6] = [' ', '\t', '\n', '\r', '\u{0b}', '\u{0c}'];

/// `is_numeric($s) ? (int) $s : null` for a string, with PHP 8 semantics:
/// optional surrounding whitespace, optional sign, decimal digits with an
/// optional fraction and exponent. Values outside the int64 range saturate
/// and fractions truncate, like PHP's `(int)` cast of a numeric string.
pub(crate) fn php_numeric_string_to_int(s: &str) -> Option<i64> {
    let t = s.trim_start_matches(PHP_WHITESPACE).trim_end_matches(PHP_WHITESPACE);
    let bytes = t.as_bytes();
    let mut i = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let int_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut is_float = false;
    let mut frac_digits = 0;
    if i < bytes.len() && bytes[i] == b'.' {
        let mut j = i + 1;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        frac_digits = j - (i + 1);
        if int_digits + frac_digits > 0 {
            is_float = true;
            i = j;
        }
    }
    if int_digits + frac_digits == 0 {
        return None;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let mut j = i + 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            is_float = true;
            i = j;
        }
    }
    if i != bytes.len() {
        return None;
    }
    if !is_float {
        if let Ok(v) = t.parse::<i64>() {
            return Some(v);
        }
    }
    // Like PHP's capped conversion: out-of-range values saturate (as Rust's
    // `as` cast does), non-finite ones become 0.
    t.parse::<f64>().ok().map(|f| if f.is_finite() { f as i64 } else { 0 })
}

/// PHP's `(string) $float` with the default `precision` of 14 significant
/// digits. Returns the string and whether it is in exponent notation.
pub(crate) fn php_float_to_string(value: f64) -> (String, bool) {
    if value.is_nan() {
        return ("NAN".to_string(), false);
    }
    if value.is_infinite() {
        return (if value > 0.0 { "INF" } else { "-INF" }.to_string(), false);
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value == 0.0 {
        return (format!("{sign}0"), false);
    }

    const PRECISION: i32 = 14;
    let formatted = format!("{:.*e}", (PRECISION - 1) as usize, value.abs());
    let (mantissa, exponent) = formatted.split_once('e').unwrap_or((&formatted, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    // Position of the decimal point relative to the start of `digits`.
    let decpt = exponent + 1;

    if decpt < -3 || decpt > PRECISION {
        // Exponential format, e.g. 1.0E+25 or 1.5E-5.
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        let exp_sign = if exponent < 0 { '-' } else { '+' };
        return (format!("{sign}{first}.{rest}E{exp_sign}{}", exponent.abs()), true);
    }

    let plain = if decpt <= 0 {
        format!("0.{}{digits}", "0".repeat((-decpt) as usize))
    } else if decpt as usize >= digits.len() {
        format!("{digits}{}", "0".repeat(decpt as usize - digits.len()))
    } else {
        format!("{}.{}", &digits[..decpt as usize], &digits[decpt as usize..])
    };
    (format!("{sign}{plain}"), false)
}

/// Convert a float to a decimal string without exponent notation, which the
/// API rejects. Values the string cast already writes in fixed-point
/// notation are returned unchanged.
fn float_to_decimal_string(value: f64) -> String {
    let (string, has_exponent) = php_float_to_string(value);
    if !value.is_finite() || !has_exponent {
        return string;
    }

    // The string cast rounds to `precision` (14) significant digits, so
    // expanding its exponent could change the value. Use the float's
    // shortest round-trip digits instead (what PHP's var_export() writes).
    let mut shortest = format!("{:e}", value.abs());
    // Where two digit strings of that length round-trip, PHP picks the one
    // nearest the exact value, ties to even; Rust's shortest formatting may
    // pick the other.
    let digit_count = shortest.bytes().take_while(|b| *b != b'e').filter(u8::is_ascii_digit).count();
    let nearest = format!("{:.*e}", digit_count - 1, value.abs());
    if nearest.parse::<f64>() == Ok(value.abs()) {
        shortest = nearest;
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let (mantissa, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
    let exponent: i64 = exponent.parse().unwrap_or(0);
    let (int_part, frac_part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{int_part}{frac_part}");
    let point_pos = int_part.len() as i64 + exponent;

    let mut plain = if point_pos <= 0 {
        format!("0.{}{digits}", "0".repeat((-point_pos) as usize))
    } else if point_pos as usize >= digits.len() {
        format!("{digits}{}", "0".repeat(point_pos as usize - digits.len()))
    } else {
        format!("{}.{}", &digits[..point_pos as usize], &digits[point_pos as usize..])
    };

    if plain.contains('.') {
        plain = plain.trim_end_matches('0').trim_end_matches('.').to_string();
    }

    format!("{sign}{plain}")
}
