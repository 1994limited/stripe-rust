//! Port of `Stripe\StripeClient`: a [`BaseStripeClient`] plus accessors for
//! every service (`client.customers()`, `client.v1().charges()`, ...). The
//! accessors are generated; see `src/generated/`.

use crate::base_stripe_client::{BaseStripeClient, ClientConfig, IntoStripeContextSetting};
use crate::error::Result;

/// Client used to send requests to Stripe's API.
#[derive(Clone)]
pub struct StripeClient(pub(crate) BaseStripeClient);

impl StripeClient {
    /// Initializes a new client from an API key string or a configuration
    /// map (see [`BaseStripeClient::new`]).
    pub fn new(config: impl Into<ClientConfig>) -> Result<Self> {
        Ok(StripeClient(BaseStripeClient::new(config)?))
    }

    /// Returns a new client with the same configuration, scoped to the given
    /// Stripe Context (see [`BaseStripeClient::with_stripe_context`]).
    pub fn with_stripe_context(&self, context: impl IntoStripeContextSetting) -> Result<Self> {
        Ok(StripeClient(self.0.with_stripe_context(context)?))
    }

    /// Port of `__unserialize` (see [`BaseStripeClient::unserialize`]).
    pub fn unserialize(config: Option<crate::value::Map>, default_opts: Option<crate::util::request_options::RequestOptions>) -> Self {
        StripeClient(BaseStripeClient::unserialize(config, default_opts))
    }

    /// The client as it comes back from a serialize/unserialize round trip:
    /// the same configuration, without API credentials.
    pub fn to_serialized_form(&self) -> Self {
        StripeClient(self.0.to_serialized_form())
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

impl std::fmt::Debug for StripeClient {
    /// Like the base client's: the API key is redacted.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let info = self.0.debug_info();
        f.debug_struct("StripeClient").field("config", &info["config"]).field("defaultOpts", &info["defaultOpts"]).finish()
    }
}
