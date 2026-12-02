//! Port of `Stripe\StripeObject`.
//!
//! In stripe-php every API object is a `StripeObject` subclass holding a
//! dynamic bag of attributes. Here a single concrete [`StripeObject`] struct
//! carries the attributes plus a pointer to its class description
//! ([`ClassMeta`]). The typed resource structs (`Customer`, `Invoice`, ...)
//! are thin newtype wrappers around it; see [`StripeClass`].

use crate::api_response::ApiResponse;
use crate::error::{Error, Result};
use crate::stripe::Stripe;
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::{php_json, util};
use crate::value::{Map, Value, NULL};
use indexmap::IndexSet;
use std::fmt;
use std::sync::Arc;

/// Static description of a class in the stripe-php object hierarchy.
#[derive(Debug)]
pub struct ClassMeta {
    /// Rust path of the class, e.g. `stripe::Customer` or
    /// `stripe::checkout::Session`.
    pub name: &'static str,
    /// The `OBJECT_NAME` constant (the API's `object` field value).
    pub object_name: Option<&'static str>,
    /// Ancestor class names, nearest first.
    pub parents: &'static [&'static str],
    /// Whether the class extends `ApiResource`.
    pub is_api_resource: bool,
    /// `getSavedNestedResources()`.
    pub saved_nested_resources: &'static [&'static str],
    /// Keys defaulted to null on refresh (`ErrorObject`, `OAuthErrorObject`).
    pub default_null_keys: &'static [&'static str],
    /// Override of `classUrl()`.
    pub class_url: Option<fn() -> Result<String>>,
    /// Override of `instanceUrl()`.
    pub instance_url: Option<fn(&StripeObject) -> Result<String>>,
    /// Override of `baseUrl()`.
    pub base_url: Option<fn() -> String>,
    /// `fieldEncodings()` (int64-as-string fields).
    pub field_encodings: Option<fn() -> Value>,
    /// Override of `serializeParameters($force)`. The override reaches the
    /// parent implementation through
    /// [`StripeObject::serialize_parameters_default`].
    pub serialize_parameters: Option<fn(&StripeObject, bool) -> Result<Value>>,
    /// Tail of an overridden `refreshFrom()`: runs after the default refresh
    /// with the API mode.
    pub after_refresh: Option<fn(&mut StripeObject, &str)>,
    /// Tail of an overridden `constructFrom()`: runs after the default
    /// construction with the original options and API mode.
    pub after_construct: Option<fn(&mut StripeObject, &RequestOptions, &str)>,
}

impl ClassMeta {
    pub const DEFAULT: ClassMeta = ClassMeta {
        name: "stripe::StripeObject",
        object_name: None,
        parents: &[],
        is_api_resource: false,
        saved_nested_resources: &[],
        default_null_keys: &[],
        class_url: None,
        instance_url: None,
        base_url: None,
        field_encodings: None,
        serialize_parameters: None,
        after_refresh: None,
        after_construct: None,
    };

    /// PHP `instanceof`: is this class `other` or a subclass of it?
    pub fn is_a(&self, other: &ClassMeta) -> bool {
        self.name == other.name || self.parents.contains(&other.name)
    }
}

/// The class of plain `StripeObject`s.
pub static STRIPE_OBJECT: ClassMeta = ClassMeta::DEFAULT;

/// Implemented by [`StripeObject`] and by every typed wrapper around it.
pub trait StripeClass: Sized {
    /// The class description.
    const CLASS: &'static ClassMeta;

    /// Wraps an object without checking its runtime class.
    fn from_object(object: StripeObject) -> Self;
    fn as_object(&self) -> &StripeObject;
    fn as_object_mut(&mut self) -> &mut StripeObject;
    fn into_object(self) -> StripeObject;

    /// Port of `new static($id, $opts)`.
    fn new_instance(id: impl Into<Value>, opts: impl Into<Opts>) -> Result<Self> {
        Ok(Self::from_object(StripeObject::new_with_class(Self::CLASS, id, opts)?))
    }

