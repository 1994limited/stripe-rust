//! What the generated typed parameter structs (`stripe::params::*`) are
//! built from. Everything public here is re-exported from [`crate::params`].

use crate::value::Value;
use serde::ser::{Serialize, SerializeMap, Serializer};

/// The map type of `array<string, T>` parameters such as `metadata`: keeps
/// insertion order.
pub type StringMap<T> = indexmap::IndexMap<String, T>;

/// Implemented by every generated parameter struct.
///
/// A params struct is `Serialize`, so it is accepted wherever a service
/// method takes parameters ([`IntoParams`](crate::params::IntoParams)). It
/// also converts into a [`Value`] (`Value::from(params)`,
/// [`to_value`](Params::to_value)) to be inspected or changed dynamically:
///
/// ```
/// use stripe::params::{Params, customers};
///
/// let mut value = customers::Create::new().email("jenny@example.com").into_value();
/// value.as_map_mut().unwrap().insert("a_parameter_newer_than_this_library".into(), true.into());
/// assert_eq!(value["email"], "jenny@example.com");
/// ```
pub trait Params: Serialize + Sized {
    /// The parameters as the [`Value`] that is sent.
    fn to_value(&self) -> Value {
        crate::serde_impls::to_value(self).expect("a params struct always serializes")
    }

    /// The parameters as the [`Value`] that is sent.
    fn into_value(self) -> Value {
        self.to_value()
    }
}

impl<T: Params> From<T> for Value {
    fn from(params: T) -> Value {
        params.to_value()
    }
}

/// The value of a parameter stripe-php documents as `null|T`: sending it
/// empty unsets it on the object (stripe-php sends `''` for a `null` in
/// `$params`). A field of this type that is `None` is not sent at all;
/// `Some(Nullable::Null)` is sent empty (the `unset_<name>()` method of the
/// struct); `Some(Nullable::Value(..))` is sent as the value.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Nullable<T> {
    /// Sent as the empty value (`null`), which unsets the parameter.
    #[default]
    Null,
    Value(T),
}

impl<T> Nullable<T> {
    pub fn is_null(&self) -> bool {
        matches!(self, Nullable::Null)
    }

    pub fn as_ref(&self) -> Option<&T> {
        match self {
            Nullable::Null => None,
            Nullable::Value(v) => Some(v),
        }
    }
}

impl<T> From<Option<T>> for Nullable<T> {
    fn from(v: Option<T>) -> Self {
        match v {
            Some(v) => Nullable::Value(v),
            None => Nullable::Null,
        }
    }
}

impl<T: Serialize> Serialize for Nullable<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Nullable::Null => s.serialize_unit(),
            Nullable::Value(v) => v.serialize(s),
        }
    }
}

/// Declares a union enum: `From` for every member, `Serialize` as the member.
macro_rules! support_union {
    ($(#[$attr:meta])* $name:ident { $($variant:ident($ty:ty)),+ $(,)? }) => {
        $(#[$attr])*
        #[derive(Clone, Debug, PartialEq)]
        #[non_exhaustive]
        pub enum $name {
            $($variant($ty),)+
        }
        $(impl From<$ty> for $name {
            fn from(v: $ty) -> Self {
                $name::$variant(v)
            }
        })+
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                match self {
                    $($name::$variant(v) => v.serialize(s),)+
                }
            }
        }
    };
}

support_union!(
    /// A parameter that is an integer or a string (`up_to: 1000` or
    /// `up_to: "inf"`, a timestamp or `"now"`).
    IntOrString { Int(i64), String(String) }
);
support_union!(
    /// A parameter that is a boolean or a string (`off_session`).
    BoolOrString { Bool(bool), String(String) }
);
support_union!(
    /// A list filter that is an exact integer (a timestamp) or a range:
    /// `created(1700000000)` or `created(RangeQuery::new().gte(1700000000))`.
    IntOrRange { Int(i64), Range(RangeQuery) }
);

impl From<&str> for IntOrString {
    fn from(v: &str) -> Self {
        IntOrString::String(v.to_string())
    }
}
impl From<i32> for IntOrString {
    fn from(v: i32) -> Self {
        IntOrString::Int(v.into())
    }
}
impl From<&str> for BoolOrString {
    fn from(v: &str) -> Self {
        BoolOrString::String(v.to_string())
    }
}
impl From<i32> for IntOrRange {
    fn from(v: i32) -> Self {
        IntOrRange::Int(v.into())
    }
}

/// The range form of a list filter (`created`, `arrival_date`, ...):
/// `array{gt?: int, gte?: int, lt?: int, lte?: int}`.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct RangeQuery {
    pub gt: Option<i64>,
    pub gte: Option<i64>,
    pub lt: Option<i64>,
    pub lte: Option<i64>,
}

impl RangeQuery {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn gt(mut self, value: i64) -> Self {
        self.gt = Some(value);
        self
    }
    pub fn gte(mut self, value: i64) -> Self {
        self.gte = Some(value);
        self
    }
    pub fn lt(mut self, value: i64) -> Self {
        self.lt = Some(value);
        self
    }
    pub fn lte(mut self, value: i64) -> Self {
        self.lte = Some(value);
        self
    }
}

