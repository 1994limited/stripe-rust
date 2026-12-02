//! Port of `tests/Stripe/HttpClient/CurlClientTest.php`.
//!
//! `CurlClient` is `ReqwestClient` here. Where a PHP test is about curl
//! option plumbing, the closest reqwest behaviour is tested instead; those
//! tests are listed in `tests/porting_notes/CurlClientTest.md`.

mod common;
use common::TestHelper;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use stripe::http_client::curl_errno::{CURLE_COULDNT_CONNECT, CURLE_OPERATION_TIMEOUTED, CURLE_SSL_PEER_CERTIFICATE};
use stripe::http_client::{ClientInterface, DefaultOptions, IpResolve, ReqwestClient, ReqwestOptions, RequestBody, SslVersion};
use stripe::util::CaseInsensitiveArray;
use stripe::util::random_generator::RandomGeneratorInterface;
use stripe::{ApiErrorKind, ApiRequestor, Stripe, Value, api_resource};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

static CHARGE: stripe::ClassMeta =
    stripe::ClassMeta { name: "stripe::Charge", object_name: Some("charge"), parents: &["stripe::ApiResource", "stripe::StripeObject"], is_api_resource: true, ..stripe::ClassMeta::DEFAULT };
static COUPON: stripe::ClassMeta =
    stripe::ClassMeta { name: "stripe::Coupon", object_name: Some("coupon"), parents: &["stripe::ApiResource", "stripe::StripeObject"], is_api_resource: true, ..stripe::ClassMeta::DEFAULT };

/// `TestHelper` plus the `@before` / `@after` hooks of the PHP test class
/// (`saveOriginalNetworkValues` / `restoreOriginalNetworkValues`).
struct Fixture {
    orig_initial_network_retry_delay: f64,
    orig_max_network_retries: i64,
    orig_max_network_retry_delay: f64,
    _t: TestHelper,
}

impl Fixture {
    fn set_up() -> Self {
        let t = TestHelper::set_up();
        Fixture {
            orig_max_network_retries: Stripe::get_max_network_retries(),
            orig_max_network_retry_delay: Stripe::get_max_network_retry_delay(),
            orig_initial_network_retry_delay: Stripe::get_initial_network_retry_delay(),
            _t: t,
        }
    }

    fn set_max_network_retry_delay(&self, max_network_retry_delay: f64) {
        Stripe::set_network_retry_delays(max_network_retry_delay, Stripe::get_initial_network_retry_delay());
    }

    fn set_initial_network_retry_delay(&self, initial_network_retry_delay: f64) {
        Stripe::set_network_retry_delays(Stripe::get_max_network_retry_delay(), initial_network_retry_delay);
    }

    fn fast_retries(&self) {
        self.set_initial_network_retry_delay(0.001);
        self.set_max_network_retry_delay(0.002);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        Stripe::set_max_network_retries(self.orig_max_network_retries);
        Stripe::set_network_retry_delays(self.orig_max_network_retry_delay, self.orig_initial_network_retry_delay);
    }
}

/// The stand-in for PHPUnit's mock of `RandomGenerator`.
struct FakeRandomGenerator {
    rand_float: f64,
    uuid: String,
    uuid_calls: AtomicUsize,
}

impl RandomGeneratorInterface for FakeRandomGenerator {
    fn rand_float(&self, _max: f64) -> f64 {
        self.rand_float
    }
    fn uuid(&self) -> String {
        self.uuid_calls.fetch_add(1, Ordering::SeqCst);
        self.uuid.clone()
    }
}

fn create_fake_random_generator(return_value: f64) -> Arc<FakeRandomGenerator> {
    Arc::new(FakeRandomGenerator { rand_float: return_value, uuid: String::new(), uuid_calls: AtomicUsize::new(0) })
}

fn create_fake_uuid_generator(uuid: &str) -> Arc<FakeRandomGenerator> {
    Arc::new(FakeRandomGenerator { rand_float: 1.0, uuid: uuid.to_string(), uuid_calls: AtomicUsize::new(0) })
}

