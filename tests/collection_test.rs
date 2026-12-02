//! Port of `tests/Stripe/CollectionTest.php`.

mod common;
use async_trait::async_trait;
use common::TestHelper;
use std::sync::{Arc, Mutex};
use stripe::http_client::{ClientInterface, RawResponse};
use stripe::util::CaseInsensitiveArray;
use stripe::{ApiRequestor, Collection, Result, Stripe, StripeClass, StripeObject, Value, json};

/// `setUpFixture`.
fn fixture() -> Collection {
    <Collection>::construct_from(
        json!({
            "data": [{"id": "1"}],
            "has_more": true,
            "url": "/things",
        }),
        (),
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

    // String keys keep working.
    assert_eq!(fixture.offset_get("url").unwrap(), "/things");
}

#[tokio::test]
async fn test_can_list() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request(
        "GET",
        "/things",
        Some(json!([]).into()),
        None,
        false,
        json!({
            "object": "list",
            "data": [{"id": "1"}],
            "has_more": true,
            "url": "/things",
        }),
        200,
        None,
    );

    let resources = fixture.all((), ()).await.unwrap();
    assert!(resources["data"].is_array());
}

#[tokio::test]
async fn test_can_retrieve() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request("GET", "/things/1", Some(json!([]).into()), None, false, json!({"id": "1"}), 200, None);

    fixture.retrieve("1", (), ()).await.unwrap();
}

#[tokio::test]
async fn test_can_create() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request("POST", "/things", Some(json!({"foo": "bar"}).into()), None, false, json!({"id": "2"}), 200, None);

    fixture.create(json!({"foo": "bar"}), ()).await.unwrap();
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
            "has_more": true,
            "url": "/things",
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
            "has_more": true,
            "url": "/things",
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

    assert_eq!(seen, ["1"]);
}

#[tokio::test]
async fn test_provides_auto_paging_iterator() {
    let t = TestHelper::set_up();
    let fixture = fixture();
    t.stub_request(
        "GET",
        "/things",
        Some(json!({"starting_after": "1"}).into()),
        None,
        false,
        json!({
            "object": "list",
            "data": [{"id": "2"}, {"id": "3"}],
            "has_more": false,
        }),
        200,
        None,
    );

    let mut seen = vec![];
    let mut pager = fixture.auto_paging_iterator();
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
        "/things",
        Some(json!({"starting_after": "1"}).into()),
        None,
        false,
        json!({
            "object": "list",
            "data": [{"id": "2"}, {"id": "3"}],
            "has_more": false,
        }),
        200,
        None,
    );

    let array = fixture.auto_paging_iterator().to_array().await.unwrap();
    let seen = ids(&array);

    assert_eq!(seen, ["1", "2", "3"]);
}

#[tokio::test]
async fn test_provides_auto_paging_iterator_that_supports_backwards_pagination() {
    let t = TestHelper::set_up();
    t.stub_request(
        "GET",
        "/things",
        Some(json!({"ending_before": "3"}).into()),
        None,
        false,
        json!({
            "object": "list",
            "data": [{"id": "1"}, {"id": "2"}],
            "has_more": false,
        }),
        200,
        None,
    );

    let mut collection = <Collection>::construct_from(
        json!({
            "data": [{"id": "3"}],
            "has_more": true,
            "url": "/things",
        }),
        (),
    );
    collection.set_filters(json!({"ending_before": "4"}));

    let mut seen = vec![];
    let mut pager = collection.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["3", "2", "1"]);
}

#[tokio::test]
async fn test_headers() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request(
        "POST",
        "/things",
        Some(json!({"foo": "bar"}).into()),
        Some(["Stripe-Account: acct_foo", "Idempotency-Key: qwertyuiop"].into()),
        false,
        json!({"id": "2"}),
        200,
        None,
    );

    fixture
        .create(
            json!({"foo": "bar"}),
            json!({
                "stripe_account": "acct_foo",
                "idempotency_key": "qwertyuiop",
            }),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn test_empty_collection() {
    let _t = TestHelper::set_up();
    let empty_collection = <Collection>::empty_collection(());
    assert_eq!(empty_collection["data"], json!([]));
    assert!(empty_collection.data().is_empty());
}

#[tokio::test]
async fn test_is_empty() {
    let _t = TestHelper::set_up();
    let empty = <Collection>::construct_from(json!({"data": []}), ());
    assert!(empty.is_empty());

    let not_empty = <Collection>::construct_from(json!({"data": [{"id": "1"}]}), ());
    assert!(!not_empty.is_empty());
}

#[tokio::test]
async fn test_next_page() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request(
        "GET",
        "/things",
        Some(json!({"starting_after": "1"}).into()),
        None,
        false,
        json!({
            "object": "list",
            "data": [{"id": "2"}, {"id": "3"}],
            "has_more": false,
        }),
        200,
        None,
    );

    let next_page = fixture.next_page((), ()).await.unwrap();
    let mut ids = vec![];
    for element in next_page.data() {
        ids.push(element["id"].to_string());
    }
    assert_eq!(ids, ["2", "3"]);
}