    /// Port of `static::constructFrom($values, $opts)`.
    fn construct_from(values: impl Into<Value>, opts: impl Into<Opts>) -> Self {
        let opts = RequestOptions::parse(opts, false).unwrap_or_default();
        Self::from_object(StripeObject::construct_from_class(Self::CLASS, values.into(), opts, "v1"))
    }

    /// Port of `static::constructFrom($values, $opts, $apiMode)` with an
    /// explicit API mode (`"v1"` or `"v2"`).
    fn construct_from_with_api_mode(values: impl Into<Value>, opts: impl Into<Opts>, api_mode: &str) -> Self {
        let opts = RequestOptions::parse(opts, false).unwrap_or_default();
        Self::from_object(StripeObject::construct_from_class(Self::CLASS, values.into(), opts, api_mode))
    }
}

/// Marker for classes that are `#[repr(transparent)]` wrappers around a
/// [`StripeObject`] (everything declared with [`stripe_class!`], the
/// collection types, and `StripeObject` itself). It allows viewing a borrowed
/// object as the typed class without copying it, which is what typed
/// iteration over a collection's `data` relies on.
///
/// # Safety
///
/// The implementing type must be `StripeObject` or a `#[repr(transparent)]`
/// struct whose only non-zero-sized field is a `StripeObject`.
pub unsafe trait TransparentClass: StripeClass {
    /// Views a borrowed object as this class without checking its runtime
    /// class (the borrowed counterpart of [`StripeClass::from_object`]).
    fn from_object_ref(object: &StripeObject) -> &Self {
        // SAFETY: guaranteed by the trait contract: `Self` has the same
        // layout as `StripeObject`.
        unsafe { &*(object as *const StripeObject as *const Self) }
    }

    /// Mutable counterpart of [`TransparentClass::from_object_ref`].
    fn from_object_mut(object: &mut StripeObject) -> &mut Self {
        // SAFETY: as above.
        unsafe { &mut *(object as *mut StripeObject as *mut Self) }
    }
}

// SAFETY: `StripeObject` is trivially layout-compatible with itself.
unsafe impl TransparentClass for StripeObject {}

impl StripeClass for StripeObject {
    const CLASS: &'static ClassMeta = &STRIPE_OBJECT;
    fn from_object(object: StripeObject) -> Self {
        object
    }
    fn as_object(&self) -> &StripeObject {
        self
    }
    fn as_object_mut(&mut self) -> &mut StripeObject {
        self
    }
    fn into_object(self) -> StripeObject {
        self
    }
}

#[derive(Clone)]
pub struct StripeObject {
    pub(crate) class: &'static ClassMeta,
    pub(crate) opts: RequestOptions,
    pub(crate) original_values: Map,
    pub(crate) values: Map,
    pub(crate) unsaved_values: IndexSet<String>,
    pub(crate) transient_values: IndexSet<String>,
    pub(crate) retrieve_options: Value,
    pub(crate) last_response: Option<Arc<ApiResponse>>,
    /// `ApiResource::$saveWithParent`.
    pub save_with_parent: bool,
    /// `Collection::$filters` / `SearchResult::$filters`.
    pub(crate) filters: Value,
}

const PERMANENT_ATTRIBUTES: [&str; 1] = ["id"];
const ADDITIVE_PARAMS: [&str; 1] = ["metadata"];
/// The characters PHP's `trim()` strips by default.
const PHP_TRIM_CHARS: &[char] = &[' ', '\n', '\r', '\t', '\u{0B}', '\0'];

impl Default for StripeObject {
    fn default() -> Self {
        StripeObject::new()
    }
}

impl StripeObject {
    /// `new StripeObject()`.
    pub fn new() -> Self {
        Self::empty_with_class(&STRIPE_OBJECT)
    }

    pub(crate) fn empty_with_class(class: &'static ClassMeta) -> Self {
        StripeObject {
            class,
            opts: RequestOptions::default(),
            original_values: Map::new(),
            values: Map::new(),
            unsaved_values: IndexSet::new(),
            transient_values: IndexSet::new(),
            retrieve_options: Value::Array(vec![]),
            last_response: None,
            save_with_parent: false,
            filters: Value::Array(vec![]),
        }
    }

