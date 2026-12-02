//! Port of `Stripe\V2\DeletedObject`.

use crate::stripe_object::ClassMeta;

/// Class of `Stripe\V2\DeletedObject`.
pub static V2_DELETED_OBJECT: ClassMeta =
    ClassMeta { name: "stripe::v2::DeletedObject", object_name: Some(""), parents: &["stripe::ApiResource", "stripe::StripeObject"], is_api_resource: true, ..ClassMeta::DEFAULT };

crate::stripe_class!(
    /// The response of a v2 delete request.
    DeletedObject,
    &V2_DELETED_OBJECT
);
