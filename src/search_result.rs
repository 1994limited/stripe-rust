//! Port of `Stripe\SearchResult`.
//!
//! Search results are similar to (but not the same as) list results: they
//! are paged with an opaque `next_page` token instead of object IDs, and can
//! only be walked forwards.

use crate::api_resource;
use crate::collection::{array_merge, expect_class, extract_path_and_update_params, item_into, list_class, map_or_empty};
use crate::error::Result;
use crate::stripe_object::{ClassMeta, StripeClass, StripeObject, TransparentClass};
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::util;
use crate::value::{Map, Value};

/// Class of `Stripe\SearchResult`.
pub static SEARCH_RESULT: ClassMeta = ClassMeta { name: "stripe::SearchResult", object_name: Some("search_result"), parents: &["stripe::StripeObject"], ..ClassMeta::DEFAULT };

list_class!(
    /// A page of search results of `T` returned by the API.
    SearchResult, &SEARCH_RESULT, offset_get: "SearchResult", "Search"
);

impl<T> SearchResult<T> {
    /// Port of `SearchResult::baseUrl()`.
    pub fn base_url() -> String {
        api_resource::base_url(&SEARCH_RESULT)
    }

    /// Port of `SearchResult::emptySearchResult($opts)`.
    pub fn empty_search_result(opts: impl Into<Opts>) -> Self {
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

    /// Port of `all($params, $opts)`: searches from this result's `url`.
    pub async fn all(&mut self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<SearchResult<T>> {
        let params = params.into();
        api_resource::validate_params(&params)?;
        let (url, params) = self.extract_path_and_update_params(params)?;

        let (response, opts) = api_resource::instance_request(&mut self.0, "get", &url, params.clone(), opts, &[], "v1").await?;
        let mut obj = expect_class(util::convert_to_stripe_object(response, &opts, "v1", false), &SEARCH_RESULT)?;
        obj.set_filters(params);

        Ok(SearchResult::from_object(obj))
    }

    /// Port of `nextPage($params, $opts)`: the next page of results, or an
    /// empty search result when there is none.
    ///
    /// This method will try to respect the limit of the current page. If
    /// none was given, the default limit will be fetched again.
    pub async fn next_page(&mut self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<SearchResult<T>> {
        let (params, opts) = (params.into(), opts.into());
        if !self.0["has_more"].is_truthy() {
            return Ok(Self::empty_search_result(RequestOptions::parse(opts, false)?));
        }
        api_resource::validate_params(&params)?;

        let params = array_merge([map_or_empty(self.0.get_filters()), Map::from_iter([("page".to_string(), self.0["next_page"].clone())]), map_or_empty(&params)]);

        self.all(Value::Map(params), opts).await
    }

    /// Port of `autoPagingIterator()`: a pager over all the results of this
    /// search, fetching the following pages lazily as needed.
    ///
    /// The pager works on a copy of this page; see
    /// [`SearchResult::into_auto_paging_iterator`] to avoid the copy.
    pub fn auto_paging_iterator(&self) -> AutoPagingIterator<T> {
        self.clone().into_auto_paging_iterator()
    }

    /// Like [`SearchResult::auto_paging_iterator`], consuming the first page.
    pub fn into_auto_paging_iterator(self) -> AutoPagingIterator<T> {
        AutoPagingIterator { page: self, index: 0, done: false }
    }
}

impl<T: TransparentClass> SearchResult<T> {
    /// Port of `first()`: the first item of the page, if any.
    pub fn first(&self) -> Option<&T> {
        self.data().first().and_then(Value::as_object).map(T::from_object_ref)
    }

    /// Port of `last()`: the last item of the page, if any.
    pub fn last(&self) -> Option<&T> {
        self.data().last().and_then(Value::as_object).map(T::from_object_ref)
    }
}

/// The port of the generator returned by `SearchResult::autoPagingIterator()`.
/// See [`crate::collection::AutoPagingIterator`] for how PHP generators map
/// to this pager.
pub struct AutoPagingIterator<T = StripeObject> {
    page: SearchResult<T>,
    index: usize,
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
                    let i = self.index;
                    self.index += 1;
                    if let Some(item) = item_into(data[i].clone()) {
                        return Ok(Some(item));
                    }
                }
            }
            match self.page.next_page((), ()).await {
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

    /// The port of `iterator_to_array($result->autoPagingIterator())`:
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
