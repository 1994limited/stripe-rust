//! Support for the generated typed field accessors.
//!
//! Every resource class (`Customer`, `checkout::Session`, ...) has one
//! read-only accessor per property documented by stripe-php:
//!
//! ```
//! use stripe::{json, Customer, StripeClass};
//!
//! let c = Customer::construct_from(
//!     json!({
//!         "id": "cus_1",
//!         "email": "jenny@example.com",
//!         "created": 1700000000,
//!         "livemode": false,
//!         "tax_exempt": "reverse",
//!         "preferred_locales": ["en", "fr"],
//!         "metadata": {"plan": "gold"},
//!         "address": {"city": "Dublin", "country": "IE"},
//!     }),
//!     (),
//! );
//! assert_eq!(c.id(), Some("cus_1"));
//! assert_eq!(c.email(), Some("jenny@example.com"));
//! assert_eq!(c.created(), Some(1700000000));
//! assert_eq!(c.livemode(), Some(false));
//! assert_eq!(c.tax_exempt(), Some(stripe::CustomerTaxExempt::Reverse));
//! assert_eq!(c.preferred_locales(), ["en", "fr"]);
//! assert_eq!(c.metadata().get("plan"), Some("gold"));
//! assert_eq!(c.address().and_then(|a| a.city()), Some("Dublin"));
//! assert_eq!(c.phone(), None);
//! ```
//!
//! The accessors borrow from the object and never panic on API data: `None`
//! (or an empty list / empty [`Metadata`]) means the field is absent, `null`,
//! or holds a JSON type other than the documented one. The dynamic API
//! (`obj["email"]`, `obj.get("email")`) is still there for anything the
//! accessors do not cover.
//!
//! The functions in this module are what the generated one-line accessors
//! call; they are public so that the same reads can be made by key.

use crate::expandable::Expandable;
use crate::stripe_object::{StripeObject, TransparentClass};
use crate::value::Value;
use std::fmt;

/// Types that are a `#[repr(transparent)]` wrapper around a [`StripeObject`]
/// and can therefore be borrowed from one: every resource class (anything
/// implementing [`TransparentClass`]) and the generated views of nested
/// objects (declared with [`typed_view!`](crate::typed_view)).
///
/// Viewing does not check the object's runtime class: a view is a typed
/// lens over the same data, not an `instanceof` assertion. Reading through a
/// lens of the wrong class is memory-safe; its accessors simply return `None`
/// for fields the object does not have.
///
/// # Safety
///
/// The implementing type must be `StripeObject` or a `#[repr(transparent)]`
/// struct whose only non-zero-sized field is a `StripeObject`.
pub unsafe trait View {
    /// Views a borrowed object as `Self`.
    fn view(object: &StripeObject) -> &Self
    where
        Self: Sized,
    {
        // SAFETY: guaranteed by the trait contract: `Self` has the same
        // layout as `StripeObject`.
        unsafe { &*(object as *const StripeObject as *const Self) }
    }

    /// The underlying object.
    fn stripe_object(&self) -> &StripeObject
    where
        Self: Sized,
    {
        // SAFETY: as above.
        unsafe { &*(self as *const Self as *const StripeObject) }
    }
}

// SAFETY: `TransparentClass` has the same contract.
unsafe impl<T: TransparentClass> View for T {}

/// Declares a typed view of a nested object: a `#[repr(transparent)]` wrapper
/// around [`StripeObject`] that `Deref`s to it. Used by the generated code
/// for the anonymous object shapes of stripe-php's docblocks
/// (`Customer.invoice_settings` is a `CustomerInvoiceSettings`).
#[macro_export]
macro_rules! typed_view {
    ($(#[$attr:meta])* $name:ident) => {
        $(#[$attr])*
        #[repr(transparent)]
        pub struct $name($crate::StripeObject);
        // SAFETY: `$name` is a `#[repr(transparent)]` wrapper around
        // `StripeObject` (declared just above).
        unsafe impl $crate::typed::View for $name {}
        impl ::std::ops::Deref for $name {
            type Target = $crate::StripeObject;
            #[inline]
            fn deref(&self) -> &$crate::StripeObject {
                &self.0
            }
        }
        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Debug::fmt(&self.0, f)
            }
        }
    };
}

/// Views `object` as `T` when its runtime class is `T` or a subclass of it
/// (the borrowed counterpart of [`StripeObject::downcast`]).
pub fn downcast<T: TransparentClass>(object: &StripeObject) -> Option<&T> {
    object.class().is_a(T::CLASS).then(|| T::from_object_ref(object))
}

// ---------------------------------------------------------------- scalars

/// A string field.
#[inline]
pub fn str<'a>(o: &'a StripeObject, k: &str) -> Option<&'a str> {
    match o.values.get(k) {
        Some(Value::String(s)) => Some(s),
        _ => None,
    }
}

