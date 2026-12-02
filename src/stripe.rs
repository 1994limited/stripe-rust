//! Global configuration: the port of the static `Stripe\Stripe` class.

use crate::util::api_version;
use crate::util::default_logger::DefaultLogger;
use crate::util::logger_interface::LoggerInterface;
use crate::value::Value;
use std::sync::{Arc, LazyLock, RwLock};

#[derive(Clone)]
struct Config {
    api_key: Option<String>,
    #[cfg(feature = "legacy-static-api")]
    client_id: Option<String>,
    api_base: String,
    connect_base: String,
    api_upload_base: String,
    api_version: Option<String>,
    account_id: Option<String>,
    ca_bundle_path: Option<String>,
    verify_ssl_certs: bool,
    app_info: Option<Value>,
    logger: Option<Arc<dyn LoggerInterface>>,
    max_network_retries: i64,
    enable_telemetry: bool,
    max_network_retry_delay: f64,
    initial_network_retry_delay: f64,
    warning_handler: Option<Arc<dyn Fn(&str) + Send + Sync>>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            api_key: None,
            #[cfg(feature = "legacy-static-api")]
            client_id: None,
            api_base: Stripe::DEFAULT_API_BASE.to_string(),
            connect_base: Stripe::DEFAULT_CONNECT_BASE.to_string(),
            api_upload_base: Stripe::DEFAULT_UPLOAD_BASE.to_string(),
            api_version: Some(api_version::CURRENT.to_string()),
            account_id: None,
            ca_bundle_path: None,
            verify_ssl_certs: true,
            app_info: None,
            logger: None,
            max_network_retries: 0,
            enable_telemetry: true,
            max_network_retry_delay: 2.0,
            initial_network_retry_delay: 0.5,
            warning_handler: None,
        }
    }
}

/// Accepted by the nullable string setters: a string, an `Option`, or `()`
/// for PHP's `null`.
pub trait IntoOptString {
    fn into_opt_string(self) -> Option<String>;
}
impl IntoOptString for &str {
    fn into_opt_string(self) -> Option<String> {
        Some(self.to_string())
    }
}
impl IntoOptString for String {
    fn into_opt_string(self) -> Option<String> {
        Some(self)
    }
}
impl IntoOptString for &String {
    fn into_opt_string(self) -> Option<String> {
        Some(self.clone())
    }
}
impl IntoOptString for Option<String> {
    fn into_opt_string(self) -> Option<String> {
        self
    }
}
impl IntoOptString for Option<&str> {
    fn into_opt_string(self) -> Option<String> {
        self.map(String::from)
    }
}
impl IntoOptString for () {
    fn into_opt_string(self) -> Option<String> {
        None
    }
}

static CONFIG: LazyLock<RwLock<Config>> = LazyLock::new(|| RwLock::new(Config::default()));

fn read<T>(f: impl FnOnce(&Config) -> T) -> T {
    f(&CONFIG.read().unwrap_or_else(|e| e.into_inner()))
}
fn write(f: impl FnOnce(&mut Config)) {
    f(&mut CONFIG.write().unwrap_or_else(|e| e.into_inner()))
}

/// Process-wide Stripe configuration.
///
/// A [`StripeClient`](crate::StripeClient) carries its own credentials, API
/// bases and HTTP client, and so does every object it returns; nothing here
/// is needed to use one. What remains process-wide is ambient configuration
/// (logger, warning handler, retry delays, TLS settings of the default HTTP
/// client) and the defaults of stripe-php's resource-level static API.
///
/// The process-wide *credentials* (`set_api_key`, `set_client_id`,
/// `set_account_id` and their getters) only exist with the
/// `legacy-static-api` cargo feature.
pub struct Stripe;

impl Stripe {
    pub const VERSION: &'static str = "23.1.0";
    pub const DEFAULT_API_BASE: &'static str = "https://api.stripe.com";
    pub const DEFAULT_CONNECT_BASE: &'static str = "https://connect.stripe.com";
    pub const DEFAULT_UPLOAD_BASE: &'static str = "https://files.stripe.com";

    /// The process-wide API key (see [`Stripe::set_api_key`]).
    #[cfg(feature = "legacy-static-api")]
    pub fn get_api_key() -> Option<String> {
        Self::global_api_key()
    }
    /// The process-wide API key. Without the `legacy-static-api` feature
    /// nothing can set it, so it is always `None`.
    pub(crate) fn global_api_key() -> Option<String> {
        read(|c| c.api_key.clone())
    }
    /// Process-wide credential, used only by the static resource API
    /// (`Customer::retrieve(...)`). Every task in the process shares it, so a
    /// server handling more than one Stripe account must not use it: build a
    /// [`crate::StripeClient`] per account instead. Only available with the
    /// `legacy-static-api` cargo feature, which is off by default.
    #[cfg(feature = "legacy-static-api")]
    pub fn set_api_key(api_key: impl IntoOptString) {
        let v = api_key.into_opt_string();
        write(|c| c.api_key = v);
    }
    /// The process-wide OAuth client ID (see [`Stripe::set_client_id`]).
    #[cfg(feature = "legacy-static-api")]
    pub fn get_client_id() -> Option<String> {
        read(|c| c.client_id.clone())
    }
    /// Process-wide credential, used only by the static resource API
    /// (`Customer::retrieve(...)`). Every task in the process shares it, so a
    /// server handling more than one Stripe account must not use it: build a
    /// [`crate::StripeClient`] per account instead. Only available with the
    /// `legacy-static-api` cargo feature, which is off by default.
    #[cfg(feature = "legacy-static-api")]
    pub fn set_client_id(client_id: impl IntoOptString) {
        let v = client_id.into_opt_string();
        write(|c| c.client_id = v);
    }

