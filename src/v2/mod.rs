//! Port of the `Stripe\V2` namespace (hand-written parts).

pub mod collection;
pub mod deleted_object;
pub mod event_notification;
pub mod search_result;

pub use collection::Collection;
pub use deleted_object::DeletedObject;
pub use search_result::SearchResult;

// The generated classes of the `Stripe\V2` namespace (`v2::core::Event`, ...).
pub use crate::generated::resources::v2::*;