/// An integer field.
#[inline]
pub fn int(o: &StripeObject, k: &str) -> Option<i64> {
    match o.values.get(k) {
        Some(Value::Int(i)) => Some(*i),
        _ => None,
    }
}

/// A float field. JSON integers are accepted too (`1` reads as `1.0`).
#[inline]
pub fn float(o: &StripeObject, k: &str) -> Option<f64> {
    match o.values.get(k) {
        Some(Value::Float(f)) => Some(*f),
        Some(Value::Int(i)) => Some(*i as f64),
        _ => None,
    }
}

/// A boolean field.
#[inline]
pub fn bool(o: &StripeObject, k: &str) -> Option<bool> {
    match o.values.get(k) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

/// A field with no usable type information: the raw value, `None` when
/// absent or `null`.
#[inline]
pub fn value<'a>(o: &'a StripeObject, k: &str) -> Option<&'a Value> {
    match o.values.get(k) {
        None | Some(Value::Null) => None,
        Some(v) => Some(v),
    }
}

/// A string field with a generated enum (see [`typed_enum!`](crate::typed_enum)).
/// A value the enum does not know reads as its `Unknown` variant.
#[inline]
pub fn enumeration<E: ApiEnum>(o: &StripeObject, k: &str) -> Option<E> {
    str(o, k).map(E::from_api)
}

// ---------------------------------------------------------------- objects

/// A nested object viewed as `T`.
#[inline]
pub fn object<'a, T: View>(o: &'a StripeObject, k: &str) -> Option<&'a T> {
    match o.values.get(k) {
        Some(Value::Object(obj)) => Some(T::view(obj)),
        _ => None,
    }
}

fn expandable_of<T: View>(v: &Value) -> Option<Expandable<'_, T>> {
    match v {
        Value::String(id) => Some(Expandable::Id(id)),
        Value::Object(obj) => Some(Expandable::Object(T::view(obj))),
        _ => None,
    }
}

/// An expandable field: an ID string or the expanded object.
#[inline]
pub fn expandable<'a, T: View>(o: &'a StripeObject, k: &str) -> Option<Expandable<'a, T>> {
    o.values.get(k).and_then(expandable_of)
}

// ---------------------------------------------------------------- lists

fn items<'a>(o: &'a StripeObject, k: &str) -> &'a [Value] {
    match o.values.get(k) {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

/// A list of strings. Empty when the field is absent, `null` or not a list;
/// elements that are not strings are skipped.
pub fn str_list<'a>(o: &'a StripeObject, k: &str) -> Vec<&'a str> {
    items(o, k).iter().filter_map(Value::as_str).collect()
}

/// A list of integers. Empty when the field is absent, `null` or not a list;
/// elements that are not integers are skipped.
pub fn int_list(o: &StripeObject, k: &str) -> Vec<i64> {
    items(o, k).iter().filter_map(Value::as_i64).collect()
}

/// A list of floats (see [`float`]).
pub fn float_list(o: &StripeObject, k: &str) -> Vec<f64> {
    items(o, k).iter().filter_map(Value::as_f64).collect()
}

/// A list of booleans.
pub fn bool_list(o: &StripeObject, k: &str) -> Vec<bool> {
    items(o, k).iter().filter_map(Value::as_bool).collect()
}

/// A list of objects viewed as `T`. Empty when the field is absent, `null`
/// or not a list; elements that are not objects are skipped.
pub fn object_list<'a, T: View>(o: &'a StripeObject, k: &str) -> Vec<&'a T> {
    items(o, k).iter().filter_map(Value::as_object).map(T::view).collect()
}

/// A list of expandable references (IDs or expanded objects).
pub fn expandable_list<'a, T: View>(o: &'a StripeObject, k: &str) -> Vec<Expandable<'a, T>> {
    items(o, k).iter().filter_map(expandable_of).collect()
}

/// A list with no usable element type: the raw values (empty when the field
/// is absent, `null` or not a list).
pub fn value_list<'a>(o: &'a StripeObject, k: &str) -> &'a [Value] {
    items(o, k)
}

// ---------------------------------------------------------------- metadata

/// A `metadata` field: a read-only map from string keys to string values.
#[inline]
pub fn metadata<'a>(o: &'a StripeObject, k: &str) -> Metadata<'a> {
    Metadata(o.values.get(k).and_then(Value::as_object))
}

/// A borrowed view of an object's `metadata`: string keys, string values, in
/// the order the API returned them.
///
/// The view is empty when the object has no metadata (absent or `null`).
/// Entries whose value is not a string cannot occur in API responses and are
/// skipped.
///
/// ```
/// use stripe::{json, Customer, StripeClass};
///
/// let c = Customer::construct_from(json!({"metadata": {"plan": "gold", "seats": "3"}}), ());
/// let md = c.metadata();
/// assert_eq!(md.get("plan"), Some("gold"));
/// assert_eq!(md.len(), 2);
/// assert_eq!(md.iter().collect::<Vec<_>>(), [("plan", "gold"), ("seats", "3")]);
/// for (key, value) in md {
///     println!("{key}={value}");
/// }
/// ```
#[derive(Clone, Copy)]
pub struct Metadata<'a>(Option<&'a StripeObject>);

