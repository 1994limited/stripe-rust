//! Port of `Stripe\WebhookSignature`.

use crate::error::{Result, SignatureVerificationError};
use crate::stripe::IntoOptString;
use crate::util::util;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

pub struct WebhookSignature;

/// PHP `explode('=', $item, 2)`.
fn split_item(item: &[u8]) -> (&[u8], Option<&[u8]>) {
    match item.iter().position(|&b| b == b'=') {
        Some(i) => (&item[..i], Some(&item[i + 1..])),
        None => (item, None),
    }
}

/// PHP `trim()` with the given set of bytes.
fn trim_bytes<'a>(mut s: &'a [u8], set: &[u8]) -> &'a [u8] {
    while let [first, rest @ ..] = s {
        if !set.contains(first) {
            break;
        }
        s = rest;
    }
    while let [rest @ .., last] = s {
        if !set.contains(last) {
            break;
        }
        s = rest;
    }
    s
}

/// PHP `substr($s, -$n)`.
fn suffix(s: &[u8], n: usize) -> &[u8] {
    &s[s.len().saturating_sub(n)..]
}

fn lossy(s: &[u8]) -> String {
    String::from_utf8_lossy(s).into_owned()
}

/// Recognized debug metadata fields, with unusable values set to `None`.
/// The outer `Option` says whether the key appeared in the header at all.
#[derive(Default)]
struct DebugMetadata {
    secret: Option<Option<Vec<u8>>>,
    destination: Option<Option<Vec<u8>>>,
    payload: Option<Option<Vec<u8>>>,
}

impl WebhookSignature {
    pub const EXPECTED_SCHEME: &'static str = "v1";

    /// Verifies the signature header sent by Stripe. Returns an
    /// `Error::SignatureVerification` if the verification fails for any
    /// reason.
    ///
    /// * `payload` — the payload sent by Stripe
    /// * `header` — the contents of the signature header sent by Stripe
    /// * `secret` — secret used to generate the signature
    /// * `tolerance` — maximum difference allowed between the header's
    ///   timestamp and the current time, in seconds. If `None` or 0,
    ///   timestamp validation is skipped
    pub fn verify_header(payload: impl AsRef<[u8]>, header: impl AsRef<[u8]>, secret: impl IntoOptString, tolerance: Option<i64>) -> Result<bool> {
        let (payload, header) = (payload.as_ref(), header.as_ref());
        let secret = secret.into_opt_string();
        let fail = |message: &str| -> crate::Error { SignatureVerificationError::factory(message, Some(&lossy(payload)), Some(&lossy(header))).into() };

        // Extract timestamp and signatures from header
        let timestamp = Self::get_timestamp(header);
        let signatures = Self::get_signatures(header, Self::EXPECTED_SCHEME);
        if timestamp == -1 {
            return Err(fail("Unable to extract timestamp and signatures from header"));
        }
        if signatures.is_empty() {
            return Err(fail("No signatures found with expected scheme"));
        }
        // PHP `empty()` also rejects the string "0".
        let secret = match secret {
            Some(s) if !s.is_empty() && s != "0" && !trim_bytes(s.as_bytes(), b" \t\r\n\x0c\x0b").is_empty() => s,
            _ => return Err(fail("No webhook secret value was provided. It should start with `whsec_`")),
        };

        // Check if expected signature is found in list of signatures from
        // header
        let mut signed_payload = format!("{timestamp}.").into_bytes();
        signed_payload.extend_from_slice(payload);
        let expected_signature = Self::compute_signature(&signed_payload, secret.as_bytes());
        let signature_found = signatures.iter().any(|signature| util::secure_compare(&expected_signature, signature));
        if !signature_found {
            return Err(fail(&Self::get_signature_error_message(header, payload, secret.as_bytes())));
        }

        // Check if timestamp is within tolerance
        if let Some(tolerance) = tolerance {
            if tolerance > 0 && Self::time().saturating_sub(timestamp).unsigned_abs() > tolerance.unsigned_abs() {
                return Err(fail("Timestamp outside the tolerance zone"));
            }
        }

        Ok(true)
    }