/// The port of the `TestServer` trait: a local HTTP server answering every
/// request with the same raw response and then closing the connection.
struct TestServer {
    abs_url: String,
    n_requests: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}

async fn start_test_server(raw_response: &'static [u8]) -> TestServer {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let abs_url = format!("http://{}/", listener.local_addr().unwrap());
    let n_requests = Arc::new(AtomicUsize::new(0));
    let counter = n_requests.clone();
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let counter = counter.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                counter.fetch_add(1, Ordering::SeqCst);
                let _ = socket.write_all(raw_response).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    TestServer { abs_url, n_requests, task }
}

impl TestServer {
    /// Stops the test server and returns the number of requests it received.
    fn stop(self) -> usize {
        self.task.abort();
        self.n_requests.load(Ordering::SeqCst)
    }
}

fn no_headers() -> CaseInsensitiveArray {
    CaseInsensitiveArray::new()
}

#[tokio::test]
async fn test_timeout() {
    let _f = Fixture::set_up();
    let curl = ReqwestClient::new();
    assert_eq!(ReqwestClient::DEFAULT_TIMEOUT, curl.get_timeout());
    assert_eq!(ReqwestClient::DEFAULT_CONNECT_TIMEOUT, curl.get_connect_timeout());

    // implicitly tests whether we're returning the client instance
    let curl = curl.set_connect_timeout(1).set_timeout(10);
    assert_eq!(1, curl.get_connect_timeout());
    assert_eq!(10, curl.get_timeout());

    curl.set_timeout(-1);
    curl.set_connect_timeout(-999);
    assert_eq!(0, curl.get_timeout());
    assert_eq!(0, curl.get_connect_timeout());
}

#[tokio::test]
async fn test_user_agent_info() {
    let _f = Fixture::set_up();
    let curl = ReqwestClient::new();
    let ua_info = ClientInterface::get_user_agent_info(&curl);
    assert!(ua_info.is_some());
    let ua_info = ua_info.unwrap();
    assert!(!ua_info["httplib"].is_null());
    assert!(!ua_info["ssllib"].is_null());
}

#[tokio::test]
async fn test_default_options() {
    let _f = Fixture::set_up();
    // make sure static options load/save properly
    let options_array = ReqwestOptions { proxy: Some("localhost:80".to_string()), ..Default::default() };
    let with_options_array = ReqwestClient::new_with(options_array.clone(), None);
    assert_eq!(with_options_array.get_default_options().as_options(), Some(&options_array));

    // make sure closure-based options work properly, including argument passing
    let healthcheck = format!("{}/healthcheck", common::mock_url());
    #[allow(clippy::type_complexity)]
    let reference: Arc<Mutex<Option<(String, String, Vec<String>, Value, bool)>>> = Arc::new(Mutex::new(None));
    let r = reference.clone();
    let with_closure = ReqwestClient::new_with(
        DefaultOptions::callback(move |method, abs_url, headers, params, has_file| {
            *r.lock().unwrap() = Some((method.to_string(), abs_url.to_string(), headers.to_vec(), params.clone(), has_file));

            Some(ReqwestOptions::default())
        }),
        None,
    );

    with_closure.request("get", &healthcheck, &[], &Value::Array(vec![]), false, "v1", None).await.unwrap();
    assert_eq!(reference.lock().unwrap().clone(), Some(("get".to_string(), healthcheck.clone(), vec![], Value::Array(vec![]), false)));

    // this is the last test case that will run, since it returns an error at the end
    let with_bad_closure = ReqwestClient::new_with(DefaultOptions::callback(|_, _, _, _, _| None), None);
    let err = with_bad_closure.request("get", &healthcheck, &[], &Value::Array(vec![]), false, "v1", None).await.unwrap_err();
    assert!(err.is_unexpected_value());
    assert_eq!(err.message(), "Non-array value returned by defaultOptions CurlClient callback");
}

