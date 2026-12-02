//! Hand-written parts of `Stripe\File`.

use crate::util::util;
use crate::value::{Map, Value};

/// `array_column(Util::flattenParams($params), 1, 0)`: nested parameters
/// flattened to `key[sub]` keys, since multipart bodies cannot nest.
pub(crate) fn flat_params(params: &Value) -> Value {
    let flat: Map = util::flatten_params(params, None, "v1").into_iter().collect();
    Value::Map(flat)
}

/// The static entry points, driven by the process-wide configuration.
#[cfg(feature = "legacy-static-api")]
mod legacy_static_api {
    use super::flat_params;
    use crate::api_resource;
    use crate::error::Result;
    use crate::generated::resources::File;
    use crate::stripe::Stripe;
    use crate::stripe_object::StripeClass;
    use crate::util::request_options::{Opts, RequestOptions};
    use crate::value::Value;

    impl File {
        /// To upload a file to Stripe, you need to send a request of type
        /// `multipart/form-data`. Include the file you want to upload in the
        /// request, and the parameters for the file. The request goes to
        /// `Stripe::api_upload_base()` unless the options carry an API base.
        pub async fn create(params: impl Into<Value>, opts: impl Into<Opts>) -> Result<Self> {
            let mut opts = RequestOptions::parse(opts, false)?;
            if opts.api_base.is_none() {
                opts.api_base = Some(Stripe::api_upload_base());
            }
            api_resource::create(Self::CLASS, flat_params(&params.into()), opts).await.map(StripeClass::from_object)
        }
    }
}