    fn time() -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
    }

    /// Builds a signature verification error message using optional header
    /// metadata: the diagnostic message, or the generic one.
    fn get_signature_error_message(header: &[u8], payload: &[u8], secret: &[u8]) -> String {
        let metadata = Self::get_signature_debug_metadata(header);

        // If metadata has an asterisk-masked secret, compare against its length and last four characters
        let masked_secret: &[u8] = metadata.secret.as_ref().and_then(|s| s.as_deref()).unwrap_or(b"");
        let masked_length = masked_secret.len();
        let masked_suffix = suffix(masked_secret, 4);
        let secret_length = secret.len();
        let secret_suffix = suffix(secret, 4);
        if masked_secret.contains(&b'*') && (secret_length != masked_length || secret_suffix != masked_suffix) {
            let mut dashboard_url = "https://dashboard.stripe.com/webhooks".to_string();
            if let Some(Some(destination)) = &metadata.destination {
                dashboard_url.push('/');
                dashboard_url.push_str(&util::php_urlencode_bytes(destination));
            }
            let (secret_suffix, masked_secret) = (lossy(secret_suffix), lossy(masked_secret));

            return format!(
                "Webhook signature verification failed. This request may not have originated from Stripe.\n\n\
                 The signing secret you provided is {secret_length} characters long and ends in `{secret_suffix}`. \
                 However, the signing secret for this destination is {masked_length} characters long \
                 and looks like `{masked_secret}`. Ensure you're using the signing secret for this \
                 destination, as shown on the Dashboard: {dashboard_url}\n\n\
                 Learn more: https://docs.stripe.com/webhooks/signature"
            );
        }

        // If metadata includes the truncated payload hash, compare with the payload passed in
        if let Some(Some(hash)) = &metadata.payload {
            if hash.len() == 8 && hash.iter().all(u8::is_ascii_hexdigit) {
                let expected_hash = lossy(hash).to_lowercase();
                let full_hash = hex::encode(Sha256::digest(payload));
                let actual_hash = &full_hash[full_hash.len() - 8..];
                if expected_hash != actual_hash {
                    return format!(
                        "Webhook signature verification failed.\n\n\
                         The request body you passed to this function differs from the request body sent by Stripe \
                         to this webhook destination.\n\
                         The SHA-256 hash of the body should end in `{expected_hash}`. However, \
                         the SHA-256 hash of the body you provided ends in `{actual_hash}`.\n\n\
                         Make sure your code does not reformat or otherwise alter the raw HTTP request body \
                         before passing it to this function.\n\n\
                         Learn more: https://docs.stripe.com/webhooks/signature"
                    );
                }
            }
        }

        // Fall back to the generic message if no debug metadata available
        "No signatures found matching the expected signature for payload".to_string()
    }

    /// Extracts metadata from the stripe-signature header value to help
    /// debug verification failures.
    fn get_signature_debug_metadata(header: &[u8]) -> DebugMetadata {
        const WHITESPACE: &[u8] = b" \t\n\r\x0b\x0c";
        // For each metadata key, extract the first value found in the header
        let mut metadata = DebugMetadata::default();
        // Items are separated by a comma and any whitespace following it.
        for (i, mut item) in header.split(|&b| b == b',').enumerate() {
            if i > 0 {
                while let [first, rest @ ..] = item {
                    if !WHITESPACE.contains(first) {
                        break;
                    }
                    item = rest;
                }
            }
            let (key, value) = split_item(item);
            let slot = match key {
                b"secret" => &mut metadata.secret,
                b"destination" => &mut metadata.destination,
                b"payload" => &mut metadata.payload,
                _ => continue,
            };
            if slot.is_none() {
                // Ignore overly long, potentially attacker-provided metadata values
                let value = value.filter(|v| v.len() <= 100).map(|v| trim_bytes(v, b" \n\r\t\x0b\0")).filter(|v| !v.is_empty());
                *slot = Some(value.map(<[u8]>::to_vec));
            }
        }

        metadata
    }

    /// Extracts the timestamp in a signature header: the timestamp contained
    /// in the header, or -1 if no valid timestamp is found.
    fn get_timestamp(header: &[u8]) -> i64 {
        for item in header.split(|&b| b == b',') {
            let (key, value) = split_item(item);
            if key == b"t" {
                return value.and_then(|v| std::str::from_utf8(v).ok()).and_then(crate::util::int64::php_numeric_string_to_int).unwrap_or(-1);
            }
        }

        -1
    }

    /// Extracts the signatures matching a given scheme in a signature header.
    fn get_signatures<'a>(header: &'a [u8], scheme: &str) -> Vec<&'a [u8]> {
        let mut signatures = Vec::new();
        for item in header.split(|&b| b == b',') {
            let (key, value) = split_item(item);
            if trim_bytes(key, b" \n\r\t\x0b\0") == scheme.as_bytes() {
                signatures.push(value.unwrap_or(b""));
            }
        }

        signatures
    }

    /// Compute the `Stripe-Signature` header for a given webhook body &
    /// secret. Useful for signing payloads in unit tests.
    ///
    /// * `payload` — the webhook body to sign
    /// * `secret` — the webhook endpoint's signing secret
    /// * `timestamp` — unix timestamp to use (`None` or `()`: current time)
    pub fn generate_signature_header(payload: impl AsRef<[u8]>, secret: impl AsRef<[u8]>, timestamp: impl Into<Timestamp>) -> String {
        let timestamp = timestamp.into().0.unwrap_or_else(Self::time);
        let scheme = Self::EXPECTED_SCHEME;
        let mut signed_payload = format!("{timestamp}.").into_bytes();
        signed_payload.extend_from_slice(payload.as_ref());
        let signature = Self::compute_signature(&signed_payload, secret.as_ref());

        format!("t={timestamp},{scheme}={signature}")
    }

    /// Computes the signature for a given payload and secret.
    ///
    /// The current scheme used by Stripe ("v1") is HMAC/SHA-256.
    fn compute_signature(payload: &[u8], secret: &[u8]) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC accepts keys of any length");
        mac.update(payload);
        hex::encode(mac.finalize().into_bytes())
    }
}

/// The optional `$timestamp` argument of
/// [`WebhookSignature::generate_signature_header`]: an integer, an `Option`,
/// or `()` for PHP's `null`.
pub struct Timestamp(Option<i64>);
impl From<i64> for Timestamp {
    fn from(t: i64) -> Self {
        Timestamp(Some(t))
    }
}
impl From<Option<i64>> for Timestamp {
    fn from(t: Option<i64>) -> Self {
        Timestamp(t)
    }
}
impl From<()> for Timestamp {
    fn from(_: ()) -> Self {
        Timestamp(None)
    }
}
