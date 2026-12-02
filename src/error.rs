//! Errors: the port of `Stripe\Exception\*`.
//!
//! PHP's exception class hierarchy becomes one [`Error`] enum. Every
//! `ApiErrorException` subclass is an [`ApiError`] tagged with an
//! [`ApiErrorKind`].

use crate::stripe_object::StripeObject;
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::value::Value;
use std::backtrace::Backtrace;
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

/// The port of `ApiErrorException` and all of its subclasses.
#[derive(Clone, Debug)]
pub struct ApiError {
    pub kind: ApiErrorKind,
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
    /// Where the error was created (PHP: the exception's stack trace).
    /// Only captured when backtraces are enabled (`RUST_BACKTRACE`).
    pub backtrace: Arc<Backtrace>,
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
            backtrace: Arc::new(Backtrace::capture()),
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

    pub fn get_error(&self) -> Option<&StripeObject> {
        self.error.as_ref()
    }
    pub fn get_http_body(&self) -> Option<&str> {
        self.http_body.as_deref()
    }
    pub fn get_http_headers(&self) -> Option<&CaseInsensitiveArray> {
        self.http_headers.as_ref()
    }
    pub fn get_http_status(&self) -> Option<u16> {
        self.http_status
    }
    pub fn get_json_body(&self) -> Option<&Value> {
        self.json_body.as_ref()
    }
    pub fn get_request_id(&self) -> Option<&str> {
        self.request_id.as_deref()
    }
    pub fn get_stripe_code(&self) -> Option<&str> {
        self.stripe_code.as_deref()
    }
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
    pub fn get_decline_code(&self) -> Option<&str> {
        self.decline_code.as_deref()
    }
    pub fn get_stripe_param(&self) -> Option<&str> {
        self.stripe_param.as_deref()
    }
    pub fn get_reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
    pub fn get_invalid_param(&self) -> Option<&str> {
        self.invalid_param.as_deref()
    }
    pub fn get_verification_status(&self) -> Option<&str> {
        self.verification_status.as_deref()
    }

    /// PHP `instanceof` for the exception hierarchy:
    /// `RateLimitException extends InvalidRequestException`.
    pub fn is_a(&self, kind: ApiErrorKind) -> bool {
        self.kind == kind || (self.kind == ApiErrorKind::RateLimit && kind == ApiErrorKind::InvalidRequest)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = match self.http_status {
            Some(s) => format!("(Status {s}) "),
            None => String::new(),
        };
        // PHP appends the parent exception's string form: class, message
        // and stack trace.
        write!(f, "Error sending request to Stripe: {status}{}\nstripe::ApiError({:?}): {}\nStack trace:\n{}", self.message, self.kind, self.message, self.backtrace)
    }
}

/// The port of `SignatureVerificationException`.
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
    pub fn get_message(&self) -> &str {
        &self.message
    }
    pub fn get_http_body(&self) -> Option<&str> {
        self.http_body.as_deref()
    }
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

/// Every error this library returns.
#[derive(Clone, Debug)]
pub enum Error {
    /// `ApiErrorException` and subclasses.
    Api(Box<ApiError>),
    /// `Exception\InvalidArgumentException`.
    InvalidArgument(String),
    /// `Exception\UnexpectedValueException`.
    UnexpectedValue(String),
    /// `Exception\BadMethodCallException`.
    BadMethodCall(String),
    /// `Exception\SignatureVerificationException`.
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

    /// The exception message (`getMessage()`).
    pub fn message(&self) -> &str {
        match self {
            Error::Api(e) => &e.message,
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
    pub fn api_kind(&self) -> Option<ApiErrorKind> {
        self.as_api().map(|e| e.kind)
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
            Error::Api(e) => e.fmt(f),
            other => f.write_str(other.message()),
        }
    }
}

impl std::error::Error for Error {}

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
