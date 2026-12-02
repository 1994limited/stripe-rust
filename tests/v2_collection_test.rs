//! Port of `tests/Stripe/V2/CollectionTest.php`.

mod common;
use async_trait::async_trait;
use common::TestHelper;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use stripe::http_client::{ClientInterface, RawResponse};
use stripe::util::CaseInsensitiveArray;
use stripe::v2::Collection;
use stripe::{ApiRequestor, Result, Stripe, StripeClass, StripeObject, Value, json};

/// `setUpFixture`.
fn fixture() -> Collection {
    <Collection>::construct_from_with_api_mode(
        json!({
            "data": [
                {"id": "pm_123", "object": "pageablemodel"},
                {"id": "pm_456", "object": "pageablemodel"},
            ],
            "next_page_url": "/v2/pageablemodel?page=page_2",
            "previous_page_url": null,
        }),
        json!({"api_key": "sk_test", "stripe_context": "wksp_123"}),
        "v2",
    )
}

fn ids<'a>(items: impl IntoIterator<Item = &'a StripeObject>) -> Vec<String> {
    items.into_iter().map(|item| item["id"].to_string()).collect()
}

#[tokio::test]
async fn test_offset_get_numeric_index() {
    let _t = TestHelper::set_up();
    let fixture = fixture();

    let err = fixture.offset_get(0).unwrap_err();
    assert!(err.is_invalid_argument());
    assert!(regex::Regex::new(r"You tried to access the \d index").unwrap().is_match(err.message()), "{}", err.message());
}

#[tokio::test]
async fn test_can_count() {
    let _t = TestHelper::set_up();
    let collection = <Collection>::construct_from(json!({"data": [{"id": "1"}]}), ());
    assert_eq!(collection.count(), 1);

    let collection = <Collection>::construct_from(json!({"data": [{"id": "1"}, {"id": "2"}, {"id": "3"}]}), ());
    assert_eq!(collection.count(), 3);
}

#[tokio::test]
async fn test_can_iterate() {
    let _t = TestHelper::set_up();
    let collection = <Collection>::construct_from(
        json!({
            "data": [{"id": "1"}, {"id": "2"}, {"id": "3"}],
            "next_page_url": null,
            "previous_page_url": null,
        }),
        (),
    );

    let mut seen = vec![];
    for item in &collection {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["1", "2", "3"]);
}

#[tokio::test]
async fn test_can_iterate_backwards() {
    let _t = TestHelper::set_up();
    let collection = <Collection>::construct_from(
        json!({
            "data": [{"id": "1"}, {"id": "2"}, {"id": "3"}],
            "next_page_url": null,
            "previous_page_url": null,
        }),
        (),
    );

    let mut seen = vec![];
    for item in collection.get_reverse_iterator() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["3", "2", "1"]);
}

#[tokio::test]
async fn test_supports_iterator_to_array() {
    let _t = TestHelper::set_up();
    let fixture = fixture();

    let array: Vec<StripeObject> = fixture.into_iter().collect();
    let seen = ids(&array);

    assert_eq!(seen, ["pm_123", "pm_456"]);
}

#[tokio::test]
async fn test_auto_paging_iterator_supports_one_page() {
    let _t = TestHelper::set_up();
    let lo = <Collection>::construct_from(
        json!({
            "data": [
                {"id": "1"},
                {"id": "2"},
                {"id": "3"},
            ],
            "next_page_url": null,
            "previous_page_url": null,
        }),
        (),
    );

    let mut seen = vec![];
    let mut pager = lo.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["1", "2", "3"]);
}

#[tokio::test]
async fn test_auto_paging_iterator_supports_two_pages() {
    let t = TestHelper::set_up();
    let lo = <Collection>::construct_from(
        json!({
            "data": [
                {"id": "1"},
            ],
            "next_page_url": "/v2/pageablemodel?foo=bar&page=page_2",
            "previous_page_url": null,
        }),
        (),
    );

    t.stub_request(
        "GET",
        "/v2/pageablemodel?foo=bar&page=page_2",
        None,
        None,
        false,
        json!({
            "data": [
                {"id": "2"},
                {"id": "3"},
            ],
            "next_page_url": null,
            "previous_page_url": null,
        }),
        200,
        None,
    );

    let mut seen = vec![];
    let mut pager = lo.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["1", "2", "3"]);
}

#[tokio::test]
async fn test_auto_paging_iterator_supports_iterator_to_array() {
    let t = TestHelper::set_up();
    let fixture = fixture();
    t.stub_request(
        "GET",
        "/v2/pageablemodel?page=page_2",
        None,
        None,
        false,
        json!({
            "data": [{"id": "pm_789"}],
            "next_page_url": null,
            "previous_page_url": null,
        }),
        200,
        None,
    );

    let array = fixture.auto_paging_iterator().to_array().await.unwrap();
    let seen = ids(&array);

    assert_eq!(seen, ["pm_123", "pm_456", "pm_789"]);
}

/// The port of the `CurlClient` stub in `testForwardsRequestOpts`: checks the
/// headers of every request and returns the canned responses in order.
struct ForwardsOptsClient {
    responses: Mutex<VecDeque<&'static str>>,
    calls: Mutex<usize>,
}

#[async_trait]
impl ClientInterface for ForwardsOptsClient {
    async fn request(&self, _method: &str, _abs_url: &str, headers: &[String], _params: &Value, _has_file: bool, _api_mode: &str, _max_network_retries: Option<i64>) -> Result<RawResponse> {
        *self.calls.lock().unwrap() += 1;
        assert!(headers.contains(&"Authorization: Bearer sk_test".to_string()), "{headers:?}");
        assert!(headers.contains(&"Stripe-Context: wksp_123".to_string()), "{headers:?}");

        let body = self.responses.lock().unwrap().pop_front().expect("unexpected request");
        Ok((body.to_string(), 200, CaseInsensitiveArray::new()))
    }
}

#[tokio::test]
async fn test_forwards_request_opts() {
    let _t = TestHelper::set_up();
    let fixture = fixture();
    let client = Arc::new(ForwardsOptsClient {
        responses: Mutex::new(VecDeque::from([
            r#"{"data": [{"id": "pm_777"}], "next_page_url": "/v2/pageablemodel?page_3", "previous_page_url": "/v2/pageablemodel?page_1"}"#,
            r#"{"data": [{"id": "pm_888"}], "next_page_url": null, "previous_page_url": "/v2/pageablemodel?page_2"}"#,
        ])),
        calls: Mutex::new(0),
    });

    ApiRequestor::set_http_client(client.clone());

    let mut seen = vec![];
    let mut pager = fixture.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["pm_123", "pm_456", "pm_777", "pm_888"]);
    assert_eq!(*client.calls.lock().unwrap(), 2);
}

#[tokio::test]
async fn test_restored_collection_auto_paging_uses_reattached_api_key() {
    let t = TestHelper::set_up();
    // `unserialize(serialize($this->fixture))`
    let mut collection: Collection = fixture().to_serialized_form().cast();
    collection.reattach_api_key("pagination_test_secret").unwrap();
    Stripe::set_api_key(());
    t.stub_request(
        "GET",
        "/v2/pageablemodel?page=page_2",
        None,
        Some(["Authorization: Bearer pagination_test_secret", "Stripe-Context: wksp_123"].into()),
        false,
        json!({"data": [{"id": "pm_789"}], "next_page_url": null, "previous_page_url": null}),
        200,
        None,
    );

    let mut seen = vec![];
    let mut pager = collection.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["pm_123", "pm_456", "pm_789"]);
}
