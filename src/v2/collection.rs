//! Port of `Stripe\V2\Collection`. (Minimal: the full port adds pagination.)

use crate::stripe_object::{ClassMeta, StripeClass, StripeObject};
use std::marker::PhantomData;

/// Class of `Stripe\Collection`.
pub static V2_COLLECTION: ClassMeta = ClassMeta { name: "stripe::v2::Collection", object_name: Some("list"), parents: &["stripe::StripeObject"], ..ClassMeta::DEFAULT };

/// A list of `T` returned by the API.
#[repr(transparent)]
pub struct Collection<T = StripeObject>(pub(crate) StripeObject, PhantomData<fn() -> T>);

impl<T> StripeClass for Collection<T> {
    const CLASS: &'static ClassMeta = &V2_COLLECTION;
    fn from_object(object: StripeObject) -> Self {
        Collection(object, PhantomData)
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
impl<T> Clone for Collection<T> {
    fn clone(&self) -> Self {
        Collection(self.0.clone(), PhantomData)
    }
}
impl<T> std::ops::Deref for Collection<T> {
    type Target = StripeObject;
    fn deref(&self) -> &StripeObject {
        &self.0
    }
}
impl<T> std::ops::DerefMut for Collection<T> {
    fn deref_mut(&mut self) -> &mut StripeObject {
        &mut self.0
    }
}
impl<T> std::fmt::Debug for Collection<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}
impl<T> From<Collection<T>> for StripeObject {
    fn from(c: Collection<T>) -> StripeObject {
        c.0
    }
}