/// The port of the PHPUnit mock in
/// `testRestoredCollectionAutoPagingUsesReattachedApiKey`: checks every
/// request and answers from its `starting_after` parameter.
#[derive(Default)]
struct PagingClient {
    calls: Mutex<usize>,
}

#[async_trait]
impl ClientInterface for PagingClient {
    async fn request(&self, method: &str, abs_url: &str, headers: &[String], params: &Value, has_file: bool, _api_mode: &str, _max_network_retries: Option<i64>) -> Result<RawResponse> {
        *self.calls.lock().unwrap() += 1;
        assert_eq!(method, "get");
        assert_eq!(abs_url, format!("{}/things", Stripe::api_base()));
        assert!(headers.contains(&"Authorization: Bearer pagination_test_secret".to_string()), "{headers:?}");
        assert!(headers.contains(&"Stripe-Account: test_account".to_string()), "{headers:?}");
        assert!(!has_file);

        let id = if params["starting_after"] == "1" { "2" } else { "3" };

        let body = json!({
            "object": "list",
            "data": [{"id": id}],
            "has_more": id == "2",
            "url": "/things",
        });
        Ok((body.to_string(), 200, CaseInsensitiveArray::new()))
    }
}

#[tokio::test]
async fn test_restored_collection_auto_paging_uses_reattached_api_key() {
    let _t = TestHelper::set_up();
    let collection = restored_collection(json!({"limit": 1}));
    let client = Arc::new(PagingClient::default());
    ApiRequestor::set_http_client(client.clone());

    let mut seen = vec![];
    let mut pager = collection.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["1", "2", "3"]);
    assert_eq!(*client.calls.lock().unwrap(), 2);
    assert_eq!(Stripe::get_api_key(), None);
}

#[tokio::test]
async fn test_restored_collection_backwards_auto_paging_uses_reattached_api_key() {
    let t = TestHelper::set_up();
    let collection = restored_collection(json!({"ending_before": "2"}));
    t.stub_request(
        "GET",
        "/things",
        Some(json!({"ending_before": "1"}).into()),
        Some(["Authorization: Bearer pagination_test_secret", "Stripe-Account: test_account"].into()),
        false,
        json!({"object": "list", "data": [{"id": "0"}], "has_more": false, "url": "/things"}),
        200,
        None,
    );

    let mut seen = vec![];
    let mut pager = collection.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["1", "0"]);
}

fn restored_collection(filters: serde_json::Value) -> Collection {
    let mut collection = <Collection>::construct_from(
        json!({
            "data": [{"id": "1"}],
            "has_more": true,
            "url": "/things",
        }),
        json!({"api_key": "serialization_test_secret", "stripe_account": "test_account"}),
    );
    collection.set_filters(filters);
    // `unserialize(serialize($collection))`
    let mut restored: Collection = collection.to_serialized_form().cast();
    restored.reattach_api_key("pagination_test_secret").unwrap();
    Stripe::set_api_key(());

    restored
}

#[tokio::test]
async fn test_previous_page() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request(
        "GET",
        "/things",
        Some(json!({"ending_before": "1"}).into()),
        None,
        false,
        json!({
            "object": "list",
            "data": [],
            "has_more": false,
        }),
        200,
        None,
    );

    let previous_page = fixture.previous_page((), ()).await.unwrap();
    assert_eq!(previous_page["data"], json!([]));
}

#[tokio::test]
async fn test_first() {
    let _t = TestHelper::set_up();
    let collection = <Collection>::construct_from(
        json!({
            "data": [
                {"content": "first"},
                {"content": "middle"},
                {"content": "last"},
            ],
        }),
        (),
    );
    assert_eq!(collection.first().unwrap()["content"], "first");
}

#[tokio::test]
async fn test_last() {
    let _t = TestHelper::set_up();
    let collection = <Collection>::construct_from(
        json!({
            "data": [
                {"content": "first"},
                {"content": "middle"},
                {"content": "last"},
            ],
        }),
        (),
    );
    assert_eq!(collection.last().unwrap()["content"], "last");
}
