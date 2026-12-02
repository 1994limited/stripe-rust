//! `serde` support for the dynamic value model.
//!
//! * [`Value`], [`StripeObject`], every typed wrapper and the list classes
//!   implement [`Serialize`]. For an ordinary serializer (`serde_json`, ...)
//!   an object is the map of its attributes, a file upload is its path, and
//!   request options and API keys are never written.
//! * [`to_value`] turns anything serializable into a [`Value`] without
//!   losing information: integers stay integers, floats stay floats, map
//!   order is kept, and a [`Value::File`] or a nested [`StripeObject`] comes
//!   out as the very same value (class, options and dirty state included).
//! * [`Value`], [`StripeObject`] and the typed wrappers implement
//!   [`Deserialize`]. A map deserialized as a `StripeObject` goes through
//!   [`convert_to_stripe_object`](crate::util::util::convert_to_stripe_object),
//!   so the classes named by `object` fields are restored.
//!
//! How files and objects survive [`to_value`]: they are serialized as a
//! newtype struct with a private name (the technique `toml` uses for its
//! datetimes). An ordinary serializer treats a newtype struct as its content.
//! The serializer behind `to_value` recognises the name and takes the
//! original value from the payload instead of its serialized form.

use crate::error::Error;
use crate::stripe_object::{StripeClass, StripeObject};
use crate::util::request_options::RequestOptions;
use crate::value::{FileParam, Map, Value};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{self, Serialize, SerializeMap, Serializer};
use std::cell::{Cell, RefCell};
use std::fmt;

/// Newtype-struct name marking a nested [`StripeObject`].
const OBJECT_TOKEN: &str = "$__stripe_private_StripeObject";
/// Newtype-struct name marking a [`FileParam`].
const FILE_TOKEN: &str = "$__stripe_private_FileParam";

thread_local! {
    /// Set by [`ValueSerializer`] just before it serializes the payload of
    /// one of the private newtype structs.
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    /// Where the payload leaves the original value when `CAPTURING` is set.
    static CAPTURED: RefCell<Option<Value>> = const { RefCell::new(None) };
}

/// Hands the original value to [`ValueSerializer`] if it is the one asking.
fn capture(original: impl FnOnce() -> Value) -> bool {
    if CAPTURING.with(|c| c.replace(false)) {
        CAPTURED.with(|slot| *slot.borrow_mut() = Some(original()));
        true
    } else {
        false
    }
}

struct ObjectPayload<'a>(&'a StripeObject);

impl Serialize for ObjectPayload<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if capture(|| Value::Object(Box::new(self.0.clone()))) {
            return serializer.serialize_unit();
        }
        // The attributes only: never the request options or the API key.
        let mut map = serializer.serialize_map(Some(self.0.values.len()))?;
        for (k, v) in &self.0.values {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

struct FilePayload<'a>(&'a FileParam);

impl Serialize for FilePayload<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if capture(|| Value::File(self.0.clone())) {
            return serializer.serialize_unit();
        }
        serializer.serialize_str(&self.0.path.to_string_lossy())
    }
}

impl Serialize for StripeObject {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_struct(OBJECT_TOKEN, &ObjectPayload(self))
    }
}

impl Serialize for FileParam {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_struct(FILE_TOKEN, &FilePayload(self))
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Null => serializer.serialize_unit(),
            Value::Bool(b) => serializer.serialize_bool(*b),
            Value::Int(i) => serializer.serialize_i64(*i),
            Value::Float(f) => serializer.serialize_f64(*f),
            Value::String(s) => serializer.serialize_str(s),
            Value::Array(a) => serializer.collect_seq(a),
            Value::Map(m) => serializer.collect_map(m),
            Value::Object(o) => o.as_ref().serialize(serializer),
            Value::File(f) => f.serialize(serializer),
        }
    }
}

// ---------------------------------------------------------------------------
// Serializer producing a `Value`
// ---------------------------------------------------------------------------

/// Error of [`to_value`]; converts into [`Error::InvalidArgument`].
#[derive(Debug)]
pub struct SerializeError(String);

impl fmt::Display for SerializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SerializeError {}
impl ser::Error for SerializeError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        SerializeError(msg.to_string())
    }
}
impl From<SerializeError> for Error {
    fn from(e: SerializeError) -> Error {
        Error::invalid_argument(format!("Could not serialize the value: {}", e.0))
    }
}

/// Converts anything serializable into a [`Value`], losslessly (see the
/// module documentation).
pub fn to_value<T: Serialize + ?Sized>(value: &T) -> crate::error::Result<Value> {
    Ok(value.serialize(ValueSerializer)?)
}

