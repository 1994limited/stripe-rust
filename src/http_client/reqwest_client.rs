//! The default HTTP client, standing in for stripe-php's `CurlClient`.
//! (Minimal transport: the full port adds retries, timeouts and streaming.)

use super::{ClientInterface, RawResponse, ReadBodyChunk, StreamingClientInterface};
use crate::error::{ApiErrorKind, Error, Result};
use crate::util::case_insensitive_array::CaseInsensitiveArray;
use crate::util::{php_json, util};
use crate::value::Value;
use async_trait::async_trait;
use std::sync::{Arc, LazyLock};

pub struct ReqwestClient {
    client: reqwest::Client,
}

static INSTANCE: LazyLock<Arc<ReqwestClient>> = LazyLock::new(|| Arc::new(ReqwestClient::new()));

impl Default for ReqwestClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestClient {
    pub fn new() -> Self {
        ReqwestClient { client: reqwest::Client::new() }
    }

    /// The shared instance (PHP: `CurlClient::instance()`).
    pub fn instance() -> Arc<ReqwestClient> {
        INSTANCE.clone()
    }

    async fn send(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str) -> Result<reqwest::Response> {
        let method = method.to_lowercase();
        let mut url = abs_url.to_string();
        let mut body: Option<String> = None;
        let mut form: Option<reqwest::multipart::Form> = None;

        match method.as_str() {
            "get" | "delete" => {
                if has_file {
                    return Err(Error::unexpected_value(format!("Issuing a {} request with a file parameter", method.to_uppercase())));
                }
                if !params.is_empty() {
                    let encoded = util::encode_parameters(params, api_mode);
                    url = format!("{url}?{encoded}");
                }
            }
            "post" => {
                if has_file {
                    let mut f = reqwest::multipart::Form::new();
                    for (k, v) in util::flatten_params(params, None, api_mode) {
                        match v {
                            Value::File(file) => {
                                let bytes = tokio::fs::read(&file.path).await.map_err(|e| Error::invalid_argument(format!("Could not read file {}: {e}", file.path.display())))?;
                                let name = file.posted_filename.clone().unwrap_or_else(|| file.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                                let mut part = reqwest::multipart::Part::bytes(bytes).file_name(name);
                                if let Some(m) = &file.mime_type {
                                    part = part.mime_str(m).map_err(|e| Error::invalid_argument(e.to_string()))?;
                                }
                                f = f.part(k, part);
                            }
                            other => f = f.text(k, other.to_php_string()),
                        }
                    }
                    form = Some(f);
                } else if api_mode == "v2" {
                    body = Some(if params.is_empty() { String::new() } else { php_json::encode(params) });
                } else {
                    body = Some(util::encode_parameters(params, api_mode));
                }
            }
            other => return Err(Error::unexpected_value(format!("Unrecognized method {other}"))),
        }

        let m = reqwest::Method::from_bytes(method.to_uppercase().as_bytes()).map_err(|e| Error::unexpected_value(e.to_string()))?;
        let mut req = self.client.request(m, &url);
        for h in headers {
            if let Some((name, value)) = h.split_once(':') {
                if form.is_some() && name.eq_ignore_ascii_case("content-type") {
                    continue;
                }
                req = req.header(name.trim(), value.trim());
            }
        }
        if let Some(f) = form {
            req = req.multipart(f);
        } else if let Some(b) = body {
            req = req.body(b);
        }
        req.send().await.map_err(|e| {
            Error::api(
                ApiErrorKind::ApiConnection,
                format!("Could not connect to Stripe ({url}).  Please check your internet connection and try again.  If this problem persists, you should check Stripe's service status at https://twitter.com/stripestatus, or let us know at support@stripe.com.\n\n(Network error: {e})"),
            )
        })
    }

    fn headers_of(resp: &reqwest::Response) -> CaseInsensitiveArray {
        let mut headers = CaseInsensitiveArray::new();
        for (k, v) in resp.headers() {
            headers.set(k.as_str(), v.to_str().unwrap_or_default());
        }
        headers
    }
}

#[async_trait]
impl ClientInterface for ReqwestClient {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, api_mode: &str, _max_network_retries: Option<i64>) -> Result<RawResponse> {
        let resp = self.send(method, abs_url, headers, params, has_file, api_mode).await?;
        let code = resp.status().as_u16();
        let rheaders = Self::headers_of(&resp);
        let body = resp.text().await.map_err(|e| Error::api(ApiErrorKind::ApiConnection, e.to_string()))?;
        Ok((body, code, rheaders))
    }
}

#[async_trait]
impl StreamingClientInterface for ReqwestClient {
    async fn request_stream(
        &self,
        method: &str,
        abs_url: &str,
        headers: &[String],
        params: &Value,
        has_file: bool,
        read_body_chunk: ReadBodyChunk<'_>,
        api_mode: &str,
        _max_network_retries: Option<i64>,
    ) -> Result<RawResponse> {
        use futures_util::StreamExt;
        let resp = self.send(method, abs_url, headers, params, has_file, api_mode).await?;
        let code = resp.status().as_u16();
        let rheaders = Self::headers_of(&resp);
        if code >= 300 {
            let body = resp.text().await.map_err(|e| Error::api(ApiErrorKind::ApiConnection, e.to_string()))?;
            return Ok((body, code, rheaders));
        }
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| Error::api(ApiErrorKind::ApiConnection, e.to_string()))?;
            read_body_chunk(&chunk);
        }
        Ok((String::new(), code, rheaders))
    }
}
