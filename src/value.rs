//! Dynamic value model.
//!
//! stripe-php is built on PHP arrays: request parameters, request options and
//! object attributes are all untyped. [`Value`] plays the role of a PHP value
//! in this port. It is JSON plus two extras: nested [`StripeObject`]s and file
//! uploads.

use crate::stripe_object::StripeObject;
use indexmap::IndexMap;
use std::fmt;
use std::path::PathBuf;

/// An ordered string-keyed map (a PHP associative array).
pub type Map = IndexMap<String, Value>;

/// A file to upload (the port of `\CURLFile` / a plain-file stream resource).
#[derive(Clone, Debug, PartialEq)]
pub struct FileParam {
    pub path: PathBuf,
    pub mime_type: Option<String>,
    pub posted_filename: Option<String>,
    /// `true` when this was built from a raw "stream resource" (the port of
    /// passing an `fopen` handle); `false` when built as a `CURLFile`.
    pub is_resource: bool,
    /// For resources only: whether the stream is a plain file.
    pub is_plain_file: bool,
}

impl FileParam {
    /// The equivalent of `new \CURLFile($path)`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        FileParam { path: path.into(), mime_type: None, posted_filename: None, is_resource: false, is_plain_file: true }
    }

    /// The equivalent of passing `fopen($path, 'r')` as a parameter.
    pub fn from_resource(path: impl Into<PathBuf>) -> Self {
        FileParam { path: path.into(), mime_type: None, posted_filename: None, is_resource: true, is_plain_file: true }
    }

    /// The equivalent of passing a non-plainfile stream (e.g. `php://temp`).
    pub fn from_non_plain_resource(path: impl Into<PathBuf>) -> Self {
        FileParam { path: path.into(), mime_type: None, posted_filename: None, is_resource: true, is_plain_file: false }
    }

    pub fn with_mime_type(mut self, mime: impl Into<String>) -> Self {
        self.mime_type = Some(mime.into());
        self
    }

    pub fn with_posted_filename(mut self, name: impl Into<String>) -> Self {
        self.posted_filename = Some(name.into());
        self
    }
}

/// A dynamically typed value.
#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    /// A PHP list (sequential array).
    Array(Vec<Value>),
    /// A PHP associative array.
    Map(Map),
    /// A nested Stripe object.
    Object(Box<StripeObject>),
    /// A file upload.
    File(FileParam),
}

pub(crate) static NULL: Value = Value::Null;

impl Value {
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// Port of `Util::isList`: true for lists and for the empty array.
    pub fn is_list(&self) -> bool {
        match self {
            Value::Array(_) => true,
            Value::Map(m) => m.is_empty(),
            _ => false,
        }
    }

    /// Port of PHP's `is_array`.
    pub fn is_array(&self) -> bool {
        matches!(self, Value::Array(_) | Value::Map(_))
    }

    pub fn is_string(&self) -> bool {
        matches!(self, Value::String(_))
    }

    pub fn is_int(&self) -> bool {
        matches!(self, Value::Int(_))
    }

    pub fn is_object(&self) -> bool {
        matches!(self, Value::Object(_))
    }

