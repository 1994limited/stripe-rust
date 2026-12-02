//! Port of `Stripe\OAuth`: the legacy OAuth helper driven by the global
//! [`Stripe`] configuration.

use crate::api_requestor::ApiRequestor;
use crate::error::{ApiErrorKind, Error, Result};
use crate::stripe::Stripe;
use crate::stripe_object::StripeObject;
use crate::util::request_options::RequestOptions;
use crate::util::util;
use crate::value::{Map, Value};

pub struct OAuth;

impl OAuth {
    /// Generates a URL to Stripe's OAuth form.
    ///
    /// `opts` may carry a `connect_base` key to override the global connect
    /// base.
    pub fn authorize_url(params: impl Into<Value>, opts: impl Into<Value>) -> Result<String> {
        let mut params = Self::params_map(params.into());
        let base = Self::connect_base(&opts.into());

        let client_id = Self::get_client_id(&params)?;
        params.insert("client_id".into(), client_id);
        if !params.contains_key("response_type") {
            params.insert("response_type".into(), Value::from("code"));
        }
        let query = util::encode_parameters(&Value::Map(params), "v1");

        Ok(format!("{base}/oauth/authorize?{query}"))
    }

    /// Use an authorization code to connect an account to your platform and
    /// fetch the user's credentials.
    ///
    /// Fails with one of the OAuth [`ApiErrorKind`]s if the request fails.
    pub async fn token(params: impl Into<Value>, opts: impl Into<Value>) -> Result<StripeObject> {
        let params = params.into();
        let opts = opts.into();
        let base = Self::connect_base(&opts);
        let requestor = ApiRequestor::new(None, Some(base), None);
        let params = if params.is_null() { None } else { Some(params) };
        let (response, _api_key) = requestor.request("post", "/oauth/token", params, None, "v1", &[], None).await?;

        Self::to_object(response.json, opts)
    }

    /// Disconnects an account from your platform.
    ///
    /// Fails with one of the OAuth [`ApiErrorKind`]s if the request fails.
    pub async fn deauthorize(params: impl Into<Value>, opts: impl Into<Value>) -> Result<StripeObject> {
        let mut params = Self::params_map(params.into());
        let opts = opts.into();
        let base = Self::connect_base(&opts);
        let requestor = ApiRequestor::new(None, Some(base), None);
        let client_id = Self::get_client_id(&params)?;
        params.insert("client_id".into(), client_id);
        let (response, _api_key) = requestor.request("post", "/oauth/deauthorize", Some(Value::Map(params)), None, "v1", &[], None).await?;

        Self::to_object(response.json, opts)
    }

    /// `$params ?: []` as a map.
    fn params_map(params: Value) -> Map {
        match params {
            Value::Map(m) => m,
            Value::Array(a) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
            _ => Map::new(),
        }
    }

    fn connect_base(opts: &Value) -> String {
        match opts {
            Value::Map(m) if m.contains_key("connect_base") => m["connect_base"].to_php_string(),
            _ => Stripe::connect_base(),
        }
    }

    /// `Util::convertToStripeObject($response->json, $opts)`.
    fn to_object(json: Value, opts: Value) -> Result<StripeObject> {
        let opts = RequestOptions::parse(opts, false)?;
        Ok(match util::convert_to_stripe_object(json, &opts, "v1", false) {
            Value::Object(o) => *o,
            _ => StripeObject::new(),
        })
    }

    fn get_client_id(params: &Map) -> Result<Value> {
        let mut client_id = params.get("client_id").cloned().unwrap_or(Value::Null);
        if client_id.is_null() {
            client_id = Value::from(Stripe::get_client_id());
        }
        if client_id.is_null() {
            let msg = "No client_id provided.  (HINT: set your client_id using \
                       \"Stripe::setClientId(<CLIENT-ID>)\".  You can find your client_ids \
                       in your Stripe dashboard at \
                       https://dashboard.stripe.com/account/applications/settings, \
                       after registering your account as a platform. See \
                       https://stripe.com/docs/connect/standard-accounts for details, \
                       or email support@stripe.com if you have any questions.";
            return Err(Error::api(ApiErrorKind::Authentication, msg));
        }
        Ok(client_id)
    }
}
