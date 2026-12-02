//! Errors.
//!
//! Every fallible call in this crate returns [`Error`]. It implements
//! [`std::error::Error`] (`Send + Sync + 'static`), so `?` converts it into
//! `Box<dyn std::error::Error + Send + Sync>`, `anyhow::Error` and friends,
//! and its `Display` is one line: the message.
//!
//! ```
//! # fn charge() -> Result<(), stripe::Error> { Ok(()) }
//! match charge() {
//!     Ok(()) => {}
//!     Err(e) if e.is_card_error() => println!("declined: {:?}", e.decline_code()),
//!     Err(e) if e.is_retryable() => println!("try again later: {e}"),
//!     Err(e) => println!("{e} (status {:?}, request {:?})", e.status(), e.request_id()),
//! }
//! ```
//!
//! stripe-php's exception hierarchy (`Stripe\Exception\*`) is one [`Error`]
//! enum here: every `ApiErrorException` subclass is an [`ApiError`] tagged
//! with an [`ApiErrorKind`].

use crate::stripe_object::StripeObject;
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::value::Value;
use std::fmt;
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, Error>;

/// The concrete `ApiErrorException` subclass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ApiErrorKind {
    AlreadyCanceled,
    ApiConnection,
    Authentication,
    BlockedByStripe,
    CannotProceed,
    CapabilityNotEnabled,
    Card,
    ControlledByAlternateResource,
    FeatureNotEnabled,
    FinancialAccountNotOpen,
    FxQuoteNeedsRefresh,
    Idempotency,
    InsufficientFunds,
    InvalidPaymentMethod,
    InvalidPayoutMethod,
    InvalidRequest,
    InvalidVaultedCredential,
    NotCancelable,
    Permission,
    QuotaExceeded,
    RateLimit,
    RecipientNotNotifiable,
    TemporarySessionExpired,
    UnknownApiError,
    VerificationAttemptFailed,
    VerificationExpired,
    VerificationNotInitiated,
    OAuthInvalidClient,
    OAuthInvalidGrant,
    OAuthInvalidRequest,
    OAuthInvalidScope,
    OAuthUnknownOAuthError,
    OAuthUnsupportedGrantType,
    OAuthUnsupportedResponseType,
}

impl ApiErrorKind {
    /// Whether this is one of the `Exception\OAuth\*` errors.
    pub fn is_oauth(self) -> bool {
        use ApiErrorKind::*;
        matches!(
            self,
            OAuthInvalidClient | OAuthInvalidGrant | OAuthInvalidRequest | OAuthInvalidScope | OAuthUnknownOAuthError | OAuthUnsupportedGrantType | OAuthUnsupportedResponseType
        )
    }

    /// The PHP exception class this kind corresponds to, without namespace.
    pub fn exception_name(self) -> &'static str {
        use ApiErrorKind::*;
        match self {
            AlreadyCanceled => "AlreadyCanceledException",
            ApiConnection => "ApiConnectionException",
            Authentication => "AuthenticationException",
            BlockedByStripe => "BlockedByStripeException",
            CannotProceed => "CannotProceedException",
            CapabilityNotEnabled => "CapabilityNotEnabledException",
            Card => "CardException",
            ControlledByAlternateResource => "ControlledByAlternateResourceException",
            FeatureNotEnabled => "FeatureNotEnabledException",
            FinancialAccountNotOpen => "FinancialAccountNotOpenException",
            FxQuoteNeedsRefresh => "FxQuoteNeedsRefreshException",
            Idempotency => "IdempotencyException",
            InsufficientFunds => "InsufficientFundsException",
            InvalidPaymentMethod => "InvalidPaymentMethodException",
            InvalidPayoutMethod => "InvalidPayoutMethodException",
            InvalidRequest => "InvalidRequestException",
            InvalidVaultedCredential => "InvalidVaultedCredentialException",
            NotCancelable => "NotCancelableException",
            Permission => "PermissionException",
            QuotaExceeded => "QuotaExceededException",
            RateLimit => "RateLimitException",
            RecipientNotNotifiable => "RecipientNotNotifiableException",
            TemporarySessionExpired => "TemporarySessionExpiredException",
            UnknownApiError => "UnknownApiErrorException",
            VerificationAttemptFailed => "VerificationAttemptFailedException",
            VerificationExpired => "VerificationExpiredException",
            VerificationNotInitiated => "VerificationNotInitiatedException",
            OAuthInvalidClient => "OAuth\\InvalidClientException",
            OAuthInvalidGrant => "OAuth\\InvalidGrantException",
            OAuthInvalidRequest => "OAuth\\InvalidRequestException",
            OAuthInvalidScope => "OAuth\\InvalidScopeException",
            OAuthUnknownOAuthError => "OAuth\\UnknownOAuthErrorException",
            OAuthUnsupportedGrantType => "OAuth\\UnsupportedGrantTypeException",
            OAuthUnsupportedResponseType => "OAuth\\UnsupportedResponseTypeException",
        }
    }
}

