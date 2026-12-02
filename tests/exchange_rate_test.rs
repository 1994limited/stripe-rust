//! Port of `tests/Stripe/ExchangeRateTest.php`.

mod common;
use common::TestHelper;
use stripe::{ExchangeRate, json};

#[tokio::test]
async fn test_is_listable() {
    let t = TestHelper::set_up();
    t.stub_request(
        "get",
        "/v1/exchange_rates",
        Some(json!([]).into()),
        None,
        false,
        json!({
            "object": "list",
            "data": [
                {
                    "id": "eur",
                    "object": "exchange_rate",
                    "rates": {"usd": 1.18221},
                },
                {
                    "id": "usd",
                    "object": "exchange_rate",
                    "rates": {"eur": 0.845876},
                },
            ],
        }),
        200,
        None,
    );

    let resources = ExchangeRate::all((), ()).await.unwrap();
    assert!(resources["data"].is_array());
    assert!(resources["data"][0].as_object().unwrap().is::<ExchangeRate>());
}

#[tokio::test]
async fn test_is_retrievable() {
    let t = TestHelper::set_up();
    t.stub_request(
        "get",
        "/v1/exchange_rates/usd",
        Some(json!([]).into()),
        None,
        false,
        json!({
            "id": "usd",
            "object": "exchange_rate",
            "rates": {"eur": 0.845876},
        }),
        200,
        None,
    );
    let resource = ExchangeRate::retrieve("usd", ()).await.unwrap();
    assert!(resource.is::<ExchangeRate>());
}
