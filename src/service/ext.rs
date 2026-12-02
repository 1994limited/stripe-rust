//! Hand-written service methods: the ones whose stripe-php bodies are not
//! one of the generated shapes. `src/generated/MANIFEST.txt` lists them.

use crate::base_stripe_client::BaseStripeClient;
use crate::error::{ApiErrorKind, Error, Result};
use crate::generated::resources::{Account, EphemeralKey, File};
use crate::generated::services::v2::billing::MeterEventStreamService;
use crate::generated::services::{AccountService, EphemeralKeyService, FileService, OAuthService, QuoteService};
use crate::http_client::ReadBodyChunk;
use crate::params::IntoParams;
use crate::request::{Request, StreamRequest};
use crate::stripe_object::StripeObject;
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::util;
use crate::value::{Map, Value};

impl AccountService {
    /// Retrieves the details of an account.
    pub fn retrieve(&self, id: &str) -> Request<Account> {
        Request::object_at(&self.client, "get", "/v1/accounts/%s", &[id])
    }

    /// Retrieves the account the API key belongs to (stripe-php's
    /// `retrieve()` without an ID).
    pub fn retrieve_current(&self) -> Request<Account> {
        Request::object(&self.client, "get", "/v1/account")
    }
}

impl EphemeralKeyService {
    /// Creates a short-lived API key for a given resource. The API version
    /// is mandatory: set it with `.stripe_version(...)`.
    pub fn create(&self, params: impl IntoParams) -> Request<EphemeralKey> {
        fn prepare(_: &BaseStripeClient, _: &mut Value, opts: &mut RequestOptions) -> Result<()> {
            if !opts.headers.contains_key("Stripe-Version") {
                return Err(Error::invalid_argument("stripe_version must be specified to create an ephemeral key"));
            }
            Ok(())
        }
        Request::object(&self.client, "post", "/v1/ephemeral_keys").prepare(prepare).params(params)
    }
}

impl FileService {
    /// Create a file. The request goes to the client's files base unless
    /// `.api_base(...)` is set.
    pub fn create(&self, params: impl IntoParams) -> Request<File> {
        fn prepare(client: &BaseStripeClient, params: &mut Value, opts: &mut RequestOptions) -> Result<()> {
            if opts.api_base.is_none() {
                opts.api_base = Some(client.get_files_base());
            }
            // Manually flatten params: multipart bodies cannot nest.
            *params = crate::resources_ext::file::flat_params(params);
            Ok(())
        }
        Request::object(&self.client, "post", "/v1/files").lenient_options().prepare(prepare).params(params)
    }
}

impl QuoteService {
    /// Download the PDF for a finalized quote: `read_body_chunk` is called
    /// with each chunk of the body. The request goes to the client's files
    /// base unless `.api_base(...)` is set.
    pub fn pdf<'a>(&self, id: &str, read_body_chunk: ReadBodyChunk<'a>) -> StreamRequest<'a> {
        fn prepare(client: &BaseStripeClient, _: &mut Value, opts: &mut RequestOptions) -> Result<()> {
            if opts.api_base.is_none() {
                opts.api_base = Some(client.get_files_base());
            }
            Ok(())
        }
        Request::<()>::object_at(&self.client, "get", "/v1/quotes/%s/pdf", &[id]).lenient_options().prepare(prepare).into_stream(read_body_chunk)
    }
}