/// The transport failure underneath a connection error: what
/// [`std::error::Error::source`] returns for an [`ApiError`] of kind
/// [`ApiErrorKind::ApiConnection`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkError {
    /// The closest curl error number (see `stripe::http_client::curl_errno`),
    /// as stripe-php reports it: 7 could not connect, 28 timed out, ...
    pub errno: i32,
    /// The HTTP client's own description of the failure, including the
    /// chain of underlying causes (DNS, TLS, I/O).
    pub message: String,
}

impl NetworkError {
    pub fn new(errno: i32, message: impl Into<String>) -> Self {
        NetworkError { errno, message: message.into() }
    }
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.message.is_empty() { write!(f, "network error (errno {})", self.errno) } else { f.write_str(&self.message) }
    }
}

impl std::error::Error for NetworkError {}

/// An error reported by the Stripe API, or a failure to reach it (the port
/// of `ApiErrorException` and all of its subclasses).
///
/// `Display` is the message on one line. Everything else is behind
/// accessors: [`status`](Self::status), [`code`](Self::code),
/// [`request_id`](Self::request_id), [`param`](Self::param),
/// [`decline_code`](Self::decline_code), [`error_object`](Self::error_object).
#[derive(Clone)]
pub struct ApiError {
    pub kind: ApiErrorKind,
    /// The message as stripe-php's `getMessage()` reports it: prefixed with
    /// `[request id] ` when the response carried one. See
    /// [`ApiError::message`] for the message alone.
    pub message: String,
    pub http_status: Option<u16>,
    pub http_body: Option<String>,
    pub json_body: Option<Value>,
    pub http_headers: Option<CaseInsensitiveArray>,
    pub request_id: Option<String>,
    pub stripe_code: Option<String>,
    /// `ErrorObject` (or `OAuthErrorObject` for OAuth errors).
    pub error: Option<StripeObject>,
    /// `CardException::getDeclineCode`.
    pub decline_code: Option<String>,
    /// `getStripeParam` on card / invalid request / rate limit errors.
    pub stripe_param: Option<String>,
    /// `CannotProceedException::getReason`.
    pub reason: Option<String>,
    /// `getInvalidParam` on invalid payment method / vaulted credential errors.
    pub invalid_param: Option<String>,
    /// `getVerificationStatus` on the verification errors.
    pub verification_status: Option<String>,
    /// The underlying failure, for connection errors.
    pub(crate) source: Option<Arc<dyn std::error::Error + Send + Sync + 'static>>,
}

impl ApiError {
    /// A bare error with only a message (`new FooException($message)`).
    pub fn new(kind: ApiErrorKind, message: impl Into<String>) -> Self {
        ApiError {
            kind,
            message: message.into(),
            http_status: None,
            http_body: None,
            json_body: None,
            http_headers: None,
            request_id: None,
            stripe_code: None,
            error: None,
            decline_code: None,
            stripe_param: None,
            reason: None,
            invalid_param: None,
            verification_status: None,
            source: None,
        }
    }

    /// Port of `ApiErrorException::factory`.
    pub fn factory(
        kind: ApiErrorKind,
        message: Option<&str>,
        http_status: Option<u16>,
        http_body: Option<&str>,
        json_body: Option<Value>,
        http_headers: Option<CaseInsensitiveArray>,
        stripe_code: Option<&str>,
    ) -> Self {
        let request_id = http_headers.as_ref().and_then(|h| h.get("Request-Id")).map(|s| s.to_string());
        let message = message.unwrap_or("");
        let message = match &request_id {
            Some(id) => format!("[{id}] {message}"),
            None => message.to_string(),
        };
        let mut e = ApiError::new(kind, message);
        e.http_status = http_status;
        e.http_body = http_body.map(|s| s.to_string());
        e.json_body = json_body;
        e.http_headers = http_headers;
        e.stripe_code = stripe_code.map(|s| s.to_string());
        e.request_id = request_id;
        e.error = e.construct_error_object();
        e
    }