    /// `new StripeObject($id, $opts)`. `$id` may be a string or an array with
    /// an `id` key plus extra retrieve parameters.
    pub fn with_id(id: impl Into<Value>, opts: impl Into<Opts>) -> Result<Self> {
        Self::new_with_class(&STRIPE_OBJECT, id, opts)
    }

    /// `new $class($id, $opts)`.
    pub fn new_with_class(class: &'static ClassMeta, id: impl Into<Value>, opts: impl Into<Opts>) -> Result<Self> {
        let (id, retrieve_options) = util::normalize_id(id.into());
        let mut obj = Self::empty_with_class(class);
        obj.retrieve_options = retrieve_options;
        obj.opts = RequestOptions::parse(opts, false)?;
        if !id.is_null() {
            obj.values.insert("id".into(), id);
        }
        Ok(obj)
    }

    // -- class ------------------------------------------------------------

    pub fn class(&self) -> &'static ClassMeta {
        self.class
    }

    /// The class name, e.g. `stripe::Customer` (PHP: `static::class`).
    pub fn class_name(&self) -> &'static str {
        self.class.name
    }

    /// PHP `$obj instanceof T`.
    pub fn is<T: StripeClass>(&self) -> bool {
        self.class.is_a(T::CLASS)
    }

    /// PHP `$obj instanceof ApiResource`.
    pub fn is_api_resource(&self) -> bool {
        self.class.is_api_resource
    }

    /// Converts into a typed wrapper if the runtime class matches.
    pub fn downcast<T: StripeClass>(self) -> std::result::Result<T, StripeObject> {
        if self.is::<T>() { Ok(T::from_object(self)) } else { Err(self) }
    }

    /// Wraps into a typed wrapper without checking the runtime class.
    pub fn cast<T: StripeClass>(self) -> T {
        T::from_object(self)
    }

    pub fn get_permanent_attributes() -> &'static [&'static str] {
        &PERMANENT_ATTRIBUTES
    }

    pub fn get_additive_params() -> &'static [&'static str] {
        &ADDITIVE_PARAMS
    }

    // -- options ----------------------------------------------------------

    pub fn opts(&self) -> &RequestOptions {
        &self.opts
    }
    pub fn opts_mut(&mut self) -> &mut RequestOptions {
        &mut self.opts
    }
    pub fn retrieve_options(&self) -> &Value {
        &self.retrieve_options
    }
    pub fn set_retrieve_options(&mut self, v: Value) {
        self.retrieve_options = v;
    }

    /// Port of `Collection::getFilters` / `SearchResult::getFilters`.
    pub fn get_filters(&self) -> &Value {
        &self.filters
    }
    /// Port of `setFilters`. The value is stored as given (PHP stores
    /// `null` too); readers treat any falsy value as "no filters".
    pub fn set_filters(&mut self, filters: impl Into<Value>) {
        self.filters = filters.into();
    }

    /// Marks this object (and everything nested in it) as restored from
    /// serialization, i.e. puts it in the state PHP's
    /// `unserialize(serialize($obj))` produces: all state is kept (values,
    /// original values, unsaved and transient keys, retrieve options, the
    /// last response, filters, `save_with_parent`, and every request option)
    /// except API keys, which are replaced by
    /// [`RequestOptions::API_KEY_SERIALIZATION_CONSTANT`].
    pub fn strip_api_keys_for_serialization(&mut self) {
        self.opts = self.opts.to_serialized_form();
        for v in self.values.values_mut().chain(self.original_values.values_mut()) {
            strip_keys(v);
        }
    }

    /// The port of `unserialize(serialize($this))`: a copy of this object in
    /// the state described on
    /// [`StripeObject::strip_api_keys_for_serialization`]. The original
    /// object is left untouched.
    pub fn to_serialized_form(&self) -> StripeObject {
        let mut copy = self.clone();
        copy.strip_api_keys_for_serialization();
        copy
    }

    /// Reattaches an API key to this object and its nested objects after it
    /// has been restored from serialization.
    ///
    /// `api_key` is anything convertible to a [`Value`] because PHP accepts
    /// (and rejects at runtime) non-string keys; pass a `&str`.
    pub fn reattach_api_key(&mut self, api_key: impl Into<Value>) -> Result<()> {
        if self.opts.api_key.as_deref() != Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT) {
            return Err(Error::invalid_argument(
                "API credentials can only be reattached to an unserialized \
                 object that has not already been reattached.",
            ));
        }
        let api_key = match api_key.into() {
            Value::String(k) if !(k.trim_matches(PHP_TRIM_CHARS).is_empty() || k == "0" || k == RequestOptions::API_KEY_SERIALIZATION_CONSTANT) => k,
            _ => return Err(Error::invalid_argument("apiKey must be a non-empty, valid API key.")),
        };
        self.reattach(&api_key);
        Ok(())
    }

    fn reattach(&mut self, api_key: &str) {
        if self.opts.api_key.as_deref() == Some(RequestOptions::API_KEY_SERIALIZATION_CONSTANT) {
            self.opts.api_key = Some(api_key.to_string());
        }
        for v in self.values.values_mut().chain(self.original_values.values_mut()) {
            reattach_value(v, api_key);
        }
    }

    // -- attribute access --------------------------------------------------

    /// Port of `__set` / `offsetSet`.
    pub fn set(&mut self, k: &str, v: impl Into<Value>) -> Result<()> {
        let v = v.into();
        if PERMANENT_ATTRIBUTES.contains(&k) {
            return Err(Error::invalid_argument(format!("Cannot set {k} on this object. HINT: you can't set: {}", PERMANENT_ATTRIBUTES.join(", "))));
        }
        if matches!(&v, Value::String(s) if s.is_empty()) {
            return Err(Error::invalid_argument(format!(
                "You cannot set '{k}'to an empty string. We interpret empty strings as NULL in requests. You may set obj->{k} = NULL to delete the property"
            )));
        }
        let mut converted = util::convert_to_stripe_object(v, &self.opts, "v1", false);
        dirty_value(&mut converted);
        if self.class.is_api_resource && self.class.saved_nested_resources.contains(&k) {
            if let Value::Object(o) = &mut converted {
                if o.is_api_resource() {
                    o.save_with_parent = true;
                }
            }
        }
        self.values.insert(k.to_string(), converted);
        self.unsaved_values.insert(k.to_string());
        Ok(())
    }

    /// Port of `__isset`: the key exists and is not null.
    pub fn isset(&self, k: &str) -> bool {
        self.values.get(k).is_some_and(|v| !v.is_null())
    }

    /// Port of `__unset` / `offsetUnset`.
    pub fn unset(&mut self, k: &str) {
        self.values.shift_remove(k);
        self.transient_values.insert(k.to_string());
        self.unsaved_values.shift_remove(k);
    }

    /// Port of `offsetGet`: the value, or `None` when the key is absent.
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.values.get(k)
    }

    /// Mutable access to a value. Mutations made through this reference are
    /// not tracked as unsaved; use [`StripeObject::set`] on the nested object.
    pub fn get_mut(&mut self, k: &str) -> Option<&mut Value> {
        self.values.get_mut(k)
    }

    /// Mutable access to a nested object attribute (`$obj->metadata`).
    pub fn object_mut(&mut self, k: &str) -> Option<&mut StripeObject> {
        self.values.get_mut(k).and_then(Value::as_object_mut)
    }

    /// A nested object attribute.
    pub fn object(&self, k: &str) -> Option<&StripeObject> {
        self.values.get(k).and_then(Value::as_object)
    }

    /// A string attribute.
    pub fn str(&self, k: &str) -> Option<&str> {
        self.values.get(k).and_then(Value::as_str)
    }

    /// The object's `id`, if it is a string.
    pub fn id(&self) -> Option<&str> {
        self.str("id")
    }

    /// Port of `__get`: like indexing, but logs an error for undefined
    /// properties, as the PHP magic getter does.
    pub fn prop(&self, k: &str) -> &Value {
        if let Some(v) = self.values.get(k) {
            return v;
        }
        let class = self.class_name();
        if self.transient_values.contains(k) {
            let attrs: Vec<&str> = self.values.keys().map(String::as_str).collect();
            let message = format!(
                "Stripe Notice: Undefined property of {class} instance: {k}. \
                 HINT: The {k} attribute was set in the past, however. \
                 It was then wiped when refreshing the object \
                 with the result returned by Stripe's API, \
                 probably as a result of a save(). The attributes currently \
                 available on this object are: {}",
                attrs.join(", ")
            );
            Stripe::get_logger().error(&message);
            return &NULL;
        }
        Stripe::get_logger().error(&format!("Stripe Notice: Undefined property of {class} instance: {k}"));
        &NULL
    }

    /// Port of `offsetExists`.
    pub fn contains_key(&self, k: &str) -> bool {
        self.values.contains_key(k)
    }

    /// Port of `count()`.
    pub fn count(&self) -> usize {
        self.values.len()
    }

    pub fn keys(&self) -> Vec<&str> {
        self.values.keys().map(String::as_str).collect()
    }

    pub fn values(&self) -> Vec<&Value> {
        self.values.values().collect()
    }

    /// Port of `__debugInfo`: the raw attribute map.
    pub fn debug_info(&self) -> &Map {
        &self.values
    }

    pub fn unsaved_values(&self) -> &IndexSet<String> {
        &self.unsaved_values
    }

    pub fn transient_values(&self) -> &IndexSet<String> {
        &self.transient_values
    }

    pub fn original_values(&self) -> &Map {
        &self.original_values
    }

    // -- construction / refresh ---------------------------------------------

    /// Port of `StripeObject::constructFrom($values, $opts, $apiMode)`.
    pub fn construct_from(values: impl Into<Value>, opts: impl Into<Opts>) -> Self {
        let opts = RequestOptions::parse(opts, false).unwrap_or_default();
        Self::construct_from_class(&STRIPE_OBJECT, values.into(), opts, "v1")
    }

    /// `$class::constructFrom($values, $opts, $apiMode)`.
    pub fn construct_from_class(class: &'static ClassMeta, values: Value, opts: RequestOptions, api_mode: &str) -> Self {
        // `new static(isset($values['id']) ? $values['id'] : null)`: the id
        // goes through `normalizeId`, like in the constructor.
        let mut obj = Self::empty_with_class(class);
        if let Some(id) = values.get("id") {
            let (id, retrieve_options) = util::normalize_id(id.clone());
            obj.retrieve_options = retrieve_options;
            if !id.is_null() {
                obj.values.insert("id".into(), id);
            }
        }
        match class.after_construct {
            Some(hook) => {
                obj.refresh_from(values, opts.clone(), false, api_mode);
                hook(&mut obj, &opts, api_mode);
            }
            None => obj.refresh_from(values, opts, false, api_mode),
        }
        obj
    }

    /// Refreshes this object using the provided values.
    pub fn refresh_from(&mut self, values: impl Into<Value>, opts: impl Into<Opts>, partial: bool, api_mode: &str) {
        let values = values.into();
        self.opts = RequestOptions::parse(opts, false).unwrap_or_default();

        let mut values: Map = match values {
            Value::Map(m) => m,
            Value::Object(o) => match o.to_array() {
                Value::Map(m) => m,
                _ => Map::new(),
            },
            Value::Array(a) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
            _ => Map::new(),
        };

        if !self.class.default_null_keys.is_empty() {
            let mut merged = Map::new();
            for k in self.class.default_null_keys {
                merged.insert((*k).to_string(), Value::Null);
            }
            for (k, v) in values {
                merged.insert(k, v);
            }
            values = merged;
        }

        // `deepCopy`: nested objects are rebuilt, so the originals carry no
        // unsaved state of the objects they were copied from.
        self.original_values = values.iter().map(|(k, v)| (k.clone(), Self::deep_copy(v))).collect();

        if let Some(encodings) = self.class.field_encodings {
            let enc = encodings();
            if !enc.is_empty() {
                if let Value::Map(m) = crate::util::int64::coerce_response_values(Value::Map(values.clone()), &enc) {
                    values = m;
                }
            }
        }

        // Wipe old state before setting new. This is useful for e.g. updating
        // a customer, where there is no persistent card parameter. Mark those
        // values which don't persist as transient.
        if !partial {
            let removed: Vec<String> = self.values.keys().filter(|k| !values.contains_key(*k)).cloned().collect();
            for k in removed {
                self.unset(&k);
            }
        }

        let keys: Vec<String> = values.keys().cloned().collect();
        self.update_attributes(Value::Map(values), self.opts.clone(), false, api_mode);
        for k in keys {
            self.transient_values.shift_remove(&k);
            self.unsaved_values.shift_remove(&k);
        }
        if let Some(hook) = self.class.after_refresh {
            hook(self, api_mode);
        }
    }

    /// Mass assigns attributes on the model.
    pub fn update_attributes(&mut self, values: impl Into<Value>, opts: impl Into<Opts>, dirty: bool, api_mode: &str) {
        let opts = RequestOptions::parse(opts, false).unwrap_or_default();
        let values = match values.into() {
            Value::Map(m) => m,
            _ => return,
        };
        for (k, v) in values {
            // Special-case metadata to always be cast as a StripeObject.
            // This is necessary in case metadata is empty, as PHP arrays do
            // not differentiate between lists and hashes, and we consider
            // empty arrays to be lists.
            let mut converted = if (k == "metadata" || k == "previous_attributes") && v.is_array() {
                Value::from(StripeObject::construct_from_class(&STRIPE_OBJECT, v, opts.clone(), api_mode))
            } else {
                util::convert_to_stripe_object(v, &opts, api_mode, false)
            };
            if dirty {
                dirty_value(&mut converted);
            }
            self.values.insert(k.clone(), converted);
            self.unsaved_values.insert(k);
        }
    }

    // -- serialization for update requests ----------------------------------

    /// A recursive mapping of attributes to values for this object,
    /// including the proper value for deleted attributes.
    pub fn serialize_parameters(&self, force: bool) -> Result<Value> {
        match self.class.serialize_parameters {
            Some(hook) => hook(self, force),
            None => self.serialize_parameters_default(force),
        }
    }

    /// `StripeObject::serializeParameters` itself, ignoring class overrides
    /// (PHP: `parent::serializeParameters($force)`).
    pub fn serialize_parameters_default(&self, force: bool) -> Result<Value> {
        let mut update_params = Map::new();
        for (k, v) in &self.values {
            // There are a few reasons that we may want to add in a parameter
            // for update:
            //   1. The `force` option has been set.
            //   2. We know that it was modified.
            //   3. Its value is a StripeObject. A StripeObject may contain
            //      modified values within in that its parent StripeObject
            //      doesn't know about.
            let original = self.original_values.get(k);
            let unsaved = self.unsaved_values.contains(k);
            if force || unsaved || v.is_object() {
                if let Some(val) = self.serialize_params_value(v, original, unsaved, force, Some(k))? {
                    update_params.insert(k.clone(), val);
                }
            }
        }
        Ok(Value::Map(update_params))
    }

    /// Port of `serializeParamsValue`. `None` is PHP's `null` return ("no
    /// update needed").
    pub fn serialize_params_value(&self, value: &Value, original: Option<&Value>, unsaved: bool, force: bool, key: Option<&str>) -> Result<Option<Value>> {
        match value {
            // The logic here is that essentially any object embedded in
            // another object that had a `type` is actually an API resource of
            // a different type that's been included in the response. These
            // other resources must be updated from their proper endpoints,
            // and therefore they are not included when serializing even if
            // they've been modified.
            //
            // There are _some_ known exceptions though.
            Value::Null => Ok(Some(Value::from(""))),
            Value::Object(o) if o.is_api_resource() && !o.save_with_parent => {
                if !unsaved {
                    return Ok(None);
                }
                if o.isset("id") {
                    return Ok(Some(value.clone()));
                }
                Err(Error::invalid_argument(format!(
                    "Cannot save property `{}` containing an API resource of type {}. It doesn't appear to be persisted and is not marked as `saveWithParent`.",
                    key.unwrap_or(""),
                    o.class_name()
                )))
            }
            Value::Array(_) | Value::Map(_) => {
                if value.is_list() {
                    let mut update = Vec::new();
                    for v in entries_of(value) {
                        update.push(self.serialize_params_value(v, None, true, force, None)?.unwrap_or(Value::Null));
                    }
                    let update = Value::Array(update);
                    // This prevents an array that's unchanged from being
                    // resent.
                    let serialized_original = match original {
                        Some(o) => self.serialize_params_value(o, None, true, force, key)?,
                        None => Some(Value::from("")),
                    };
                    if serialized_original.as_ref() != Some(&update) {
                        return Ok(Some(update));
                    }
                    Ok(None)
                } else {
                    match util::convert_to_stripe_object(value.clone(), &self.opts, "v1", false) {
                        Value::Object(o) => Ok(Some(o.serialize_parameters(false)?)),
                        other => Ok(Some(other)),
                    }
                }
            }
            Value::Object(o) => {
                let mut update = match o.serialize_parameters(force)? {
                    Value::Map(m) => m,
                    _ => Map::new(),
                };
                if let (Some(original), true, Some(key)) = (original, unsaved, key) {
                    if original.is_truthy() && ADDITIVE_PARAMS.contains(&key) {
                        let mut merged = match Self::empty_values(original)? {
                            Value::Map(m) => m,
                            _ => Map::new(),
                        };
                        for (k, v) in update {
                            merged.insert(k, v);
                        }
                        update = merged;
                    }
                }
                Ok(Some(Value::Map(update)))
            }
            other => Ok(Some(other.clone())),
        }
    }

    /// Returns a map with every key of the given array/object mapped to an
    /// empty string. Useful for clearing a hash in an update request.
    pub fn empty_values(obj: &Value) -> Result<Value> {
        let keys: Vec<String> = match obj {
            Value::Map(m) => m.keys().cloned().collect(),
            Value::Array(a) => (0..a.len()).map(|i| i.to_string()).collect(),
            Value::Object(o) => o.values.keys().cloned().collect(),
            other => return Err(Error::invalid_argument(format!("empty_values got unexpected object type: {}", other.type_name()))),
        };
        Ok(Value::Map(keys.into_iter().map(|k| (k, Value::from(""))).collect()))
    }

    // -- conversion -----------------------------------------------------------

    /// Returns an associative array with the key and values composing the
    /// Stripe object. Keys starting with `_` are skipped.
    pub fn to_array(&self) -> Value {
        let mut acc = Map::new();
        for (k, v) in &self.values {
            if k.starts_with('_') {
                continue;
            }
            acc.insert(k.clone(), v.to_plain());
        }
        Value::Map(acc)
    }

    /// Returns a pretty JSON representation of the Stripe object (PHP's
    /// `json_encode(..., JSON_PRETTY_PRINT)` format).
    pub fn to_json(&self) -> String {
        php_json::encode_pretty(&self.to_array())
    }

    /// Port of `jsonSerialize()`.
    pub fn json_serialize(&self) -> Value {
        self.to_array()
    }

    /// Sets all keys within the StripeObject as unsaved so that they will be
    /// included with an update when `serialize_parameters` is called. This
    /// method is also recursive, so any StripeObjects contained as values or
    /// which are values in a tenant array are also marked as dirty.
    pub fn dirty(&mut self) {
        self.unsaved_values = self.values.keys().cloned().collect();
        for v in self.values.values_mut() {
            dirty_value(v);
        }
    }

    /// Produces a deep copy of the given value. Like in PHP, nested
    /// `StripeObject`s are rebuilt with `constructFrom` (same class, copied
    /// options), so the copies carry no unsaved or transient state.
    pub fn deep_copy(obj: &Value) -> Value {
        match obj {
            Value::Array(a) => Value::Array(a.iter().map(Self::deep_copy).collect()),
            Value::Map(m) => Value::Map(m.iter().map(|(k, v)| (k.clone(), Self::deep_copy(v))).collect()),
            Value::Object(o) => {
                let values: Map = o.values.iter().map(|(k, v)| (k.clone(), Self::deep_copy(v))).collect();
                Value::from(Self::construct_from_class(o.class, Value::Map(values), o.opts.clone(), "v1"))
            }
            other => other.clone(),
        }
    }

    /// The last response from the Stripe API.
    pub fn get_last_response(&self) -> Option<&ApiResponse> {
        self.last_response.as_deref()
    }

    /// Sets the last response from the Stripe API.
    pub fn set_last_response(&mut self, resp: impl Into<Option<ApiResponse>>) {
        self.last_response = resp.into().map(Arc::new);
    }

    pub(crate) fn set_last_response_arc(&mut self, resp: Arc<ApiResponse>) {
        self.last_response = Some(resp);
    }

    /// Indicates whether or not the resource has been deleted on the server.
    /// Note that some, but not all, resources can indicate whether they have
    /// been deleted.
    pub fn is_deleted(&self) -> bool {
        match self.values.get("deleted") {
            Some(Value::Null) | None => false,
            Some(v) => v.is_truthy(),
        }
    }
}

