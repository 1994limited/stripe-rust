//! Hand-written parts of `Stripe\CashBalance`.

use super::helpers::url_part;
use crate::api_resource;
use crate::error::Result;
use crate::generated::resources::CUSTOMER;
use crate::stripe_object::StripeObject;

/// `CashBalance::instanceUrl()`: the cash balance of the owning customer.
pub fn instance_url(obj: &StripeObject) -> Result<String> {
    let base = api_resource::class_url(&CUSTOMER)?;
    Ok(format!("{base}/{}/cash_balance", url_part(&obj["customer"])))
}