    /// `Stripe::$apiBase`.
    pub fn api_base() -> String {
        read(|c| c.api_base.clone())
    }
    pub fn set_api_base(base: impl Into<String>) {
        let v = base.into();
        write(|c| c.api_base = v);
    }
    /// `Stripe::$connectBase`.
    pub fn connect_base() -> String {
        read(|c| c.connect_base.clone())
    }
    pub fn set_connect_base(base: impl Into<String>) {
        let v = base.into();
        write(|c| c.connect_base = v);
    }
    /// `Stripe::$apiUploadBase`.
    pub fn api_upload_base() -> String {
        read(|c| c.api_upload_base.clone())
    }
    pub fn set_api_upload_base(base: impl Into<String>) {
        let v = base.into();
        write(|c| c.api_upload_base = v);
    }

    pub fn get_logger() -> Arc<dyn LoggerInterface> {
        read(|c| c.logger.clone()).unwrap_or_else(|| Arc::new(DefaultLogger::default()))
    }
    pub fn set_logger(logger: Option<Arc<dyn LoggerInterface>>) {
        write(|c| c.logger = logger);
    }

    pub fn get_api_version() -> Option<String> {
        read(|c| c.api_version.clone())
    }
    pub fn set_api_version(v: impl IntoOptString) {
        let v = v.into_opt_string();
        write(|c| c.api_version = v);
    }
    /// `Stripe::$majorApiVersion`.
    pub fn major_api_version() -> &'static str {
        api_version::CURRENT_MAJOR
    }

    /// The configured CA bundle path. stripe-php falls back to the bundle it
    /// ships; this port ships none (the HTTP client uses its built-in roots),
    /// so an unset or empty path is `None`.
    pub fn get_ca_bundle_path() -> Option<String> {
        read(|c| c.ca_bundle_path.clone()).filter(|p| !p.is_empty() && p != "0")
    }
    pub fn set_ca_bundle_path(v: impl IntoOptString) {
        let v = v.into_opt_string();
        write(|c| c.ca_bundle_path = v);
    }
    pub fn get_verify_ssl_certs() -> bool {
        read(|c| c.verify_ssl_certs)
    }
    pub fn set_verify_ssl_certs(verify: bool) {
        write(|c| c.verify_ssl_certs = verify);
    }

    /// The process-wide connected account ID (see
    /// [`Stripe::set_account_id`]).
    #[cfg(feature = "legacy-static-api")]
    pub fn get_account_id() -> Option<String> {
        Self::global_account_id()
    }
    pub(crate) fn global_account_id() -> Option<String> {
        read(|c| c.account_id.clone())
    }
    /// Process-wide credential, used only by the static resource API
    /// (`Customer::retrieve(...)`). Every task in the process shares it, so a
    /// server handling more than one Stripe account must not use it: build a
    /// [`crate::StripeClient`] per account instead. Only available with the
    /// `legacy-static-api` cargo feature, which is off by default.
    #[cfg(feature = "legacy-static-api")]
    pub fn set_account_id(v: impl IntoOptString) {
        let v = v.into_opt_string();
        write(|c| c.account_id = v);
    }

    /// The app info as a map with `name`, `partner_id`, `url`, `version`.
    pub fn get_app_info() -> Option<Value> {
        read(|c| c.app_info.clone())
    }
    pub fn set_app_info(app_name: &str, app_version: Option<&str>, app_url: Option<&str>, app_partner_id: Option<&str>) {
        write(|c| {
            // Like PHP, update the existing array in place.
            let mut m = match c.app_info.take() {
                Some(Value::Map(m)) => m,
                _ => crate::value::Map::new(),
            };
            m.insert("name".into(), Value::from(app_name));
            m.insert("partner_id".into(), Value::from(app_partner_id));
            m.insert("url".into(), Value::from(app_url));
            m.insert("version".into(), Value::from(app_version));
            c.app_info = Some(Value::Map(m));
        });
    }
    /// Clears the app info (PHP: `Stripe::$appInfo = null`).
    pub fn clear_app_info() {
        write(|c| c.app_info = None);
    }

    pub fn get_max_network_retries() -> i64 {
        read(|c| c.max_network_retries)
    }
    pub fn set_max_network_retries(n: i64) {
        write(|c| c.max_network_retries = n);
    }
    pub fn get_max_network_retry_delay() -> f64 {
        read(|c| c.max_network_retry_delay)
    }
    pub fn get_initial_network_retry_delay() -> f64 {
        read(|c| c.initial_network_retry_delay)
    }
    /// Test hook: PHP tests set these private statics through reflection.
    pub fn set_network_retry_delays(max: f64, initial: f64) {
        write(|c| {
            c.max_network_retry_delay = max;
            c.initial_network_retry_delay = initial;
        });
    }

    pub fn get_enable_telemetry() -> bool {
        read(|c| c.enable_telemetry)
    }
    pub fn set_enable_telemetry(enable: bool) {
        write(|c| c.enable_telemetry = enable);
    }

    /// Installs a handler for warnings (PHP's `trigger_error(..., E_USER_WARNING)`).
    /// Without a handler, warnings go to the logger.
    pub fn set_warning_handler(handler: Option<Arc<dyn Fn(&str) + Send + Sync>>) {
        write(|c| c.warning_handler = handler);
    }

    /// The port of `trigger_error($message, E_USER_WARNING)`.
    pub fn trigger_warning(message: &str) {
        match read(|c| c.warning_handler.clone()) {
            Some(h) => h(message),
            None => Stripe::get_logger().error(message),
        }
    }
}