    /// PHP truthiness.
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::String(s) => !(s.is_empty() || s == "0"),
            Value::Array(a) => !a.is_empty(),
            Value::Map(m) => !m.is_empty(),
            Value::Object(_) | Value::File(_) => true,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            Value::Int(i) => Some(*i as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Value>> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&Map> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_map_mut(&mut self) -> Option<&mut Map> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&StripeObject> {
        match self {
            Value::Object(o) => Some(o.as_ref()),
            _ => None,
        }
    }

    pub fn as_object_mut(&mut self) -> Option<&mut StripeObject> {
        match self {
            Value::Object(o) => Some(o.as_mut()),
            _ => None,
        }
    }

    pub fn into_object(self) -> Option<StripeObject> {
        match self {
            Value::Object(o) => Some(*o),
            _ => None,
        }
    }

    /// Number of elements for arrays/maps/objects (PHP `count`).
    pub fn len(&self) -> usize {
        match self {
            Value::Array(a) => a.len(),
            Value::Map(m) => m.len(),
            Value::Object(o) => o.count(),
            _ => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Looks up a key in a map or object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(m) => m.get(key),
            Value::Object(o) => o.get(key),
            _ => None,
        }
    }

    /// PHP `(string)` cast, as used when building form bodies and URLs.
    pub fn to_php_string(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(true) => "1".to_string(),
            Value::Bool(false) => String::new(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => format_php_float(*f),
            Value::String(s) => s.clone(),
            Value::Array(_) | Value::Map(_) => "Array".to_string(),
            Value::Object(o) => o.to_string(),
            Value::File(f) => f.path.to_string_lossy().into_owned(),
        }
    }

    /// Converts into plain JSON. Objects are converted with
    /// [`StripeObject::to_array`]; files become their path.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Value::Null => serde_json::Value::Null,
            Value::Bool(b) => serde_json::Value::Bool(*b),
            Value::Int(i) => serde_json::Value::from(*i),
            Value::Float(f) => serde_json::Number::from_f64(*f).map(serde_json::Value::Number).unwrap_or(serde_json::Value::Null),
            Value::String(s) => serde_json::Value::String(s.clone()),
            Value::Array(a) => serde_json::Value::Array(a.iter().map(Value::to_json).collect()),
            Value::Map(m) => {
                if m.is_empty() {
                    // PHP cannot tell `[]` from `{}`; json_encode([]) is `[]`.
                    serde_json::Value::Array(vec![])
                } else {
                    serde_json::Value::Object(m.iter().map(|(k, v)| (k.clone(), v.to_json())).collect())
                }
            }
            Value::Object(o) => o.to_array().to_json(),
            Value::File(f) => serde_json::Value::String(f.path.to_string_lossy().into_owned()),
        }
    }

    /// Recursively converts nested objects into plain maps.
    pub fn to_plain(&self) -> Value {
        match self {
            Value::Array(a) => Value::Array(a.iter().map(Value::to_plain).collect()),
            Value::Map(m) => Value::Map(m.iter().map(|(k, v)| (k.clone(), v.to_plain())).collect()),
            Value::Object(o) => o.to_array(),
            other => other.clone(),
        }
    }

    /// The PHP type name (`gettype`-like), used in error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "NULL",
            Value::Bool(_) => "boolean",
            Value::Int(_) => "integer",
            Value::Float(_) => "double",
            Value::String(_) => "string",
            Value::Array(_) | Value::Map(_) => "array",
            Value::Object(_) => "object",
            Value::File(_) => "resource",
        }
    }
}

/// Formats a float exactly as PHP's `(string)` cast does (14 significant
/// digits, exponent form such as `1.0E+15` outside the fixed-point range).
/// This is what ends up in form bodies and query strings.
pub fn format_php_float(f: f64) -> String {
    crate::util::int64::php_float_to_string(f).0
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => write!(f, "Null"),
            Value::Bool(b) => write!(f, "{b:?}"),
            Value::Int(i) => write!(f, "{i:?}"),
            Value::Float(x) => write!(f, "{x:?}"),
            Value::String(s) => write!(f, "{s:?}"),
            Value::Array(a) => f.debug_list().entries(a).finish(),
            Value::Map(m) => f.debug_map().entries(m).finish(),
            Value::Object(o) => write!(f, "{:?}", o.as_ref()),
            Value::File(file) => write!(f, "{file:?}"),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_php_string())
    }
}

// ---------------------------------------------------------------------------
// Equality. Mirrors PHP `===` on the "array view" of values: an object equals
// a map with identical contents, and the empty map equals the empty list.
// ---------------------------------------------------------------------------

impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        use Value::*;
        match (self, other) {
            (Null, Null) => true,
            (Bool(a), Bool(b)) => a == b,
            (Int(a), Int(b)) => a == b,
            (Float(a), Float(b)) => a == b,
            (String(a), String(b)) => a == b,
            (File(a), File(b)) => a == b,
            (Array(a), Array(b)) => a == b,
            (Map(a), Map(b)) => a.len() == b.len() && a.iter().zip(b.iter()).all(|((ka, va), (kb, vb))| ka == kb && va == vb),
            (Array(a), Map(m)) | (Map(m), Array(a)) => a.is_empty() && m.is_empty(),
            (Object(a), Object(b)) => a.to_array() == b.to_array(),
            (Object(o), m @ (Map(_) | Array(_))) | (m @ (Map(_) | Array(_)), Object(o)) => &o.to_array() == m,
            _ => false,
        }
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == Some(other)
    }
}
impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}
impl PartialEq<String> for Value {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == Some(other.as_str())
    }
}
impl PartialEq<bool> for Value {
    fn eq(&self, other: &bool) -> bool {
        self.as_bool() == Some(*other)
    }
}
impl PartialEq<f64> for Value {
    fn eq(&self, other: &f64) -> bool {
        matches!(self, Value::Float(f) if f == other)
    }
}
macro_rules! int_eq {
    ($($t:ty),*) => {$(
        impl PartialEq<$t> for Value {
            fn eq(&self, other: &$t) -> bool {
                matches!(self, Value::Int(i) if *i == *other as i64)
            }
        }
    )*};
}
int_eq!(i8, i16, i32, i64, u8, u16, u32, usize);

