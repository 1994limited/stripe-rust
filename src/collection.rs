//! Port of `Stripe\Collection`.

use crate::api_resource;
use crate::error::{Error, Result};
use crate::stripe_object::{ClassMeta, StripeClass, StripeObject, TransparentClass};
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::util;
use crate::value::{Map, Value};
use std::marker::PhantomData;

/// Class of `Stripe\Collection`.
pub static COLLECTION: ClassMeta = ClassMeta { name: "stripe::Collection", object_name: Some("list"), parents: &["stripe::StripeObject"], ..ClassMeta::DEFAULT };

/// Declares one of the list-like classes (`Collection`, `SearchResult` and
/// their v2 counterparts): a `#[repr(transparent)]` generic wrapper around
/// [`StripeObject`] plus everything these PHP classes share: `count()`, the
/// iterators and (where PHP overrides it) the `offsetGet` guard.
macro_rules! list_class {
    (
        $(#[$attr:meta])*
        $name:ident, $class:expr $(, offset_get: $label:literal, $calls:literal)?
    ) => {
        $(#[$attr])*
        #[repr(transparent)]
        pub struct $name<T = $crate::StripeObject>(pub(crate) $crate::StripeObject, ::std::marker::PhantomData<fn() -> T>);

        impl<T> $crate::StripeClass for $name<T> {
            const CLASS: &'static $crate::ClassMeta = $class;
            fn from_object(object: $crate::StripeObject) -> Self {
                $name(object, ::std::marker::PhantomData)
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
        // SAFETY: `#[repr(transparent)]` over `StripeObject`; the only other
        // field is a zero-sized `PhantomData`.
        unsafe impl<T> $crate::stripe_object::TransparentClass for $name<T> {}
        impl<T> Clone for $name<T> {
            fn clone(&self) -> Self {
                $name(self.0.clone(), ::std::marker::PhantomData)
            }
        }
        impl<T> PartialEq for $name<T> {
            fn eq(&self, other: &Self) -> bool {
                self.0 == other.0
            }
        }
        impl<T> ::std::ops::Deref for $name<T> {
            type Target = $crate::StripeObject;
            fn deref(&self) -> &$crate::StripeObject {
                &self.0
            }
        }
        impl<T> ::std::ops::DerefMut for $name<T> {
            fn deref_mut(&mut self) -> &mut $crate::StripeObject {
                &mut self.0
            }
        }
        impl<T> ::std::fmt::Debug for $name<T> {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Debug::fmt(&self.0, f)
            }
        }
        impl<T> ::std::fmt::Display for $name<T> {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Display::fmt(&self.0, f)
            }
        }
        impl<T> From<$name<T>> for $crate::StripeObject {
            fn from(c: $name<T>) -> $crate::StripeObject {
                c.0
            }
        }
        impl<T> From<$name<T>> for $crate::Value {
            fn from(c: $name<T>) -> $crate::Value {
                $crate::Value::from(c.0)
            }
        }

        impl<T> $name<T> {
            /// The raw `data` array (`$this->data`): untyped access to the
            /// elements of this page. Empty when `data` is missing or is not
            /// a list.
            pub fn data(&self) -> &[$crate::Value] {
                $crate::collection::data_of(&self.0)
            }

            /// Port of `count()`: the number of elements in `data`.
            pub fn count(&self) -> usize {
                self.data().len()
            }

            /// Untyped iteration over the objects in `data`.
            pub fn objects(&self) -> impl DoubleEndedIterator<Item = &$crate::StripeObject> {
                $crate::collection::Objects { inner: self.data().iter() }
            }

            /// Re-types the elements of this list without touching the data.
            pub fn cast_items<U>(self) -> $name<U> {
                $name(self.0, ::std::marker::PhantomData)
            }

            $(
                /// Port of `offsetGet($k)`: these types only support string
                /// keys. A string key returns the attribute (`Null` when
                /// absent); anything else is an `InvalidArgument` error with
                /// stripe-php's hint about `->data[$k]`.
                pub fn offset_get(&self, k: impl Into<$crate::Value>) -> $crate::Result<&$crate::Value> {
                    match k.into() {
                        $crate::Value::String(k) => Ok(&self.0[k.as_str()]),
                        k => Err($crate::Error::invalid_argument(format!(
                            "You tried to access the {k} index, but {} types only support string keys. (HINT: {} calls return an object with a `data` (which is the data array). You likely want to call ->data[{k}])",
                            $label, $calls
                        ))),
                    }
                }
            )?
        }

        impl<T: $crate::stripe_object::TransparentClass> $name<T> {
            /// Port of `getIterator()`: iterates over the elements of `data`
            /// as `&T`. (Elements that are not objects cannot be viewed as
            /// `T` and are skipped; use `data()` to see everything.)
            pub fn iter(&self) -> $crate::collection::Iter<'_, T> {
                $crate::collection::Iter::new(self.data())
            }
        }

        impl<'a, T: $crate::stripe_object::TransparentClass> IntoIterator for &'a $name<T> {
            type Item = &'a T;
            type IntoIter = $crate::collection::Iter<'a, T>;
            fn into_iter(self) -> Self::IntoIter {
                self.iter()
            }
        }

        impl<T: $crate::StripeClass> IntoIterator for $name<T> {
            type Item = T;
            type IntoIter = $crate::collection::IntoIter<T>;
            /// Consumes the list and yields its elements as `T` (the port of
            /// `iterator_to_array($collection)` when collected).
            fn into_iter(mut self) -> Self::IntoIter {
                let data = match self.0.get_mut("data").map(::std::mem::take) {
                    Some($crate::Value::Array(a)) => a,
                    _ => Vec::new(),
                };
                $crate::collection::IntoIter::new(data)
            }
        }
    };
}
pub(crate) use list_class;

list_class!(
    /// A list of `T` returned by the API.
    Collection, &COLLECTION, offset_get: "Collection", "List"
);

/// `$obj->data` as a slice.
pub(crate) fn data_of(obj: &StripeObject) -> &[Value] {
    match obj.get("data") {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

/// Converts one element of `data` into `T`.
pub(crate) fn item_into<T: StripeClass>(v: Value) -> Option<T> {
    match v {
        Value::Object(o) => Some(T::from_object(*o)),
        _ => None,
    }
}

/// Untyped iterator over the objects of a `data` array.
pub(crate) struct Objects<'a> {
    pub(crate) inner: std::slice::Iter<'a, Value>,
}
impl<'a> Iterator for Objects<'a> {
    type Item = &'a StripeObject;
    fn next(&mut self) -> Option<&'a StripeObject> {
        self.inner.by_ref().find_map(Value::as_object)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, self.inner.size_hint().1)
    }
}
impl DoubleEndedIterator for Objects<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.by_ref().rev().find_map(Value::as_object)
    }
}

