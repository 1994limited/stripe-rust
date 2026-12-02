//! Port of `tests/Stripe/Service/OAuthServiceTest.php`.

mod common;
use common::{TestHelper, mock_url};
use stripe::service::OAuthService;
use stripe::{ApiErrorKind, StripeClient, json};

/// The decoded components of an authorize URL (PHP: `parse_url` plus
/// `parse_str`, which nests `a[b]=c` keys).
struct ParsedUrl {
    scheme: String,
    host: String,
    path: String,
    params: stripe::Map,
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

fn parse_url(uri: &str) -> ParsedUrl {
    let (scheme, rest) = uri.split_once("://").unwrap();
    let (host, rest) = rest.split_once('/').unwrap();
    let (path, query) = rest.split_once('?').unwrap();
    let mut params = stripe::Map::new();
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap();
        let (k, v) = (percent_decode(k), percent_decode(v));
        match k.split_once('[') {
            Some((outer, inner)) => {
                let inner = inner.strip_suffix(']').unwrap();
                let entry = params.entry(outer.to_string()).or_insert_with(|| stripe::Value::Map(stripe::Map::new()));
                entry.as_map_mut().unwrap().insert(inner.to_string(), stripe::Value::from(v));
            }
            None => {
                params.insert(k, stripe::Value::from(v));
            }
        }
    }
    ParsedUrl { scheme: scheme.to_string(), host: host.to_string(), path: format!("/{path}"), params }
}

/// `setUpService`: `[$this->client, $this->service]`.
fn set_up_service() -> (StripeClient, OAuthService) {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url(), "client_id": "ca_123"})).unwrap();
    let service = OAuthService::new(&client);
    (client, service)
}

/// `setUpServiceWithNoClientId`.
fn set_up_service_with_no_client_id() -> (StripeClient, OAuthService) {
    let client = StripeClient::new(json!({"api_key": "sk_test_123", "api_base": mock_url()})).unwrap();
    let service = OAuthService::new(&client);
    (client, service)
}

#[test]
fn test_authorize_url() {
    let _t = TestHelper::set_up();
    let (_client, service) = set_up_service();

    let uri_str = service
        .authorize_url(
            json!({
                "scope": "read_write",
                "state": "csrf_token",
                "stripe_user": {
                    "email": "test@example.com",
                    "url": "https://example.com/profile/test",
                    "country": "US",
                },
            }),
            (),
        )
        .unwrap();

    let uri = parse_url(&uri_str);
    let params = &uri.params;

    assert_eq!("https", uri.scheme);
    assert_eq!("connect.stripe.com", uri.host);
    assert_eq!("/oauth/authorize", uri.path);

    assert_eq!(params["client_id"], "ca_123");
    assert_eq!(params["scope"], "read_write");
    assert_eq!(params["stripe_user"]["email"], "test@example.com");
    assert_eq!(params["stripe_user"]["url"], "https://example.com/profile/test");
    assert_eq!(params["stripe_user"]["country"], "US");
}

#[test]
fn test_authorize_url_raises_authentication_error_when_no_client_id() {
    let _t = TestHelper::set_up();
    let (_client, service) = set_up_service_with_no_client_id();

    let err = service.authorize_url((), ()).unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
    assert!(err.message().contains("No client_id provided"), "{}", err.message());
}

#[test]
fn test_authorize_url_raises_invalid_argument_exception_when_connect_base() {
    let _t = TestHelper::set_up();
    let (_client, service) = set_up_service();

    let err = service.authorize_url((), json!({"connect_base": "foo"})).unwrap_err();
    assert!(err.is_invalid_argument(), "{err:?}");
    assert!(err.message().contains("Use `api_base`"), "{}", err.message());
}

#[tokio::test]
async fn test_deauthorize_raises_authentication_error_when_no_client_id() {
    let _t = TestHelper::set_up();
    let (_client, service) = set_up_service_with_no_client_id();

    let err = service.deauthorize((), ()).await.unwrap_err();
    assert!(err.is_api(ApiErrorKind::Authentication), "{err:?}");
    assert!(err.message().contains("No client_id provided"), "{}", err.message());
}

#[tokio::test]
async fn test_token() {
    let t = TestHelper::set_up();
    let (client, _service) = set_up_service();

    t.stub_request(
        "POST",
        "/oauth/token",
        Some(
            json!({
                "grant_type": "authorization_code",
                "code": "this_is_an_authorization_code",
                "client_secret": "sk_test_123",
            })
            .into(),
        ),
        None,
        false,
        json!({
            "access_token": "sk_access_token",
            "scope": "read_only",
            "livemode": false,
            "token_type": "bearer",
            "refresh_token": "sk_refresh_token",
            "stripe_user_id": "acct_test",
            "stripe_publishable_key": "pk_test",
        }),
        200,
        Some(&client.get_connect_base()),
    );

    let resp = client
        .oauth()
        .token(
            json!({
                "grant_type": "authorization_code",
                "code": "this_is_an_authorization_code",
            }),
            (),
        )
        .await
        .unwrap();
    assert_eq!(resp["access_token"], "sk_access_token");
}

#[tokio::test]
async fn test_deauthorize() {
    let t = TestHelper::set_up();
    let (client, _service) = set_up_service();

    t.stub_request(
        "POST",
        "/oauth/deauthorize",
        Some(
            json!({
                "client_id": "ca_123",
                "stripe_user_id": "acct_test",
            })
            .into(),
        ),
        None,
        false,
        json!({
            "stripe_user_id": "acct_test",
        }),
        200,
        Some(&client.get_connect_base()),
    );

    let resp = client
        .oauth()
        .deauthorize(
            json!({
                "client_id": "ca_123",
                "stripe_user_id": "acct_test",
            }),
            (),
        )
        .await
        .unwrap();
    assert_eq!(resp["stripe_user_id"], "acct_test");
}
