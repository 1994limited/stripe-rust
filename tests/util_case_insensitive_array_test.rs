//! Port of `tests/Stripe/Util/CaseInsensitiveArrayTest.php`.

mod common;
use common::TestHelper;
use std::collections::HashMap;
use stripe::util::CaseInsensitiveArray;

#[test]
fn test_array_access() {
    let _t = TestHelper::set_up();
    let mut arr = CaseInsensitiveArray::from_pairs([("One", "1"), ("TWO", "2")]);

    arr.set("thrEE", "3");

    assert_eq!(arr.get("one"), Some("1"));
    assert_eq!(arr.get("One"), Some("1"));
    assert_eq!(arr.get("ONE"), Some("1"));

    assert_eq!(arr.get("two"), Some("2"));
    assert_eq!(arr.get("twO"), Some("2"));
    assert_eq!(arr.get("TWO"), Some("2"));

    assert_eq!(arr.get("three"), Some("3"));
    assert_eq!(arr.get("ThReE"), Some("3"));
    assert_eq!(arr.get("THREE"), Some("3"));
}

#[test]
fn test_count() {
    let _t = TestHelper::set_up();
    let arr = CaseInsensitiveArray::from_pairs([("One", "1"), ("TWO", "2")]);

    assert_eq!(arr.count(), 2);
}

#[test]
fn test_iterable() {
    let _t = TestHelper::set_up();
    let arr = CaseInsensitiveArray::from_pairs([("One", "1"), ("TWO", "2")]);

    let mut seen = HashMap::new();

    for (k, v) in arr.iter() {
        seen.insert(k, v);
    }

    assert_eq!(seen["one"], "1");
    assert_eq!(seen["two"], "2");
}
