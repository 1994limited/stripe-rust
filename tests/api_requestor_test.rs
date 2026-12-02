//! Port of `tests/Stripe/ApiRequestorTest.php`.
//!
//! PHP reaches `ApiRequestor`'s private methods through reflection; here
//! they are public (`encode_objects`, `default_headers`, `is_disabled`,
//! `detect_ai_agent`, `maybe_emit_stripe_notice`, `validate_path`,
//! `assert_no_header_injection`). Differences are listed in
//! `tests/porting_notes/ApiRequestorTest.md`.

mod common;
use common::{HeaderMatcher, TestHelper};
use std::sync::Arc;
use stripe::http_client::ReqwestClient;
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiErrorKind, ApiRequestor, BaseStripeClient, Map, OAuth, Stripe, StripeClass, StripeClient, TelemetryId, Value, json};

fn clear_agent_env_vars() {
    for (var, _agent) in stripe::api_requestor::AI_AGENTS {
        remove_env(var);
    }
}

/// `putenv("NAME=value")`.
fn set_env(name: &str, value: &str) {
    // SAFETY: tests that touch the environment hold the `TestHelper` lock.
    unsafe { std::env::set_var(name, value) };
}

/// `putenv("NAME")`.
fn remove_env(name: &str) {
    // SAFETY: tests that touch the environment hold the `TestHelper` lock.
    unsafe { std::env::remove_var(name) };
}

/// Sets an environment variable and restores its previous state on drop
/// (the PHP tests' `try { ... } finally { putenv(...) }`).
struct EnvGuard {
    name: &'static str,
    original: Option<String>,
}

impl EnvGuard {
    fn set(name: &'static str, value: &str) -> Self {
        let original = std::env::var(name).ok();
        set_env(name, value);
        EnvGuard { name, original }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.original {
            Some(v) => set_env(self.name, v),
            None => remove_env(self.name),
        }
    }
}

/// Restores `Stripe::getEnableTelemetry()` on drop.
struct TelemetryGuard(bool);

impl TelemetryGuard {
    fn set(enable: bool) -> Self {
        let original = Stripe::get_enable_telemetry();
        Stripe::set_enable_telemetry(enable);
        TelemetryGuard(original)
    }
}

impl Drop for TelemetryGuard {
    fn drop(&mut self) {
        Stripe::set_enable_telemetry(self.0);
        TelemetryId::reset();
    }
}

/// PHP's `[]`.
fn empty() -> Value {
    Value::Array(vec![])
}

fn ua_of(headers: &indexmap::IndexMap<String, String>) -> serde_json::Value {
    serde_json::from_str(&headers["X-Stripe-Client-User-Agent"]).unwrap()
}

#[test]
fn test_encode_objects() {
    let _t = TestHelper::set_up();

    let mut a = Map::new();
    a.insert("customer".into(), Value::from(stripe::Customer::new_instance("abcd", ()).unwrap().into_object()));
    let enc = ApiRequestor::encode_objects(&Value::Map(a));
    assert_eq!(enc, json!({"customer": "abcd"}));

    // Preserves UTF-8
    let v = Value::from(json!({"customer": "☃"}));
    let enc = ApiRequestor::encode_objects(&v);
    assert_eq!(enc, v);

    // Encodes latin-1 -> UTF-8
    let v = Value::from(json!({"customer": stripe::util::utf8_bytes(b"\xe9")}));
    let enc = ApiRequestor::encode_objects(&v);
    assert_eq!(enc["customer"].as_str().unwrap().as_bytes(), b"\xc3\xa9");

    // Encodes booleans
    let v = Value::from(true);
    let enc = ApiRequestor::encode_objects(&v);
    assert_eq!(enc, "true");

    let v = Value::from(false);
    let enc = ApiRequestor::encode_objects(&v);
    assert_eq!(enc, "false");
}

#[test]
fn test_http_client_injection() {
    let _t = TestHelper::set_up();

    let curl = Arc::new(ReqwestClient::new());
    curl.set_timeout(10);
    ApiRequestor::set_http_client(curl.clone());

    let injected_curl = ApiRequestor::http_client();
    assert!(std::ptr::eq(Arc::as_ptr(&injected_curl) as *const (), Arc::as_ptr(&curl) as *const ()));
}

