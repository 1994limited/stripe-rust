//! Port of `Stripe\V2\SearchResult`.
//!
//! V2 search endpoints are `POST` requests; the following pages are fetched
//! by replaying the original search body (minus `limit`, which the
//! `next_page_url` already carries) against `next_page_url`.

use crate::api_resource;
use crate::collection::{list_class, map_or_empty};
use crate::stripe_object::ClassMeta;
use crate::v2::collection::{AutoPagingIterator, NextPageRequest};
use crate::value::Value;

/// Class of `Stripe\V2\SearchResult`.
pub static V2_SEARCH_RESULT: ClassMeta = ClassMeta { name: "stripe::v2::SearchResult", object_name: Some("v2.search_result"), parents: &["stripe::StripeObject"], ..ClassMeta::DEFAULT };

list_class!(
    /// A page of v2 search results of `T` returned by the API.
    SearchResult, &V2_SEARCH_RESULT
);

impl<T> SearchResult<T> {
    /// Port of `V2\SearchResult::baseUrl()`.
    pub fn base_url() -> String {
        api_resource::base_url(&V2_SEARCH_RESULT)
    }

    /// Port of `autoPagingIterator()`: a pager over all the results of this
    /// search, following `next_page_url` lazily with `POST` requests that
    /// replay the filters set with `set_filters` (without `limit`).
    pub fn auto_paging_iterator(&self) -> AutoPagingIterator<T> {
        let mut params = map_or_empty(self.0.get_filters());
        params.shift_remove("limit");
        AutoPagingIterator::new(&self.0, NextPageRequest::Post(Value::Map(params)))
    }
}