fn entries_of(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Map(m) => m.values().collect(),
        _ => vec![],
    }
}

fn dirty_value(value: &mut Value) {
    match value {
        Value::Array(a) => a.iter_mut().for_each(dirty_value),
        Value::Map(m) => m.values_mut().for_each(dirty_value),
        Value::Object(o) => o.dirty(),
        _ => {}
    }
}

fn strip_keys(value: &mut Value) {
    match value {
        Value::Array(a) => a.iter_mut().for_each(strip_keys),
        Value::Map(m) => m.values_mut().for_each(strip_keys),
        Value::Object(o) => o.strip_api_keys_for_serialization(),
        _ => {}
    }
}

fn reattach_value(value: &mut Value, api_key: &str) {
    match value {
        Value::Array(a) => a.iter_mut().for_each(|v| reattach_value(v, api_key)),
        Value::Map(m) => m.values_mut().for_each(|v| reattach_value(v, api_key)),
        Value::Object(o) => o.reattach(api_key),
        _ => {}
    }
}

impl fmt::Display for StripeObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} JSON: {}", self.class_name(), self.to_json())
    }
}

impl fmt::Debug for StripeObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ", self.class_name())?;
        f.debug_map().entries(self.values.iter()).finish()
    }
}

impl PartialEq for StripeObject {
    fn eq(&self, other: &StripeObject) -> bool {
        self.class.name == other.class.name && self.to_array() == other.to_array()
    }
}

