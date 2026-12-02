//! Port of `tests/Stripe/WebhookTest.php`.

mod common;
use common::TestHelper;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use stripe::{Webhook, WebhookSignature};

const EVENT_PAYLOAD: &str = r#"{
  "id": "evt_test_webhook",
  "object": "event",
  "data": { "object": { "id": "rdr_123", "object": "terminal.reader" } }
}"#;
const SECRET: &str = "whsec_test_secret";

fn time() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

fn sha256_hex(data: &str) -> String {
    hex::encode(Sha256::digest(data.as_bytes()))
}

/// The `$opts` of the PHP `generateHeader` helper. Values are bytes because
/// one test puts a non-UTF-8 byte in the header.
#[derive(Default)]
struct HeaderOpts<'a> {
    scheme: Option<&'a str>,
    signature: Option<&'a str>,
    debug_metadata: Vec<(&'a str, Option<&'a [u8]>)>,
}

fn generate_header(opts: HeaderOpts) -> Vec<u8> {
    let timestamp = time();
    let scheme = opts.scheme.unwrap_or(WebhookSignature::EXPECTED_SCHEME);
    let signature = match opts.signature {
        Some(s) => s.to_string(),
        None => {
            let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
            mac.update(format!("{timestamp}.{EVENT_PAYLOAD}").as_bytes());
            hex::encode(mac.finalize().into_bytes())
        }
    };

    let mut header = format!("t={timestamp},{scheme}={signature}").into_bytes();
    for (key, value) in opts.debug_metadata {
        if let Some(value) = value {
            header.extend_from_slice(format!(",{key}=").as_bytes());
            header.extend_from_slice(value);
        }
    }

    header
}

/// Asserts a signature verification failure and returns its message.
fn signature_error<T: std::fmt::Debug>(result: stripe::Result<T>) -> String {
    match result {
        Ok(v) => panic!("Expected SignatureVerificationException was not thrown, got {v:?}"),
        Err(e) => {
            assert!(e.is_signature_verification(), "{e:?}");
            e.message().to_string()
        }
    }
}

#[test]
fn test_valid_json_and_header() {
    let _t = TestHelper::set_up();
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, ());
    let event = Webhook::construct_event(EVENT_PAYLOAD, sig_header, SECRET, Webhook::DEFAULT_TOLERANCE).unwrap();
    assert!(event.is::<stripe::Event>());
    assert_eq!(event["id"], "evt_test_webhook");
    assert!(event.object("data").unwrap().prop("object").as_object().unwrap().is::<stripe::terminal::Reader>());
}

#[test]
fn test_invalid_json() {
    let _t = TestHelper::set_up();
    let payload = "this is not valid JSON";
    let sig_header = WebhookSignature::generate_signature_header(payload, SECRET, ());
    let err = Webhook::construct_event(payload, sig_header, SECRET, Webhook::DEFAULT_TOLERANCE).unwrap_err();
    assert!(err.is_unexpected_value(), "{err:?}");
}

#[test]
fn test_valid_json_and_invalid_header() {
    let _t = TestHelper::set_up();
    let sig_header = "bad_header";
    signature_error(Webhook::construct_event(EVENT_PAYLOAD, sig_header, SECRET, Webhook::DEFAULT_TOLERANCE));
}

#[test]
fn test_malformed_header() {
    let _t = TestHelper::set_up();
    let sig_header = "i'm not even a real signature header";
    let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, None));
    assert!(message.contains("Unable to extract timestamp and signatures from header"), "{message}");
}

#[test]
fn test_no_signatures_with_expected_scheme() {
    let _t = TestHelper::set_up();
    let sig_header = generate_header(HeaderOpts { scheme: Some("v0"), ..Default::default() });
    let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, None));
    assert!(message.contains("No signatures found with expected scheme"), "{message}");
}

#[test]
fn test_no_valid_signature_for_payload() {
    let _t = TestHelper::set_up();
    let sig_header = generate_header(HeaderOpts { signature: Some("bad_signature"), ..Default::default() });
    let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, None));
    assert!(message.contains("No signatures found matching the expected signature for payload"), "{message}");
}

