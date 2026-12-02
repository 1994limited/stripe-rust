//! Hand-written parts of `Stripe\CustomerBalanceTransaction`.

use super::helpers::{interpolate, url_part};
use crate::api_resource;
use crate::error::{Error, Result};
use crate::generated::resources::CUSTOMER;
use crate::stripe_object::StripeObject;

/// `CustomerBalanceTransaction::instanceUrl()`: the URL is nested under the parent's.
pub fn instance_url(obj: &StripeObject) -> Result<String> {
    let id = &obj["id"];
    let parent = &obj["customer"];
    if !id.is_truthy() {
        return Err(Error::unexpected_value(format!("Could not determine which URL to request: class instance has invalid ID: {}", interpolate(id))));
    }
    let base = api_resource::class_url(&CUSTOMER)?;
    Ok(format!("{base}/{}/balance_transactions/{}", url_part(parent), url_part(id)))
}
