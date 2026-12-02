//! Tests for `stripe::Error` as a Rust error: one-line `Display`, `source()`,
//! accessors and predicates, and conversion with `?`. No PHP counterpart.

use std::error::Error as StdError;
use stripe::http_client::ReqwestClient;
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiError, ApiErrorKind, ApiRequestor, Error, NetworkError, Value, json};

/// The error the library builds for a response with this status and body.
fn api_error(status: u16, body: serde_json::Value, headers: &[(&str, &str)]) -> Error {
    let raw = body.to_string();
    let headers = CaseInsensitiveArray::from_pairs(headers.iter().copied());
    ApiRequestor::new(Some("sk_test_123".into()), Some("https://api.invalid".into()), None).handle_error_response(&raw, status, &headers, &Value::from(body), "v1")
}

fn declined() -> Error {
    let body = json!({"error": {"type": "card_error", "code": "card_declined", "decline_code": "insufficient_funds", "param": "payment_method", "message": "Your card has insufficient funds."}});
    api_error(402, body, &[("Request-Id", "req_123")])
}

#[test]
fn display_is_the_message_on_one_line() {
    let e = declined();
    assert_eq!(e.to_string(), "Your card has insufficient funds.");
    assert_eq!(format!("payment failed: {e}"), "payment failed: Your card has insufficient funds.");
    assert_eq!(e.message(), "Your card has insufficient funds.");

    assert_eq!(Error::invalid_argument("bad argument").to_string(), "bad argument");
    // Multi-line messages are folded onto one line.
    assert_eq!(Error::api(ApiErrorKind::ApiConnection, "Could not connect.\n\n(Network error [errno 7]: refused)").to_string(), "Could not connect. (Network error [errno 7]: refused)");
    // An error without a message still says something.
    assert_eq!(api_error(500, json!({"error": {"code": "boom"}}), &[]).to_string(), "Stripe API error (boom, HTTP 500)");
    assert_eq!(api_error(500, json!({"error": {}}), &[]).to_string(), "Stripe API error (HTTP 500)");
}

#[test]
fn accessors() {
    let e = declined();
    assert_eq!(e.status(), Some(402));
    assert_eq!(e.code(), Some("card_declined"));
    assert_eq!(e.decline_code(), Some("insufficient_funds"));
    assert_eq!(e.param(), Some("payment_method"));
    assert_eq!(e.request_id(), Some("req_123"));
    assert_eq!(e.kind(), Some(ApiErrorKind::Card));
    assert_eq!(e.error_object().unwrap()["decline_code"], "insufficient_funds");

    let api: &ApiError = e.as_api().unwrap();
    assert_eq!((api.status(), api.code(), api.request_id()), (Some(402), Some("card_declined"), Some("req_123")));
    assert_eq!(api.kind(), ApiErrorKind::Card);
    assert!(api.http_body().unwrap().contains("card_declined"));
    assert_eq!(api.json_body().unwrap()["error"]["code"], "card_declined");
    assert_eq!(api.http_headers().unwrap().get("request-id"), Some("req_123"));
    // The stripe-php names remain as aliases.
    assert_eq!((api.get_http_status(), api.get_stripe_code(), api.get_decline_code()), (api.status(), api.code(), api.decline_code()));
    assert_eq!(api.get_message(), "[req_123] Your card has insufficient funds.");

    let plain = Error::invalid_argument("nope");
    assert_eq!((plain.status(), plain.code(), plain.request_id(), plain.kind()), (None, None, None, None));
}

#[test]
fn debug_has_status_code_and_request_id_but_no_bodies() {
    let debug = format!("{:?}", declined());
    for part in ["Card", "402", "card_declined", "req_123", "insufficient_funds", "Your card has insufficient funds."] {
        assert!(debug.contains(part), "{part} missing from {debug}");
    }
    assert!(!debug.contains("http_body") && !debug.contains("json_body") && !debug.contains("acktrace"), "{debug}");
    assert_eq!(debug.lines().count(), 1, "{debug}");
}

