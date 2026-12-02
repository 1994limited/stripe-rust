//! Port of `Stripe\HttpClient\*`.

pub mod reqwest_client;

use crate::error::Result;
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::value::{Map, Value};
use async_trait::async_trait;

pub use reqwest_client::{DefaultOptions, HttpVersion, IpResolve, ReqwestClient, ReqwestOptions, RequestBody, RequestStatusCallback, SslVersion, curl_errno};

/// `[$rbody, $rcode, $rheaders]`.
pub type RawResponse = (String, u16, CaseInsensitiveArray);

/// Callback receiving chunks of a streamed response body.
pub type ReadBodyChunk<'a> = &'a mut (dyn FnMut(&[u8]) + Send);

/// Port of `ClientInterface`.
#[async_trait]
pub trait ClientInterface: Send + Sync {
    /// * `method` — the HTTP method being used (lowercase)
    /// * `abs_url` — the URL being requested, including domain and protocol
    /// * `headers` — headers to be used in the request (full `Name: value` strings)
    /// * `params` — KV pairs for parameters. Can be nested for arrays and hashes
    /// * `has_file` — whether or not `params` references a file
    /// * `api_mode` — `"v1"` or `"v2"`
    /// * `max_network_retries` — per-request retry override
    #[allow(clippy::too_many_arguments)]
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, max_network_retries: Option<i64>) -> Result<RawResponse>;

    /// Extra entries for the `X-Stripe-Client-User-Agent` header
    /// (PHP: the optional `getUserAgentInfo` method).
    fn get_user_agent_info(&self) -> Option<Map> {
        None
    }
}

/// Port of `StreamingClientInterface`.
#[async_trait]
pub trait StreamingClientInterface: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    async fn request_stream(
        &self,
        method: &str,
        abs_url: &str,
        headers: &[String],
        params: &Value,
        has_file: bool,
        read_body_chunk: ReadBodyChunk<'_>,
        api_mode: &str,
        max_network_retries: Option<i64>,
    ) -> Result<RawResponse>;
}