/// The [`Serializer`] behind [`to_value`].
pub struct ValueSerializer;

/// Integers outside the `i64` range become floats, as they do when JSON is
/// decoded.
fn int_or_float<I: TryInto<i64> + Copy>(i: I, as_float: impl FnOnce(I) -> f64) -> Value {
    match i.try_into() {
        Ok(i) => Value::Int(i),
        Err(_) => Value::Float(as_float(i)),
    }
}

impl Serializer for ValueSerializer {
    type Ok = Value;
    type Error = SerializeError;
    type SerializeSeq = SeqSerializer;
    type SerializeTuple = SeqSerializer;
    type SerializeTupleStruct = SeqSerializer;
    type SerializeTupleVariant = VariantSerializer<SeqSerializer>;
    type SerializeMap = MapSerializer;
    type SerializeStruct = MapSerializer;
    type SerializeStructVariant = VariantSerializer<MapSerializer>;

    fn serialize_bool(self, v: bool) -> Result<Value, SerializeError> {
        Ok(Value::Bool(v))
    }
    fn serialize_i8(self, v: i8) -> Result<Value, SerializeError> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_i16(self, v: i16) -> Result<Value, SerializeError> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_i32(self, v: i32) -> Result<Value, SerializeError> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_i64(self, v: i64) -> Result<Value, SerializeError> {
        Ok(Value::Int(v))
    }
    fn serialize_i128(self, v: i128) -> Result<Value, SerializeError> {
        Ok(int_or_float(v, |v| v as f64))
    }
    fn serialize_u8(self, v: u8) -> Result<Value, SerializeError> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_u16(self, v: u16) -> Result<Value, SerializeError> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_u32(self, v: u32) -> Result<Value, SerializeError> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_u64(self, v: u64) -> Result<Value, SerializeError> {
        Ok(int_or_float(v, |v| v as f64))
    }
    fn serialize_u128(self, v: u128) -> Result<Value, SerializeError> {
        Ok(int_or_float(v, |v| v as f64))
    }
    fn serialize_f32(self, v: f32) -> Result<Value, SerializeError> {
        Ok(Value::Float(v.into()))
    }
    fn serialize_f64(self, v: f64) -> Result<Value, SerializeError> {
        Ok(Value::Float(v))
    }
    fn serialize_char(self, v: char) -> Result<Value, SerializeError> {
        Ok(Value::String(v.to_string()))
    }
    fn serialize_str(self, v: &str) -> Result<Value, SerializeError> {
        Ok(Value::String(v.to_string()))
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<Value, SerializeError> {
        Ok(Value::Array(v.iter().map(|b| Value::Int((*b).into())).collect()))
    }
    fn serialize_none(self) -> Result<Value, SerializeError> {
        Ok(Value::Null)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Value, SerializeError> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<Value, SerializeError> {
        Ok(Value::Null)
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<Value, SerializeError> {
        Ok(Value::Null)
    }
    fn serialize_unit_variant(self, _name: &'static str, _index: u32, variant: &'static str) -> Result<Value, SerializeError> {
        Ok(Value::String(variant.to_string()))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, name: &'static str, value: &T) -> Result<Value, SerializeError> {
        if name == OBJECT_TOKEN || name == FILE_TOKEN {
            CAPTURED.with(|slot| slot.borrow_mut().take());
            CAPTURING.with(|c| c.set(true));
            let serialized = value.serialize(ValueSerializer);
            CAPTURING.with(|c| c.set(false));
            // Empty only if a foreign type happens to use the private name;
            // it is then serialized like any other newtype struct.
            return match CAPTURED.with(|slot| slot.borrow_mut().take()) {
                Some(original) => Ok(original),
                None => serialized,
            };
        }
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _name: &'static str, _index: u32, variant: &'static str, value: &T) -> Result<Value, SerializeError> {
        let mut map = Map::new();
        map.insert(variant.to_string(), value.serialize(ValueSerializer)?);
        Ok(Value::Map(map))
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSerializer, SerializeError> {
        Ok(SeqSerializer(Vec::with_capacity(len.unwrap_or(0))))
    }
    fn serialize_tuple(self, len: usize) -> Result<SeqSerializer, SerializeError> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<SeqSerializer, SerializeError> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(self, _name: &'static str, _index: u32, variant: &'static str, len: usize) -> Result<Self::SerializeTupleVariant, SerializeError> {
        Ok(VariantSerializer { variant, inner: SeqSerializer(Vec::with_capacity(len)) })
    }
    fn serialize_map(self, len: Option<usize>) -> Result<MapSerializer, SerializeError> {
        Ok(MapSerializer { map: Map::with_capacity(len.unwrap_or(0)), key: None })
    }
    fn serialize_struct(self, _name: &'static str, len: usize) -> Result<MapSerializer, SerializeError> {
        self.serialize_map(Some(len))
    }
    fn serialize_struct_variant(self, _name: &'static str, _index: u32, variant: &'static str, len: usize) -> Result<Self::SerializeStructVariant, SerializeError> {
        Ok(VariantSerializer { variant, inner: MapSerializer { map: Map::with_capacity(len), key: None } })
    }
}

#[doc(hidden)]
pub struct SeqSerializer(Vec<Value>);

impl SeqSerializer {
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializeError> {
        self.0.push(value.serialize(ValueSerializer)?);
        Ok(())
    }
}

impl ser::SerializeSeq for SeqSerializer {
    type Ok = Value;
    type Error = SerializeError;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializeError> {
        self.push(value)
    }
    fn end(self) -> Result<Value, SerializeError> {
        Ok(Value::Array(self.0))
    }
}
impl ser::SerializeTuple for SeqSerializer {
    type Ok = Value;
    type Error = SerializeError;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializeError> {
        self.push(value)
    }
    fn end(self) -> Result<Value, SerializeError> {
        Ok(Value::Array(self.0))
    }
}
impl ser::SerializeTupleStruct for SeqSerializer {
    type Ok = Value;
    type Error = SerializeError;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializeError> {
        self.push(value)
    }
    fn end(self) -> Result<Value, SerializeError> {
        Ok(Value::Array(self.0))
    }
}

#[doc(hidden)]
pub struct MapSerializer {
    map: Map,
    key: Option<String>,
}

impl ser::SerializeMap for MapSerializer {
    type Ok = Value;
    type Error = SerializeError;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), SerializeError> {
        self.key = Some(match key.serialize(ValueSerializer)? {
            Value::String(s) => s,
            Value::Int(i) => i.to_string(),
            Value::Bool(b) => b.to_string(),
            other => return Err(ser::Error::custom(format!("map keys must be strings, got {}", other.type_name()))),
        });
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializeError> {
        let key = self.key.take().ok_or_else(|| <SerializeError as ser::Error>::custom("map value without a key"))?;
        self.map.insert(key, value.serialize(ValueSerializer)?);
        Ok(())
    }
    fn end(self) -> Result<Value, SerializeError> {
        Ok(Value::Map(self.map))
    }
}
impl ser::SerializeStruct for MapSerializer {
    type Ok = Value;
    type Error = SerializeError;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Result<(), SerializeError> {
        self.map.insert(key.to_string(), value.serialize(ValueSerializer)?);
        Ok(())
    }
    fn end(self) -> Result<Value, SerializeError> {
        Ok(Value::Map(self.map))
    }
}

/// `{"Variant": <content>}`, the externally tagged form `serde_json` uses.
#[doc(hidden)]
pub struct VariantSerializer<S> {
    variant: &'static str,
    inner: S,
}

impl<S> VariantSerializer<S> {
    fn wrap(variant: &'static str, content: Value) -> Value {
        let mut map = Map::new();
        map.insert(variant.to_string(), content);
        Value::Map(map)
    }
}
impl ser::SerializeTupleVariant for VariantSerializer<SeqSerializer> {
    type Ok = Value;
    type Error = SerializeError;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializeError> {
        self.inner.push(value)
    }
    fn end(self) -> Result<Value, SerializeError> {
        Ok(Self::wrap(self.variant, Value::Array(self.inner.0)))
    }
}
impl ser::SerializeStructVariant for VariantSerializer<MapSerializer> {
    type Ok = Value;
    type Error = SerializeError;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Result<(), SerializeError> {
        ser::SerializeStruct::serialize_field(&mut self.inner, key, value)
    }
    fn end(self) -> Result<Value, SerializeError> {
        Ok(Self::wrap(self.variant, Value::Map(self.inner.map)))
    }
}

// ---------------------------------------------------------------------------
// Deserialize
// ---------------------------------------------------------------------------

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any JSON-like value")
    }
    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Int(v))
    }
    fn visit_i128<E: de::Error>(self, v: i128) -> Result<Value, E> {
        Ok(int_or_float(v, |v| v as f64))
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        Ok(int_or_float(v, |v| v as f64))
    }
    fn visit_u128<E: de::Error>(self, v: u128) -> Result<Value, E> {
        Ok(int_or_float(v, |v| v as f64))
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        Ok(Value::Float(v))
    }
    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_string()))
    }
    fn visit_string<E: de::Error>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }
    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Value, E> {
        Ok(Value::Array(v.iter().map(|b| Value::Int((*b).into())).collect()))
    }
    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_none<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        Value::deserialize(deserializer)
    }
    fn visit_newtype_struct<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        Value::deserialize(deserializer)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(v) = seq.next_element()? {
            out.push(v);
        }
        Ok(Value::Array(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut out = Map::with_capacity(map.size_hint().unwrap_or(0).min(4096));
        while let Some((k, v)) = map.next_entry::<String, Value>()? {
            out.insert(k, v);
        }
        Ok(Value::Map(out))
    }
}

