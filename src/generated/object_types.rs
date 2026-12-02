// Placeholder until the generator runs.
use crate::stripe_object::ClassMeta;

pub fn mapping(object_name: &str) -> Option<&'static ClassMeta> {
    match object_name {
        "list" => Some(&crate::collection::COLLECTION),
        "search_result" => Some(&crate::search_result::SEARCH_RESULT),
        _ => None,
    }
}
pub fn v2_mapping(_object_name: &str) -> Option<&'static ClassMeta> {
    None
}
pub fn v2_event_mapping(_event_type: &str) -> Option<&'static ClassMeta> {
    None
}
pub fn v2_core_event_class() -> &'static ClassMeta {
    &crate::stripe_object::STRIPE_OBJECT
}
