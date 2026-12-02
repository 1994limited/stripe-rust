//! Port of `Stripe\ApiRequestor`.

use crate::api_response::ApiResponse;
use crate::error::{ApiError, ApiErrorKind, Error, Result};
use crate::http_client::{ClientInterface, RawResponse, ReadBodyChunk, ReqwestClient, StreamingClientInterface};
use crate::stripe::Stripe;
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::util::request_options::RequestOptions;
use crate::util::{php_json, util};
use crate::value::{FileParam, Map, Value};
use indexmap::IndexMap;
use std::sync::{Arc, LazyLock, RwLock};

pub use crate::request_telemetry::RequestTelemetry;

struct Statics {
    http_client: Option<Arc<dyn ClientInterface>>,
    streaming_http_client: Option<Arc<dyn StreamingClientInterface>>,
    request_telemetry: Option<RequestTelemetry>,
}

static STATICS: LazyLock<RwLock<Statics>> = LazyLock::new(|| RwLock::new(Statics { http_client: None, streaming_http_client: None, request_telemetry: None }));

fn statics_read<T>(f: impl FnOnce(&Statics) -> T) -> T {
    f(&STATICS.read().unwrap_or_else(|e| e.into_inner()))
}
fn statics_write<T>(f: impl FnOnce(&mut Statics) -> T) -> T {
    f(&mut STATICS.write().unwrap_or_else(|e| e.into_inner()))
}

const OPTIONS_KEYS: [&str; 6] = ["api_key", "idempotency_key", "stripe_account", "stripe_context", "stripe_version", "api_base"];

/// Environment variables that identify an AI coding agent, and its name.
pub const AI_AGENTS: [(&str, &str); 12] = [
    // The beginning of the section generated from our OpenAPI spec
    ("ANTIGRAVITY_CLI_ALIAS", "antigravity"),
    ("CLAUDECODE", "claude_code"),
    ("CLINE_ACTIVE", "cline"),
    ("CODEX_SANDBOX", "codex_cli"),
    ("CODEX_THREAD_ID", "codex_cli"),
    ("CODEX_SANDBOX_NETWORK_DISABLED", "codex_cli"),
    ("CODEX_CI", "codex_cli"),
    ("CURSOR_AGENT", "cursor"),
    ("GEMINI_CLI", "gemini_cli"),
    ("HERMES_AGENT", "hermes"),
    ("OPENCLAW_SHELL", "openclaw"),
    ("OPENCODE", "open_code"),
    // The end of the section generated from our OpenAPI spec
];

fn default_get_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Per-client request state.
///
/// stripe-php keeps the HTTP client, the last-request telemetry and
/// `Stripe::$accountId` in static properties, which is safe there because a
/// PHP process serves one request at a time. In a long-lived async server
/// many tenants share one process, so a request made through a
/// [`crate::StripeClient`] is scoped to that client instead: it uses the
/// client's own HTTP client when one was configured, records telemetry on
/// the client, and never picks up the process-wide account ID.
#[derive(Default)]
pub struct ClientScope {
    pub(crate) http_client: Option<Arc<dyn ClientInterface>>,
    pub(crate) streaming_http_client: Option<Arc<dyn StreamingClientInterface>>,
    pub(crate) enable_telemetry: Option<bool>,
    request_telemetry: std::sync::Mutex<Option<RequestTelemetry>>,
}

impl ClientScope {
    pub(crate) fn new(http_client: Option<Arc<dyn ClientInterface>>, streaming_http_client: Option<Arc<dyn StreamingClientInterface>>, enable_telemetry: Option<bool>) -> Self {
        ClientScope { http_client, streaming_http_client, enable_telemetry, request_telemetry: std::sync::Mutex::new(None) }
    }