impl PartialEq<serde_json::Value> for Value {
    fn eq(&self, other: &serde_json::Value) -> bool {
        *self == Value::from(other.clone())
    }
}
impl PartialEq<Value> for serde_json::Value {
    fn eq(&self, other: &Value) -> bool {
        other == self
    }
}
impl PartialEq<StripeObject> for Value {
    fn eq(&self, other: &StripeObject) -> bool {
        *self == other.to_array()
    }
}

// ---------------------------------------------------------------------------
// Indexing: missing keys yield Null, like reading a missing PHP array key.
// ---------------------------------------------------------------------------

impl std::ops::Index<&str> for Value {
    type Output = Value;
    fn index(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&NULL)
    }
}

impl std::ops::Index<usize> for Value {
    type Output = Value;
    fn index(&self, idx: usize) -> &Value {
        match self {
            Value::Array(a) => a.get(idx).unwrap_or(&NULL),
            _ => &NULL,
        }
    }
}

// ---------------------------------------------------------------------------
// Conversions
// ---------------------------------------------------------------------------

impl From<serde_json::Value> for Value {
    fn from(v: serde_json::Value) -> Value {
        match v {
            serde_json::Value::Null => Value::Null,
            serde_json::Value::Bool(b) => Value::Bool(b),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Value::Int(i)
                } else {
                    Value::Float(n.as_f64().unwrap_or(0.0))
                }
            }
            serde_json::Value::String(s) => Value::String(s),
            serde_json::Value::Array(a) => Value::Array(a.into_iter().map(Value::from).collect()),
            serde_json::Value::Object(o) => Value::Map(o.into_iter().map(|(k, v)| (k, Value::from(v))).collect()),
        }
    }
}

impl From<&serde_json::Value> for Value {
    fn from(v: &serde_json::Value) -> Value {
        Value::from(v.clone())
    }
}

impl From<()> for Value {
    fn from(_: ()) -> Value {
        Value::Null
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}
impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::String(s.to_string())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::String(s)
    }
}
impl From<&String> for Value {
    fn from(s: &String) -> Value {
        Value::String(s.clone())
    }
}
impl From<f64> for Value {
    fn from(f: f64) -> Value {
        Value::Float(f)
    }
}
macro_rules! int_from {
    ($($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(i: $t) -> Value { Value::Int(i as i64) }
        }
    )*};
}
int_from!(i8, i16, i32, i64, u8, u16, u32, usize);

impl From<StripeObject> for Value {
    fn from(o: StripeObject) -> Value {
        Value::Object(Box::new(o))
    }
}
impl From<&StripeObject> for Value {
    fn from(o: &StripeObject) -> Value {
        Value::Object(Box::new(o.clone()))
    }
}
impl From<FileParam> for Value {
    fn from(f: FileParam) -> Value {
        Value::File(f)
    }
}
impl From<Map> for Value {
    fn from(m: Map) -> Value {
        Value::Map(m)
    }
}
impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(v: Vec<T>) -> Value {
        Value::Array(v.into_iter().map(Into::into).collect())
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Value {
        match v {
            Some(v) => v.into(),
            None => Value::Null,
        }
    }
}
impl From<&Value> for Value {
    fn from(v: &Value) -> Value {
        v.clone()
    }
}

/// Builds a [`Value`] with `serde_json::json!` syntax. Interpolated
/// expressions must be serializable; to embed objects or files, build the map
/// and insert them, or use [`Value::Map`] directly.
#[macro_export]
macro_rules! value {
    ($($json:tt)+) => {
        $crate::Value::from($crate::__serde_json::json!($($json)+))
    };
}