#[tokio::test]
async fn test_ssl_option() {
    let _f = Fixture::set_up();
    // make sure static options load/save properly
    let options_array = ReqwestOptions { ssl_version: Some(SslVersion::Tlsv1), ..Default::default() };
    let with_options_array = ReqwestClient::new_with(options_array.clone(), None);
    assert_eq!(with_options_array.get_default_options().as_options(), Some(&options_array));
}

#[tokio::test]
async fn test_ip_resolve_option() {
    let _f = Fixture::set_up();
    // make sure static options load/save properly
    let options_array = ReqwestOptions { ip_resolve: Some(IpResolve::Whatever), ..Default::default() };
    let with_options_array = ReqwestClient::new_with(options_array.clone(), None);
    assert_eq!(with_options_array.get_default_options().as_options(), Some(&options_array));
}

#[tokio::test]
async fn test_should_retry_on_timeout() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(curl_client.should_retry(CURLE_OPERATION_TIMEOUTED, 0, &no_headers(), 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(curl_client.should_retry(CURLE_OPERATION_TIMEOUTED, 0, &no_headers(), 0, None));
}

#[tokio::test]
async fn test_should_retry_on_connection_failure() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(curl_client.should_retry(CURLE_COULDNT_CONNECT, 0, &no_headers(), 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(curl_client.should_retry(CURLE_COULDNT_CONNECT, 0, &no_headers(), 0, None));
}

#[tokio::test]
async fn test_should_retry_on_conflict() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(curl_client.should_retry(0, 409, &no_headers(), 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(curl_client.should_retry(0, 409, &no_headers(), 0, None));
}

#[tokio::test]
async fn test_should_not_retry_on429() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(!curl_client.should_retry(0, 429, &no_headers(), 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(!curl_client.should_retry(0, 429, &no_headers(), 0, None));
}

#[tokio::test]
async fn test_should_retry_on500() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(curl_client.should_retry(0, 500, &no_headers(), 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(curl_client.should_retry(0, 500, &no_headers(), 0, None));
}

#[tokio::test]
async fn test_should_retry_on503() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(curl_client.should_retry(0, 503, &no_headers(), 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(curl_client.should_retry(0, 503, &no_headers(), 0, None));
}

#[tokio::test]
async fn test_should_retry_on_stripe_should_retry_true() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();
    let should_retry_true = CaseInsensitiveArray::from_pairs([("stripe-should-retry", "true")]);

    // call works when `max_network_retries` is provided directly
    assert!(!curl_client.should_retry(0, 400, &no_headers(), 0, Some(2)));
    assert!(curl_client.should_retry(0, 400, &should_retry_true, 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(!curl_client.should_retry(0, 400, &no_headers(), 0, None));
    assert!(curl_client.should_retry(0, 400, &should_retry_true, 0, None));
}

#[tokio::test]
async fn test_should_not_retry_on_stripe_should_retry_false() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();
    let should_retry_false = CaseInsensitiveArray::from_pairs([("stripe-should-retry", "false")]);

    // call works when `max_network_retries` is provided directly
    assert!(curl_client.should_retry(0, 500, &no_headers(), 0, Some(2)));
    assert!(!curl_client.should_retry(0, 500, &should_retry_false, 0, Some(2)));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(curl_client.should_retry(0, 500, &no_headers(), 0, None));
    assert!(!curl_client.should_retry(0, 500, &should_retry_false, 0, None));
}

#[tokio::test]
async fn test_should_not_retry_at_maximum_count() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(!curl_client.should_retry(0, 0, &no_headers(), Stripe::get_max_network_retries(), None));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(!curl_client.should_retry(0, 0, &no_headers(), Stripe::get_max_network_retries(), None));
}

#[tokio::test]
async fn test_should_not_retry_on_cert_validation_error() {
    let _f = Fixture::set_up();
    let curl_client = ReqwestClient::new();

    // call works when `max_network_retries` is provided directly
    assert!(!curl_client.should_retry(CURLE_SSL_PEER_CERTIFICATE, -1, &no_headers(), 0, None));

    // and when the arg is `None` and the value is read globally instead
    Stripe::set_max_network_retries(2);
    assert!(!curl_client.should_retry(CURLE_SSL_PEER_CERTIFICATE, -1, &no_headers(), 0, None));
}

#[tokio::test]
async fn test_sleep_time_should_grow_exponentially() {
    let f = Fixture::set_up();
    f.set_max_network_retry_delay(999.0);

    let curl_client = ReqwestClient::new_with((), Some(create_fake_random_generator(1.0)));

    assert_eq!(Stripe::get_initial_network_retry_delay() * 1.0, curl_client.sleep_time(1));
    assert_eq!(Stripe::get_initial_network_retry_delay() * 2.0, curl_client.sleep_time(2));
    assert_eq!(Stripe::get_initial_network_retry_delay() * 4.0, curl_client.sleep_time(3));
    assert_eq!(Stripe::get_initial_network_retry_delay() * 8.0, curl_client.sleep_time(4));
}

#[tokio::test]
async fn test_sleep_time_should_enforce_max_network_retry_delay() {
    let f = Fixture::set_up();
    f.set_initial_network_retry_delay(1.0);
    f.set_max_network_retry_delay(2.0);

    let curl_client = ReqwestClient::new_with((), Some(create_fake_random_generator(1.0)));

    assert_eq!(1.0, curl_client.sleep_time(1));
    assert_eq!(2.0, curl_client.sleep_time(2));
    assert_eq!(2.0, curl_client.sleep_time(3));
    assert_eq!(2.0, curl_client.sleep_time(4));
}

#[tokio::test]
async fn test_sleep_time_should_add_some_randomness() {
    let f = Fixture::set_up();
    let random_value = 0.8;
    f.set_initial_network_retry_delay(1.0);
    f.set_max_network_retry_delay(8.0);

    let curl_client = ReqwestClient::new_with((), Some(create_fake_random_generator(random_value)));

    let base_value = Stripe::get_initial_network_retry_delay() * (0.5 * (1.0 + random_value));

    // the initial value cannot be smaller than the base,
    // so the randomness is ignored
    assert_eq!(Stripe::get_initial_network_retry_delay(), curl_client.sleep_time(1));

    // after the first one, the randomness is applied
    assert_eq!(base_value * 2.0, curl_client.sleep_time(2));
    assert_eq!(base_value * 4.0, curl_client.sleep_time(3));
    assert_eq!(base_value * 8.0, curl_client.sleep_time(4));
}

/// Checks if a list of headers contains a specific header name. Copied from the client.
fn has_header(headers: &[String], name: &str) -> bool {
    let prefix = format!("{name}: ");
    headers.iter().any(|header| header.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(&prefix)))
}

/// `$this->constructCurlOptionsMethod->invoke($curlClient, $method, '', $headers, '', [], $apiMode, $maxNetworkRetries)[CURLOPT_HTTPHEADER]`.
fn constructed_headers(curl_client: &ReqwestClient, method: &str, headers: &[String], api_mode: &str, max_network_retries: Option<i64>) -> Vec<String> {
    let curl_opts = curl_client.construct_request_options(method, "", headers, RequestBody::Text(String::new()), ReqwestOptions::default(), api_mode, max_network_retries).unwrap();
    curl_opts.headers
}

#[tokio::test]
async fn test_idempotency_key_v2_post_requests_no_retry() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(0);
    let curl_client = ReqwestClient::new();
    let headers = constructed_headers(&curl_client, "post", &[], "v2", Some(0));
    assert!(has_header(&headers, "Idempotency-Key"));
}

#[tokio::test]
async fn test_idempotency_key_v2_delete_requests_no_retry() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(0);
    let curl_client = ReqwestClient::new();
    let headers = constructed_headers(&curl_client, "delete", &[], "v2", Some(0));
    assert!(has_header(&headers, "Idempotency-Key"));
}

#[tokio::test]
async fn test_idempotency_key_all_v2_requests_with_retry() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(3);
    let curl_client = ReqwestClient::new();
    let headers = constructed_headers(&curl_client, "post", &[], "v2", Some(3));
    assert!(has_header(&headers, "Idempotency-Key"));
}

// we don't want this behavior - write requests should basically always have an IK. But until we fix it, let's test it
#[tokio::test]
async fn test_no_idempotency_key_v1_post_requests_with_no_local_or_global_retries() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(0);
    let curl_client = ReqwestClient::new();
    let headers = constructed_headers(&curl_client, "post", &[], "v1", None);
    assert!(!has_header(&headers, "Idempotency-Key"));
}

