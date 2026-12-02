//! Expandable fields.
//!
//! Many API fields hold the ID of another object and can be *expanded* into
//! the full object with the `expand` request parameter. stripe-php documents
//! them as `null|string|\Stripe\Customer`. The generated accessors return
//! `Option<Expandable<'_, Customer>>` for them.

use crate::stripe_object::{StripeObject, TransparentClass};
use crate::typed::View;
use std::fmt;

/// A field that is either an object ID or, when expanded, the object itself.
///
/// ```
/// use stripe::{json, Expandable, StripeClass, Subscription};
///
/// let sub = Subscription::construct_from(json!({"id": "sub_1", "customer": "cus_1"}), ());
/// let customer = sub.customer().unwrap();
/// assert_eq!(customer.id(), "cus_1");
/// assert!(customer.object().is_none());
///
/// let sub = Subscription::construct_from(
///     json!({"id": "sub_1", "customer": {"id": "cus_1", "object": "customer", "email": "a@b.c"}}),
///     (),
/// );
/// let customer = sub.customer().unwrap();
/// assert_eq!(customer.id(), "cus_1");
/// assert_eq!(customer.object().and_then(|c| c.email()), Some("a@b.c"));
/// assert!(matches!(customer, Expandable::Object(_)));
/// ```
///
/// Where stripe-php documents a union of several classes (for example
/// `null|string|Account|BankAccount|Card|Source`), the accessor returns
/// `Expandable<'_, StripeObject>`; use [`Expandable::downcast`] to get at the
/// concrete class.
pub enum Expandable<'a, T> {
    /// The field was not expanded: only the ID is available.
    Id(&'a str),
    /// The field was expanded.
    Object(&'a T),
}

impl<T> Clone for Expandable<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Expandable<'_, T> {}

impl<'a, T: View> Expandable<'a, T> {
    /// The ID of the referenced object, whether or not it was expanded.
    ///
    /// An expanded object always carries its `id` in practice; should it be
    /// missing (or not a string) this returns `""` rather than panicking.
    pub fn id(&self) -> &'a str {
        match *self {
            Expandable::Id(id) => id,
            Expandable::Object(o) => View::stripe_object(o).id().unwrap_or(""),
        }
    }

    /// The expanded object, or `None` when only the ID was returned.
    pub fn object(&self) -> Option<&'a T> {
        match *self {
            Expandable::Id(_) => None,
            Expandable::Object(o) => Some(o),
        }
    }

    /// Whether the field was expanded.
    pub fn is_expanded(&self) -> bool {
        matches!(self, Expandable::Object(_))
    }

    /// The expanded object viewed as `U`, if its runtime class is `U` (or a
    /// subclass of it). This is how a field documented as a union of several
    /// classes is narrowed:
    ///
    /// ```
    /// use stripe::{json, Card, Customer, StripeClass};
    ///
    /// let c = Customer::construct_from(json!({"default_source": {"id": "card_1", "object": "card", "last4": "4242"}}), ());
    /// let source = c.default_source().unwrap();
    /// assert_eq!(source.downcast::<Card>().and_then(|card| card.last4()), Some("4242"));
    /// assert!(source.downcast::<stripe::BankAccount>().is_none());
    /// ```
    pub fn downcast<U: TransparentClass>(&self) -> Option<&'a U> {
        match *self {
            Expandable::Id(_) => None,
            Expandable::Object(o) => {
                let o: &'a StripeObject = View::stripe_object(o);
                o.class().is_a(U::CLASS).then(|| U::from_object_ref(o))
            }
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for Expandable<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expandable::Id(id) => f.debug_tuple("Id").field(id).finish(),
            Expandable::Object(o) => f.debug_tuple("Object").field(o).finish(),
        }
    }
}
