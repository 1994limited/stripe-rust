//! Regression tests for defects found in review. These cover places where
//! the port re-implements a PHP built-in or libcurl behaviour, which the
//! PHPUnit suite cannot exercise. Expected values were produced by PHP 8.3
//! and stripe-php 23.1.0.

use stripe::http_client::{ClientInterface, ReqwestClient};
use stripe::util::{php_json, util};
use stripe::{Opts, Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn form_encoding_formats_floats_like_php_string_cast() {
    let params: Value = json!({
        "amount": 19.99 * 100.0,
        "application_fee_percent": 0.07 * 100.0,
        "unit_amount_decimal": 4.35 * 100.0,
        "q": 1.1 * 3.0,
        "big": 1e15,
        "small": 1.5e-7,
        "tenth": 0.1,
    })
    .into();
    assert_eq!(util::encode_parameters(&params, "v1"), "amount=1999&application_fee_percent=7&unit_amount_decimal=435&q=3.3&big=1.0E%2B15&small=1.5E-7&tenth=0.1");
}

#[test]
fn json_encoding_formats_floats_like_php_json_encode() {
    let cases: [(f64, &str); 16] = [
        (1.0, "1"),
        (2.0, "2"),
        (-0.0, "-0"),
        (0.1, "0.1"),
        (19.99 * 100.0, "1998.9999999999998"),
        (123456.789, "123456.789"),
        (1e14, "100000000000000"),
        (1e16, "10000000000000000"),
        (1.5e16, "15000000000000000"),
        (1e17, "1.0e+17"),
        (1e20, "1.0e+20"),
        (-2.5e20, "-2.5e+20"),
        (0.0001, "0.0001"),
        (0.00015, "0.00015"),
        (0.00001, "1.0e-5"),
        (1.5e-7, "1.5e-7"),
    ];
    for (input, expected) in cases {
        assert_eq!(php_json::encode(&Value::Float(input)), expected, "json_encode({input:?})");
    }
}

#[test]
fn opts_debug_output_redacts_api_keys() {
    let key = "sk_test_supersecretkey123";
    for opts in [Opts::from(json!({"api_key": key, "idempotency_key": "abc"})), Opts::from(key)] {
        let printed = format!("{opts:?} {opts:#?}");
        assert!(!printed.contains("supersecretkey"), "API key leaked: {printed}");
        assert!(printed.contains("y123"), "expected the redacted tail to remain: {printed}");
    }
}

/// Accepts one HTTP/1.1 request, returns its raw head, answers `{}`.
async fn capture_one_request() -> (String, tokio::task::JoinHandle<String>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = socket.read(&mut chunk).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").await.unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    });
    (url, handle)
}

#[tokio::test]
async fn bodyless_post_sends_content_length_zero() {
    let (url, server) = capture_one_request().await;
    let client = ReqwestClient::new();
    let headers = vec!["Authorization: Bearer sk_test_123".to_string(), "Content-Type: application/x-www-form-urlencoded".to_string()];
    let (body, code, _) = client.request("post", &format!("{url}/v1/customers"), &headers, &Value::Array(vec![]), false, "v1", Some(0)).await.unwrap();
    assert_eq!((body.as_str(), code), ("{}", 200));
    let head = server.await.unwrap().to_lowercase();
    assert!(head.contains("content-length: 0\r\n"), "missing Content-Length: 0 in:\n{head}");
}

#[tokio::test]
async fn non_ascii_header_values_are_sent() {
    let (url, server) = capture_one_request().await;
    let client = ReqwestClient::new();
    let headers = vec!["Authorization: Bearer sk_test_123".to_string(), "Idempotency-Key: clé-1".to_string(), "Content-Type: application/x-www-form-urlencoded".to_string()];
    let params: Value = json!({"name": "x"}).into();
    let (_, code, _) = client.request("post", &format!("{url}/v1/customers"), &headers, &params, false, "v1", Some(0)).await.unwrap();
    assert_eq!(code, 200);
    let head = server.await.unwrap();
    assert!(head.contains("clé-1"), "header value not sent verbatim:\n{head}");
}

#[test]
fn request_options_debug_output_redacts_authorization_header() {
    let opts = stripe::http_client::reqwest_client::ReqwestOptions { headers: vec!["Authorization: Bearer sk_test_supersecretkey123".to_string(), "Stripe-Version: x".to_string()], ..Default::default() };
    let printed = format!("{opts:?}");
    assert!(!printed.contains("supersecretkey"), "API key leaked: {printed}");
    assert!(printed.contains("Stripe-Version: x"));
}

#[test]
fn webhook_tolerance_check_does_not_overflow_on_extreme_timestamps() {
    use sha2::Sha256;
    use hmac::{Hmac, Mac};
    let (payload, secret, timestamp) = ("{}", "whsec_test", i64::MIN);
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{timestamp}.{payload}").as_bytes());
    let header = format!("t={timestamp},v1={}", hex::encode(mac.finalize().into_bytes()));
    let err = stripe::WebhookSignature::verify_header(payload, &header, secret, Some(300)).unwrap_err();
    assert_eq!(err.message(), "Timestamp outside the tolerance zone");
}
