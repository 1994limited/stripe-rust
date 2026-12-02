//! Hand-written parts of `Stripe\ApplicationFeeRefund`.

use super::helpers::{interpolate, url_part};
use crate::api_resource;
use crate::error::{Error, Result};
use crate::generated::resources::APPLICATION_FEE;
use crate::stripe_object::StripeObject;

/// `ApplicationFeeRefund::instanceUrl()`: the URL is nested under the parent's.
pub fn instance_url(obj: &StripeObject) -> Result<String> {
    let id = &obj["id"];
    let parent = &obj["fee"];
    if !id.is_truthy() {
        return Err(Error::unexpected_value(format!("Could not determine which URL to request: class instance has invalid ID: {}", interpolate(id))));
    }
    let base = api_resource::class_url(&APPLICATION_FEE)?;
    Ok(format!("{base}/{}/refunds/{}", url_part(parent), url_part(id)))
}