#[tokio::test]
async fn test_no_idempotency_key_v1_delete_requests_with_local_retries() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(0);
    let curl_client = ReqwestClient::new();
    let headers = constructed_headers(&curl_client, "delete", &[], "v1", Some(3));
    assert!(!has_header(&headers, "Idempotency-Key"));
}

#[tokio::test]
async fn test_idempotency_key_v1_post_requests_with_local_retries() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(0);
    let random_generator = create_fake_uuid_generator("fixed-idempotency-key");
    let curl_client = ReqwestClient::new_with((), Some(random_generator.clone()));
    let headers = constructed_headers(&curl_client, "post", &[], "v1", Some(3));
    assert!(headers.contains(&"Idempotency-Key: fixed-idempotency-key".to_string()));
    // expects(self::once())
    assert_eq!(1, random_generator.uuid_calls.load(Ordering::SeqCst));
}

#[tokio::test]
async fn test_no_idempotency_key_v1_post_requests_when_local_retries_override_global_retries() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(3);
    let curl_client = ReqwestClient::new();
    let headers = constructed_headers(&curl_client, "post", &[], "v1", Some(0));
    assert!(!has_header(&headers, "Idempotency-Key"));
}

#[tokio::test]
async fn test_idempotency_key_v1_post_requests_with_global_retries() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(3);
    let curl_client = ReqwestClient::new();
    let headers = constructed_headers(&curl_client, "post", &[], "v1", None);
    assert!(has_header(&headers, "Idempotency-Key"));
}