    fn construct_error_object(&self) -> Option<StripeObject> {
        let body = self.json_body.as_ref()?;
        if self.kind.is_oauth() {
            return Some(crate::error_object::oauth_error_object_from(body));
        }
        let err = body.get("error")?;
        Some(crate::error_object::error_object_from(err))
    }

    /// Attaches the underlying failure, returned by
    /// [`std::error::Error::source`].
    pub fn with_source(mut self, source: impl std::error::Error + Send + Sync + 'static) -> Self {
        self.source = Some(Arc::new(source));
        self
    }

    /// The error message, without the `[request id]` prefix stripe-php puts
    /// in front of it (see [`ApiError::request_id`]).
    pub fn message(&self) -> &str {
        match &self.request_id {
            Some(id) => self.message.strip_prefix('[').and_then(|m| m.strip_prefix(id.as_str())).and_then(|m| m.strip_prefix("] ")).unwrap_or(&self.message),
            None => &self.message,
        }
    }
    /// What went wrong, as a category.
    pub fn kind(&self) -> ApiErrorKind {
        self.kind
    }
    /// The HTTP status of the response; `None` when there was no response.
    pub fn status(&self) -> Option<u16> {
        self.http_status
    }
    /// Stripe's error code, e.g. `card_declined` or `resource_missing`.
    pub fn code(&self) -> Option<&str> {
        self.stripe_code.as_deref()
    }
    /// The ID of the failed request (the `Request-Id` response header), to
    /// quote when contacting Stripe support.
    pub fn request_id(&self) -> Option<&str> {
        self.request_id.as_deref()
    }
    /// The request parameter the error relates to, if any.
    pub fn param(&self) -> Option<&str> {
        self.stripe_param.as_deref()
    }
    /// The card issuer's reason for a decline, e.g. `insufficient_funds`.
    pub fn decline_code(&self) -> Option<&str> {
        self.decline_code.as_deref()
    }
    /// The `error` object of the response body (an `ErrorObject`, or an
    /// `OAuthErrorObject` for OAuth errors).
    pub fn error_object(&self) -> Option<&StripeObject> {
        self.error.as_ref()
    }
    /// The raw response body.
    pub fn http_body(&self) -> Option<&str> {
        self.http_body.as_deref()
    }
    /// The decoded response body.
    pub fn json_body(&self) -> Option<&Value> {
        self.json_body.as_ref()
    }
    /// The response headers.
    pub fn http_headers(&self) -> Option<&CaseInsensitiveArray> {
        self.http_headers.as_ref()
    }
    /// `CannotProceedException::getReason`.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
    /// The invalid parameter of the v2 invalid payment method / vaulted
    /// credential errors.
    pub fn invalid_param(&self) -> Option<&str> {
        self.invalid_param.as_deref()
    }
    /// The verification status of the v2 verification errors.
    pub fn verification_status(&self) -> Option<&str> {
        self.verification_status.as_deref()
    }

    /// Whether repeating the request can succeed: the request never reached
    /// Stripe (connection error), Stripe said so (`Stripe-Should-Retry`), or
    /// the status is 409, 429 or 5xx.
    ///
    /// This is the rule the HTTP client applies for its own automatic
    /// retries (`max_network_retries`), plus 429: the client does not retry
    /// rate-limited requests by itself, but a caller with a backoff can.
    pub fn is_retryable(&self) -> bool {
        if self.kind == ApiErrorKind::ApiConnection {
            return true;
        }
        match self.http_headers.as_ref().and_then(|h| h.get("stripe-should-retry")) {
            Some("false") => return false,
            Some("true") => return true,
            _ => {}
        }
        matches!(self.http_status, Some(409 | 429 | 500..))
    }

    /// stripe-php's `__toString()`: `Error sending request to Stripe:
    /// (Status N) message`, then the exception class with its message and a
    /// stack trace section. Rust errors carry no stack trace, so that section
    /// is the empty PHP trace (`#0 {main}`). Use `Display` (`to_string()`)
    /// for a one-line message instead.
    pub fn to_php_string(&self) -> String {
        let status = match self.http_status {
            Some(s) => format!("(Status {s}) "),
            None => String::new(),
        };
        format!("Error sending request to Stripe: {status}{}\nstripe::ApiError({:?}): {}\nStack trace:\n#0 {{main}}", self.message, self.kind, self.message)
    }