#[test]
fn predicates() {
    let e = declined();
    assert!(e.is_card_error());
    assert!(!e.is_invalid_request() && !e.is_resource_missing() && !e.is_rate_limited() && !e.is_retryable());

    let missing = api_error(404, json!({"error": {"type": "invalid_request_error", "code": "resource_missing", "message": "No such customer: 'cus_x'", "param": "id"}}), &[]);
    assert!(missing.is_invalid_request() && missing.is_resource_missing() && !missing.is_retryable());

    let limited = api_error(429, json!({"error": {"type": "rate_limit_error", "message": "Too many requests"}}), &[]);
    assert!(limited.is_rate_limited() && limited.is_retryable() && !limited.is_invalid_request());

    let idempotency = api_error(400, json!({"error": {"type": "idempotency_error", "message": "Keys for idempotent requests can only be used with the same parameters"}}), &[]);
    assert!(idempotency.is_idempotency_error() && !idempotency.is_invalid_request() && !idempotency.is_retryable());

    let auth = api_error(401, json!({"error": {"type": "invalid_request_error", "message": "Invalid API Key provided"}}), &[]);
    assert!(auth.is_authentication_error() && !auth.is_retryable());
    assert!(api_error(403, json!({"error": {"message": "no"}}), &[]).is_permission_error());

    assert!(!Error::unexpected_value("garbled").is_retryable());
    assert!(!Error::invalid_argument("bad").is_card_error());
}

/// `is_retryable` follows the HTTP client's retry rule (plus 429).
#[test]
fn is_retryable_mirrors_the_http_client() {
    let client = ReqwestClient::new();
    let body = || json!({"error": {"message": "x"}});
    for status in [400u16, 401, 402, 403, 404, 409, 500, 502, 503] {
        for should_retry in [None, Some("true"), Some("false")] {
            let headers: Vec<(&str, &str)> = should_retry.map(|v| ("Stripe-Should-Retry", v)).into_iter().collect();
            let expected = client.should_retry(0, i64::from(status), &CaseInsensitiveArray::from_pairs(headers.iter().copied()), 0, Some(1));
            assert_eq!(api_error(status, body(), &headers).is_retryable(), expected, "status {status}, Stripe-Should-Retry {should_retry:?}");
        }
    }
    // The one deliberate difference: the client never retries a 429 by
    // itself, a caller with a backoff can.
    assert!(api_error(429, body(), &[]).is_retryable());
    assert!(!api_error(429, body(), &[("Stripe-Should-Retry", "false")]).is_retryable());
}

#[tokio::test]
async fn connection_errors_have_a_source() {
    // Nothing listens on port 1.
    let client = stripe::StripeClient::new(json!({"api_key": "sk_test_123", "api_base": "http://127.0.0.1:1", "max_network_retries": 0})).unwrap();
    let e = client.request("get", "/v1/customers/cus_123", Value::Null, ()).await.unwrap_err();

    assert!(e.is_connection_error() && e.is_retryable());
    assert_eq!(e.status(), None);
    assert_eq!(e.to_string().lines().count(), 1, "{e}");
    assert!(e.to_string().starts_with("Could not connect to Stripe (http://127.0.0.1:1/v1/customers/cus_123)."), "{e}");

    let source = e.source().expect("a connection error has a source");
    let network = source.downcast_ref::<NetworkError>().expect("the source is the transport failure");
    assert_eq!(network.errno, stripe::http_client::curl_errno::CURLE_COULDNT_CONNECT);
    assert!(!network.to_string().is_empty());
    // API errors that are answers from Stripe have no source.
    assert!(declined().source().is_none());
    assert!(format!("{e:?}").contains("source"));
}

fn fails() -> Result<(), Error> {
    Err(declined())
}

#[test]
fn converts_with_question_mark() {
    fn assert_error<T: StdError + Send + Sync + 'static>() {}
    assert_error::<Error>();
    assert_error::<ApiError>();
    assert_error::<stripe::SignatureVerificationError>();
    assert_error::<NetworkError>();

    fn boxed() -> Result<(), Box<dyn StdError + Send + Sync>> {
        fails()?;
        Ok(())
    }
    fn boxed_plain() -> Result<(), Box<dyn StdError>> {
        fails()?;
        Ok(())
    }
    let e = boxed().unwrap_err();
    assert_eq!(e.to_string(), "Your card has insufficient funds.");
    // The concrete error is still there for callers that want to branch.
    assert!(e.downcast_ref::<Error>().unwrap().is_card_error());
    assert!(boxed_plain().is_err());

    fn with_anyhow() -> anyhow::Result<()> {
        use anyhow::Context;
        fails().context("charging the customer")?;
        Ok(())
    }
    let e = with_anyhow().unwrap_err();
    assert_eq!(format!("{e:#}"), "charging the customer: Your card has insufficient funds.");
    assert!(e.downcast_ref::<Error>().unwrap().is_card_error());
}