#[tokio::test]
async fn test_existing_idempotency_key_is_preserved() {
    let _f = Fixture::set_up();
    Stripe::set_max_network_retries(0);
    let random_generator = create_fake_uuid_generator("unexpected");
    let curl_client = ReqwestClient::new_with((), Some(random_generator.clone()));
    let headers = constructed_headers(&curl_client, "post", &["Idempotency-Key: caller-provided-key".to_string()], "v1", Some(3));
    assert!(headers.contains(&"Idempotency-Key: caller-provided-key".to_string()));
    // expects(self::never())
    assert_eq!(0, random_generator.uuid_calls.load(Ordering::SeqCst));
}

#[tokio::test]
async fn test_response_headers_case_insensitive() {
    let _f = Fixture::set_up();
    let charge = api_resource::all(&CHARGE, Value::Null, ()).await.unwrap();

    let headers = &charge.get_last_response().unwrap().headers;
    assert!(headers.get("request-id").is_some());
    assert_eq!(headers.get("request-id"), headers.get("Request-Id"));
}

#[tokio::test]
async fn test_set_request_status_callback() {
    let _f = Fixture::set_up();
    let called = Arc::new(AtomicBool::new(false));

    let curl = Arc::new(ReqwestClient::new());
    let c = called.clone();
    curl.set_request_status_callback(Some(Arc::new(move |rbody, rcode, rheaders, errno, message, will_be_retried, num_retries| {
        c.store(true, Ordering::SeqCst);

        assert!(rbody.is_some());
        assert_eq!(200, rcode);
        assert_eq!(Some("req_123"), rheaders.get("request-id"));
        assert_eq!(0, errno);
        assert!(message.is_none());
        assert!(!will_be_retried);
        assert_eq!(0, num_retries);
    })));

    ApiRequestor::set_http_client(curl);

    api_resource::all(&CHARGE, Value::Null, ()).await.unwrap();

    assert!(called.load(Ordering::SeqCst));
    // (the `finally` resetting the HTTP client is TestHelper's tear-down)
}

