//! Port of `Stripe\StripeClient`: a [`BaseStripeClient`] plus accessors for
//! every service (`client.customers()`, `client.v1().charges()`, ...). The
//! accessors are generated; see `src/generated/`.

use crate::base_stripe_client::BaseStripeClient;
use crate::error::Result;
use crate::value::Value;

/// Client used to send requests to Stripe's API.
#[derive(Clone, Debug)]
pub struct StripeClient(pub(crate) BaseStripeClient);

impl StripeClient {
    /// Initializes a new client from an API key string or a configuration
    /// map (see [`BaseStripeClient::new`]).
    pub fn new(config: impl Into<Value>) -> Result<Self> {
        Ok(StripeClient(BaseStripeClient::new(config)?))
    }

    /// The underlying base client.
    pub fn base(&self) -> &BaseStripeClient {
        &self.0
    }
}

impl std::ops::Deref for StripeClient {
    type Target = BaseStripeClient;
    fn deref(&self) -> &BaseStripeClient {
        &self.0
    }
}

impl From<BaseStripeClient> for StripeClient {
    fn from(base: BaseStripeClient) -> Self {
        StripeClient(base)
    }
}
