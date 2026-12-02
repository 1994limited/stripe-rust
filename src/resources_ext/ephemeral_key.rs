//! Hand-written parts of `Stripe\EphemeralKey`.

use crate::util::request_options::Opts;

/// The static entry points, driven by the process-wide configuration.
#[cfg(feature = "legacy-static-api")]
mod legacy_static_api {
    use super::has_stripe_version;
    use crate::api_resource;
    use crate::error::{Error, Result};
    use crate::generated::resources::EphemeralKey;
    use crate::stripe_object::StripeClass;
    use crate::util::request_options::Opts;
    use crate::value::Value;

    impl EphemeralKey {
        /// Creates a short-lived API key for a given resource. The
        /// `stripe_version` option is mandatory.
        pub async fn create(params: impl Into<Value>, opts: impl Into<Opts>) -> Result<Self> {
            let opts = opts.into();
            if !has_stripe_version(&opts) {
                return Err(Error::invalid_argument("stripe_version must be specified to create an ephemeral key"));
            }
            api_resource::create(Self::CLASS, params.into(), opts).await.map(StripeClass::from_object)
        }
    }
}

/// `$opts && isset($opts['stripe_version'])`.
#[cfg_attr(not(feature = "legacy-static-api"), allow(dead_code))]
pub(crate) fn has_stripe_version(opts: &Opts) -> bool {
    match opts {
        Opts::Value(v) => v.get("stripe_version").is_some_and(|v| !v.is_null()),
        Opts::Options(_) => false,
    }
}
