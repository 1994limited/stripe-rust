//! Hand-written parts of `Stripe\BankAccount`.

use super::helpers::url_part;
use crate::api_resource;
use crate::error::{Error, Result};
use crate::generated::resources::{ACCOUNT, CUSTOMER};
use crate::stripe_object::StripeObject;

/// `BankAccount::instanceUrl()`: bank accounts live under a customer or an
/// account.
pub fn instance_url(obj: &StripeObject) -> Result<String> {
    let (base, parent, path) = if obj["customer"].is_truthy() {
        (api_resource::class_url(&CUSTOMER)?, &obj["customer"], "sources")
    } else if obj["account"].is_truthy() {
        (api_resource::class_url(&ACCOUNT)?, &obj["account"], "external_accounts")
    } else {
        return Err(Error::unexpected_value("Bank accounts cannot be accessed without a customer ID or account ID."));
    };
    Ok(format!("{base}/{}/{path}/{}", url_part(parent), url_part(&obj["id"])))
}