/// Plain data: maps stay [`Value::Map`]s. Deserialize a [`StripeObject`] (or
/// a typed wrapper) to get objects.
impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(ValueVisitor)
    }
}

/// A map becomes the object `convert_to_stripe_object` makes of it: the
/// class named by its `object` field (a plain `StripeObject` if there is
/// none), nested objects included. The result carries no API key.
impl<'de> Deserialize<'de> for StripeObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<StripeObject, D::Error> {
        let values = match Value::deserialize(deserializer)? {
            Value::Map(m) => m,
            Value::Array(a) if a.is_empty() => Map::new(),
            other => return Err(de::Error::custom(format!("expected a map to build a StripeObject from, got {}", other.type_name()))),
        };
        if values.is_empty() {
            return Ok(StripeObject::new());
        }
        let api_mode = match values.get("object") {
            Some(Value::String(name)) if name.starts_with("v2.") => "v2",
            _ => "v1",
        };
        match crate::util::util::convert_to_stripe_object(Value::Map(values), &RequestOptions::default(), api_mode, false) {
            Value::Object(o) => Ok(*o),
            _ => Err(de::Error::custom("the value did not convert to a StripeObject")),
        }
    }
}

/// Serializes a typed wrapper like the object it wraps.
#[doc(hidden)]
pub fn serialize_class<T: StripeClass, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
    value.as_object().serialize(serializer)
}

