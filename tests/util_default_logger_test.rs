//! Port of `tests/Stripe/Util/DefaultLoggerTest.php`.

mod common;
use common::TestHelper;
use stripe::util::{DefaultLogger, LoggerInterface};

#[test]
fn test_default_logger() {
    let _t = TestHelper::set_up();
    // PHP redirects `error_log` to a temporary file through an ini setting.
    // Here the logger's `destination` does the redirecting (porting notes).
    let capture = tempfile::NamedTempFile::new().unwrap();

    let logger = DefaultLogger::with_destination(capture.path().to_str().unwrap());
    logger.error("This is a test message");

    let contents = std::fs::read_to_string(capture.path()).unwrap();
    assert!(contents.contains("This is a test message"), "{contents}");
}