/// Borrowing iterator over a list's `data`, yielding `&T`
/// (the port of `getIterator()`; reversible, see `get_reverse_iterator()`).
pub struct Iter<'a, T> {
    inner: std::slice::Iter<'a, Value>,
    _t: PhantomData<fn() -> &'a T>,
}
impl<'a, T> Iter<'a, T> {
    pub(crate) fn new(data: &'a [Value]) -> Self {
        Iter { inner: data.iter(), _t: PhantomData }
    }
}
impl<T> Clone for Iter<'_, T> {
    fn clone(&self) -> Self {
        Iter { inner: self.inner.clone(), _t: PhantomData }
    }
}
impl<'a, T: TransparentClass + 'a> Iterator for Iter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<&'a T> {
        self.inner.by_ref().find_map(Value::as_object).map(T::from_object_ref)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, self.inner.size_hint().1)
    }
}
impl<'a, T: TransparentClass + 'a> DoubleEndedIterator for Iter<'a, T> {
    fn next_back(&mut self) -> Option<&'a T> {
        self.inner.by_ref().rev().find_map(Value::as_object).map(T::from_object_ref)
    }
}

/// Owning iterator over a list's `data`, yielding `T`.
pub struct IntoIter<T> {
    inner: std::vec::IntoIter<Value>,
    _t: PhantomData<fn() -> T>,
}
impl<T> IntoIter<T> {
    pub(crate) fn new(data: Vec<Value>) -> Self {
        IntoIter { inner: data.into_iter(), _t: PhantomData }
    }
}
impl<T: StripeClass> Iterator for IntoIter<T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        self.inner.by_ref().find_map(item_into)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, self.inner.size_hint().1)
    }
}
impl<T: StripeClass> DoubleEndedIterator for IntoIter<T> {
    fn next_back(&mut self) -> Option<T> {
        self.inner.by_ref().rev().find_map(item_into)
    }
}