    #[doc(hidden)]
    pub fn get_error(&self) -> Option<&StripeObject> {
        self.error.as_ref()
    }
    #[doc(hidden)]
    pub fn get_http_body(&self) -> Option<&str> {
        self.http_body.as_deref()
    }
    #[doc(hidden)]
    pub fn get_http_headers(&self) -> Option<&CaseInsensitiveArray> {
        self.http_headers.as_ref()
    }
    #[doc(hidden)]
    pub fn get_http_status(&self) -> Option<u16> {
        self.http_status
    }
    #[doc(hidden)]
    pub fn get_json_body(&self) -> Option<&Value> {
        self.json_body.as_ref()
    }
    #[doc(hidden)]
    pub fn get_request_id(&self) -> Option<&str> {
        self.request_id.as_deref()
    }
    #[doc(hidden)]
    pub fn get_stripe_code(&self) -> Option<&str> {
        self.stripe_code.as_deref()
    }
    /// stripe-php's `getMessage()`: the message with its `[request id]`
    /// prefix.
    #[doc(hidden)]
    pub fn get_message(&self) -> &str {
        &self.message
    }
    pub fn set_error(&mut self, error: Option<StripeObject>) {
        self.error = error;
    }
    pub fn set_http_body(&mut self, http_body: Option<&str>) {
        self.http_body = http_body.map(String::from);
    }
    pub fn set_http_headers(&mut self, http_headers: Option<CaseInsensitiveArray>) {
        self.http_headers = http_headers;
    }
    pub fn set_http_status(&mut self, http_status: Option<u16>) {
        self.http_status = http_status;
    }
    pub fn set_json_body(&mut self, json_body: Option<Value>) {
        self.json_body = json_body;
    }
    pub fn set_request_id(&mut self, request_id: Option<&str>) {
        self.request_id = request_id.map(String::from);
    }
    pub fn set_stripe_code(&mut self, stripe_code: Option<&str>) {
        self.stripe_code = stripe_code.map(String::from);
    }
    pub fn set_decline_code(&mut self, decline_code: Option<&str>) {
        self.decline_code = decline_code.map(String::from);
    }
    pub fn set_stripe_param(&mut self, stripe_param: Option<&str>) {
        self.stripe_param = stripe_param.map(String::from);
    }
    pub fn set_reason(&mut self, reason: Option<&str>) {
        self.reason = reason.map(String::from);
    }
    pub fn set_invalid_param(&mut self, invalid_param: Option<&str>) {
        self.invalid_param = invalid_param.map(String::from);
    }
    pub fn set_verification_status(&mut self, verification_status: Option<&str>) {
        self.verification_status = verification_status.map(String::from);
    }
    #[doc(hidden)]
    pub fn get_decline_code(&self) -> Option<&str> {
        self.decline_code.as_deref()
    }
    #[doc(hidden)]
    pub fn get_stripe_param(&self) -> Option<&str> {
        self.stripe_param.as_deref()
    }
    #[doc(hidden)]
    pub fn get_reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
    #[doc(hidden)]
    pub fn get_invalid_param(&self) -> Option<&str> {
        self.invalid_param.as_deref()
    }
    #[doc(hidden)]
    pub fn get_verification_status(&self) -> Option<&str> {
        self.verification_status.as_deref()
    }

    /// PHP `instanceof` for the exception hierarchy:
    /// `RateLimitException extends InvalidRequestException`.
    pub fn is_a(&self, kind: ApiErrorKind) -> bool {
        self.kind == kind || (self.kind == ApiErrorKind::RateLimit && kind == ApiErrorKind::InvalidRequest)
    }
}

/// The message on one line. Status, code and request ID are available
/// through the accessors (and in `Debug`).
impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines = self.message().lines().map(str::trim).filter(|l| !l.is_empty());
        match lines.next() {
            Some(first) => {
                f.write_str(first)?;
                lines.try_for_each(|line| write!(f, " {line}"))
            }
            None => match (self.http_status, &self.stripe_code) {
                (Some(status), Some(code)) => write!(f, "Stripe API error ({code}, HTTP {status})"),
                (Some(status), None) => write!(f, "Stripe API error (HTTP {status})"),
                (None, _) => write!(f, "Stripe API error ({:?})", self.kind),
            },
        }
    }
}