/// Deserializes a typed wrapper: a [`StripeObject`] whose class is then
/// checked the way a service method checks its response (see
/// [`into_class`](crate::request::into_class)).
#[doc(hidden)]
pub fn deserialize_class<'de, T: StripeClass, D: Deserializer<'de>>(deserializer: D) -> Result<T, D::Error> {
    let object = StripeObject::deserialize(deserializer)?;
    crate::request::into_class(object).map_err(|e| de::Error::custom(e.message()))
}

/// Implements `Serialize` and `Deserialize` for typed wrappers around
/// [`StripeObject`]; the generic form is for the list classes.
#[macro_export]
#[doc(hidden)]
macro_rules! serde_class {
    ($($ty:ty),* $(,)?) => {$(
        impl $crate::__serde::Serialize for $ty {
            fn serialize<S: $crate::__serde::Serializer>(&self, serializer: S) -> ::std::result::Result<S::Ok, S::Error> {
                $crate::serde_impls::serialize_class(self, serializer)
            }
        }
        impl<'de> $crate::__serde::Deserialize<'de> for $ty {
            fn deserialize<D: $crate::__serde::Deserializer<'de>>(deserializer: D) -> ::std::result::Result<Self, D::Error> {
                $crate::serde_impls::deserialize_class(deserializer)
            }
        }
    )*};
    (generic: $($ty:ident),* $(,)?) => {$(
        impl<T> $crate::__serde::Serialize for $ty<T> {
            fn serialize<S: $crate::__serde::Serializer>(&self, serializer: S) -> ::std::result::Result<S::Ok, S::Error> {
                $crate::serde_impls::serialize_class(self, serializer)
            }
        }
        impl<'de, T> $crate::__serde::Deserialize<'de> for $ty<T> {
            fn deserialize<D: $crate::__serde::Deserializer<'de>>(deserializer: D) -> ::std::result::Result<Self, D::Error> {
                $crate::serde_impls::deserialize_class(deserializer)
            }
        }
    )*};
}

// The hand-written classes. The generated ones are listed in
// `src/generated/serde_impls.rs`.
use crate::collection::Collection;
use crate::search_result::SearchResult;
use crate::v2::collection::Collection as V2Collection;
use crate::v2::search_result::SearchResult as V2SearchResult;
serde_class!(generic: Collection, SearchResult, V2Collection, V2SearchResult);
serde_class!(crate::v2::deleted_object::DeletedObject, crate::error_object::ErrorObject, crate::error_object::OAuthErrorObject);