impl Serialize for RangeQuery {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = begin(s)?;
        opt(&mut m, "gt", &self.gt)?;
        opt(&mut m, "gte", &self.gte)?;
        opt(&mut m, "lt", &self.lt)?;
        opt(&mut m, "lte", &self.lte)?;
        end(m)
    }
}
impl Params for RangeQuery {}

// ---------------------------------------------------------------------------
// Helpers of the generated code
// ---------------------------------------------------------------------------

#[doc(hidden)]
#[inline]
pub fn begin<S: Serializer>(s: S) -> Result<S::SerializeMap, S::Error> {
    s.serialize_map(None)
}

#[doc(hidden)]
#[inline]
pub fn req<M: SerializeMap, T: Serialize>(m: &mut M, key: &'static str, value: &T) -> Result<(), M::Error> {
    m.serialize_entry(key, value)
}

#[doc(hidden)]
#[inline]
pub fn opt<M: SerializeMap, T: Serialize>(m: &mut M, key: &'static str, value: &Option<T>) -> Result<(), M::Error> {
    match value {
        Some(value) => m.serialize_entry(key, value),
        None => Ok(()),
    }
}

#[doc(hidden)]
#[inline]
pub fn end<M: SerializeMap>(m: M) -> Result<M::Ok, M::Error> {
    m.end()
}

#[doc(hidden)]
#[inline]
pub fn list<T, U: Into<T>>(items: impl IntoIterator<Item = U>) -> Vec<T> {
    items.into_iter().map(Into::into).collect()
}

#[doc(hidden)]
#[inline]
pub fn map<T, K: Into<String>, U: Into<T>>(entries: impl IntoIterator<Item = (K, U)>) -> StringMap<T> {
    entries.into_iter().map(|(k, v)| (k.into(), v.into())).collect()
}

#[doc(hidden)]
#[inline]
pub fn map_nullable<T, K: Into<String>, U: Into<T>>(entries: impl IntoIterator<Item = (K, Option<U>)>) -> StringMap<Option<T>> {
    entries.into_iter().map(|(k, v)| (k.into(), v.map(Into::into))).collect()
}

/// Declares the enum of a string parameter from the class constants
/// stripe-php defines for the field. The enum is `#[non_exhaustive]` and
/// has an `Other(String)` variant for values this library does not know;
/// `From<&str>` / `From<String>` pick the variant of a known value.
#[macro_export]
#[doc(hidden)]
macro_rules! params_enum {
    ($(#[$attr:meta])* $name:ident { $($variant:ident = $value:literal,)+ }) => {
        $(#[$attr])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $(#[doc = concat!("`", $value, "`")] $variant,)+
            /// A value this version of the library has no variant for.
            Other(String),
        }
        impl $name {
            /// The API value.
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $value,)+
                    Self::Other(value) => value,
                }
            }
        }
        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                match value {
                    $($value => Self::$variant,)+
                    _ => Self::Other(value.to_string()),
                }
            }
        }
        impl From<String> for $name {
            fn from(value: String) -> Self {
                match value.as_str() {
                    $($value => Self::$variant,)+
                    _ => Self::Other(value),
                }
            }
        }
        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
        impl $crate::__serde::Serialize for $name {
            fn serialize<S: $crate::__serde::Serializer>(&self, s: S) -> ::std::result::Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }
    };
}

/// Declares a generated union enum (a parameter that is an object or a
/// scalar): `From` for every member (and `&str` for a string member),
/// `Serialize` as the member.
#[macro_export]
#[doc(hidden)]
macro_rules! params_union {
    ($(#[$attr:meta])* $name:ident { $($kind:ident $variant:ident($ty:ty),)+ }) => {
        $(#[$attr])*
        #[derive(Clone, Debug)]
        #[non_exhaustive]
        pub enum $name {
            $($variant($crate::params_union!(@storage $kind $ty)),)+
        }
        $($crate::params_union!(@from $kind $name $variant $ty);)+
        impl $crate::__serde::Serialize for $name {
            fn serialize<S: $crate::__serde::Serializer>(&self, s: S) -> ::std::result::Result<S::Ok, S::Error> {
                match self {
                    $(Self::$variant(v) => $crate::__serde::Serialize::serialize(v, s),)+
                }
            }
        }
    };
    (@storage boxed $ty:ty) => { Box<$ty> };
    (@storage $kind:ident $ty:ty) => { $ty };
    (@from boxed $name:ident $variant:ident $ty:ty) => {
        impl From<$ty> for $name {
            fn from(v: $ty) -> Self {
                Self::$variant(Box::new(v))
            }
        }
    };
    (@from string $name:ident $variant:ident $ty:ty) => {
        impl From<String> for $name {
            fn from(v: String) -> Self {
                Self::$variant(v)
            }
        }
        impl From<&str> for $name {
            fn from(v: &str) -> Self {
                Self::$variant(v.to_string())
            }
        }
    };
    (@from plain $name:ident $variant:ident $ty:ty) => {
        impl From<$ty> for $name {
            fn from(v: $ty) -> Self {
                Self::$variant(v)
            }
        }
    };
}