#[test]
fn test_diagnose_secret_mismatch() {
    let _t = TestHelper::set_up();
    let secret = "whsec_abcdefghijklmnopqrstuvwxyz";
    let masked_secret = "whsec_****************************1q84";
    let cases: [(&str, &str, Option<&str>, &str, &str); 5] = [
        // A mismatched secret links to the supplied destination.
        (secret, masked_secret, Some("we_example"), "wxyz", "/we_example"),
        // A missing destination uses the bare Dashboard URL.
        (secret, masked_secret, None, "wxyz", ""),
        // A matching suffix is not enough if the lengths differ.
        ("short1q84", masked_secret, None, "1q84", ""),
        // A mostly unmasked value still reveals only the last four secret characters.
        (secret, "whsec_*bcdefghijklmnopqrstuvwxyZ", None, "wxyz", ""),
        // A secret shorter than four characters is shown in full.
        ("abc", "*", None, "abc", ""),
    ];
    for (secret, masked_secret, destination, suffix, dashboard_path) in cases {
        let length = secret.len();
        let masked_length = masked_secret.len();
        let url = format!("https://dashboard.stripe.com/webhooks{dashboard_path}");
        let header = generate_header(HeaderOpts {
            signature: Some("bad_signature"),
            debug_metadata: vec![("secret", Some(masked_secret.as_bytes())), ("destination", destination.map(str::as_bytes)), ("payload", Some(b"00000000"))],
            ..Default::default()
        });
        let expected = format!(
            "Webhook signature verification failed. This request may not have originated from Stripe.\n\n\
             The signing secret you provided is {length} characters long and ends in `{suffix}`. \
             However, the signing secret for this destination is {masked_length} characters long and looks like `{masked_secret}`. \
             Ensure you're using the signing secret for this destination, as shown on the Dashboard: {url}\n\n\
             Learn more: https://docs.stripe.com/webhooks/signature"
        );

        let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, header, secret, None));
        assert_eq!(message, expected);
    }
}

#[test]
fn test_diagnose_payload_mismatch() {
    let _t = TestHelper::set_up();
    // User supplies the original body with an extra trailing space.
    let payload = format!("{EVENT_PAYLOAD} ");
    let expected_hash = &sha256_hex(EVENT_PAYLOAD)[56..];
    let actual_hash = &sha256_hex(&payload)[56..];
    let expected = format!(
        "Webhook signature verification failed.\n\n\
         The request body you passed to this function differs from the request body sent by Stripe to this webhook destination.\n\
         The SHA-256 hash of the body should end in `{expected_hash}`. \
         However, the SHA-256 hash of the body you provided ends in `{actual_hash}`.\n\n\
         Make sure your code does not reformat or otherwise alter the raw HTTP request body before passing it to this function.\n\n\
         Learn more: https://docs.stripe.com/webhooks/signature"
    );
    let upper_hash = expected_hash.to_uppercase();
    let header = generate_header(HeaderOpts { debug_metadata: vec![("secret", Some(b"whsec_*******cret")), ("payload", Some(upper_hash.as_bytes()))], ..Default::default() });

    let message = signature_error(WebhookSignature::verify_header(&payload, header, SECRET, None));
    assert_eq!(message, expected);
}

#[test]
fn test_debug_metadata_falls_back_to_existing_message() {
    let _t = TestHelper::set_up();
    let payload_hash = sha256_hex(EVENT_PAYLOAD)[56..].to_string();
    let payload_hash = payload_hash.as_bytes();
    let cases: Vec<(Vec<(&str, Option<&[u8]>)>, &str)> = vec![
        (vec![("secret", Some(b"whsec_*******cret")), ("payload", Some(payload_hash))], SECRET),
        (vec![("secret", Some(b"other_*******cret")), ("payload", Some(payload_hash))], SECRET),
        (vec![("secret", Some(b"whsec_*bcdefghijklmnopqrstuvwxyz"))], "whsec_abcdefghijklmnopqrstuvwxyz"),
        (vec![("secret", Some(b"*"))], "*"),
    ];
    for (metadata, secret) in cases {
        let header = generate_header(HeaderOpts { signature: Some("bad_signature"), debug_metadata: metadata, ..Default::default() });

        let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, header, secret, None));
        assert_eq!(message, "No signatures found matching the expected signature for payload");
    }
}

