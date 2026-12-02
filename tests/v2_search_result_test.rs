//! Port of `tests/Stripe/V2/SearchResultTest.php`.

mod common;
use async_trait::async_trait;
use common::TestHelper;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use stripe::http_client::{ClientInterface, RawResponse};
use stripe::util::CaseInsensitiveArray;
use stripe::util::php_json;
use stripe::v2::SearchResult;
use stripe::{ApiRequestor, RequestOptions, Result, Stripe, StripeClass, Value, json};

/// Stands in for PHP's `TestSearchResult`, the subclass overriding
/// `_request` to record `[$method, $url, $params, $options, $apiMode]` and
/// return canned pages. Rust has no subclassing, so the recording happens one
/// layer down, in the HTTP client the request reaches.
struct RecordingClient {
    pages: Mutex<VecDeque<Value>>,
    requests: Mutex<Vec<(String, String, Value, String)>>,
}

#[async_trait]
impl ClientInterface for RecordingClient {
    async fn request(&self, method: &str, abs_url: &str, _headers: &[String], params: &Value, _has_file: bool, api_mode: &str, _max_network_retries: Option<i64>) -> Result<RawResponse> {
        self.requests.lock().unwrap().push((method.to_string(), abs_url.to_string(), params.clone(), api_mode.to_string()));
        let page = self.pages.lock().unwrap().pop_front().expect("unexpected request");
        Ok((php_json::encode(&page), 200, CaseInsensitiveArray::new()))
    }
}

#[tokio::test]
async fn test_converts_tagged_search_result() {
    let result = stripe::util::convert_to_stripe_object(
        json!({
            "object": "v2.search_result",
            "data": [],
            "next_page_url": null,
            "previous_page_url": null,
            "total_count": 3,
        })
        .into(),
        &RequestOptions::default(),
        "v2",
        false,
    );

    let result = result.into_object().expect("an object");
    assert!(result.is::<SearchResult>());
    assert_eq!(result.class_name(), "stripe::v2::SearchResult");
    assert_eq!(result["total_count"], 3);
}

#[tokio::test]
async fn test_auto_paging_replays_original_post_body_across_empty_pages() {
    let _t = TestHelper::set_up();
    let params = json!({
        "query": "widgets",
        "sort": ["name", "-created"],
        "limit": 2,
        "future": {"enabled": true},
    });
    let mut result = <SearchResult>::construct_from_with_api_mode(
        json!({
            "object": "v2.search_result",
            "data": [{"id": "one"}],
            "next_page_url": "/v2/widgets/search?page=2&limit=2",
            "total_count": 2,
        }),
        (),
        "v2",
    );
    result.set_filters(params);
    let client = Arc::new(RecordingClient {
        pages: Mutex::new(VecDeque::from([
            json!({"object": "v2.search_result", "data": [], "next_page_url": "/v2/widgets/search?page=3&limit=2", "total_count": 2}).into(),
            json!({"object": "v2.search_result", "data": [{"id": "two"}], "next_page_url": null, "total_count": 2}).into(),
        ])),
        requests: Mutex::new(vec![]),
    });
    ApiRequestor::set_http_client(client.clone());

    let mut ids = vec![];
    let mut pager = result.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        ids.push(item["id"].to_string());
    }

    assert_eq!(ids, ["one", "two"]);
    let request_body: Value = json!({
        "query": "widgets",
        "sort": ["name", "-created"],
        "future": {"enabled": true},
    })
    .into();
    let base = Stripe::api_base();
    assert_eq!(
        *client.requests.lock().unwrap(),
        [
            ("post".to_string(), format!("{base}/v2/widgets/search?page=2&limit=2"), request_body.clone(), "v2".to_string()),
            ("post".to_string(), format!("{base}/v2/widgets/search?page=3&limit=2"), request_body, "v2".to_string()),
        ]
    );
}
