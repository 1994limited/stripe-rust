//! Port of `Stripe\SearchResult`. (Minimal: the full port adds pagination.)

use crate::stripe_object::{ClassMeta, StripeClass, StripeObject};
use std::marker::PhantomData;

/// Class of `Stripe\SearchResult`.
pub static SEARCH_RESULT: ClassMeta = ClassMeta { name: "stripe::SearchResult", object_name: Some("search_result"), parents: &["stripe::StripeObject"], ..ClassMeta::DEFAULT };

/// A page of search results of `T` returned by the API.
#[repr(transparent)]
pub struct SearchResult<T = StripeObject>(pub(crate) StripeObject, PhantomData<fn() -> T>);

impl<T> StripeClass for SearchResult<T> {
    const CLASS: &'static ClassMeta = &SEARCH_RESULT;
    fn from_object(object: StripeObject) -> Self {
        SearchResult(object, PhantomData)
    }
    fn as_object(&self) -> &StripeObject {
        &self.0
    }
    fn as_object_mut(&mut self) -> &mut StripeObject {
        &mut self.0
    }
    fn into_object(self) -> StripeObject {
        self.0
    }
}
impl<T> Clone for SearchResult<T> {
    fn clone(&self) -> Self {
        SearchResult(self.0.clone(), PhantomData)
    }
}
impl<T> std::ops::Deref for SearchResult<T> {
    type Target = StripeObject;
    fn deref(&self) -> &StripeObject {
        &self.0
    }
}
impl<T> std::ops::DerefMut for SearchResult<T> {
    fn deref_mut(&mut self) -> &mut StripeObject {
        &mut self.0
    }
}
impl<T> std::fmt::Debug for SearchResult<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}
impl<T> From<SearchResult<T>> for StripeObject {
    fn from(c: SearchResult<T>) -> StripeObject {
        c.0
    }
}