impl MeterEventStreamService {
    /// Creates meter events. Events are processed asynchronously, including
    /// validation. Requires a meter event session for authentication. The
    /// request goes to the client's meter events base unless
    /// `.api_base(...)` is set.
    pub fn create(&self, params: impl IntoParams) -> Request<()> {
        fn prepare(client: &BaseStripeClient, _: &mut Value, opts: &mut RequestOptions) -> Result<()> {
            if opts.api_base.is_none() {
                opts.api_base = Some(client.get_meter_events_base());
            }
            Ok(())
        }
        Request::object(&self.client, "post", "/v2/billing/meter_event_stream").lenient_options().prepare(prepare).params(params)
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
    /// A request to Stripe's Connect API: it goes to the client's connect
    /// base unless `.api_base(...)` is set.
    fn connect_request(&self, path: &str) -> Request<StripeObject> {
        Request::object(&self.client, "post", path).lenient_options().opts_guard(Self::reject_connect_base)
    }

    /// Generates a URL to Stripe's OAuth form.
    pub fn authorize_url(&self, params: impl IntoParams) -> Result<String> {
        self.authorize_url_with_options(params, ())
    }

    /// Generates a URL to Stripe's OAuth form with request options; the
    /// only one used is `api_base`, to replace the client's connect base.
    /// (This returns a URL, not a request, so there is no builder to set
    /// the option on.)
    pub fn authorize_url_with_options(&self, params: impl IntoParams, opts: impl Into<Opts>) -> Result<String> {
        let mut params = params_map(params.into_params()?);

        let opts = opts.into();
        Self::reject_connect_base(&opts)?;
        let opts = RequestOptions::parse(opts, false)?;
        let base = self.get_base(&opts);

        let client_id = Self::get_client_id(&self.client, &params)?;
        params.insert("client_id".to_string(), client_id);
        if !params.contains_key("response_type") {
            params.insert("response_type".to_string(), Value::from("code"));
        }
        let query = util::encode_parameters(&Value::Map(params), "v1");

        Ok(format!("{base}/oauth/authorize?{query}"))
    }

    /// Use an authoriztion code to connect an account to your platform and
    /// fetch the user's credentials.
    pub fn token(&self, params: impl IntoParams) -> Request<StripeObject> {
        fn prepare(client: &BaseStripeClient, params: &mut Value, opts: &mut RequestOptions) -> Result<()> {
            let mut map = params_map(std::mem::take(params));
            let client_secret = match map.get("client_secret") {
                Some(v) => v.clone(),
                None => Value::from(client.get_api_key()),
            };
            map.insert("client_secret".to_string(), client_secret);
            *params = Value::Map(map);
            OAuthService::default_to_connect_base(client, opts);
            Ok(())
        }
        self.connect_request("/oauth/token").prepare(prepare).params(params)
    }

    /// Disconnects an account from your platform.
    pub fn deauthorize(&self, params: impl IntoParams) -> Request<StripeObject> {
        fn prepare(client: &BaseStripeClient, params: &mut Value, opts: &mut RequestOptions) -> Result<()> {
            let mut map = params_map(std::mem::take(params));
            let client_id = OAuthService::get_client_id(client, &map)?;
            map.insert("client_id".to_string(), client_id);
            *params = Value::Map(map);
            OAuthService::default_to_connect_base(client, opts);
            Ok(())
        }
        self.connect_request("/oauth/deauthorize").prepare(prepare).params(params)
    }

    fn get_client_id(client: &BaseStripeClient, params: &Map) -> Result<Value> {
        if let Some(client_id) = params.get("client_id").filter(|v| !v.is_null()) {
            return Ok(client_id.clone());
        }
        match client.get_client_id() {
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

    /// Throws for the convenience of anybody migrating to `OAuthService`
    /// from `OAuth`, where `connect_base` was the name of the option that
    /// behaves as `api_base` does here.
    fn reject_connect_base(opts: &Opts) -> Result<()> {
        if let Opts::Value(v) = opts {
            if v.is_array() && v.get("connect_base").is_some() {
                return Err(Error::invalid_argument("Use `api_base`, not `connect_base`"));
            }
        }
        Ok(())
    }

    fn default_to_connect_base(client: &BaseStripeClient, opts: &mut RequestOptions) {
        if opts.api_base.is_none() {
            opts.api_base = Some(client.get_connect_base());
        }
    }

    fn get_base(&self, opts: &RequestOptions) -> String {
        match &opts.api_base {
            Some(base) => base.clone(),
            None => self.client.get_connect_base(),
        }
    }
}