impl std::ops::Index<&str> for StripeObject {
    type Output = Value;
    fn index(&self, key: &str) -> &Value {
        self.values.get(key).unwrap_or(&NULL)
    }
}

/// Declares a typed wrapper around [`StripeObject`].
#[macro_export]
macro_rules! stripe_class {
    ($(#[$attr:meta])* $name:ident, $class:expr) => {
        $(#[$attr])*
        #[derive(Clone, PartialEq)]
        #[repr(transparent)]
        pub struct $name(pub(crate) $crate::StripeObject);

        impl $crate::StripeClass for $name {
            const CLASS: &'static $crate::ClassMeta = $class;
            fn from_object(object: $crate::StripeObject) -> Self {
                $name(object)
            }
            fn as_object(&self) -> &$crate::StripeObject {
                &self.0
            }
            fn as_object_mut(&mut self) -> &mut $crate::StripeObject {
                &mut self.0
            }
            fn into_object(self) -> $crate::StripeObject {
                self.0
            }
        }
        // SAFETY: `$name` is a `#[repr(transparent)]` wrapper around
        // `StripeObject` (declared just above).
        unsafe impl $crate::stripe_object::TransparentClass for $name {}
        impl ::std::ops::Deref for $name {
            type Target = $crate::StripeObject;
            fn deref(&self) -> &$crate::StripeObject {
                &self.0
            }
        }
        impl ::std::ops::DerefMut for $name {
            fn deref_mut(&mut self) -> &mut $crate::StripeObject {
                &mut self.0
            }
        }
        impl From<$name> for $crate::StripeObject {
            fn from(v: $name) -> $crate::StripeObject {
                v.0
            }
        }
        impl From<$name> for $crate::Value {
            fn from(v: $name) -> $crate::Value {
                $crate::Value::from(v.0)
            }
        }
        impl From<&$name> for $crate::Value {
            fn from(v: &$name) -> $crate::Value {
                $crate::Value::from(v.0.clone())
            }
        }
        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Debug::fmt(&self.0, f)
            }
        }
        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Display::fmt(&self.0, f)
            }
        }
    };
}