impl<'a> Metadata<'a> {
    /// The value stored under `key`.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.0.and_then(|o| str(o, key))
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Iterates over the `(key, value)` pairs.
    pub fn iter(&self) -> MetadataIter<'a> {
        MetadataIter(self.0.map(|o| o.values.iter()))
    }

    pub fn keys(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        self.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        self.iter().map(|(_, v)| v)
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    /// The underlying object, when the field is present.
    pub fn as_object(&self) -> Option<&'a StripeObject> {
        self.0
    }
}

/// Iterator over the entries of a [`Metadata`] view.
#[derive(Clone)]
pub struct MetadataIter<'a>(Option<indexmap::map::Iter<'a, String, Value>>);

impl<'a> Iterator for MetadataIter<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        let inner = self.0.as_mut()?;
        loop {
            let (k, v) = inner.next()?;
            if let Value::String(v) = v {
                return Some((k.as_str(), v.as_str()));
            }
        }
    }
}

impl<'a> IntoIterator for Metadata<'a> {
    type Item = (&'a str, &'a str);
    type IntoIter = MetadataIter<'a>;

    fn into_iter(self) -> MetadataIter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &Metadata<'a> {
    type Item = (&'a str, &'a str);
    type IntoIter = MetadataIter<'a>;

    fn into_iter(self) -> MetadataIter<'a> {
        self.iter()
    }
}

impl fmt::Debug for Metadata<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

// ---------------------------------------------------------------- enums

/// Implemented by the generated enums of string fields
/// (`SubscriptionStatus`, `InvoiceCollectionMethod`, ...).
pub trait ApiEnum: Sized + Copy {
    /// The enum for an API value; a value this version of the library does
    /// not know maps to the `Unknown` variant.
    fn from_api(value: &str) -> Self;

    /// The API value. The `Unknown` variant reads as `"unknown"`; the
    /// original string is still available through the dynamic API
    /// (`obj.str("status")`).
    fn as_str(self) -> &'static str;
}

/// Error of the strict conversions (`FromStr`, `TryFrom<&str>`) of the
/// generated enums: the string is not one of the enum's known API values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseEnumError {
    /// Name of the enum, e.g. `SubscriptionStatus`.
    pub enum_name: &'static str,
    /// The rejected value.
    pub value: String,
}

impl fmt::Display for ParseEnumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown {} value: {:?}", self.enum_name, self.value)
    }
}

impl std::error::Error for ParseEnumError {}

/// Declares the enum of a string field from the class constants stripe-php
/// defines for it (`Subscription::STATUS_ACTIVE` ... become
/// `SubscriptionStatus::Active` ...).
///
/// The enum is `#[non_exhaustive]` and has an extra `Unknown` variant, which
/// is what an accessor returns for a value added to the API after this
/// library was generated. `FromStr` / `TryFrom<&str>` are strict (unknown
/// strings are an error); [`ApiEnum::from_api`] is the lenient conversion.
#[macro_export]
macro_rules! typed_enum {
    ($(#[$attr:meta])* $name:ident { $($variant:ident = $value:literal,)+ }) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $(#[doc = concat!("`", $value, "`")] $variant,)+
            /// A value this version of the library does not know.
            Unknown,
        }
        impl $name {
            /// The API value (`"unknown"` for `Unknown`).
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $value,)+
                    Self::Unknown => "unknown",
                }
            }
            fn parse(value: &str) -> Option<Self> {
                match value {
                    $($value => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
        impl $crate::typed::ApiEnum for $name {
            #[inline]
            fn from_api(value: &str) -> Self {
                Self::parse(value).unwrap_or(Self::Unknown)
            }
            #[inline]
            fn as_str(self) -> &'static str {
                $name::as_str(self)
            }
        }
        impl ::std::str::FromStr for $name {
            type Err = $crate::typed::ParseEnumError;
            fn from_str(value: &str) -> ::std::result::Result<Self, $crate::typed::ParseEnumError> {
                Self::parse(value).ok_or_else(|| $crate::typed::ParseEnumError { enum_name: stringify!($name), value: value.to_string() })
            }
        }
        impl<'a> ::std::convert::TryFrom<&'a str> for $name {
            type Error = $crate::typed::ParseEnumError;
            fn try_from(value: &'a str) -> ::std::result::Result<Self, $crate::typed::ParseEnumError> {
                <Self as ::std::str::FromStr>::from_str(value)
            }
        }
        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}
