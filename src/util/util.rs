//! Port of `Stripe\Util\Util`.

use crate::stripe_object::{ClassMeta, StripeObject};
use crate::util::request_options::RequestOptions;
use crate::value::{Map, Value};

/// Whether a value is a list (sequential array). The empty array is a list.
pub fn is_list(array: &Value) -> bool {
    array.is_list()
}

/// Picks the class for a decoded response map.
pub fn class_for(resp: &Map, api_mode: &str, is_v2_deleted_object: bool) -> &'static ClassMeta {
    if is_v2_deleted_object {
        return crate::object_types::v2_deleted_object_class();
    }
    if let Some(Value::String(object)) = resp.get("object") {
        let found = if api_mode == "v1" { crate::object_types::lookup(object) } else { crate::object_types::lookup_v2(object) };
        if let Some(class) = found {
            if api_mode == "v2" && object == "v2.core.event" {
                if let Some(Value::String(t)) = resp.get("type") {
                    if let Some(event_class) = crate::object_types::lookup_v2_event(t) {
                        return event_class;
                    }
                }
                return crate::object_types::v2_event_class();
            }
            return class;
        }
    }
    if resp.contains_key("data") && resp.contains_key("next_page_url") {
        return crate::object_types::v2_collection_class();
    }
    &crate::stripe_object::STRIPE_OBJECT
}

/// Converts a response from the Stripe API to the corresponding object(s).
pub fn convert_to_stripe_object(resp: Value, opts: &RequestOptions, api_mode: &str, is_v2_deleted_object: bool) -> Value {
    match resp {
        Value::Array(a) => Value::Array(a.into_iter().map(|i| convert_to_stripe_object(i, opts, api_mode, false)).collect()),
        Value::Map(m) if m.is_empty() => Value::Array(vec![]),
        Value::Map(m) => {
            let class = class_for(&m, api_mode, is_v2_deleted_object);
            Value::from(StripeObject::construct_from_class(class, Value::Map(m), opts.clone(), api_mode))
        }
        other => other,
    }
}

/// PHP's version converts ISO-8859-1 input to UTF-8. Rust strings are always
/// valid UTF-8, so this is the identity; kept for parity.
pub fn utf8(value: &str) -> String {
    value.to_string()
}

/// Converts raw bytes to UTF-8 the way the PHP helper does: valid UTF-8 is
/// kept, anything else is treated as ISO-8859-1.
pub fn utf8_bytes(value: &[u8]) -> String {
    match std::str::from_utf8(value) {
        Ok(s) => s.to_string(),
        Err(_) => value.iter().map(|&b| b as char).collect(),
    }
}

/// Compares two strings for equality in constant time.
pub fn secure_compare(a: impl AsRef<[u8]>, b: impl AsRef<[u8]>) -> bool {
    let (a, b) = (a.as_ref(), b.as_ref());
    if a.len() != b.len() {
        return false;
    }
    let mut result = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        result |= x ^ y;
    }
    result == 0
}

/// The class of PHP's `stdClass`, used for the empty-object marker returned
/// by [`objects_to_ids`]. `php_json` encodes it as `{}`.
pub static STD_CLASS: ClassMeta = ClassMeta { name: "stdClass", ..ClassMeta::DEFAULT };

/// An empty `stdClass` object (PHP `(object) []`).
pub fn std_class() -> Value {
    Value::from(StripeObject::empty_with_class(&STD_CLASS))
}

/// Recursively goes through an array of parameters. If a parameter is an
/// `ApiResource`, it is replaced by the resource's ID. Null values are
/// dropped unless `serialize_null` is set.
pub fn objects_to_ids(h: &Value, serialize_null: bool) -> Value {
    match h {
        Value::Object(o) if o.is_api_resource() => o.get("id").cloned().unwrap_or(Value::Null),
        Value::Array(a) => Value::Array(a.iter().map(|v| objects_to_ids(v, serialize_null)).collect()),
        Value::Map(m) => {
            let mut results = Map::new();
            for (k, v) in m {
                if v.is_null() {
                    if serialize_null {
                        results.insert(k.clone(), Value::Null);
                    }
                    continue;
                }
                results.insert(k.clone(), objects_to_ids(v, serialize_null));
            }
            // If the input was an associative array but all values were
            // stripped, the result must still encode as a JSON object (`{}`)
            // rather than as an empty list (`[]`): PHP casts it to stdClass.
            if results.is_empty() && !m.is_empty() {
                return std_class();
            }
            Value::Map(results)
        }
        other => other.clone(),
    }
}

/// Encodes parameters as a query string / form body.
pub fn encode_parameters(params: &Value, api_mode: &str) -> String {
    flatten_params(params, None, api_mode).into_iter().map(|(k, v)| format!("{}={}", url_encode(&k), url_encode(&v.to_php_string()))).collect::<Vec<_>>().join("&")
}

fn entries(params: &Value) -> Vec<(String, &Value)> {
    match params {
        Value::Map(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => vec![],
    }
}

/// Flattens nested parameters into `key[sub]` pairs.
pub fn flatten_params(params: &Value, parent_key: Option<&str>, api_mode: &str) -> Vec<(String, Value)> {
    let mut result = Vec::new();
    for (key, value) in entries(params) {
        let calculated_key = match parent_key {
            Some(p) if !p.is_empty() && p != "0" => format!("{p}[{key}]"),
            _ => key,
        };
        if value.is_list() {
            result.extend(flatten_params_list(value, &calculated_key, api_mode));
        } else if value.is_array() {
            result.extend(flatten_params(value, Some(&calculated_key), api_mode));
        } else {
            result.push((calculated_key, value.clone()));
        }
    }
    result
}

pub fn flatten_params_list(value: &Value, calculated_key: &str, api_mode: &str) -> Vec<(String, Value)> {
    let mut result = Vec::new();
    for (i, elem) in entries(value) {
        let key = format!("{calculated_key}[{i}]");
        if elem.is_list() {
            result.extend(flatten_params_list(elem, &key, api_mode));
        } else if elem.is_array() {
            result.extend(flatten_params(elem, Some(&key), api_mode));
        } else {
            result.push((key, elem.clone()));
        }
    }
    result
}

/// PHP's `urlencode` (spaces become `+`).
pub fn php_urlencode(s: &str) -> String {
    php_urlencode_bytes(s.as_bytes())
}

/// [`php_urlencode`] for arbitrary bytes.
pub fn php_urlencode_bytes(s: &[u8]) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// PHP's `rawurlencode` (RFC 3986).
pub fn php_rawurlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// URL-encodes a key or value, leaving square brackets readable.
pub fn url_encode(key: &str) -> String {
    php_urlencode(key).replace("%5B", "[").replace("%5D", "]")
}

/// Splits an `$id` argument into the ID and extra retrieve parameters.
pub fn normalize_id(id: Value) -> (Value, Value) {
    match id {
        Value::Map(mut params) => match params.get("id") {
            Some(v) if !v.is_null() => {
                let id = params.shift_remove("id").unwrap_or(Value::Null);
                (id, Value::Map(params))
            }
            _ => (Value::Null, Value::Map(params)),
        },
        Value::Array(a) => (Value::Null, Value::Array(a)),
        other => (other, Value::Array(vec![])),
    }
}

/// Current time in milliseconds since the Unix epoch.
pub fn current_time_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn get_api_mode(path: &str) -> &'static str {
    if path.starts_with("/v2") { "v2" } else { "v1" }
}

pub fn is_v2_delete_request(method: &str, api_mode: &str) -> bool {
    method == "delete" && api_mode == "v2"
}
