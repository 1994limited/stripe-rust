//! Port of `tests/Stripe/Exception/OAuth/OAuthErrorExceptionTest.php`.

mod common;
use common::TestHelper;
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiError, ApiErrorKind, OAuthErrorObject, Value, json};

fn default_headers() -> Vec<(&'static str, &'static str)> {
    vec![("Some-Header", "Some Value"), ("Request-Id", "req_test")]
}

/// PHP mocks the abstract `OAuthErrorException`; any OAuth kind will do.
fn create_fixture(headers: Vec<(&str, &str)>) -> ApiError {
    ApiError::factory(
        ApiErrorKind::OAuthUnknownOAuthError,
        Some("description"),
        Some(200),
        Some(r#"{"error": "code", "error_description": "description"}"#),
        Some(Value::from(json!({"error": "code", "error_description": "description"}))),
        Some(CaseInsensitiveArray::from_pairs(headers)),
        Some("code"),
    )
}

#[test]
fn test_getters() {
    let _t = TestHelper::set_up();
    let e = create_fixture(default_headers());
    assert_eq!(e.get_http_status(), Some(200));
    assert_eq!(e.get_http_body(), Some(r#"{"error": "code", "error_description": "description"}"#));
    assert_eq!(e.get_json_body(), Some(&Value::from(json!({"error": "code", "error_description": "description"}))));
    assert_eq!(e.get_http_headers().unwrap().get("Some-Header"), Some("Some Value"));
    assert_eq!(e.get_request_id(), Some("req_test"));
    assert_eq!(e.get_stripe_code(), Some("code"));
    assert!(e.get_error().is_some());
    assert!(e.get_error().unwrap().is::<OAuthErrorObject>());
    assert_eq!(e.get_error().unwrap()["error"], "code");
    assert_eq!(e.get_error().unwrap()["error_description"], "description");
}

#[test]
fn test_get_message_includes_request_id() {
    let _t = TestHelper::set_up();
    let e = create_fixture(default_headers());
    assert_eq!(e.get_message(), "[req_test] description");
}

#[test]
fn test_get_message_without_request_id_is_unchanged() {
    let _t = TestHelper::set_up();
    let e = create_fixture(vec![("Some-Header", "Some Value")]);
    assert_eq!(e.get_message(), "description");
    assert!(e.get_request_id().is_none());
}

#[test]
fn test_to_string() {
    let _t = TestHelper::set_up();
    let e = create_fixture(default_headers());
    // PHP's `(string) $e` is `to_php_string()`; `Display` is the message
    // on one line.
    assert!(e.to_php_string().contains("[req_test]"));
    assert_eq!(e.to_string(), "description");
}
