//! Class lookup: the port of `Stripe\Util\ObjectTypes` and
//! `Stripe\Util\EventTypes`, plus accessors for the hand-written classes the
//! core needs to know about.

use crate::stripe_object::ClassMeta;

/// `ObjectTypes::mapping`: v1 `object` name to class.
pub fn lookup(object_name: &str) -> Option<&'static ClassMeta> {
    crate::generated::object_types::mapping(object_name)
}

/// `ObjectTypes::v2Mapping`: v2 `object` name to class.
pub fn lookup_v2(object_name: &str) -> Option<&'static ClassMeta> {
    crate::generated::object_types::v2_mapping(object_name).or_else(|| match object_name {
        // Hand-written class; kept here so that it resolves whether or not
        // the generated map lists it.
        "v2.search_result" => Some(&crate::v2::search_result::V2_SEARCH_RESULT),
        _ => None,
    })
}

/// `EventTypes::v2EventMapping`: v2 event `type` to class.
pub fn lookup_v2_event(event_type: &str) -> Option<&'static ClassMeta> {
    crate::generated::object_types::v2_event_mapping(event_type)
}

pub fn collection_class() -> &'static ClassMeta {
    &crate::collection::COLLECTION
}
pub fn search_result_class() -> &'static ClassMeta {
    &crate::search_result::SEARCH_RESULT
}
pub fn v2_collection_class() -> &'static ClassMeta {
    &crate::v2::collection::V2_COLLECTION
}
pub fn v2_deleted_object_class() -> &'static ClassMeta {
    &crate::v2::deleted_object::V2_DELETED_OBJECT
}
pub fn v2_event_class() -> &'static ClassMeta {
    crate::generated::object_types::v2_core_event_class()
}
pub fn error_object_class() -> &'static ClassMeta {
    &crate::error_object::ERROR_OBJECT
}
pub fn oauth_error_object_class() -> &'static ClassMeta {
    &crate::error_object::OAUTH_ERROR_OBJECT
}
