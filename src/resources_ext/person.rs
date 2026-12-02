//! Hand-written parts of `Stripe\Person`.

use super::helpers::{interpolate, url_part};
use crate::api_resource;
use crate::error::{Error, Result};
use crate::generated::resources::ACCOUNT;
use crate::stripe_object::StripeObject;

/// `Person::instanceUrl()`: the URL is nested under the parent's.
pub fn instance_url(obj: &StripeObject) -> Result<String> {
    let id = &obj["id"];
    let parent = &obj["account"];
    if !id.is_truthy() {
        return Err(Error::unexpected_value(format!("Could not determine which URL to request: class instance has invalid ID: {}", interpolate(id))));
    }
    let base = api_resource::class_url(&ACCOUNT)?;
    Ok(format!("{base}/{}/persons/{}", url_part(parent), url_part(id)))
}