/// PHP `$filters ?: []` / `$params ?: []` as a map.
pub(crate) fn map_or_empty(v: &Value) -> Map {
    match v {
        Value::Map(m) => m.clone(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        Value::Object(o) => match o.to_array() {
            Value::Map(m) => m,
            _ => Map::new(),
        },
        _ => Map::new(),
    }
}

/// PHP `array_merge` for string-keyed arrays: later values win, keys keep the
/// position of their first occurrence.
pub(crate) fn array_merge(parts: impl IntoIterator<Item = Map>) -> Map {
    let mut out = Map::new();
    for part in parts {
        for (k, v) in part {
            out.insert(k, v);
        }
    }
    out
}

/// The `path` and `query` components PHP's `parse_url` reports. `None` is
/// `parse_url() === false`.
pub(crate) fn parse_url(url: &str) -> Option<(Option<String>, Option<String>)> {
    let without_fragment = url.split('#').next().unwrap_or("");
    let (before_query, query) = match without_fragment.split_once('?') {
        Some((b, q)) => (b, Some(q.to_string())),
        None => (without_fragment, None),
    };
    let mut rest = before_query;
    let mut has_authority = false;
    if let Some(idx) = rest.find("://") {
        let scheme = &rest[..idx];
        if !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
            rest = &rest[idx + 3..];
            has_authority = true;
        }
    } else if let Some(stripped) = rest.strip_prefix("//") {
        rest = stripped;
        has_authority = true;
    }
    let path = if has_authority {
        match rest.find('/') {
            Some(0) => return None, // `http:///x`, `//`: seriously malformed
            Some(i) => Some(rest[i..].to_string()),
            None if rest.is_empty() => return None,
            None => None,
        }
    } else {
        // PHP 8 reports an empty path for the empty string.
        Some(rest.to_string())
    };
    Some((path, query))
}

fn php_urldecode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit) && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit) => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'%'));
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    util::utf8_bytes(&out)
}

