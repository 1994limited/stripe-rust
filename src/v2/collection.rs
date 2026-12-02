//! Port of `Stripe\V2\Collection`.
//!
//! V2 lists are paged with `next_page_url` / `previous_page_url` links
//! instead of cursors.

use crate::api_resource;
use crate::collection::{item_into, list_class};
use crate::error::{Error, Result};
use crate::stripe_object::{ClassMeta, StripeClass, StripeObject, TransparentClass};
use crate::util::util;
use crate::value::Value;
use std::marker::PhantomData;

/// Class of `Stripe\V2\Collection`.
pub static V2_COLLECTION: ClassMeta = ClassMeta { name: "stripe::v2::Collection", object_name: Some("list"), parents: &["stripe::StripeObject"], ..ClassMeta::DEFAULT };

list_class!(
    /// A v2 list of `T` returned by the API.
    Collection, &V2_COLLECTION, offset_get: "V2Collection", "List"
);

impl<T> Collection<T> {
    /// Port of `V2\Collection::baseUrl()`.
    pub fn base_url() -> String {
        api_resource::base_url(&V2_COLLECTION)
    }

    /// Port of `autoPagingIterator()`: a pager over all the items of this
    /// list, following `next_page_url` lazily with `GET` requests.
    pub fn auto_paging_iterator(&self) -> AutoPagingIterator<T> {
        AutoPagingIterator::new(&self.0, NextPageRequest::Get)
    }
}

impl<T: TransparentClass> Collection<T> {
    /// Port of `getReverseIterator()`: iterates over `data` backwards.
    pub fn get_reverse_iterator(&self) -> std::iter::Rev<crate::collection::Iter<'_, T>> {
        self.iter().rev()
    }
}

/// How the following page of a v2 list is requested.
pub(crate) enum NextPageRequest {
    /// `V2\Collection`: `GET next_page_url`.
    Get,
    /// `V2\SearchResult`: `POST next_page_url` replaying the search body.
    Post(Value),
}

/// The port of the generators returned by `V2\Collection::autoPagingIterator()`
/// and `V2\SearchResult::autoPagingIterator()`. See
/// [`crate::collection::AutoPagingIterator`] for how PHP generators map to
/// this pager.
pub struct AutoPagingIterator<T = StripeObject> {
    /// Stands in for `$this` in the generator: it carries the request
    /// options every page is fetched with and receives the last response.
    origin: StripeObject,
    request: NextPageRequest,
    page: std::vec::IntoIter<Value>,
    next_page_url: Value,
    done: bool,
    _t: PhantomData<fn() -> T>,
}

impl<T> AutoPagingIterator<T> {
    pub(crate) fn new(list: &StripeObject, request: NextPageRequest) -> Self {
        let mut origin = StripeObject::empty_with_class(list.class());
        origin.opts = list.opts.clone();
        AutoPagingIterator {
            origin,
            request,
            page: crate::collection::data_of(list).to_vec().into_iter(),
            next_page_url: list["next_page_url"].clone(),
            done: false,
            _t: PhantomData,
        }
    }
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
            if let Some(item) = self.page.by_ref().find_map(item_into) {
                return Ok(Some(item));
            }
            if self.next_page_url.is_null() {
                self.done = true;
                return Ok(None);
            }
            match self.fetch().await {
                Ok(()) => {}
                Err(e) => {
                    self.done = true;
                    return Err(e);
                }
            }
        }
    }

    async fn fetch(&mut self) -> Result<()> {
        let url = self.next_page_url.to_php_string();
        let (method, params) = match &self.request {
            NextPageRequest::Get => ("get", Value::Null),
            NextPageRequest::Post(body) => ("post", body.clone()),
        };
        let (response, opts) = api_resource::instance_request(&mut self.origin, method, &url, params, (), &[], "v2").await?;
        match util::convert_to_stripe_object(response, &opts, "v2", false) {
            Value::Object(mut obj) => {
                self.next_page_url = obj["next_page_url"].clone();
                self.page = match obj.get_mut("data").map(std::mem::take) {
                    Some(Value::Array(data)) => data.into_iter(),
                    _ => Vec::new().into_iter(),
                };
                Ok(())
            }
            other => Err(Error::unexpected_value(format!("Expected a list object, got \"{}\" instead.", other.type_name()))),
        }
    }

    /// The port of `iterator_to_array($list->autoPagingIterator())`: drains
    /// the pager into a `Vec`.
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