#[test]
fn test_default_headers() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();

    // no way to stub static methods with PHPUnit 4.x :(
    Stripe::set_app_info("MyTestApp", Some("1.2.34"), Some("https://mytestapp.example"), Some("partner_1234"));
    let api_key = "sk_test_notarealkey";
    let mut client_info = Map::new();
    client_info.insert("httplib".into(), Value::from("testlib 0.1.2"));

    let headers = ApiRequestor::default_headers(api_key, Some(&client_info), None, "v1");
    Stripe::clear_app_info();

    let ua = ua_of(&headers);
    assert_eq!(ua["application"]["name"], "MyTestApp");
    assert_eq!(ua["application"]["version"], "1.2.34");
    assert_eq!(ua["application"]["url"], "https://mytestapp.example");
    assert_eq!(ua["application"]["partner_id"], "partner_1234");

    assert_eq!(ua["httplib"], "testlib 0.1.2");

    assert_eq!(headers["User-Agent"], format!("Stripe/v1 RustBindings/{} MyTestApp/1.2.34 (https://mytestapp.example)", Stripe::VERSION));

    assert_eq!(Some(headers["Stripe-Version"].clone()), Stripe::get_api_version());

    assert_eq!(headers["Authorization"], format!("Bearer {api_key}"));
}

#[test]
fn test_default_headers_include_telemetry_id_when_telemetry_enabled() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();
    TelemetryId::reset();

    let _telemetry = TelemetryGuard::set(true);

    let headers = ApiRequestor::default_headers("sk_test_notarealkey", None, None, "v1");

    let ua = ua_of(&headers);
    if let Some(telemetry_id) = ua.get("telemetry_id") {
        // telemetry_id is a 32-char hex string (16 random bytes as hex)
        let telemetry_id = telemetry_id.as_str().unwrap();
        assert!(
            telemetry_id.len() == 32 && telemetry_id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "Expected telemetry_id to be a 32-char hex string, got: {telemetry_id}"
        );
    }
}

#[test]
fn test_default_headers_omit_telemetry_id_when_telemetry_disabled() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();
    TelemetryId::reset();

    let _telemetry = TelemetryGuard::set(false);

    let headers = ApiRequestor::default_headers("sk_test_notarealkey", None, None, "v1");

    let ua = ua_of(&headers);
    assert!(ua.get("telemetry_id").is_none());
}

#[test]
fn test_default_headers_omit_platform_when_telemetry_disabled() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();

    let _telemetry = TelemetryGuard::set(false);

    let headers = ApiRequestor::default_headers("sk_test_notarealkey", None, None, "v1");

    let ua = ua_of(&headers);
    assert!(ua.get("platform").is_none());
}

#[test]
fn test_default_headers_include_platform_when_telemetry_enabled() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();

    let _telemetry = TelemetryGuard::set(true);

    let headers = ApiRequestor::default_headers("sk_test_notarealkey", None, None, "v1");

    let ua = ua_of(&headers);
    assert!(ua.get("platform").is_some());
    assert!(!ua["platform"].as_str().unwrap().is_empty());
}

#[test]
fn test_default_headers_include_ai_agent() {
    let _t = TestHelper::set_up();
    clear_agent_env_vars();
    let _env = EnvGuard::set("CLAUDECODE", "1");

    let headers = ApiRequestor::default_headers("sk_test_notarealkey", None, None, "v1");

    assert!(headers["User-Agent"].contains("AIAgent/claude_code"));

    let ua = ua_of(&headers);
    assert_eq!("claude_code", ua["ai_agent"]);
}

#[tokio::test]
async fn test_raises_authentication_error_when_no_api_key() {
    let _t = TestHelper::set_up();

    Stripe::set_api_key(());
    let err = stripe::Charge::create((), ()).await.unwrap_err();

    assert!(err.is_api(ApiErrorKind::Authentication));
    assert!(err.message().contains("No API key provided"));
}

#[tokio::test]
async fn test_raises_invalid_request_error_on400() {
    let t = TestHelper::set_up();
    t.stub_request(
        "POST",
        "/v1/charges",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "type": "invalid_request_error",
                "message": "Missing id",
                "param": "id",
            },
        }),
        400,
        None,
    );

    let err = stripe::Charge::create((), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::InvalidRequest), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!("Missing id", e.get_message());
    assert_eq!(Some("id"), e.get_stripe_param());
}

#[tokio::test]
async fn test_raises_idempotency_error_on400_and_type_idempotency_error() {
    let t = TestHelper::set_up();
    t.stub_request(
        "POST",
        "/v1/charges",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "type": "idempotency_error",
                "message": "Keys for idempotent requests can only be used with the same parameters they were first used with. Try using a key other than 'abc' if you meant to execute a different request.",
            },
        }),
        400,
        None,
    );

    let err = stripe::Charge::create((), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::Idempotency), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!(
        "Keys for idempotent requests can only be used with the same parameters they were first used with. Try using a key other than 'abc' if you meant to execute a different request.",
        e.get_message()
    );
}

#[tokio::test]
async fn test_raises_authentication_error_on401() {
    let t = TestHelper::set_up();
    t.stub_request(
        "POST",
        "/v1/charges",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "type": "invalid_request_error",
                "message": "You did not provide an API key.",
            },
        }),
        401,
        None,
    );

    let err = stripe::Charge::create((), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::Authentication), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(401), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!("You did not provide an API key.", e.get_message());
}