/// Port of PHP's `parse_str`: decodes a query string into a (possibly
/// nested) array. Values are strings, as in PHP.
pub(crate) fn parse_str(query: &str) -> Map {
    fn insert(map: &mut Map, key: &str, subkeys: &[String], value: Value) {
        match subkeys.split_first() {
            None => {
                map.insert(key.to_string(), value);
            }
            Some((sub, rest)) => {
                let entry = map.entry(key.to_string()).or_insert_with(|| Value::Map(Map::new()));
                if !matches!(entry, Value::Map(_)) {
                    *entry = Value::Map(Map::new());
                }
                if let Value::Map(inner) = entry {
                    let sub = if sub.is_empty() {
                        // `a[]=`: append with the next integer key.
                        let next = inner.keys().filter_map(|k| k.parse::<i64>().ok()).max().map_or(0, |m| m + 1);
                        next.to_string()
                    } else {
                        sub.clone()
                    };
                    insert(inner, &sub, rest, value);
                }
            }
        }
    }

    // Maps with keys 0..n-1 are PHP lists.
    fn normalize(v: Value) -> Value {
        match v {
            Value::Map(m) => {
                let m: Map = m.into_iter().map(|(k, v)| (k, normalize(v))).collect();
                if !m.is_empty() && m.keys().enumerate().all(|(i, k)| *k == i.to_string()) { Value::Array(m.into_values().collect()) } else { Value::Map(m) }
            }
            other => other,
        }
    }

    let mut out = Map::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = php_urldecode(raw_key);
        let value = Value::String(php_urldecode(raw_value));
        let key = key.trim_start_matches(' ');
        if key.is_empty() || key.starts_with('[') {
            continue;
        }
        // Split `name[a][b]` into `name` and its sub-keys.
        let (name, mut tail) = match key.find('[') {
            Some(i) => (&key[..i], &key[i..]),
            None => (key, ""),
        };
        let mut subkeys = Vec::new();
        let mut name = name.to_string();
        while let Some(stripped) = tail.strip_prefix('[') {
            match stripped.find(']') {
                Some(end) => {
                    subkeys.push(stripped[..end].to_string());
                    tail = &stripped[end + 1..];
                }
                None => {
                    // An unterminated bracket is part of the name in PHP.
                    if subkeys.is_empty() {
                        name.push('_');
                        name.push_str(stripped);
                    }
                    break;
                }
            }
        }
        let name = name.replace(['.', ' '], "_");
        insert(&mut out, &name, &subkeys, value);
    }
    out.into_iter().map(|(k, v)| (k, normalize(v))).collect()
}

/// Port of the private `extractPathAndUpdateParams($params)`: splits the
/// list's `url` into its path and merges any query parameters it carries into
/// `params`.
pub(crate) fn extract_path_and_update_params(url: &Value, params: Value) -> Result<(String, Value)> {
    let url = url.to_php_string();
    let (path, query) = match parse_url(&url) {
        None => return Err(Error::unexpected_value("Could not parse list url into parts: ")),
        // PHP interpolates the `parse_url` result (an array) here.
        Some((None, _)) => return Err(Error::unexpected_value("Could not parse list url into parts: Array")),
        Some((Some(path), query)) => (path, query),
    };
    let params = match query {
        // If the URL contains a query param, parse it out into `params` so
        // they don't interact weirdly with each other.
        Some(query) => Value::Map(array_merge([map_or_empty(&params), parse_str(&query)])),
        None => params,
    };
    Ok((path, params))
}

/// Port of `'Expected type X, got "Y" instead.'` for a converted response.
pub(crate) fn expect_class(converted: Value, class: &'static ClassMeta) -> Result<StripeObject> {
    match converted {
        Value::Object(o) if o.class().is_a(class) => Ok(*o),
        Value::Object(o) => Err(Error::unexpected_value(format!("Expected type {}, got \"{}\" instead.", class.name, o.class_name()))),
        other => Err(Error::unexpected_value(format!("Expected type {}, got \"{}\" instead.", class.name, other.type_name()))),
    }
}

/// Converts the JSON of a response into `T` (PHP returns whatever
/// `convertToStripeObject` produced; a non-object response becomes an empty
/// object here, as in [`api_resource::object_from_response`]).
fn object_from_json<T: StripeClass>(json: Value, opts: &RequestOptions) -> T {
    match util::convert_to_stripe_object(json, opts, "v1", false) {
        Value::Object(o) => T::from_object(*o),
        _ => T::from_object(StripeObject::new()),
    }
}

impl<T> Collection<T> {
    /// Port of `Collection::baseUrl()`.
    pub fn base_url() -> String {
        api_resource::base_url(&COLLECTION)
    }

    /// Port of `Collection::emptyCollection($opts)`.
    pub fn empty_collection(opts: impl Into<Opts>) -> Self {
        Self::construct_from(Value::Map(Map::from_iter([("data".to_string(), Value::Array(vec![]))])), opts)
    }

