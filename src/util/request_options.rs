//! Port of `Stripe\Util\RequestOptions`.

use crate::error::{ApiErrorKind, Error, Result};
use crate::value::Value;
use crate::api_requestor::ClientBinding;
use indexmap::IndexMap;
use std::sync::Arc;

/// Anything accepted where stripe-php takes `$opts`: nothing, an API key
/// string, an options array, or a [`RequestOptions`].
#[derive(Clone)]
pub enum Opts {
    Value(Value),
    Options(RequestOptions),
}

/// Never prints an API key in full: options commonly end up in logs and
/// tracing spans.
impl std::fmt::Debug for Opts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Opts::Options(o) => f.debug_tuple("Options").field(o).finish(),
            Opts::Value(Value::String(key)) => f.debug_tuple("Value").field(&RequestOptions::redact_api_key(Some(key))).finish(),
            Opts::Value(Value::Map(m)) => {
                let mut redacted = m.clone();
                if let Some(Value::String(key)) = m.get("api_key") {
                    redacted.insert("api_key".into(), Value::from(RequestOptions::redact_api_key(Some(key))));
                }
                f.debug_tuple("Value").field(&Value::Map(redacted)).finish()
            }
            Opts::Value(v) => f.debug_tuple("Value").field(v).finish(),
        }
    }
}

impl Default for Opts {
    fn default() -> Self {
        Opts::Value(Value::Null)
    }
}

impl From<()> for Opts {
    fn from(_: ()) -> Opts {
        Opts::Value(Value::Null)
    }
}
impl From<&str> for Opts {
    fn from(s: &str) -> Opts {
        Opts::Value(Value::from(s))
    }
}
impl From<String> for Opts {
    fn from(s: String) -> Opts {
        Opts::Value(Value::from(s))
    }
}
impl From<Value> for Opts {
    fn from(v: Value) -> Opts {
        Opts::Value(v)
    }
}
impl From<&Value> for Opts {
    fn from(v: &Value) -> Opts {
        Opts::Value(v.clone())
    }
}
impl From<serde_json::Value> for Opts {
    fn from(v: serde_json::Value) -> Opts {
        Opts::Value(Value::from(v))
    }
}
impl From<RequestOptions> for Opts {
    fn from(o: RequestOptions) -> Opts {
        Opts::Options(o)
    }
}
impl From<&RequestOptions> for Opts {
    fn from(o: &RequestOptions) -> Opts {
        Opts::Options(o.clone())
    }
}
impl<T: Into<Opts>> From<Option<T>> for Opts {
    fn from(o: Option<T>) -> Opts {
        match o {
            Some(o) => o.into(),
            None => Opts::Value(Value::Null),
        }
    }
}

#[derive(Clone, Default)]
pub struct RequestOptions {
    /// Headers that should be sent with the request (and, for the persistent
    /// ones, with follow-up requests on the returned object).
    pub headers: IndexMap<String, String>,
    pub api_key: Option<String>,
    pub api_base: Option<String>,
    pub max_network_retries: Option<i64>,
    /// The client these options came from, if any. Objects returned by a
    /// [`StripeClient`](crate::StripeClient) carry it so that their own
    /// requests (`save`, `refresh`, paging, ...) go through that client's
    /// HTTP client, API base and telemetry rather than the process-wide
    /// ones. Not part of equality or `Debug`; dropped on serialization.
    pub(crate) client: Option<Arc<ClientBinding>>,
}

/// Two sets of options are equal when they would send the same key, headers,
/// base and retry count; which client they belong to is not compared.
impl PartialEq for RequestOptions {
    fn eq(&self, other: &Self) -> bool {
        self.headers == other.headers && self.api_key == other.api_key && self.api_base == other.api_base && self.max_network_retries == other.max_network_retries
    }
}

