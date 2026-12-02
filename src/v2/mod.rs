//! Port of the `Stripe\V2` namespace (hand-written parts).

pub mod collection;
pub mod deleted_object;

pub use collection::Collection;
pub use deleted_object::DeletedObject;
