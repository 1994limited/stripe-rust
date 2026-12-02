//! Hand-written service methods: the ones whose stripe-php bodies are not
//! one of the generated shapes. `src/generated/MANIFEST.txt` lists them.

use crate::error::{ApiErrorKind, Error, Result};
use crate::generated::resources::{Account, EphemeralKey, File};
use crate::generated::services::v2::billing::MeterEventStreamService;
use crate::generated::services::{AccountService, EphemeralKeyService, FileService, OAuthService, QuoteService};
use crate::http_client::ReadBodyChunk;
use crate::service::abstract_service as svc;
use crate::stripe_object::{StripeClass, StripeObject};
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::util;
use crate::value::{Map, Value};

impl AccountService {
    /// Retrieves the details of an account. Pass `()` as the ID to retrieve
    /// the account the API key belongs to.
    pub async fn retrieve(&self, id: impl Into<Value>, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<Account> {
        let id = id.into();
        if id.is_null() {
            return svc::request(&self.client, "get", "/v1/account", params.into(), opts.into(), None).await.map(StripeClass::from_object);
        }
        let path = svc::build_path("/v1/accounts/%s", &[&id.to_php_string()])?;
        svc::request(&self.client, "get", &path, params.into(), opts.into(), None).await.map(StripeClass::from_object)
    }
}

impl EphemeralKeyService {
    /// Creates a short-lived API key for a given resource. The
    /// `stripe_version` option is mandatory.
    pub async fn create(&self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<EphemeralKey> {
        let opts = opts.into();
        if !crate::resources_ext::ephemeral_key::has_stripe_version(&opts) {
            return Err(Error::invalid_argument("stripe_version must be specified to create an ephemeral key"));
        }
        svc::request(&self.client, "post", "/v1/ephemeral_keys", params.into(), opts, None).await.map(StripeClass::from_object)
    }
}

impl FileService {
    /// Create a file. The request goes to the client's files base unless
    /// the options carry an API base.
    pub async fn create(&self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<File> {
        let mut opts = RequestOptions::parse(opts, false)?;
        if opts.api_base.is_none() {
            opts.api_base = Some(self.client.get_files_base());
        }
        // Manually flatten params: multipart bodies cannot nest.
        let flat_params = crate::resources_ext::file::flat_params(&params.into());
        svc::request(&self.client, "post", "/v1/files", flat_params, opts.into(), None).await.map(StripeClass::from_object)
    }
}

impl QuoteService {
    /// Download the PDF for a finalized quote. The request goes to the
    /// client's files base unless the options carry an API base.
    pub async fn pdf(&self, id: &str, read_body_chunk: ReadBodyChunk<'_>, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<()> {
        let mut opts = RequestOptions::parse(opts, false)?;
        if opts.api_base.is_none() {
            opts.api_base = Some(self.client.get_files_base());
        }
        let path = svc::build_path("/v1/quotes/%s/pdf", &[id])?;
        svc::request_stream(&self.client, "get", &path, read_body_chunk, params.into(), opts.into()).await
    }
}

impl MeterEventStreamService {
    /// Creates meter events. Events are processed asynchronously, including
    /// validation. Requires a meter event session for authentication. The
    /// request goes to the client's meter events base unless the options
    /// carry an API base.
    pub async fn create(&self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<()> {
        let mut opts = RequestOptions::parse(opts, false)?;
        if opts.api_base.is_none() {
            opts.api_base = Some(self.client.get_meter_events_base());
        }
        svc::request(&self.client, "post", "/v2/billing/meter_event_stream", params.into(), opts.into(), None).await?;
        Ok(())
    }
}

/// `$params ?: []` as a map.
fn params_map(params: Value) -> Map {
    match params {
        Value::Map(m) => m,
        Value::Array(a) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => Map::new(),
    }
}

impl OAuthService {
    /// Sends a request to Stripe's Connect API.
    async fn request_connect(&self, method: &str, path: &str, params: Value, opts: Opts) -> Result<StripeObject> {
        let mut opts = Self::parse_opts(opts)?;
        opts.api_base = Some(self.get_base(&opts));
        svc::request(&self.client, method, path, params, opts.into(), None).await
    }

    /// Generates a URL to Stripe's OAuth form.
    pub fn authorize_url(&self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<String> {
        let mut params = params_map(params.into());

        let opts = Self::parse_opts(opts.into())?;
        let base = self.get_base(&opts);

        let client_id = self.get_client_id(&params)?;
        params.insert("client_id".to_string(), client_id);
        if !params.contains_key("response_type") {
            params.insert("response_type".to_string(), Value::from("code"));
        }
        let query = util::encode_parameters(&Value::Map(params), "v1");

        Ok(format!("{base}/oauth/authorize?{query}"))
    }

    /// Use an authoriztion code to connect an account to your platform and
    /// fetch the user's credentials.
    pub async fn token(&self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<StripeObject> {
        let mut params = params_map(params.into());
        let client_secret = match params.get("client_secret") {
            Some(v) => v.clone(),
            None => Value::from(self.client.get_api_key()),
        };
        params.insert("client_secret".to_string(), client_secret);

        self.request_connect("post", "/oauth/token", Value::Map(params), opts.into()).await
    }

    /// Disconnects an account from your platform.
    pub async fn deauthorize(&self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<StripeObject> {
        let mut params = params_map(params.into());
        let client_id = self.get_client_id(&params)?;
        params.insert("client_id".to_string(), client_id);

        self.request_connect("post", "/oauth/deauthorize", Value::Map(params), opts.into()).await
    }

    fn get_client_id(&self, params: &Map) -> Result<Value> {
        if let Some(client_id) = params.get("client_id").filter(|v| !v.is_null()) {
            return Ok(client_id.clone());
        }
        match self.client.get_client_id() {
            Some(client_id) => Ok(Value::from(client_id)),
            None => Err(Error::api(
                ApiErrorKind::Authentication,
                "No client_id provided. (HINT: set your client_id using \
                 `new \\Stripe\\StripeClient([clientId => <CLIENT-ID>\n                ])`)\".  You can find your client_ids \
                 in your Stripe dashboard at \
                 https://dashboard.stripe.com/account/applications/settings, \
                 after registering your account as a platform. See \
                 https://stripe.com/docs/connect/standard-accounts for details, \
                 or email support@stripe.com if you have any questions.",
            )),
        }
    }

    fn parse_opts(opts: Opts) -> Result<RequestOptions> {
        if let Opts::Value(v) = &opts {
            if v.is_array() && v.get("connect_base").is_some() {
                // Throw an exception for the convenience of anybody migrating to
                // `OAuthService` from `OAuth`, where `connect_base` was the name
                // of the parameter that behaves as `api_base` does here.
                return Err(Error::invalid_argument("Use `api_base`, not `connect_base`"));
            }
        }
        RequestOptions::parse(opts, false)
    }

    fn get_base(&self, opts: &RequestOptions) -> String {
        match &opts.api_base {
            Some(base) => base.clone(),
            None => self.client.get_connect_base(),
        }
    }
}