impl RequestOptions {
    /// Placeholder API key found on objects that were serialized and restored.
    pub const API_KEY_SERIALIZATION_CONSTANT: &'static str = "API_KEY_SERIALIZATION_CONSTANT";
    pub const STRIPE_ACCOUNT_UNSET: &'static str = "";
    /// Headers that persist across requests made from a returned object.
    pub const HEADERS_TO_PERSIST: [&'static str; 3] = ["Stripe-Account", "Stripe-Context", "Stripe-Version"];

    pub fn new(key: Option<String>, headers: IndexMap<String, String>, base: Option<String>, max_network_retries: Option<i64>) -> Self {
        RequestOptions { api_key: key, headers, api_base: base, max_network_retries, client: None }
    }

    /// The state an options object has after a serialize/unserialize round
    /// trip: everything is kept except the API key.
    pub fn to_serialized_form(&self) -> RequestOptions {
        let mut o = self.clone();
        o.api_key = Some(Self::API_KEY_SERIALIZATION_CONSTANT.to_string());
        o.client = None;
        o
    }

    /// Whether these options belong to a [`StripeClient`](crate::StripeClient):
    /// requests made with them use that client's HTTP client, API base and
    /// telemetry instead of the process-wide ones.
    pub fn is_client_bound(&self) -> bool {
        self.client.is_some()
    }

    /// Port of `__serialize`: the serialized state, without the API key.
    pub fn serialize(&self) -> Value {
        let mut m = crate::value::Map::new();
        m.insert("apiKey".into(), Value::from(Self::API_KEY_SERIALIZATION_CONSTANT));
        m.insert("headers".into(), Value::Map(self.headers.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect()));
        m.insert("apiBase".into(), Value::from(self.api_base.clone()));
        m.insert("maxNetworkRetries".into(), Value::from(self.max_network_retries));
        Value::Map(m)
    }

    /// Port of `__unserialize`: restores request options with a placeholder
    /// API key, discarding API keys embedded by older SDK versions too.
    /// Restored resources require `reattach_api_key` before making requests.
    pub fn unserialize(data: &Value) -> RequestOptions {
        let headers = match data.get("headers") {
            Some(Value::Map(h)) => h.iter().map(|(k, v)| (k.clone(), v.to_php_string())).collect(),
            _ => IndexMap::new(),
        };
        let api_base = data.get("apiBase").filter(|v| !v.is_null()).map(Value::to_php_string);
        let max_network_retries = data.get("maxNetworkRetries").filter(|v| !v.is_null()).map(|v| v.as_i64().unwrap_or_else(|| v.to_php_string().parse().unwrap_or(0)));
        RequestOptions::new(Some(Self::API_KEY_SERIALIZATION_CONSTANT.to_string()), headers, api_base, max_network_retries)
    }

    /// Port of `__debugInfo`: a map with a redacted API key.
    pub fn debug_info(&self) -> Value {
        let mut m = crate::value::Map::new();
        m.insert("apiKey".into(), Value::from(Self::redact_api_key(self.api_key.as_deref())));
        m.insert("headers".into(), Value::Map(self.headers.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect()));
        m.insert("apiBase".into(), Value::from(self.api_base.clone()));
        m.insert("maxNetworkRetries".into(), Value::from(self.max_network_retries));
        Value::Map(m)
    }

    /// Unpacks an options array and merges it into the existing options.
    pub fn merge(&self, options: impl Into<Opts>, strict: bool) -> Result<RequestOptions> {
        Self::assert_api_key_attached(self.api_key.as_deref())?;
        let mut other = Self::parse(options, strict)?;
        if other.api_key.is_none() {
            other.api_key = self.api_key.clone();
        }
        if other.api_base.is_none() {
            other.api_base = self.api_base.clone();
        }
        if other.max_network_retries.is_none() {
            other.max_network_retries = self.max_network_retries;
        }
        if other.client.is_none() {
            other.client = self.client.clone();
        }
        let mut headers = self.headers.clone();
        for (k, v) in other.headers {
            headers.insert(k, v);
        }
        other.headers = headers;
        if other.headers.get("Stripe-Context").is_some_and(|v| v.is_empty()) {
            other.headers.shift_remove("Stripe-Context");
        }
        Ok(other)
    }

    pub fn assert_api_key_attached(api_key: Option<&str>) -> Result<()> {
        if api_key == Some(Self::API_KEY_SERIALIZATION_CONSTANT) {
            return Err(Error::api(
                ApiErrorKind::Authentication,
                "This object was unserialized without API credentials. Call \
                 reattachApiKey($apiKey) on the object before making requests. \
                 Global and per-call API keys do not reattach credentials \
                 to an unserialized object.",
            ));
        }
        Ok(())
    }

    /// Discards all headers that we don't want to persist across requests.
    pub fn discard_non_persistent_headers(&mut self) {
        self.headers.retain(|k, _| Self::HEADERS_TO_PERSIST.contains(&k.as_str()));
    }

    /// Unpacks an options array into a `RequestOptions` object.
    pub fn parse(options: impl Into<Opts>, strict: bool) -> Result<RequestOptions> {
        let options = match options.into() {
            Opts::Options(o) => return Ok(o),
            Opts::Value(v) => v,
        };
        match options {
            Value::Null => Ok(RequestOptions::default()),
            Value::String(s) => {
                if strict {
                    return Err(Error::invalid_argument(
                        "Do not pass a string for request options. If you want to set the \
                         API key, pass an array like [\"api_key\" => <apiKey>] instead.",
                    ));
                }
                Ok(RequestOptions::new(Some(s), IndexMap::new(), None, None))
            }
            Value::Array(a) => {
                // A PHP list has none of the recognised option keys.
                if strict && !a.is_empty() {
                    let keys: Vec<String> = (0..a.len()).map(|i| i.to_string()).collect();
                    return Err(Error::invalid_argument(format!("Got unexpected keys in options array: {}", keys.join(", "))));
                }
                Ok(RequestOptions::default())
            }
            Value::Map(mut options) => {
                let mut headers: IndexMap<String, String> = IndexMap::new();
                let mut key = None;
                let mut base = None;
                let mut max_network_retries = None;

                if let Some(v) = options.shift_remove("api_key") {
                    key = match v {
                        Value::Null => None,
                        other => Some(other.to_php_string()),
                    };
                }
                if let Some(v) = options.shift_remove("idempotency_key") {
                    headers.insert("Idempotency-Key".into(), v.to_php_string());
                }
                if let Some(v) = options.shift_remove("stripe_account") {
                    headers.insert("Stripe-Account".into(), if v.is_null() { Self::STRIPE_ACCOUNT_UNSET.to_string() } else { v.to_php_string() });
                }
                if let Some(v) = options.shift_remove("stripe_context") {
                    if !v.is_null() {
                        headers.insert("Stripe-Context".into(), v.to_php_string());
                    }
                }
                if let Some(v) = options.shift_remove("stripe_version") {
                    if !v.is_null() {
                        headers.insert("Stripe-Version".into(), v.to_php_string());
                    }
                }
                if let Some(v) = options.shift_remove("max_network_retries") {
                    if !v.is_null() {
                        max_network_retries = Some(v.as_i64().unwrap_or_else(|| v.to_php_string().parse().unwrap_or(0)));
                    }
                }
                if let Some(v) = options.shift_remove("api_base") {
                    base = match v {
                        Value::Null => None,
                        other => Some(other.to_php_string()),
                    };
                }
                if let Some(v) = options.shift_remove("headers") {
                    if let Value::Map(h) = v {
                        for (k, v) in h {
                            headers.insert(k, v.to_php_string());
                        }
                    }
                }
                if strict && !options.is_empty() {
                    let keys: Vec<&str> = options.keys().map(String::as_str).collect();
                    return Err(Error::invalid_argument(format!("Got unexpected keys in options array: {}", keys.join(", "))));
                }
                Ok(RequestOptions::new(key, headers, base, max_network_retries))
            }
            _ => Err(Error::invalid_argument(
                "The second argument to Stripe API method calls is an \
                 optional per-request apiKey, which must be a string, or \
                 per-request options, which must be an array. (HINT: you can set \
                 a global apiKey by \"Stripe::setApiKey(<apiKey>)\")",
            )),
        }
    }

    /// Redacts all but the last four characters of the key's final segment.
    pub fn redact_api_key(api_key: Option<&str>) -> String {
        let Some(api_key) = api_key else { return String::new() };
        let mut pieces: Vec<String> = api_key.splitn(3, '_').map(String::from).collect();
        let last = pieces.pop().unwrap_or_default();
        let n = last.chars().count();
        let redacted = if n > 4 {
            let tail: String = last.chars().skip(n - 4).collect();
            format!("{}{}", "*".repeat(n - 4), tail)
        } else {
            last
        };
        pieces.push(redacted);
        pieces.join("_")
    }
}

impl std::fmt::Debug for RequestOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestOptions")
            .field("apiKey", &Self::redact_api_key(self.api_key.as_deref()))
            .field("headers", &self.headers)
            .field("apiBase", &self.api_base)
            .field("maxNetworkRetries", &self.max_network_retries)
            .finish()
    }
}