#[test]
fn test_invalid_secret_metadata_falls_back_to_existing_message() {
    let _t = TestHelper::set_up();
    let payload_hash = sha256_hex(EVENT_PAYLOAD)[56..].to_string();
    let stars = "*".repeat(101);
    for masked_secret in ["unmasked", stars.as_str(), ",secret=whsec_*******abcd"] {
        let header = generate_header(HeaderOpts {
            signature: Some("bad_signature"),
            debug_metadata: vec![("secret", Some(masked_secret.as_bytes())), ("payload", Some(payload_hash.as_bytes()))],
            ..Default::default()
        });

        let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, header, SECRET, None));
        assert_eq!(message, "No signatures found matching the expected signature for payload", "masked secret {masked_secret}");
    }
}

#[test]
fn test_invalid_payload_metadata_falls_back_to_existing_message() {
    let _t = TestHelper::set_up();
    let long = "a".repeat(101);
    let cases: [&[u8]; 6] = [b"1234567", b"123456789", b"not-hex!", long.as_bytes(), b"1234567\xFF", b",payload=00000000"];
    for payload_hash in cases {
        let header = generate_header(HeaderOpts {
            signature: Some("bad_signature"),
            debug_metadata: vec![("secret", Some(b"whsec_*******cret")), ("payload", Some(payload_hash))],
            ..Default::default()
        });

        let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, header, SECRET, None));
        assert_eq!(message, "No signatures found matching the expected signature for payload", "payload hash {payload_hash:?}");
    }
}

#[test]
fn test_valid_signature_ignores_conflicting_debug_metadata() {
    let _t = TestHelper::set_up();
    let header =
        generate_header(HeaderOpts { debug_metadata: vec![("secret", Some(b"*abcd")), ("destination", Some(b"clidev_example")), ("payload", Some(b"00000000"))], ..Default::default() });
    assert!(WebhookSignature::verify_header(EVENT_PAYLOAD, header, SECRET, None).unwrap());
}

/// The data provider `provideBlankSecretRejectedCases`.
fn provide_blank_secret_rejected_cases() -> Vec<(&'static str, &'static str)> {
    vec![
        ("empty", ""),
        ("space", " "),
        ("tab", "\t"),
        ("carriage return", "\r"),
        ("line feed", "\n"),
        ("form feed", "\x0c"),
        ("vertical tab", "\x0b"),
        ("mixed", " \t\r\n\x0c\x0b"),
    ]
}

#[test]
fn test_blank_secret_rejected() {
    let _t = TestHelper::set_up();
    for (name, secret) in provide_blank_secret_rejected_cases() {
        let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, secret, ());
        let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, secret, None));
        assert!(message.contains("No webhook secret value was provided. It should start with `whsec_`"), "{name}: {message}");
    }
}

#[test]
fn test_secret_with_surrounding_whitespace_is_not_normalized() {
    let _t = TestHelper::set_up();
    let secret = format!(" \t{SECRET}\r\n\x0c\x0b");
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, &secret, ());

    assert!(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, &secret, None).unwrap());
}

#[test]
fn test_non_ascii_whitespace_secret_is_not_normalized() {
    let _t = TestHelper::set_up();
    // Non-ASCII whitespace is outside the portable blank-secret contract.
    let secret = "\u{a0}";
    assert_eq!(secret.as_bytes(), b"\xC2\xA0");
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, secret, ());

    assert!(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, secret, None).unwrap());
}

#[test]
fn test_null_secret_rejected() {
    let _t = TestHelper::set_up();
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, ());
    let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, (), None));
    assert!(message.contains("No webhook secret value was provided. It should start with `whsec_`"), "{message}");
}