    /// Telemetry of the last request made through this client.
    pub fn request_telemetry(&self) -> Option<RequestTelemetry> {
        self.request_telemetry.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_request_telemetry(&self, telemetry: Option<RequestTelemetry>) {
        *self.request_telemetry.lock().unwrap_or_else(|e| e.into_inner()) = telemetry;
    }
}

/// What an object remembers about the client that fetched it: the client's
/// [`ClientScope`] and the settings its follow-up requests (`save`,
/// `refresh`, paging, ...) must use instead of the process-wide ones.
///
/// It travels inside the object's [`RequestOptions`], is never printed or
/// compared, and is dropped when the object is serialized.
pub(crate) struct ClientBinding {
    pub(crate) scope: Arc<ClientScope>,
    /// The client's `api_base`.
    pub(crate) api_base: String,
    /// The client's `files_base`.
    pub(crate) files_base: String,
    /// The client's `app_info`.
    pub(crate) app_info: Option<Value>,
}

impl std::fmt::Debug for ClientScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientScope")
            .field("http_client", &self.http_client.as_ref().map(|_| "custom"))
            .field("streaming_http_client", &self.streaming_http_client.as_ref().map(|_| "custom"))
            .field("enable_telemetry", &self.enable_telemetry)
            .finish()
    }
}

pub struct ApiRequestor {
    api_key: Option<String>,
    api_base: String,
    app_info: Option<Value>,
    /// Set for requests made through a client; `None` for the static API.
    scope: Option<Arc<ClientScope>>,
}

impl ApiRequestor {
    pub fn new(api_key: Option<String>, api_base: Option<String>, app_info: Option<Value>) -> Self {
        let api_base = match api_base {
            Some(b) if !b.is_empty() => b,
            _ => Stripe::api_base(),
        };
        ApiRequestor { api_key, api_base, app_info, scope: None }
    }

    /// A requestor for a request made through a client: see [`ClientScope`].
    pub fn for_client(api_key: Option<String>, api_base: Option<String>, app_info: Option<Value>, scope: Arc<ClientScope>) -> Self {
        let mut requestor = Self::new(api_key, api_base, app_info);
        requestor.scope = Some(scope);
        requestor
    }

    fn effective_http_client(&self) -> Arc<dyn ClientInterface> {
        self.scope.as_ref().and_then(|s| s.http_client.clone()).unwrap_or_else(Self::http_client)
    }

    fn effective_streaming_http_client(&self) -> Arc<dyn StreamingClientInterface> {
        self.scope.as_ref().and_then(|s| s.streaming_http_client.clone()).unwrap_or_else(Self::streaming_http_client)
    }

    fn telemetry_enabled(&self) -> bool {
        self.scope.as_ref().and_then(|s| s.enable_telemetry).unwrap_or_else(Stripe::get_enable_telemetry)
    }

    fn last_request_telemetry(&self) -> Option<RequestTelemetry> {
        match &self.scope {
            Some(scope) => scope.request_telemetry(),
            None => statics_read(|s| s.request_telemetry.clone()),
        }
    }

    fn record_request_telemetry(&self, telemetry: RequestTelemetry) {
        match &self.scope {
            Some(scope) => scope.set_request_telemetry(Some(telemetry)),
            None => statics_write(|s| s.request_telemetry = Some(telemetry)),
        }
    }

    /// Creates a telemetry json blob for use in the
    /// `X-Stripe-Client-Telemetry` header.
    pub fn telemetry_json(request_telemetry: &RequestTelemetry) -> String {
        let mut metrics = Map::new();
        metrics.insert("request_id".into(), Value::from(request_telemetry.request_id.as_str()));
        metrics.insert("request_duration_ms".into(), Value::from(request_telemetry.request_duration));
        if !request_telemetry.usage.is_empty() {
            metrics.insert("usage".into(), Value::Array(request_telemetry.usage.iter().map(|u| Value::from(u.as_str())).collect()));
        }
        let mut payload = Map::new();
        payload.insert("last_request_metrics".into(), Value::Map(metrics));
        php_json::encode(&Value::Map(payload))
    }

    /// Port of `_encodeObjects`.
    pub fn encode_objects(d: &Value) -> Value {
        match d {
            Value::Object(o) if o.is_api_resource() => o.get("id").cloned().unwrap_or(Value::Null),
            Value::Bool(true) => Value::from("true"),
            Value::Bool(false) => Value::from("false"),
            Value::Array(a) => Value::Array(a.iter().map(Self::encode_objects).collect()),
            Value::Map(m) => Value::Map(m.iter().map(|(k, v)| (k.clone(), Self::encode_objects(v))).collect()),
            other => other.clone(),
        }
    }