/// The fields a log line needs. Response bodies and headers are left out:
/// they are large and may hold customer data; read them through
/// [`ApiError::http_body`] and [`ApiError::http_headers`].
impl fmt::Debug for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut d = f.debug_struct("ApiError");
        d.field("kind", &self.kind).field("message", &self.message()).field("status", &self.http_status).field("code", &self.stripe_code).field("request_id", &self.request_id);
        let optional = [("param", &self.stripe_param), ("decline_code", &self.decline_code), ("reason", &self.reason), ("invalid_param", &self.invalid_param), ("verification_status", &self.verification_status)];
        for (name, value) in optional {
            if let Some(value) = value {
                d.field(name, value);
            }
        }
        if let Some(source) = &self.source {
            d.field("source", source);
        }
        d.finish_non_exhaustive()
    }
}

impl std::error::Error for ApiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_ref().map(|s| &**s as &(dyn std::error::Error + 'static))
    }
}

/// A webhook payload whose signature could not be verified (the port of
/// `SignatureVerificationException`).
#[derive(Clone, Debug)]
pub struct SignatureVerificationError {
    pub message: String,
    pub http_body: Option<String>,
    pub sig_header: Option<String>,
}

impl SignatureVerificationError {
    pub fn factory(message: impl Into<String>, http_body: Option<&str>, sig_header: Option<&str>) -> Self {
        SignatureVerificationError { message: message.into(), http_body: http_body.map(String::from), sig_header: sig_header.map(String::from) }
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    /// The payload that failed verification.
    pub fn http_body(&self) -> Option<&str> {
        self.http_body.as_deref()
    }
    /// The signature header that was checked.
    pub fn sig_header(&self) -> Option<&str> {
        self.sig_header.as_deref()
    }
    #[doc(hidden)]
    pub fn get_message(&self) -> &str {
        &self.message
    }
    #[doc(hidden)]
    pub fn get_http_body(&self) -> Option<&str> {
        self.http_body.as_deref()
    }
    #[doc(hidden)]
    pub fn get_sig_header(&self) -> Option<&str> {
        self.sig_header.as_deref()
    }
    pub fn set_http_body(&mut self, http_body: Option<&str>) {
        self.http_body = http_body.map(String::from);
    }
    pub fn set_sig_header(&mut self, sig_header: Option<&str>) {
        self.sig_header = sig_header.map(String::from);
    }
}

impl fmt::Display for SignatureVerificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SignatureVerificationError {}

/// Every error this library returns.
///
/// `Display` is one line. Branch on the predicates
/// ([`is_card_error`](Self::is_card_error),
/// [`is_resource_missing`](Self::is_resource_missing),
/// [`is_retryable`](Self::is_retryable), ...) or match on the variant.
#[derive(Clone, Debug)]
pub enum Error {
    /// The API answered with an error, or could not be reached
    /// (`ApiErrorException` and subclasses).
    Api(Box<ApiError>),
    /// An argument was rejected before any request was made
    /// (`Exception\InvalidArgumentException`).
    InvalidArgument(String),
    /// A response could not be understood
    /// (`Exception\UnexpectedValueException`).
    UnexpectedValue(String),
    /// The call is not supported on this object
    /// (`Exception\BadMethodCallException`).
    BadMethodCall(String),
    /// A webhook signature did not verify
    /// (`Exception\SignatureVerificationException`).
    SignatureVerification(Box<SignatureVerificationError>),
}

impl Error {
    pub fn api(kind: ApiErrorKind, message: impl Into<String>) -> Error {
        Error::Api(Box::new(ApiError::new(kind, message)))
    }
    pub fn invalid_argument(message: impl Into<String>) -> Error {
        Error::InvalidArgument(message.into())
    }
    pub fn unexpected_value(message: impl Into<String>) -> Error {
        Error::UnexpectedValue(message.into())
    }
    pub fn bad_method_call(message: impl Into<String>) -> Error {
        Error::BadMethodCall(message.into())
    }

    /// The error message. For an API error this is the message alone; the
    /// request ID stripe-php prefixes it with is [`Error::request_id`].
    pub fn message(&self) -> &str {
        match self {
            Error::Api(e) => e.message(),
            Error::InvalidArgument(m) | Error::UnexpectedValue(m) | Error::BadMethodCall(m) => m,
            Error::SignatureVerification(e) => &e.message,
        }
    }

    pub fn as_api(&self) -> Option<&ApiError> {
        match self {
            Error::Api(e) => Some(e),
            _ => None,
        }
    }