#[tokio::test]
async fn test_raises_card_error_on402() {
    let t = TestHelper::set_up();
    t.stub_request(
        "POST",
        "/v1/charges",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "type": "card_error",
                "message": "Your card was declined.",
                "code": "card_declined",
                "decline_code": "generic_decline",
                "charge": "ch_declined_charge",
                "param": "exp_month",
            },
        }),
        402,
        None,
    );

    let err = stripe::Charge::create((), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::Card), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(402), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!("Your card was declined.", e.get_message());
    assert_eq!(Some("card_declined"), e.get_stripe_code());
    assert_eq!(Some("generic_decline"), e.get_decline_code());
    assert_eq!(Some("exp_month"), e.get_stripe_param());
}

#[tokio::test]
async fn test_raises_permission_error_on403() {
    let t = TestHelper::set_up();
    t.stub_request(
        "GET",
        "/v1/accounts/foo",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "type": "invalid_request_error",
                "message": "The provided key 'sk_test_********************1234' does not have access to account 'foo' (or that account does not exist). Application access may have been revoked.",
            },
        }),
        403,
        None,
    );

    let err = stripe::Account::retrieve("foo", ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::Permission), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(403), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!(
        "The provided key 'sk_test_********************1234' does not have access to account 'foo' (or that account does not exist). Application access may have been revoked.",
        e.get_message()
    );
}

#[tokio::test]
async fn test_raises_invalid_request_error_on404() {
    let t = TestHelper::set_up();
    t.stub_request(
        "GET",
        "/v1/charges/foo",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "type": "invalid_request_error",
                "message": "No such charge: foo",
                "param": "id",
            },
        }),
        404,
        None,
    );

    let err = stripe::Charge::retrieve("foo", ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::InvalidRequest), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(404), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!("No such charge: foo", e.get_message());
    assert_eq!(Some("id"), e.get_stripe_param());
}

#[tokio::test]
async fn test_raises_rate_limit_error_on429() {
    let t = TestHelper::set_up();
    t.stub_request(
        "POST",
        "/v1/charges",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "message": "Too many requests",
            },
        }),
        429,
        None,
    );

    let err = stripe::Charge::create((), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::RateLimit), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(429), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!("Too many requests", e.get_message());
}

#[tokio::test]
async fn test_raises_rate_limit_error_on400_and_code_rate_limit() {
    let t = TestHelper::set_up();
    t.stub_request(
        "POST",
        "/v1/charges",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "code": "rate_limit",
                "message": "Too many requests",
            },
        }),
        400,
        None,
    );

    let err = stripe::Charge::create((), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::RateLimit), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert!(e.get_json_body().unwrap().is_array());
    assert_eq!("Too many requests", e.get_message());
}

/// Stubs `POST /oauth/token` with an OAuth error and returns what
/// `OAuth::token()` raises.
async fn oauth_token_error(t: &TestHelper, response: serde_json::Value, rcode: u16) -> stripe::Error {
    t.stub_request("POST", "/oauth/token", Some(empty()), None, false, response, rcode, Some(&Stripe::connect_base()));

    OAuth::token((), ()).await.expect_err("Did not raise error")
}