#[tokio::test]
async fn test_execute_streaming_request_with_retries_retries() {
    let f = Fixture::set_up();
    let server_code: &[u8] = b"HTTP/1.1 500 Internal Server Error\r\nstripe-should-retry: true\r\nContent-Type: text/html\r\nContent-Length: 3\r\nConnection: close\r\n\r\n{}\n";

    Stripe::set_max_network_retries(3);
    f.fast_retries();
    let server = start_test_server(server_code).await;
    let abs_url = server.abs_url.clone();
    let opts = ReqwestOptions { method: Some("get".to_string()), url: abs_url.clone(), headers: vec!["Authorization: Basic c2tfdGVzdF94eXo6".to_string()], ..Default::default() };
    let curl = ReqwestClient::new();
    let calls: Arc<Mutex<Vec<(i64, i64)>>> = Arc::new(Mutex::new(Vec::new()));
    let mut received_chunks: Vec<Vec<u8>> = Vec::new();

    let c = calls.clone();
    curl.set_request_status_callback(Some(Arc::new(move |_rbody, rcode, _rheaders, _errno, _message, _will_be_retried, num_retries| {
        c.lock().unwrap().push((rcode, num_retries));
    })));

    let _result = curl.execute_streaming_request_with_retries(&opts, &abs_url, &mut |chunk: &[u8]| received_chunks.push(chunk.to_vec()), None).await;
    let n_requests = server.stop();

    assert_eq!(Vec::<Vec<u8>>::new(), received_chunks);

    assert_eq!(4, n_requests);

    assert_eq!(vec![(500, 0), (500, 1), (500, 2), (500, 3)], *calls.lock().unwrap());
}

#[tokio::test]
async fn test_execute_streaming_request_with_retries_handles_disconnect() {
    let f = Fixture::set_up();
    // announces 6 bytes, sends 5 and closes the connection
    let server_code: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 6\r\n\r\n12345";

    f.fast_retries();
    let server = start_test_server(server_code).await;
    let abs_url = server.abs_url.clone();
    let opts = ReqwestOptions { method: Some("get".to_string()), url: abs_url.clone(), headers: vec!["Authorization: Basic c2tfdGVzdF94eXo6".to_string()], ..Default::default() };
    let curl = ReqwestClient::new();
    let mut received_chunks: Vec<Vec<u8>> = Vec::new();

    let exception = curl.execute_streaming_request_with_retries(&opts, &abs_url, &mut |chunk: &[u8]| received_chunks.push(chunk.to_vec()), None).await.err();

    let n_requests = server.stop();
    assert!(exception.is_some());
    assert!(exception.unwrap().is_api(ApiErrorKind::ApiConnection));

    assert_eq!(vec![b"12345".to_vec()], received_chunks);
    assert_eq!(1, n_requests);
}

#[tokio::test]
async fn test_execute_streaming_request_with_retries_persistent_connection() {
    let _f = Fixture::set_up();
    let curl = ReqwestClient::new();
    let _coupon = api_resource::retrieve(&COUPON, "coupon_xyz".into(), ()).await.unwrap();

    let abs_url = format!("{}/v1/coupons/xyz", Stripe::api_base());
    let opts = ReqwestOptions { method: Some("get".to_string()), url: abs_url.clone(), headers: vec!["Authorization: Basic c2tfdGVzdF94eXo6".to_string()], ..Default::default() };
    let mut discard_callback = |_chunk: &[u8]| {};
    curl.execute_streaming_request_with_retries(&opts, &abs_url, &mut discard_callback, None).await.unwrap();
    let first_handle = curl.handle_id();

    curl.execute_streaming_request_with_retries(&opts, &abs_url, &mut discard_callback, None).await.unwrap();
    let second_handle = curl.handle_id();

    curl.set_enable_persistent_connections(false);
    curl.execute_streaming_request_with_retries(&opts, &abs_url, &mut discard_callback, None).await.unwrap();
    let third_handle = curl.handle_id();

    assert!(first_handle.is_some());
    assert_eq!(first_handle, second_handle);
    assert!(third_handle.is_none());
}
