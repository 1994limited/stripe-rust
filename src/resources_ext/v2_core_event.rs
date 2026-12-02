//! Hand-written parts of `Stripe\V2\Core\Event`.

use crate::stripe_object::StripeObject;
use crate::util::request_options::RequestOptions;

/// Tail of `Event::refreshFrom()`.
///
/// Scopes this event's request options to its own `context`, discarding any
/// `Stripe-Account` header carried over from the client used to retrieve it.
/// Without it, `fetch_related_object()` (defined on generated subclasses)
/// would merge its per-request `stripe_context` override onto this event's
/// base options, but a stale `Stripe-Account` header from the retrieving
/// client would survive that merge and be sent alongside it.
pub fn after_refresh(obj: &mut StripeObject, _api_mode: &str) {
    let context = if obj.isset("context") { Some(obj["context"].to_php_string()) } else { None };
    let headers = &mut obj.opts_mut().headers;
    // Explicitly clear the account so the process-global fallback cannot refill it.
    headers.insert("Stripe-Account".to_string(), RequestOptions::STRIPE_ACCOUNT_UNSET.to_string());
    match context {
        Some(context) => {
            headers.insert("Stripe-Context".to_string(), context);
        }
        None => {
            headers.shift_remove("Stripe-Context");
        }
    }
}
