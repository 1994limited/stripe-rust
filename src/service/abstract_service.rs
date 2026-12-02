//! Port of `Stripe\Service\AbstractService`: helpers shared by all services.

use crate::error::{Error, Result};
use crate::util::util;
use crate::value::Value;

/// Translates null values to empty strings. For v1 service methods, we
/// interpret null as a request to unset the field, which corresponds to
/// sending an empty string for the field to the API. v2 params are untouched.
pub fn format_params(params: Value, api_mode: &str) -> Value {
    if params.is_null() || api_mode == "v2" {
        return params;
    }
    fn walk(v: Value) -> Value {
        match v {
            Value::Null => Value::from(""),
            Value::Array(a) => Value::Array(a.into_iter().map(walk).collect()),
            Value::Map(m) => Value::Map(m.into_iter().map(|(k, v)| (k, walk(v))).collect()),
            other => other,
        }
    }
    match params {
        Value::Array(a) => Value::Array(a.into_iter().map(walk).collect()),
        Value::Map(m) => Value::Map(m.into_iter().map(|(k, v)| (k, walk(v))).collect()),
        other => other,
    }
}

/// Port of `buildPath`: substitutes url-encoded IDs for each `%s`.
pub fn build_path(base_path: &str, ids: &[&str]) -> Result<String> {
    for id in ids {
        if id.trim().is_empty() {
            return Err(Error::invalid_argument("The resource ID cannot be null or whitespace."));
        }
    }
    let mut out = String::new();
    let mut ids = ids.iter();
    let mut rest = base_path;
    while let Some(pos) = rest.find("%s") {
        out.push_str(&rest[..pos]);
        if let Some(id) = ids.next() {
            out.push_str(&util::php_urlencode(id));
        }
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    Ok(out)
}