    /// Makes a request and returns the response and the API key used.
    #[allow(clippy::too_many_arguments)]
    pub async fn request(
        &self,
        method: &str,
        url: &str,
        params: Option<Value>,
        headers: Option<IndexMap<String, String>>,
        api_mode: &str,
        usage: &[&str],
        max_network_retries: Option<i64>,
    ) -> Result<(ApiResponse, String)> {
        let params = params.filter(Value::is_truthy).unwrap_or_else(|| Value::Array(vec![]));
        let headers = headers.unwrap_or_default();
        let (rbody, rcode, rheaders, my_api_key) = self.request_raw(method, url, params, headers, api_mode, usage, max_network_retries).await?;
        Self::maybe_emit_stripe_notice(&rheaders, &default_get_env);
        let json = self.interpret_response(&rbody, rcode, &rheaders, api_mode)?;
        let resp = ApiResponse::new(rbody, rcode, rheaders, json);
        Ok((resp, my_api_key))
    }

    /// Makes a streaming request; body chunks go to `read_body_chunk`.
    #[allow(clippy::too_many_arguments)]
    pub async fn request_stream(
        &self,
        method: &str,
        url: &str,
        read_body_chunk: ReadBodyChunk<'_>,
        params: Option<Value>,
        headers: Option<IndexMap<String, String>>,
        api_mode: &str,
        usage: &[&str],
        max_network_retries: Option<i64>,
    ) -> Result<()> {
        let params = params.filter(Value::is_truthy).unwrap_or_else(|| Value::Array(vec![]));
        let headers = headers.unwrap_or_default();
        let (rbody, rcode, rheaders, _key) = self.request_raw_streaming(method, url, params, headers, api_mode, usage, read_body_chunk, max_network_retries).await?;
        Self::maybe_emit_stripe_notice(&rheaders, &default_get_env);
        if rcode >= 300 {
            self.interpret_response(&rbody, rcode, &rheaders, api_mode)?;
        }
        Ok(())
    }

    /// Builds the error for a non-2xx response.
    pub fn handle_error_response(&self, rbody: &str, rcode: u16, rheaders: &CaseInsensitiveArray, resp: &Value, api_mode: &str) -> Error {
        let error_data = match resp.get("error") {
            Some(e) if resp.is_array() && !e.is_null() => e,
            _ => {
                let msg = format!("Invalid response object from API: {rbody} (HTTP response code was {rcode})");
                return Error::unexpected_value(msg);
            }
        };

        if let Value::String(code) = error_data {
            return Self::specific_oauth_error(rbody, rcode, rheaders, resp, code).into();
        }
        if api_mode == "v1" {
            Self::specific_v1_api_error(rbody, rcode, rheaders, resp, error_data).into()
        } else {
            Self::specific_v2_api_error(rbody, rcode, rheaders, resp, error_data).into()
        }
    }