    /// Port of `isEmpty()`: whether the page has no items.
    pub fn is_empty(&self) -> bool {
        !self.0["data"].is_truthy()
    }

    /// Port of the private `extractPathAndUpdateParams($params)`.
    pub fn extract_path_and_update_params(&self, params: impl Into<Value>) -> Result<(String, Value)> {
        extract_path_and_update_params(&self.0["url"], params.into())
    }

    /// Port of `all($params, $opts)`: lists from this collection's `url`.
    pub async fn all(&mut self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<Collection<T>> {
        let params = params.into();
        api_resource::validate_params(&params)?;
        let (url, params) = self.extract_path_and_update_params(params)?;

        let (response, opts) = api_resource::instance_request(&mut self.0, "get", &url, params.clone(), opts, &[], "v1").await?;
        let mut obj = expect_class(util::convert_to_stripe_object(response, &opts, "v1", false), &COLLECTION)?;
        obj.set_filters(params);

        Ok(Collection::from_object(obj))
    }

    /// Port of `nextPage($params, $opts)`: the next page in the resource
    /// list, or an empty collection when there is none.
    ///
    /// This method will try to respect the limit of the current page. If
    /// none was given, the default limit will be fetched again.
    pub async fn next_page(&mut self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<Collection<T>> {
        let (params, opts) = (params.into(), opts.into());
        if !self.0["has_more"].is_truthy() {
            return Self::empty_with_opts(opts);
        }
        api_resource::validate_params(&params)?;

        let last_id = self.data().last().map_or(Value::Null, |v| v["id"].clone());

        let params = array_merge([map_or_empty(self.0.get_filters()), Map::from_iter([("starting_after".to_string(), last_id)]), map_or_empty(&params)]);

        self.all(Value::Map(params), opts).await
    }

    /// Port of `previousPage($params, $opts)`: the previous page in the
    /// resource list, or an empty collection when there is none.
    ///
    /// This method will try to respect the limit of the current page. If
    /// none was given, the default limit will be fetched again.
    pub async fn previous_page(&mut self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<Collection<T>> {
        let (params, opts) = (params.into(), opts.into());
        if !self.0["has_more"].is_truthy() {
            return Self::empty_with_opts(opts);
        }
        api_resource::validate_params(&params)?;

        let first_id = self.data().first().map_or(Value::Null, |v| v["id"].clone());

        let params = array_merge([map_or_empty(self.0.get_filters()), Map::from_iter([("ending_before".to_string(), first_id)]), map_or_empty(&params)]);

        self.all(Value::Map(params), opts).await
    }

    fn empty_with_opts(opts: Opts) -> Result<Self> {
        Ok(Self::empty_collection(RequestOptions::parse(opts, false)?))
    }

    /// Port of `autoPagingIterator()`: a pager over all the items of this
    /// list, fetching the following pages lazily as needed. It pages
    /// backwards (and yields each page in reverse) when the list was fetched
    /// with `ending_before` and without `starting_after`.
    ///
    /// The pager works on a copy of this page; see
    /// [`Collection::into_auto_paging_iterator`] to avoid the copy.
    pub fn auto_paging_iterator(&self) -> AutoPagingIterator<T> {
        self.clone().into_auto_paging_iterator()
    }

    /// Like [`Collection::auto_paging_iterator`], consuming the first page.
    pub fn into_auto_paging_iterator(self) -> AutoPagingIterator<T> {
        let filters = self.0.get_filters();
        let backwards = filters.get("ending_before").is_some() && filters.get("starting_after").is_none();
        AutoPagingIterator { page: self, index: 0, backwards, done: false }
    }
}

impl<T: StripeClass> Collection<T> {
    /// Port of `create($params, $opts)`: posts to this collection's `url`.
    pub async fn create(&mut self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<T> {
        let params = params.into();
        api_resource::validate_params(&params)?;
        let (url, params) = self.extract_path_and_update_params(params)?;

        let (response, opts) = api_resource::instance_request(&mut self.0, "post", &url, params, opts, &[], "v1").await?;

        Ok(object_from_json(response, &opts))
    }

    /// Port of `retrieve($id, $params, $opts)`: fetches `{url}/{id}`.
    pub async fn retrieve(&mut self, id: &str, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<T> {
        let params = params.into();
        api_resource::validate_params(&params)?;
        let (url, params) = self.extract_path_and_update_params(params)?;

        let id = util::utf8(id);
        let extn = util::php_urlencode(&id);
        let (response, opts) = api_resource::instance_request(&mut self.0, "get", &format!("{url}/{extn}"), params, opts, &[], "v1").await?;

        Ok(object_from_json(response, &opts))
    }
}

impl<T: TransparentClass> Collection<T> {
    /// Port of `getReverseIterator()`: iterates over `data` backwards.
    pub fn get_reverse_iterator(&self) -> std::iter::Rev<Iter<'_, T>> {
        self.iter().rev()
    }

    /// Port of `first()`: the first item of the page, if any.
    pub fn first(&self) -> Option<&T> {
        self.data().first().and_then(Value::as_object).map(T::from_object_ref)
    }

    /// Port of `last()`: the last item of the page, if any.
    pub fn last(&self) -> Option<&T> {
        self.data().last().and_then(Value::as_object).map(T::from_object_ref)
    }
}

/// The port of the generator returned by `Collection::autoPagingIterator()`.
///
/// PHP generators are pulled synchronously; here every pull may need a
/// request, so the pager exposes an async [`AutoPagingIterator::next`] (and
/// [`AutoPagingIterator::into_stream`] for `Stream` combinators). Pages are
/// fetched lazily: the request for the following page is only made once every
/// item of the current page has been yielded and another one is asked for.
pub struct AutoPagingIterator<T = StripeObject> {
    page: Collection<T>,
    index: usize,
    backwards: bool,
    done: bool,
}

impl<T: StripeClass> AutoPagingIterator<T> {
    /// The next item, fetching the following page when the current one is
    /// exhausted. `Ok(None)` marks the end. After an error the pager is
    /// finished (like a PHP generator that threw).
    pub async fn next(&mut self) -> Result<Option<T>> {
        loop {
            if self.done {
                return Ok(None);
            }
            {
                let data = self.page.data();
                while self.index < data.len() {
                    let i = if self.backwards { data.len() - 1 - self.index } else { self.index };
                    self.index += 1;
                    if let Some(item) = item_into(data[i].clone()) {
                        return Ok(Some(item));
                    }
                }
            }
            let fetched = if self.backwards { self.page.previous_page((), ()).await } else { self.page.next_page((), ()).await };
            match fetched {
                Ok(page) if page.is_empty() => {
                    self.done = true;
                    return Ok(None);
                }
                Ok(page) => {
                    self.page = page;
                    self.index = 0;
                }
                Err(e) => {
                    self.done = true;
                    return Err(e);
                }
            }
        }
    }

    /// The port of `iterator_to_array($collection->autoPagingIterator())`:
    /// drains the pager into a `Vec`.
    pub async fn to_array(mut self) -> Result<Vec<T>> {
        let mut out = Vec::new();
        while let Some(item) = self.next().await? {
            out.push(item);
        }
        Ok(out)
    }

    /// Adapts the pager into a `Stream` of items.
    pub fn into_stream(self) -> impl futures_util::Stream<Item = Result<T>> {
        futures_util::stream::unfold(self, |mut pager| async move {
            match pager.next().await {
                Ok(Some(item)) => Some((Ok(item), pager)),
                Ok(None) => None,
                Err(e) => Some((Err(e), pager)),
            }
        })
    }
}