#[tokio::test]
async fn test_raises_o_auth_invalid_request_error() {
    let t = TestHelper::set_up();
    let err = oauth_token_error(
        &t,
        json!({
            "error": "invalid_request",
            "error_description": "No grant type specified",
        }),
        400,
    )
    .await;

    assert_eq!(Some(ApiErrorKind::OAuthInvalidRequest), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert_eq!(Some("invalid_request"), e.get_stripe_code());
    assert_eq!("No grant type specified", e.get_message());
}

#[tokio::test]
async fn test_raises_o_auth_invalid_client_error() {
    let t = TestHelper::set_up();
    let err = oauth_token_error(
        &t,
        json!({
            "error": "invalid_client",
            "error_description": "No authentication was provided. Send your secret API key using the Authorization header, or as a client_secret POST parameter.",
        }),
        401,
    )
    .await;

    assert_eq!(Some(ApiErrorKind::OAuthInvalidClient), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(401), e.get_http_status());
    assert_eq!(Some("invalid_client"), e.get_stripe_code());
    assert_eq!("No authentication was provided. Send your secret API key using the Authorization header, or as a client_secret POST parameter.", e.get_message());
}

#[tokio::test]
async fn test_raises_o_auth_invalid_grant_error() {
    let t = TestHelper::set_up();
    let err = oauth_token_error(
        &t,
        json!({
            "error": "invalid_grant",
            "error_description": "This authorization code has already been used. All tokens issued with this code have been revoked.",
        }),
        400,
    )
    .await;

    assert_eq!(Some(ApiErrorKind::OAuthInvalidGrant), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert_eq!(Some("invalid_grant"), e.get_stripe_code());
    assert_eq!("This authorization code has already been used. All tokens issued with this code have been revoked.", e.get_message());
}

#[tokio::test]
async fn test_raises_o_auth_invalid_scope_error() {
    let t = TestHelper::set_up();
    let err = oauth_token_error(
        &t,
        json!({
            "error": "invalid_scope",
            "error_description": "Invalid scope provided: invalid_scope.",
        }),
        400,
    )
    .await;

    assert_eq!(Some(ApiErrorKind::OAuthInvalidScope), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert_eq!(Some("invalid_scope"), e.get_stripe_code());
    assert_eq!("Invalid scope provided: invalid_scope.", e.get_message());
}

#[tokio::test]
async fn test_raises_o_auth_unsupported_grant_type_error() {
    let t = TestHelper::set_up();
    let err = oauth_token_error(
        &t,
        json!({
            "error": "unsupported_grant_type",
        }),
        400,
    )
    .await;

    assert_eq!(Some(ApiErrorKind::OAuthUnsupportedGrantType), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert_eq!(Some("unsupported_grant_type"), e.get_stripe_code());
}

#[tokio::test]
async fn test_raises_o_auth_unsupported_response_type_error() {
    let t = TestHelper::set_up();
    let err = oauth_token_error(
        &t,
        json!({
            "error": "unsupported_response_type",
            "error_description": "Only 'code' response_type is supported, but 'unsupported_response_type' was provided",
        }),
        400,
    )
    .await;

    assert_eq!(Some(ApiErrorKind::OAuthUnsupportedResponseType), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert_eq!(Some("unsupported_response_type"), e.get_stripe_code());
    assert_eq!("Only 'code' response_type is supported, but 'unsupported_response_type' was provided", e.get_message());
}

#[tokio::test]
async fn test_raises_v2_error() {
    let t = TestHelper::set_up();
    t.stub_request(
        "GET",
        "/v2/core/events/evt_123",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "type": "temporary_session_expired",
                "code": "session_bad",
                "message": "you messed up",
            },
        }),
        400,
        Some(BaseStripeClient::DEFAULT_API_BASE),
    );

    let client = StripeClient::new("sk_test_123").unwrap();
    let err = client.v2().core().events().retrieve("evt_123", (), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::TemporarySessionExpired), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert_eq!(e.get_error().unwrap()["type"], "temporary_session_expired");
    assert_eq!(Some("session_bad"), e.get_stripe_code());
    assert_eq!("you messed up", e.get_message());
}

#[tokio::test]
async fn test_v2_calls_fall_back_to_v1_errors() {
    let t = TestHelper::set_up();
    t.stub_request(
        "GET",
        "/v2/core/events/evt_123",
        Some(empty()),
        None,
        false,
        json!({
            "error": {
                "code": "invalid_request",
                "message": "your request is invalid",
                "param": "invalid_param",
            },
        }),
        400,
        Some(BaseStripeClient::DEFAULT_API_BASE),
    );

    let client = StripeClient::new("sk_test_123").unwrap();
    let err = client.v2().core().events().retrieve("evt_123", (), ()).await.expect_err("Did not raise error");
    assert_eq!(Some(ApiErrorKind::InvalidRequest), err.api_kind(), "Unexpected exception: {err:?}");
    let e = err.as_api().unwrap();
    assert_eq!(Some(400), e.get_http_status());
    assert_eq!(Some("invalid_param"), e.get_stripe_param());
    assert_eq!(Some("invalid_request"), e.get_stripe_code());
    assert_eq!("your request is invalid", e.get_message());
}

fn charge_response() -> serde_json::Value {
    json!({
        "id": "ch_123",
        "object": "charge",
    })
}

#[tokio::test]
async fn test_header_stripe_version_global() {
    let t = TestHelper::set_up();
    Stripe::set_api_version("2222-22-22");
    t.stub_request("POST", "/v1/charges", Some(empty()), Some(["Stripe-Version: 2222-22-22"].into()), false, charge_response(), 200, None);
    stripe::Charge::create((), ()).await.unwrap();
}

#[tokio::test]
async fn test_header_stripe_version_request_options() {
    let t = TestHelper::set_up();
    t.stub_request("POST", "/v1/charges", Some(empty()), Some(["Stripe-Version: 2222-22-22"].into()), false, charge_response(), 200, None);
    stripe::Charge::create(empty(), json!({"stripe_version": "2222-22-22"})).await.unwrap();
}

#[tokio::test]
async fn test_header_stripe_account_global() {
    let t = TestHelper::set_up();
    Stripe::set_account_id("acct_123");
    t.stub_request("POST", "/v1/charges", Some(empty()), Some(["Stripe-Account: acct_123"].into()), false, charge_response(), 200, None);
    stripe::Charge::create((), ()).await.unwrap();
}

#[tokio::test]
async fn test_header_stripe_account_request_options() {
    let t = TestHelper::set_up();
    t.stub_request("POST", "/v1/charges", Some(empty()), Some(["Stripe-Account: acct_123"].into()), false, charge_response(), 200, None);
    stripe::Charge::create(empty(), json!({"stripe_account": "acct_123"})).await.unwrap();
}

fn no_stripe_account_header() -> HeaderMatcher {
    HeaderMatcher::callback(|array| {
        for header in array {
            if header.to_lowercase().starts_with("stripe-account") {
                return false;
            }
        }

        true
    })
}

#[tokio::test]
async fn test_header_null_stripe_account_request_options_doesnt_send_header() {
    let t = TestHelper::set_up();
    t.stub_request("POST", "/v1/charges", Some(empty()), Some(no_stripe_account_header()), false, charge_response(), 200, None);
    stripe::Charge::create(empty(), json!({"stripe_account": null})).await.unwrap();
}

#[tokio::test]
async fn test_header_null_stripe_account_request_options_overrides_global() {
    let t = TestHelper::set_up();
    Stripe::set_account_id("acct_123");
    t.stub_request("POST", "/v1/charges", Some(empty()), Some(no_stripe_account_header()), false, charge_response(), 200, None);
    stripe::Charge::create(empty(), json!({"stripe_account": null})).await.unwrap();
}

#[tokio::test]
async fn test_header_stripe_context_request_options() {
    let t = TestHelper::set_up();
    t.stub_request(
        "POST",
        "/v2/billing/meter_event_session",
        Some(empty()),
        Some(["Stripe-Context: wksp_123"].into()),
        false,
        json!({"object": "billing.meter_event_session"}),
        200,
        Some(BaseStripeClient::DEFAULT_API_BASE),
    );

    let client = StripeClient::new("sk_test_123").unwrap();
    client.v2().billing().meter_event_session().create(empty(), json!({"stripe_context": "wksp_123"})).await.unwrap();
}

#[test]
fn test_is_disabled() {
    let _t = TestHelper::set_up();

    let result = ApiRequestor::is_disabled("", "php_uname");
    assert!(!result);

    let result = ApiRequestor::is_disabled("exec", "php_uname");
    assert!(!result);

    let result = ApiRequestor::is_disabled("exec, procopen", "php_uname");
    assert!(!result);

    let result = ApiRequestor::is_disabled("exec,procopen", "php_uname");
    assert!(!result);

    let result = ApiRequestor::is_disabled("exec,php_uname", "php_uname");
    assert!(result);

    let result = ApiRequestor::is_disabled("exec, php_uname", "php_uname");
    assert!(result);

    let result = ApiRequestor::is_disabled("php_uname, exec", "php_uname");
    assert!(result);

    let result = ApiRequestor::is_disabled("procopen,php_uname, exec", "php_uname");
    assert!(result);

    let result = ApiRequestor::is_disabled("procopen, php_uname, exec", "php_uname");
    assert!(result);
}

#[tokio::test]
async fn test_raises_for_null_bytes_in_resource_method() {
    let _t = TestHelper::set_up();

    let err = stripe::Charge::retrieve("abc_123\0", ()).await.unwrap_err();

    assert!(err.is_api(ApiErrorKind::InvalidRequest));
    assert!(err.message().contains("null byte"));
}

#[tokio::test]
async fn test_raises_for_null_bytes_in_raw_request() {
    let _t = TestHelper::set_up();

    let client = BaseStripeClient::new(json!({
        "api_key": "sk_test_client",
    }))
    .unwrap();
    let err = client.raw_request("get", "/v1/xyz\0", (), empty(), None, None).await.unwrap_err();

    assert!(err.is_api(ApiErrorKind::InvalidRequest));
    assert!(err.message().contains("null byte"));
}

#[test]
fn test_detect_ai_agent() {
    let _t = TestHelper::set_up();

    let result = ApiRequestor::detect_ai_agent(&|key| if key == "CLAUDECODE" { Some("1".to_string()) } else { None });
    assert_eq!("claude_code", result);
}

#[test]
fn test_detect_ai_agent_no_env_vars() {
    let _t = TestHelper::set_up();

    let result = ApiRequestor::detect_ai_agent(&|_key| None);
    assert_eq!("", result);
}

#[test]
fn test_detect_ai_agent_first_match_wins() {
    let _t = TestHelper::set_up();

    let result = ApiRequestor::detect_ai_agent(&|key| if ["CURSOR_AGENT", "OPENCODE"].contains(&key) { Some("1".to_string()) } else { None });
    assert_eq!("cursor", result);
}

#[tokio::test]
async fn test_emits_warning_when_stripe_notice_header_present() {
    let t = TestHelper::set_up();

    t.stub_request_raw(
        "get",
        "/v1/charges/ch_123",
        None,
        None,
        false,
        r#"{"id":"ch_123","object":"charge"}"#,
        200,
        CaseInsensitiveArray::from_pairs([("stripe-notice", "test notice")]),
        None,
    );

    let _env = EnvGuard::set("CLAUDECODE", "1");

    stripe::Charge::retrieve("ch_123", ()).await.unwrap();

    assert_eq!(vec!["test notice".to_string()], t.warnings());
}

/// Port of `captureStripeNoticeWarning`: the warning `_maybeEmitStripeNotice`
/// triggers for the given response headers and environment, if any.
fn capture_stripe_notice_warning(t: &TestHelper, headers: &[(&str, &str)], env: &[(&str, &str)]) -> Option<String> {
    let before = t.warnings().len();
    let headers = CaseInsensitiveArray::from_pairs(headers.iter().copied());
    ApiRequestor::maybe_emit_stripe_notice(&headers, &|key| env.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string()));

    let warnings = t.warnings();
    assert!(warnings.len() <= before + 1);
    warnings.get(before).cloned()
}

#[test]
fn test_stripe_notice_tells_humans_how_to_suppress_notices() {
    let t = TestHelper::set_up();
    assert_eq!(
        Some("test notice\nTo suppress Stripe notices in test and sandbox environments, set the STRIPE_SUPPRESS_NOTICES environment variable to true.".to_string()),
        capture_stripe_notice_warning(&t, &[("stripe-notice", "test notice")], &[])
    );
}

#[test]
fn test_suppresses_stripe_notices_for_humans() {
    let t = TestHelper::set_up();
    for suppression_value in ["true", "TRUE"] {
        assert_eq!(None, capture_stripe_notice_warning(&t, &[("stripe-notice", "test notice")], &[("STRIPE_SUPPRESS_NOTICES", suppression_value)]));
    }
}

#[test]
fn test_does_not_suppress_stripe_notices_for_other_values() {
    let t = TestHelper::set_up();
    for suppression_value in ["", "false", "1", "invalid"] {
        assert!(capture_stripe_notice_warning(&t, &[("stripe-notice", "test notice")], &[("STRIPE_SUPPRESS_NOTICES", suppression_value)]).is_some());
    }
}

#[test]
fn test_does_not_suppress_stripe_notices_for_ai_agents() {
    let t = TestHelper::set_up();
    assert_eq!(
        Some("test notice".to_string()),
        capture_stripe_notice_warning(&t, &[("stripe-notice", "test notice")], &[("STRIPE_SUPPRESS_NOTICES", "true"), ("CODEX_SANDBOX", "1")])
    );
}

#[tokio::test]
async fn test_no_warning_when_stripe_notice_header_absent() {
    let t = TestHelper::set_up();

    t.stub_request_raw("get", "/v1/charges/ch_123", None, None, false, r#"{"id":"ch_123","object":"charge"}"#, 200, CaseInsensitiveArray::new(), None);

    stripe::Charge::retrieve("ch_123", ()).await.unwrap();

    assert!(t.warnings().is_empty());
}

fn assert_origin_relative_path(url: &str) -> stripe::Result<()> {
    ApiRequestor::validate_path(url)
}

#[test]
fn test_assert_origin_relative_path_accepts_plain_paths() {
    let _t = TestHelper::set_up();
    let valid = [
        "/v1/customers/cus_123",
        "/v1/customers",
        "/v2/core/accounts?page=page_123&limit=2",
        // '@' is legal inside a path or query string -- it only opens an
        // authority when it precedes the first '/'.
        "/v1/customers?email=user%40example.com",
        "/v1/invoices/in_123@456",
        // A backslash does not open an authority: the '/' already closed it.
        "/v1/\\evil.example",
        // Dots are fine anywhere other than a whole '.' or '..' segment.
        "/v1/reporting/report_types/balance.summary.1",
        "/v1/customers/...",
        "/v1/customers/.cus_123",
        "/v1/customers/cus_123..",
        "/v1/customers?email=a..b%40example.com",
        // A double-encoded dot reaches the API as the literal '%2E'.
        "/v1/customers/%252E",
        // An encoded slash is fine as long as no piece around it is a dot segment.
        "/v1/coupons/summer%2F2017",
    ];

    for url in valid {
        // Not failing is the assertion.
        assert_origin_relative_path(url).unwrap_or_else(|e| panic!("{url}: {e}"));
    }
}

#[test]
fn test_assert_origin_relative_path_rejects_hostile_paths() {
    let _t = TestHelper::set_up();
    let hostile = [
        // Concatenated onto a base URL with no trailing slash, each of these
        // moves the request's authority off api.stripe.com.
        "@evil.example/v1/leak",
        ":pw@evil.example/v1/leak",
        ":80@evil.example/v1/leak",
        // Extends the host into an attacker-owned subdomain
        // (api.stripe.com.evil.example), which has a valid certificate.
        ".evil.example/v1/leak",
        "-evil.example/v1/leak",
        "https://evil.example/v1/leak",
        "//evil.example/v1/leak",
        "",
        "v1/customers",
        // PHP's parse_url() reads ":<digits>" before the query string as a
        // port without a host and fails.
        "/v1/customers:80/leak",
    ];

    for url in hostile {
        match assert_origin_relative_path(url) {
            Ok(()) => panic!("Expected InvalidArgumentException for path: {url:?}"),
            Err(e) => assert!(e.is_invalid_argument()),
        }
    }
}

#[tokio::test]
async fn test_raw_request_rejects_hostile_path_without_issuing_request() {
    let t = TestHelper::set_up();
    ApiRequestor::set_http_client(t.client_mock.clone());

    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let err = client.raw_request("get", "@evil.example/v1/leak", (), empty(), None, None).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!(0, *t.client_mock.calls.lock().unwrap());
}

#[tokio::test]
async fn test_fetch_related_object_rejects_hostile_url_without_issuing_request() {
    let t = TestHelper::set_up();
    ApiRequestor::set_http_client(t.client_mock.clone());

    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();
    let payload = stripe::util::php_json::encode(
        &json!({
            "id": "evt_123",
            "object": "v2.core.event",
            "type": "v2.core.account.created",
            "created": "2026-01-01T00:00:00Z",
            "related_object": {
                "id": "acct_123",
                "type": "account",
                "url": "@evil.example/v1/leak",
            },
        })
        .into(),
    );
    let secret = "whsec_test_secret";
    let sig_header = stripe::WebhookSignature::generate_signature_header(&payload, secret, ());

    let notification = client.parse_event_notification(&payload, &sig_header, secret, stripe::Webhook::DEFAULT_TOLERANCE).unwrap();
    // fetch_related_object() is not exposed by the base notification; each
    // generated notification class that has a related object exposes it.
    assert!(notification.is::<stripe::events::V2CoreAccountCreatedEventNotification>());
    let notification = notification.downcast::<stripe::events::V2CoreAccountCreatedEventNotification>().unwrap();

    let err = notification.fetch_related_object().await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!(0, *t.client_mock.calls.lock().unwrap());
}

#[tokio::test]
async fn test_auto_paging_iterator_rejects_hostile_next_page_url_without_issuing_request() {
    let t = TestHelper::set_up();
    ApiRequestor::set_http_client(t.client_mock.clone());

    let collection = stripe::v2::Collection::<stripe::StripeObject>::construct_from(
        json!({
            "data": [{"id": "il_123"}],
            "next_page_url": "@evil.example/v2/leak",
        }),
        (),
    );

    let mut iterator = collection.auto_paging_iterator();
    // The single element of `data` is yielded before any page is
    // fetched; the exception must arrive when turning the page.
    let item = iterator.next().await.unwrap().unwrap();
    assert_eq!(item["id"], "il_123");
    let err = iterator.next().await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!(0, *t.client_mock.calls.lock().unwrap());
}

/// `provideDotSegmentPathCases`.
const DOT_SEGMENT_PATH_CASES: [&str; 12] = [
    // HTTP clients remove these segments, so each request would reach a
    // different endpoint than the one the path was built for.
    "/v1/checkout/sessions/.",
    "/v1/checkout/sessions/..",
    "/v1/customers/../payment_methods/pm_123",
    "/v1/customers/./payment_methods/pm_123",
    "/v1/customers/cus_123/sources/..?expand[]=customer",
    "/v2/core/accounts/.",
    // Some clients decode '%2E' to '.' before removing dot segments.
    "/v1/checkout/sessions/%2E",
    "/v1/checkout/sessions/%2e%2E",
    "/v1/checkout/sessions/.%2E",
    // A proxy that decodes '%2F' before removing dot segments turns these
    // into real path separators.
    "/v1/coupons/x%2F..%2F..%2Fcustomers%2Fcus_B",
    "/v1/customers/cus_123/sources/..%2F..%2Fcus_B",
    "/v1/coupons/..%2fsummer",
];

#[test]
fn test_assert_origin_relative_path_rejects_dot_segments() {
    let _t = TestHelper::set_up();
    for url in DOT_SEGMENT_PATH_CASES {
        let err = assert_origin_relative_path(url).unwrap_err();
        assert!(err.is_invalid_argument());
        let path = &url[..url.find(['?', '#']).unwrap_or(url.len())];
        assert!(err.message().contains(&format!("Request path may not contain a \".\" or \"..\" segment, got: \"{path}\"")), "{url}: {}", err.message());
    }
}

#[test]
fn test_dot_segment_error_omits_query_string() {
    let _t = TestHelper::set_up();
    let err = assert_origin_relative_path("/v1/payment_intents/..?client_secret=pi_123_secret_456").expect_err("Did not raise error");
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("\"/v1/payment_intents/..\""));
    assert!(!err.message().contains("pi_123_secret_456"));
}

#[tokio::test]
async fn test_request_rejects_dot_segment_path_without_issuing_request() {
    for url in DOT_SEGMENT_PATH_CASES {
        let t = TestHelper::set_up();
        ApiRequestor::set_http_client(t.client_mock.clone());

        let err = ApiRequestor::new(Some("sk_test_123".to_string()), None, None).request("get", url, None, None, "v1", &[], None).await.unwrap_err();
        assert!(err.is_invalid_argument(), "{url}");
        assert_eq!(0, *t.client_mock.calls.lock().unwrap());
    }
}

#[tokio::test]
async fn test_request_stream_rejects_dot_segment_path_without_issuing_request() {
    let t = TestHelper::set_up();
    ApiRequestor::set_streaming_http_client(t.streaming_client_mock.clone());

    let err = ApiRequestor::new(Some("sk_test_123".to_string()), None, None).request_stream("get", "/v1/quotes/../pdf", &mut |_chunk: &[u8]| {}, None, None, "v1", &[], None).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!(0, *t.streaming_client_mock.calls.lock().unwrap());
}

/// `provideDotIdCases`.
const DOT_ID_CASES: [&str; 2] = [".", ".."];

#[tokio::test]
async fn test_service_retrieve_rejects_dot_id_without_issuing_request() {
    for id in DOT_ID_CASES {
        let t = TestHelper::set_up();
        ApiRequestor::set_http_client(t.client_mock.clone());

        let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

        let err = client.checkout().sessions().retrieve(id, (), ()).await.unwrap_err();
        assert!(err.is_invalid_argument(), "{id}");
        assert_eq!(0, *t.client_mock.calls.lock().unwrap());
    }
}

#[tokio::test]
async fn test_service_retrieve_rejects_id_with_encoded_dot_segments_without_issuing_request() {
    let t = TestHelper::set_up();
    ApiRequestor::set_http_client(t.client_mock.clone());

    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let err = client.coupons().retrieve("x/../../customers/cus_B", (), ()).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(err.message().contains("may not contain a \".\" or \"..\" segment"));
    assert_eq!(0, *t.client_mock.calls.lock().unwrap());
}

#[tokio::test]
async fn test_service_nested_retrieve_rejects_dot_parent_id_without_issuing_request() {
    let t = TestHelper::set_up();
    ApiRequestor::set_http_client(t.client_mock.clone());

    let client = StripeClient::new(json!({"api_key": "sk_test_123"})).unwrap();

    let err = client.customers().retrieve_payment_method("..", "pm_123", (), ()).await.unwrap_err();
    assert!(err.is_invalid_argument());
    assert_eq!(0, *t.client_mock.calls.lock().unwrap());
}

#[tokio::test]
async fn test_legacy_retrieve_rejects_dot_id_without_issuing_request() {
    for id in DOT_ID_CASES {
        let t = TestHelper::set_up();
        ApiRequestor::set_http_client(t.client_mock.clone());

        let err = stripe::checkout::Session::retrieve(id, ()).await.unwrap_err();
        assert!(err.is_invalid_argument(), "{id}");
        assert_eq!(0, *t.client_mock.calls.lock().unwrap());
    }
}

#[test]
fn test_assert_no_header_injection_accepts_ordinary_headers() {
    let _t = TestHelper::set_up();
    ApiRequestor::assert_no_header_injection("Stripe-Context", "acct_123/wksp_456").unwrap();
    ApiRequestor::assert_no_header_injection("Authorization", "Bearer sk_test_123").unwrap();
    // Non-string values are stringified by concatenation and cannot inject.
    ApiRequestor::assert_no_header_injection("Content-Length", &42.to_string()).unwrap();
}

#[test]
fn test_assert_no_header_injection_rejects_control_characters() {
    let _t = TestHelper::set_up();
    let hostile = [
        ("Stripe-Context", "acct_123\r\nX-Injected: 1"),
        ("Stripe-Request-Trigger", "event=evt_1\nX-Injected: 1"),
        ("Authorization", "Bearer sk_test_123\r\n"),
        ("Authorization", "Bearer sk_test_123\0"),
        ("X-Injected\r\nEvil", "value"),
    ];

    for (header, value) in hostile {
        match ApiRequestor::assert_no_header_injection(header, value) {
            Ok(()) => panic!("Expected InvalidArgumentException for header: {header:?}"),
            Err(e) => assert!(e.is_invalid_argument()),
        }
    }
}