    fn str_field(error_data: &Value, key: &str) -> Option<String> {
        match error_data.get(key) {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.to_php_string()),
        }
    }

    fn specific_v1_api_error(rbody: &str, rcode: u16, rheaders: &CaseInsensitiveArray, resp: &Value, error_data: &Value) -> ApiError {
        let msg = Self::str_field(error_data, "message");
        let param = Self::str_field(error_data, "param");
        let code = Self::str_field(error_data, "code");
        let type_ = Self::str_field(error_data, "type");
        let decline_code = Self::str_field(error_data, "decline_code");

        let make = |kind| ApiError::factory(kind, msg.as_deref(), Some(rcode), Some(rbody), Some(resp.clone()), Some(rheaders.clone()), code.as_deref());

        match rcode {
            400 | 404 => {
                if rcode == 400 {
                    // 'rate_limit' code is deprecated, but left here for
                    // backwards compatibility for API versions earlier than
                    // 2015-09-08
                    if code.as_deref() == Some("rate_limit") {
                        let mut e = make(ApiErrorKind::RateLimit);
                        e.stripe_param = param;
                        return e;
                    }
                    if type_.as_deref() == Some("idempotency_error") {
                        return make(ApiErrorKind::Idempotency);
                    }
                }
                let mut e = make(ApiErrorKind::InvalidRequest);
                e.stripe_param = param;
                e
            }
            401 => make(ApiErrorKind::Authentication),
            402 => {
                let mut e = make(ApiErrorKind::Card);
                e.decline_code = decline_code;
                e.stripe_param = param;
                e
            }
            403 => make(ApiErrorKind::Permission),
            429 => {
                let mut e = make(ApiErrorKind::RateLimit);
                e.stripe_param = param;
                e
            }
            _ => make(ApiErrorKind::UnknownApiError),
        }
    }

    fn specific_v2_api_error(rbody: &str, rcode: u16, rheaders: &CaseInsensitiveArray, resp: &Value, error_data: &Value) -> ApiError {
        let msg = Self::str_field(error_data, "message");
        let code = Self::str_field(error_data, "code");
        let type_ = Self::str_field(error_data, "type");

        let make = |kind| ApiError::factory(kind, msg.as_deref(), Some(rcode), Some(rbody), Some(resp.clone()), Some(rheaders.clone()), code.as_deref());
        use ApiErrorKind::*;

        match type_.as_deref() {
            Some("idempotency_error") => make(Idempotency),
            // The beginning of the section generated from our OpenAPI spec
            Some("already_canceled") => make(AlreadyCanceled),
            Some("blocked_by_stripe") => make(BlockedByStripe),
            Some("cannot_proceed") => {
                let mut e = make(CannotProceed);
                e.reason = Self::str_field(error_data, "reason");
                e
            }
            Some("capability_not_enabled") => make(CapabilityNotEnabled),
            Some("controlled_by_alternate_resource") => make(ControlledByAlternateResource),
            Some("feature_not_enabled") => make(FeatureNotEnabled),
            Some("financial_account_not_open") => make(FinancialAccountNotOpen),
            Some("fx_quote_needs_refresh") => make(FxQuoteNeedsRefresh),
            Some("insufficient_funds") => make(InsufficientFunds),
            Some("invalid_payment_method") => {
                let mut e = make(InvalidPaymentMethod);
                e.invalid_param = Self::str_field(error_data, "invalid_param");
                e
            }
            Some("invalid_payout_method") => make(InvalidPayoutMethod),
            Some("invalid_vaulted_credential") => {
                let mut e = make(InvalidVaultedCredential);
                e.invalid_param = Self::str_field(error_data, "invalid_param");
                e
            }
            Some("not_cancelable") => make(NotCancelable),
            Some("quota_exceeded") => make(QuotaExceeded),
            Some("rate_limit") => make(RateLimit),
            Some("recipient_not_notifiable") => make(RecipientNotNotifiable),
            Some("temporary_session_expired") => make(TemporarySessionExpired),
            Some("verification_attempt_failed") => {
                let mut e = make(VerificationAttemptFailed);
                e.verification_status = Self::str_field(error_data, "verification_status");
                e
            }
            Some("verification_expired") => {
                let mut e = make(VerificationExpired);
                e.verification_status = Self::str_field(error_data, "verification_status");
                e
            }
            Some("verification_not_initiated") => {
                let mut e = make(VerificationNotInitiated);
                e.verification_status = Self::str_field(error_data, "verification_status");
                e
            }
            // The end of the section generated from our OpenAPI spec
            _ => Self::specific_v1_api_error(rbody, rcode, rheaders, resp, error_data),
        }
    }

    fn specific_oauth_error(rbody: &str, rcode: u16, rheaders: &CaseInsensitiveArray, resp: &Value, error_code: &str) -> ApiError {
        let description = Self::str_field(resp, "error_description").unwrap_or_else(|| error_code.to_string());
        use ApiErrorKind::*;
        let kind = match error_code {
            "invalid_client" => OAuthInvalidClient,
            "invalid_grant" => OAuthInvalidGrant,
            "invalid_request" => OAuthInvalidRequest,
            "invalid_scope" => OAuthInvalidScope,
            "unsupported_grant_type" => OAuthUnsupportedGrantType,
            "unsupported_response_type" => OAuthUnsupportedResponseType,
            _ => OAuthUnknownOAuthError,
        };
        ApiError::factory(kind, Some(&description), Some(rcode), Some(rbody), Some(resp.clone()), Some(rheaders.clone()), Some(error_code))
    }

    /// Formats app info for the `User-Agent` header.
    pub fn format_app_info(app_info: Option<&Value>) -> Option<String> {
        let app_info = app_info?;
        let mut string = app_info.get("name").map(Value::to_php_string).unwrap_or_default();
        if let Some(v) = app_info.get("version").filter(|v| !v.is_null()) {
            string.push('/');
            string.push_str(&v.to_php_string());
        }
        if let Some(v) = app_info.get("url").filter(|v| !v.is_null()) {
            string.push_str(&format!(" ({})", v.to_php_string()));
        }
        Some(string)
    }

    /// Port of `_isDisabled`: is `function_name` in a comma-separated
    /// `disable_functions` list?
    pub fn is_disabled(disable_functions_output: &str, function_name: &str) -> bool {
        disable_functions_output.split(',').any(|f| f.trim() == function_name)
    }

    /// Detects whether we are running under an AI coding agent.
    pub fn detect_ai_agent(get_env: &dyn Fn(&str) -> Option<String>) -> String {
        for (var, name) in AI_AGENTS {
            if let Some(val) = get_env(var) {
                if !val.is_empty() {
                    return name.to_string();
                }
            }
        }
        String::new()
    }

    /// The counterpart of `php_uname('s') . ' ' . php_uname('r') . ' ' .
    /// php_uname('m')`: system name, kernel release (where the system exposes
    /// it under `/proc`) and machine architecture.
    fn platform() -> String {
        static PLATFORM: LazyLock<String> = LazyLock::new(|| {
            let read = |path: &str| std::fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let mut parts = vec![read("/proc/sys/kernel/ostype").unwrap_or_else(|| std::env::consts::OS.to_string())];
            parts.extend(read("/proc/sys/kernel/osrelease"));
            parts.push(std::env::consts::ARCH.to_string());
            parts.join(" ")
        });
        PLATFORM.clone()
    }

    /// Port of `_defaultHeaders`.
    pub fn default_headers(api_key: &str, client_info: Option<&Map>, app_info: Option<&Value>, api_mode: &str) -> IndexMap<String, String> {
        let mut ua_string = format!("Stripe/{api_mode} RustBindings/{}", Stripe::VERSION);

        let stripe_app_info = Stripe::get_app_info();
        let app_info = app_info.filter(|v| v.is_truthy()).or(stripe_app_info.as_ref());

        let mut ua = Map::new();
        ua.insert("bindings_version".into(), Value::from(Stripe::VERSION));
        ua.insert("lang".into(), Value::from("rust"));
        ua.insert("lang_version".into(), Value::from(env!("STRIPE_RUSTC_VERSION")));
        if Stripe::get_enable_telemetry() {
            if let Some(id) = crate::telemetry_id::TelemetryId::get() {
                ua.insert("telemetry_id".into(), Value::from(id));
            }
            // only get general platform information, e.g. `Linux 6.8.0 x86_64`
            ua.insert("platform".into(), Value::from(Self::platform()));
        }
        if let Some(client_info) = client_info.filter(|m| !m.is_empty()) {
            let mut merged = client_info.clone();
            for (k, v) in ua {
                merged.insert(k, v);
            }
            ua = merged;
        }
        if let Some(app_info) = app_info {
            if let Some(formatted) = Self::format_app_info(Some(app_info)) {
                ua_string.push(' ');
                ua_string.push_str(&formatted);
            }
            ua.insert("application".into(), app_info.clone());
        }

        let ai_agent = Self::detect_ai_agent(&default_get_env);
        if !ai_agent.is_empty() {
            ua_string.push_str(&format!(" AIAgent/{ai_agent}"));
            ua.insert("ai_agent".into(), Value::from(ai_agent));
        }

        let mut headers = IndexMap::new();
        headers.insert("X-Stripe-Client-User-Agent".to_string(), php_json::encode(&Value::Map(ua)));
        headers.insert("User-Agent".to_string(), ua_string);
        headers.insert("Authorization".to_string(), format!("Bearer {api_key}"));
        headers.insert("Stripe-Version".to_string(), Stripe::get_api_version().unwrap_or_default());
        headers
    }

    /// Port of `validatePath`: asserts that a request path is origin-relative,
    /// i.e. that it begins with a single "/" and carries no scheme, authority
    /// or userinfo.
    ///
    /// The absolute URL is built by concatenating the API base onto this
    /// path, and no base URL ends in a slash. A path like
    /// "@evil.example/v1/x" or ".evil.example/v1/x" would modify the resulting
    /// host and direct the request (including the API key) to a non-Stripe
    /// host. "." and ".." segments (also percent-encoded, and with "%2F"
    /// counted as a separator) are rejected because HTTP clients and proxies
    /// remove them, which changes the endpoint that is called.
    pub fn validate_path(url: &str) -> Result<()> {
        if !url.starts_with('/') || url.starts_with("//") {
            return Err(Error::invalid_argument("Request path must be a string beginning with a single \"/\"."));
        }

        if !Self::php_parse_url_accepts_path(url) {
            return Err(Error::invalid_argument("Request path may not contain a scheme or authority."));
        }

        let end = url.find(['?', '#']).unwrap_or(url.len());
        let path = &url[..end];
        let lowered = path.replace("%2f", "/").replace("%2F", "/");
        for segment in lowered.split('/') {
            let seg = segment.to_lowercase().replace("%2e", ".");
            if seg == "." || seg == ".." {
                // The message leaves out the query string, which can carry
                // secrets such as a client_secret.
                return Err(Error::invalid_argument(format!("Request path may not contain a \".\" or \"..\" segment, got: \"{path}\"")));
            }
        }
        Ok(())
    }

    /// What PHP's `parse_url()` makes of a string that starts with a single
    /// "/": it is a plain path (no scheme, host or user) unless the first ":"
    /// sits before any "?" or "#" and is followed by one to five digits and
    /// then "/" or the end of the string. PHP reads that as a port, finds no
    /// host to go with it and returns `false`.
    fn php_parse_url_accepts_path(url: &str) -> bool {
        let bytes = url.as_bytes();
        let Some(colon) = bytes.iter().position(|&b| b == b':') else { return true };
        let query_start = bytes.iter().position(|&b| b == b'?' || b == b'#').unwrap_or(bytes.len());
        if colon + 1 >= bytes.len() || colon >= query_start {
            return true;
        }
        let digits = bytes[colon + 1..].iter().take(6).take_while(|b| b.is_ascii_digit()).count();
        let after = bytes.get(colon + 1 + digits);
        !((1..6).contains(&digits) && (after.is_none() || after == Some(&b'/')))
    }

    /// Port of `assertNoHeaderInjection`: rejects CR, LF and NUL in a header
    /// name or value. Header lines are assembled by concatenation, so a
    /// newline in either half would let the remainder be parsed as additional
    /// headers.
    pub fn assert_no_header_injection(header: &str, value: &str) -> Result<()> {
        for part in [header, value] {
            if part.contains(['\r', '\n', '\0']) {
                return Err(Error::invalid_argument("Header names and values may not contain CR, LF or NUL characters."));
            }
        }
        Ok(())
    }

    /// Port of `_prepareRequest`. Returns
    /// `(abs_url, raw_headers, params, has_file, api_key)`.
    pub fn prepare_request(&self, _method: &str, url: &str, params: Value, headers: IndexMap<String, String>, api_mode: &str) -> Result<(String, Vec<String>, Value, bool, String)> {
        crate::util::agent_plugin_hint::AgentPluginHint::maybe_emit();

        let my_api_key = match &self.api_key {
            Some(k) if !k.is_empty() && k != "0" => Some(k.clone()),
            // A request that belongs to a client never borrows the
            // process-wide key.
            _ if self.scope.is_some() => None,
            _ => Stripe::global_api_key(),
        };
        RequestOptions::assert_api_key_attached(my_api_key.as_deref())?;
        let my_api_key = match my_api_key {
            Some(k) if !k.is_empty() && k != "0" => k,
            _ => {
                let msg = "No API key provided.  (HINT: set your API key using \
                           \"Stripe::setApiKey(<API-KEY>)\".  You can generate API keys from \
                           the Stripe web interface.  See https://stripe.com/api for \
                           details, or email support@stripe.com if you have any questions.";
                return Err(Error::api(ApiErrorKind::Authentication, msg));
            }
        };

        // Clients can supply arbitrary additional keys to be included in the
        // X-Stripe-Client-User-Agent header via the optional
        // get_user_agent_info() method
        let client_ua_info = self.effective_http_client().get_user_agent_info();

        if let Value::Map(m) = &params {
            let option_keys_in_params: Vec<&str> = OPTIONS_KEYS.iter().copied().filter(|k| m.contains_key(*k)).collect();
            if !option_keys_in_params.is_empty() {
                let message = format!(
                    "Options found in $params: {}. Options should be passed in their own array after $params. (HINT: pass an empty array to $params if you do not have any.)",
                    option_keys_in_params.join(", ")
                );
                Stripe::trigger_warning(&message);
            }
        }

        Self::validate_path(url)?;

        let abs_url = format!("{}{}", self.api_base, url);
        let mut params = if api_mode == "v1" { Self::encode_objects(&params) } else { params };
        let mut default_headers = Self::default_headers(&my_api_key, client_ua_info.as_ref(), self.app_info.as_ref(), api_mode);

        // `Stripe::$accountId` belongs to the static API. A client has its own
        // `stripe_account` setting, and must not inherit a process-wide one.
        if self.scope.is_none() {
            if let Some(account_id) = Stripe::global_account_id().filter(|a| !a.is_empty()) {
                default_headers.insert("Stripe-Account".into(), account_id);
            }
        }

        if self.telemetry_enabled() {
            if let Some(t) = self.last_request_telemetry() {
                default_headers.insert("X-Stripe-Client-Telemetry".into(), Self::telemetry_json(&t));
            }
        }

        let mut has_file = false;
        if let Value::Map(m) = &mut params {
            for (_k, v) in m.iter_mut() {
                if let Value::File(f) = v {
                    has_file = true;
                    if f.is_resource {
                        *v = Value::File(Self::process_resource_param(f)?);
                    }
                }
            }
        }

        if has_file {
            default_headers.insert("Content-Type".into(), "multipart/form-data".into());
        } else if api_mode == "v2" {
            default_headers.insert("Content-Type".into(), "application/json".into());
        } else if api_mode == "v1" {
            default_headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
        } else {
            return Err(Error::invalid_argument(format!("Unknown API mode: {api_mode}")));
        }

        let mut combined_headers = default_headers;
        for (k, v) in headers {
            combined_headers.insert(k, v);
        }
        if combined_headers.get("Stripe-Account").is_some_and(|v| v == RequestOptions::STRIPE_ACCOUNT_UNSET) {
            combined_headers.shift_remove("Stripe-Account");
        }

        let mut raw_headers = Vec::new();
        for (header, value) in &combined_headers {
            Self::assert_no_header_injection(header, value)?;
            raw_headers.push(format!("{header}: {value}"));
        }

        Ok((abs_url, raw_headers, params, has_file, my_api_key))
    }

    /// Emits the `Stripe-Notice` response header as a warning.
    pub fn maybe_emit_stripe_notice(rheaders: &CaseInsensitiveArray, get_env: &dyn Fn(&str) -> Option<String>) {
        let Some(notice) = rheaders.get("stripe-notice") else { return };
        let ai_agent = Self::detect_ai_agent(get_env);
        let suppression_value = get_env("STRIPE_SUPPRESS_NOTICES");
        let should_suppress = ai_agent.is_empty() && suppression_value.is_some_and(|v| v.to_lowercase() == "true");
        if should_suppress {
            return;
        }
        let mut notice = notice.to_string();
        if ai_agent.is_empty() {
            notice.push_str("\nTo suppress Stripe notices in test and sandbox environments, set the STRIPE_SUPPRESS_NOTICES environment variable to true.");
        }
        Stripe::trigger_warning(&notice);
    }

    #[allow(clippy::too_many_arguments)]
    async fn request_raw(
        &self,
        method: &str,
        url: &str,
        params: Value,
        headers: IndexMap<String, String>,
        api_mode: &str,
        usage: &[&str],
        max_network_retries: Option<i64>,
    ) -> Result<(String, u16, CaseInsensitiveArray, String)> {
        let (abs_url, raw_headers, params, has_file, my_api_key) = self.prepare_request(method, url, params, headers, api_mode)?;

        // check for NULL bytes in the URL; this is a common mistake when
        // constructing URLs from user input
        if abs_url.contains('\0') || abs_url.contains("%00") {
            let mut e = ApiError::new(ApiErrorKind::InvalidRequest, "URLs may not contain null bytes ('\\0'); double check any IDs you're including with the request.");
            e.error = None;
            return Err(e.into());
        }

        let request_start_ms = util::current_time_millis();

        let (rbody, rcode, rheaders): RawResponse = self.effective_http_client().request(method, &abs_url, &raw_headers, &params, has_file, api_mode, max_network_retries).await?;

        if let Some(request_id) = rheaders.get("request-id").filter(|s| !s.is_empty()) {
            let telemetry = RequestTelemetry { request_id: request_id.to_string(), request_duration: util::current_time_millis() - request_start_ms, usage: usage.iter().map(|s| s.to_string()).collect() };
            self.record_request_telemetry(telemetry);
        }

        Ok((rbody, rcode, rheaders, my_api_key))
    }

    #[allow(clippy::too_many_arguments)]
    async fn request_raw_streaming(
        &self,
        method: &str,
        url: &str,
        params: Value,
        headers: IndexMap<String, String>,
        api_mode: &str,
        _usage: &[&str],
        read_body_chunk: ReadBodyChunk<'_>,
        max_network_retries: Option<i64>,
    ) -> Result<(String, u16, CaseInsensitiveArray, String)> {
        let (abs_url, raw_headers, params, has_file, my_api_key) = self.prepare_request(method, url, params, headers, api_mode)?;

        let request_start_ms = util::current_time_millis();

        let (rbody, rcode, rheaders): RawResponse =
            self.effective_streaming_http_client().request_stream(method, &abs_url, &raw_headers, &params, has_file, read_body_chunk, api_mode, max_network_retries).await?;

        if let Some(request_id) = rheaders.get("request-id").filter(|s| !s.is_empty()) {
            let telemetry = RequestTelemetry { request_id: request_id.to_string(), request_duration: util::current_time_millis() - request_start_ms, usage: vec![] };
            self.record_request_telemetry(telemetry);
        }

        Ok((rbody, rcode, rheaders, my_api_key))
    }

    /// Port of `_processResourceParam`.
    fn process_resource_param(resource: &FileParam) -> Result<FileParam> {
        if !resource.is_plain_file {
            return Err(Error::invalid_argument("Only plainfile resource streams are supported"));
        }
        // We don't have the filename or mimetype, but the API doesn't care
        Ok(FileParam::new(resource.path.clone()))
    }

    /// Port of `_interpretResponse`: decodes the body and raises API errors.
    pub fn interpret_response(&self, rbody: &str, rcode: u16, rheaders: &CaseInsensitiveArray, api_mode: &str) -> Result<Value> {
        let resp = match serde_json::from_str::<serde_json::Value>(rbody) {
            Ok(v) => Value::from(v),
            Err(e) => {
                // json_last_error(): JSON_ERROR_CTRL_CHAR is 3, JSON_ERROR_SYNTAX is 4.
                let json_error = if e.to_string().starts_with("control character") { 3 } else { 4 };
                let msg = format!("Invalid response body from API: {rbody} (HTTP response code was {rcode}, json_last_error() was {json_error})");
                return Err(Error::unexpected_value(msg));
            }
        };

        if !(200..300).contains(&rcode) {
            return Err(self.handle_error_response(rbody, rcode, rheaders, &resp, api_mode));
        }

        Ok(resp)
    }

    /// Sets the HTTP client used for all requests.
    pub fn set_http_client(client: Arc<dyn ClientInterface>) {
        statics_write(|s| s.http_client = Some(client));
    }

    /// Forgets the injected HTTP clients (PHP: `setHttpClient(null)`); the
    /// default client is used again.
    pub fn reset_http_clients() {
        statics_write(|s| {
            s.http_client = None;
            s.streaming_http_client = None;
        });
    }

    /// Sets the HTTP client used for streaming requests.
    pub fn set_streaming_http_client(client: Arc<dyn StreamingClientInterface>) {
        statics_write(|s| s.streaming_http_client = Some(client));
    }

    /// Resets any stateful telemetry data.
    pub fn reset_telemetry() {
        statics_write(|s| s.request_telemetry = None);
    }

    /// The current request telemetry, if any (test hook).
    pub fn request_telemetry() -> Option<RequestTelemetry> {
        statics_read(|s| s.request_telemetry.clone())
    }

    pub fn http_client() -> Arc<dyn ClientInterface> {
        if let Some(c) = statics_read(|s| s.http_client.clone()) {
            return c;
        }
        let client: Arc<dyn ClientInterface> = ReqwestClient::instance();
        statics_write(|s| s.http_client.get_or_insert(client).clone())
    }

    pub fn streaming_http_client() -> Arc<dyn StreamingClientInterface> {
        if let Some(c) = statics_read(|s| s.streaming_http_client.clone()) {
            return c;
        }
        let client: Arc<dyn StreamingClientInterface> = ReqwestClient::instance();
        statics_write(|s| s.streaming_http_client.get_or_insert(client).clone())
    }
}
