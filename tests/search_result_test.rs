//! Port of `tests/Stripe/SearchResultTest.php`.

mod common;
use common::TestHelper;
use stripe::{SearchResult, Stripe, StripeClass, StripeObject, json};

/// `setUpFixture`.
fn fixture() -> SearchResult {
    <SearchResult>::construct_from(
        json!({
            "data": [{"id": "1"}],
            "has_more": true,
            "url": "/things",
            "next_page": "WzEuMl0=",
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
            "object": "search_result",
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
async fn test_can_count() {
    let _t = TestHelper::set_up();
    let search_result = <SearchResult>::construct_from(json!({"data": [{"id": "1"}]}), ());
    assert_eq!(search_result.count(), 1);

    let search_result = <SearchResult>::construct_from(json!({"data": [{"id": "1"}, {"id": "2"}, {"id": "3"}]}), ());
    assert_eq!(search_result.count(), 3);
}

#[tokio::test]
async fn test_can_iterate() {
    let _t = TestHelper::set_up();
    let search_result = <SearchResult>::construct_from(
        json!({
            "data": [{"id": "1"}, {"id": "2"}, {"id": "3"}],
            "has_more": true,
            "url": "/things",
            "next_page": "WzEuMl0=",
        }),
        (),
    );

    let mut seen = vec![];
    for item in &search_result {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["1", "2", "3"]);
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
        Some(json!({"page": "WzEuMl0="}).into()),
        None,
        false,
        json!({
            "object": "search_result",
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
async fn test_restored_search_result_auto_paging_uses_reattached_api_key() {
    let t = TestHelper::set_up();
    // `unserialize(serialize(...))`
    let mut search_result: SearchResult = <SearchResult>::construct_from(
        json!({
            "data": [{"id": "1"}],
            "has_more": true,
            "url": "/things",
            "next_page": "WzEuMl0=",
        }),
        json!({"api_key": "serialization_test_secret", "stripe_account": "test_account"}),
    )
    .to_serialized_form()
    .cast();
    search_result.reattach_api_key("pagination_test_secret").unwrap();
    Stripe::set_api_key(());
    t.stub_request(
        "GET",
        "/things",
        Some(json!({"page": "WzEuMl0="}).into()),
        Some(["Authorization: Bearer pagination_test_secret", "Stripe-Account: test_account"].into()),
        false,
        json!({"object": "search_result", "data": [{"id": "2"}], "has_more": false}),
        200,
        None,
    );

    let mut seen = vec![];
    let mut pager = search_result.auto_paging_iterator();
    while let Some(item) = pager.next().await.unwrap() {
        seen.push(item["id"].to_string());
    }

    assert_eq!(seen, ["1", "2"]);
}

#[tokio::test]
async fn test_auto_paging_iterator_reuses_filters() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request(
        "GET",
        "/things",
        Some(
            json!({
                "query": "metadata[\"foo\"]:\"bar\"",
                "limit": 3,
                "page": "WzEuMl0=",
            })
            .into(),
        ),
        None,
        false,
        json!({
            "object": "search_result",
            "data": [{"id": "2"}, {"id": "3"}],
            "has_more": false,
        }),
        200,
        None,
    );

    fixture.set_filters(json!({
        "query": "metadata[\"foo\"]:\"bar\"",
        "limit": 3,
    }));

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
        Some(json!({"page": "WzEuMl0="}).into()),
        None,
        false,
        json!({
            "object": "search_result",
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
async fn test_empty_search_result() {
    let _t = TestHelper::set_up();
    let empty_search_result = <SearchResult>::empty_search_result(());
    assert_eq!(empty_search_result["data"], json!([]));
    assert!(empty_search_result.data().is_empty());
}

#[tokio::test]
async fn test_is_empty() {
    let _t = TestHelper::set_up();
    let empty = <SearchResult>::construct_from(json!({"data": []}), ());
    assert!(empty.is_empty());

    let not_empty = <SearchResult>::construct_from(json!({"data": [{"id": "1"}]}), ());
    assert!(!not_empty.is_empty());
}

#[tokio::test]
async fn test_next_page() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request(
        "GET",
        "/things",
        Some(json!({"page": "WzEuMl0="}).into()),
        None,
        false,
        json!({
            "object": "search_result",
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

#[tokio::test]
async fn test_next_page_reuses_filters() {
    let t = TestHelper::set_up();
    let mut fixture = fixture();
    t.stub_request(
        "GET",
        "/things",
        Some(
            json!({
                "query": "metadata[\"foo\"]:\"bar\"",
                "limit": 3,
                "page": "WzEuMl0=",
            })
            .into(),
        ),
        None,
        false,
        json!({
            "object": "search_result",
            "data": [{"id": "2"}, {"id": "3"}],
            "has_more": false,
        }),
        200,
        None,
    );

    fixture.set_filters(json!({
        "query": "metadata[\"foo\"]:\"bar\"",
        "limit": 3,
    }));

    let next_page = fixture.next_page((), ()).await.unwrap();
    let mut ids = vec![];
    for element in next_page.data() {
        ids.push(element["id"].to_string());
    }
    assert_eq!(ids, ["2", "3"]);
}

#[tokio::test]
async fn test_first() {
    let _t = TestHelper::set_up();
    let search_result = <SearchResult>::construct_from(
        json!({
            "data": [
                {"content": "first"},
                {"content": "middle"},
                {"content": "last"},
            ],
        }),
        (),
    );
    assert_eq!(search_result.first().unwrap()["content"], "first");
}

#[tokio::test]
async fn test_last() {
    let _t = TestHelper::set_up();
    let search_result = <SearchResult>::construct_from(
        json!({
            "data": [
                {"content": "first"},
                {"content": "middle"},
                {"content": "last"},
            ],
        }),
        (),
    );
    assert_eq!(search_result.last().unwrap()["content"], "last");
}
