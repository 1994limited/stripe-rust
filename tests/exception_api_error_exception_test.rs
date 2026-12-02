//! Port of `tests/Stripe/Exception/ApiErrorExceptionTest.php`.

mod common;
use common::TestHelper;
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiError, ApiErrorKind, ErrorObject, Value, json};

fn default_headers() -> Vec<(&'static str, &'static str)> {
    vec![("Some-Header", "Some Value"), ("Request-Id", "req_test")]
}

/// PHP mocks the abstract `ApiErrorException`; any concrete kind will do.
fn create_fixture(headers: Vec<(&str, &str)>) -> ApiError {
    ApiError::factory(
        ApiErrorKind::UnknownApiError,
        Some("message"),
        Some(200),
        Some(r#"{"error": {"code": "some_code"}}"#),
        Some(Value::from(json!({"error": {"code": "some_code"}}))),
        Some(CaseInsensitiveArray::from_pairs(headers)),
        Some("some_code"),
    )
}

#[test]
fn test_getters() {
    let _t = TestHelper::set_up();
    let e = create_fixture(default_headers());
    assert_eq!(e.get_http_status(), Some(200));
    assert_eq!(e.get_http_body(), Some(r#"{"error": {"code": "some_code"}}"#));
    assert_eq!(e.get_json_body(), Some(&Value::from(json!({"error": {"code": "some_code"}}))));
    assert_eq!(e.get_http_headers().unwrap().get("Some-Header"), Some("Some Value"));
    assert_eq!(e.get_request_id(), Some("req_test"));
    assert_eq!(e.get_stripe_code(), Some("some_code"));
    assert!(e.get_error().is_some());
    assert!(e.get_error().unwrap().is::<ErrorObject>());
    assert_eq!(e.get_error().unwrap()["code"], "some_code");
}

#[test]
fn test_get_message_includes_request_id() {
    let _t = TestHelper::set_up();
    let e = create_fixture(default_headers());
    assert_eq!(e.get_message(), "[req_test] message");
    assert_eq!(stripe::Error::from(e).message(), "[req_test] message");
}

#[test]
fn test_get_message_without_request_id_is_unchanged() {
    let _t = TestHelper::set_up();
    let e = create_fixture(vec![("Some-Header", "Some Value")]);
    assert_eq!(e.get_message(), "message");
    assert!(e.get_request_id().is_none());
}

#[test]
fn test_to_string() {
    let _t = TestHelper::set_up();
    let e = create_fixture(default_headers());
    assert!(e.to_string().contains("[req_test]"));
    assert!(e.to_string().contains("Error sending request to Stripe"));
    assert!(e.to_string().contains("Stack trace:"));
    assert!(stripe::Error::from(e).to_string().contains("Stack trace:"));
}