    /// The API error kind, if this is an API error.
    pub fn kind(&self) -> Option<ApiErrorKind> {
        self.as_api().map(|e| e.kind)
    }
    #[doc(hidden)]
    pub fn api_kind(&self) -> Option<ApiErrorKind> {
        self.kind()
    }

    /// The HTTP status of the error response, if there was one.
    pub fn status(&self) -> Option<u16> {
        self.as_api().and_then(ApiError::status)
    }
    /// Stripe's error code, e.g. `card_declined` or `resource_missing`.
    pub fn code(&self) -> Option<&str> {
        self.as_api().and_then(ApiError::code)
    }
    /// The ID of the failed request, to quote when contacting Stripe.
    pub fn request_id(&self) -> Option<&str> {
        self.as_api().and_then(ApiError::request_id)
    }
    /// The request parameter the error relates to, if any.
    pub fn param(&self) -> Option<&str> {
        self.as_api().and_then(ApiError::param)
    }
    /// The card issuer's reason for a decline, e.g. `insufficient_funds`.
    pub fn decline_code(&self) -> Option<&str> {
        self.as_api().and_then(ApiError::decline_code)
    }
    /// The `error` object of the response body.
    pub fn error_object(&self) -> Option<&StripeObject> {
        self.as_api().and_then(ApiError::error_object)
    }

    /// The card was declined or could not be charged (HTTP 402).
    pub fn is_card_error(&self) -> bool {
        self.kind() == Some(ApiErrorKind::Card)
    }
    /// The request was malformed or referred to something that does not
    /// exist (HTTP 400/404). Does not include rate limiting or idempotency
    /// errors.
    pub fn is_invalid_request(&self) -> bool {
        self.kind() == Some(ApiErrorKind::InvalidRequest)
    }
    /// The object asked for does not exist (code `resource_missing`): the
    /// "not found" of the Stripe API.
    pub fn is_resource_missing(&self) -> bool {
        self.code() == Some("resource_missing")
    }
    /// Too many requests hit the API too quickly (HTTP 429).
    pub fn is_rate_limited(&self) -> bool {
        self.kind() == Some(ApiErrorKind::RateLimit)
    }
    /// An idempotency key was reused with different parameters, or while
    /// the first request was still running.
    pub fn is_idempotency_error(&self) -> bool {
        self.kind() == Some(ApiErrorKind::Idempotency)
    }
    /// The API key is missing, invalid or revoked (HTTP 401).
    pub fn is_authentication_error(&self) -> bool {
        self.kind() == Some(ApiErrorKind::Authentication)
    }
    /// The API key lacks permission for the request (HTTP 403).
    pub fn is_permission_error(&self) -> bool {
        self.kind() == Some(ApiErrorKind::Permission)
    }
    /// The request never got an answer: DNS, connect, TLS or timeout. The
    /// cause is [`std::error::Error::source`].
    pub fn is_connection_error(&self) -> bool {
        self.kind() == Some(ApiErrorKind::ApiConnection)
    }
    /// Whether repeating the request can succeed; see
    /// [`ApiError::is_retryable`].
    pub fn is_retryable(&self) -> bool {
        self.as_api().is_some_and(ApiError::is_retryable)
    }

    /// True if this is an API error that `is_a` the given kind.
    pub fn is_api(&self, kind: ApiErrorKind) -> bool {
        self.as_api().is_some_and(|e| e.is_a(kind))
    }

    pub fn is_invalid_argument(&self) -> bool {
        matches!(self, Error::InvalidArgument(_))
    }
    pub fn is_unexpected_value(&self) -> bool {
        matches!(self, Error::UnexpectedValue(_))
    }
    pub fn is_bad_method_call(&self) -> bool {
        matches!(self, Error::BadMethodCall(_))
    }
    pub fn is_signature_verification(&self) -> bool {
        matches!(self, Error::SignatureVerification(_))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Api(e) => fmt::Display::fmt(e, f),
            other => f.write_str(other.message()),
        }
    }
}

impl std::error::Error for Error {
    /// The transport failure underneath a connection error.
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Api(e) => std::error::Error::source(&**e),
            _ => None,
        }
    }
}

impl From<ApiError> for Error {
    fn from(e: ApiError) -> Error {
        Error::Api(Box::new(e))
    }
}
impl From<SignatureVerificationError> for Error {
    fn from(e: SignatureVerificationError) -> Error {
        Error::SignatureVerification(Box::new(e))
    }
}
