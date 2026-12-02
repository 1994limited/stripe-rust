//! Port of `tests/Stripe/FileCreationTest.php`.
//!
//! These tests should really be part of `FileTest`, but because the file
//! creation requests use a different host, the tests for these methods need
//! their own setup and teardown methods.

mod common;
use common::{TestHelper, mock_url};
use stripe::{File, FileParam, Map, Stripe, Value, json};

/// A host no request may be sent to: the stand-in for `Stripe::$apiBase = null`.
const NO_API_BASE: &str = "http://api-base-unset.invalid";

/// `setUpUploadBase` (`@before`); `TestHelper`'s `Drop` restores both bases.
fn set_up_upload_base() {
    Stripe::set_api_upload_base(mock_url());
    Stripe::set_api_base(NO_API_BASE);
}

fn test_png() -> String {
    format!("{}/tests/data/test.png", env!("CARGO_MANIFEST_DIR"))
}

fn params(file: FileParam) -> Value {
    Value::Map(Map::from_iter([
        ("purpose".to_string(), Value::from("dispute_evidence")),
        ("file".to_string(), Value::from(file)),
        ("file_link_data".to_string(), json!({"create": true}).into()),
    ]))
}

#[tokio::test]
async fn test_is_creatable_with_file_handle() {
    let t = TestHelper::set_up();
    set_up_upload_base();
    t.expects_request_with("post", "/v1/files", None, Some(["Content-Type: multipart/form-data"].into()), true, Some(&Stripe::api_upload_base()));
    let fp = FileParam::from_resource(test_png());
    let resource = File::create(params(fp), ()).await.unwrap();
    assert!(resource.is::<File>());
}

#[tokio::test]
async fn test_is_creatable_with_curl_file() {
    let t = TestHelper::set_up();
    set_up_upload_base();
    t.expects_request_with("post", "/v1/files", None, Some(["Content-Type: multipart/form-data"].into()), true, Some(&Stripe::api_upload_base()));
    let curl_file = FileParam::new(test_png());
    let resource = File::create(params(curl_file), ()).await.unwrap();
    assert!(resource.is::<File>());
}
