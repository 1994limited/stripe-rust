//! Port of `Stripe\Util\EventNotificationTypes`.

use crate::v2::event_notification::EventNotificationMeta;

/// `EventNotificationTypes::v2EventMapping`: v2 event `type` to notification
/// class.
pub fn v2_event_mapping(event_type: &str) -> Option<&'static EventNotificationMeta> {
    crate::generated::event_notification_types::v2_event_mapping(event_type)
}