#[test]
fn test_timestamp_too_old() {
    let _t = TestHelper::set_up();
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, time() - 15);
    let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, Some(10)));
    assert!(message.contains("Timestamp outside the tolerance zone"), "{message}");
}

#[test]
fn test_timestamp_too_recent() {
    let _t = TestHelper::set_up();
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, time() + 15);
    let message = signature_error(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, Some(10)));
    assert!(message.contains("Timestamp outside the tolerance zone"), "{message}");
}

#[test]
fn test_valid_header_and_signature() {
    let _t = TestHelper::set_up();
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, ());
    assert!(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, Some(10)).unwrap());
}

#[test]
fn test_header_contains_valid_signature() {
    let _t = TestHelper::set_up();
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, ()) + ",v1=bad_signature";
    assert!(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, Some(10)).unwrap());
}

#[test]
fn test_timestamp_off_but_no_tolerance() {
    let _t = TestHelper::set_up();
    let sig_header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, 12345);
    assert!(WebhookSignature::verify_header(EVENT_PAYLOAD, sig_header, SECRET, None).unwrap());
}

#[test]
fn test_generate_signature_header() {
    let _t = TestHelper::set_up();
    let timestamp = 1614000000;
    let header = WebhookSignature::generate_signature_header(EVENT_PAYLOAD, SECRET, timestamp);

    // Assert the format is t=<timestamp>,v1=<hex>
    assert!(regex::Regex::new(r"^t=\d+,v1=[0-9a-f]+$").unwrap().is_match(&header), "{header}");
    assert!(header.starts_with(&format!("t={timestamp},v1=")), "{header}");

    // Assert the generated header passes verification
    assert!(WebhookSignature::verify_header(EVENT_PAYLOAD, header, SECRET, None).unwrap());
}

#[test]
fn test_construct_event_rejects_v2_payload() {
    let _t = TestHelper::set_up();
    let payload = stripe::json!({
        "id": "evt_test_webhook",
        "object": "v2.core.event",
        "type": "v1.billing.meter.error_report_triggered",
    })
    .to_string();
    let sig_header = WebhookSignature::generate_signature_header(&payload, SECRET, ());

    match Webhook::construct_event(&payload, sig_header, SECRET, Webhook::DEFAULT_TOLERANCE) {
        Ok(_) => panic!("Expected UnexpectedValueException was not thrown"),
        Err(e) => {
            assert!(e.is_unexpected_value(), "{e:?}");
            assert!(e.message().contains("parseEventNotification"), "{}", e.message());
        }
    }
}

#[test]
fn test_maybe_extract_passes_through_v1_event() {
    let _t = TestHelper::set_up();
    let payload = stripe::json!({
        "id": "evt_test_webhook",
        "object": "event",
        "data": {"object": {"id": "rdr_123", "object": "terminal.reader"}},
    })
    .to_string();

    let result = Webhook::maybe_extract_from_cloud_provider_envelope(payload).unwrap();

    assert_eq!(result["object"], "event");
    assert_eq!(result["id"], "evt_test_webhook");
}

#[test]
fn test_maybe_extract_passes_through_v2_event() {
    let _t = TestHelper::set_up();
    let payload = stripe::json!({
        "id": "evt_test_webhook",
        "object": "v2.core.event",
        "type": "v1.billing.meter.error_report_triggered",
    })
    .to_string();

    let result = Webhook::maybe_extract_from_cloud_provider_envelope(payload).unwrap();

    assert_eq!(result["object"], "v2.core.event");
}

#[test]
fn test_maybe_extract_throws_for_unrecognized_format() {
    let _t = TestHelper::set_up();
    let payload = stripe::json!({"id": "some_unknown_id", "foo": "bar"}).to_string();

    let err = Webhook::maybe_extract_from_cloud_provider_envelope(payload).unwrap_err();
    assert!(err.is_unexpected_value(), "{err:?}");
    assert!(err.message().contains("Unrecognized event format"), "{}", err.message());
}
