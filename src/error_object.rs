//! Construction helpers for `ErrorObject` and `OAuthErrorObject`.

use crate::stripe_object::StripeObject;
use crate::util::request_options::RequestOptions;
use crate::value::Value;

/// `ErrorObject::constructFrom($values)`.
pub fn error_object_from(values: &Value) -> StripeObject {
    StripeObject::construct_from_class(crate::object_types::error_object_class(), values.clone(), RequestOptions::default(), "v1")
}

/// `OAuthErrorObject::constructFrom($values)`.
pub fn oauth_error_object_from(values: &Value) -> StripeObject {
    StripeObject::construct_from_class(crate::object_types::oauth_error_object_class(), values.clone(), RequestOptions::default(), "v1")
}

use crate::stripe_object::ClassMeta;

/// Class of `Stripe\ErrorObject`.
pub static ERROR_OBJECT: ClassMeta = ClassMeta {
    name: "stripe::ErrorObject",
    parents: &["stripe::StripeObject"],
    default_null_keys: &[
        "advice_code",
        "charge",
        "code",
        "decline_code",
        "doc_url",
        "message",
        "network_advice_code",
        "network_decline_code",
        "param",
        "payment_intent",
        "payment_method",
        "payment_method_type",
        "request_log_url",
        "setup_intent",
        "source",
        "type",
        "user_message",
    ],
    ..ClassMeta::DEFAULT
};

/// Class of `Stripe\OAuthErrorObject`.
pub static OAUTH_ERROR_OBJECT: ClassMeta =
    ClassMeta { name: "stripe::OAuthErrorObject", parents: &["stripe::StripeObject"], default_null_keys: &["error", "error_description"], ..ClassMeta::DEFAULT };

crate::stripe_class!(
    /// Port of `Stripe\ErrorObject`.
    ErrorObject,
    &ERROR_OBJECT
);
crate::stripe_class!(
    /// Port of `Stripe\OAuthErrorObject`.
    OAuthErrorObject,
    &OAUTH_ERROR_OBJECT
);
