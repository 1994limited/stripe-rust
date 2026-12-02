//! Port of `tests/Stripe/StripeContextTest.php`.

use stripe::StripeContext;

const NO_SEGMENTS: [&str; 0] = [];

#[test]
fn test_default_constructor() {
    let context = StripeContext::new(());
    assert_eq!(context.get_segments(), NO_SEGMENTS);
}

#[test]
fn test_constructor_with_segments() {
    let segments = ["a", "b", "c"];
    let context = StripeContext::new(segments);
    assert_eq!(context.get_segments(), segments);
}

#[test]
fn test_constructor_with_null_segments() {
    let context = StripeContext::new(None::<Vec<String>>);
    assert_eq!(context.get_segments(), NO_SEGMENTS);
}

#[test]
fn test_push() {
    let context = StripeContext::new(["a", "b"]);
    let new_context = context.push("c").unwrap();

    // Original context unchanged
    assert_eq!(context.get_segments(), ["a", "b"]);
    // New context has added segment
    assert_eq!(new_context.get_segments(), ["a", "b", "c"]);
    // Different objects
    assert!(!std::ptr::eq(&context, &new_context));
}

#[test]
fn test_push_null_throws_exception() {
    let context = StripeContext::new(());
    let err = context.push(()).unwrap_err();
    assert!(err.is_invalid_argument());
}

#[test]
fn test_pop_with_segments() {
    let context = StripeContext::new(["a", "b", "c"]);
    let new_context = context.pop().unwrap();

    // Original context unchanged
    assert_eq!(context.get_segments(), ["a", "b", "c"]);
    // New context has removed last segment
    assert_eq!(new_context.get_segments(), ["a", "b"]);
    // Different objects
    assert!(!std::ptr::eq(&context, &new_context));
}

#[test]
fn test_pop_empty() {
    let context = StripeContext::new(());
    let err = context.pop().unwrap_err(); // throws
    assert!(err.is_bad_method_call());
}

#[test]
fn test_to_string_empty() {
    let context = StripeContext::new(());
    assert_eq!(context.to_string(), "");
}

#[test]
fn test_to_string_single_segment() {
    let context = StripeContext::new(["a"]);
    assert_eq!(context.to_string(), "a");
}

#[test]
fn test_to_string_multiple_segments() {
    let context = StripeContext::new(["a", "b", "c"]);
    assert_eq!(context.to_string(), "a/b/c");
}

#[test]
fn test_parse_empty_string() {
    let context = StripeContext::parse("");
    assert_eq!(context.get_segments(), NO_SEGMENTS);
}

#[test]
fn test_parse_null() {
    let context = StripeContext::parse(());
    assert_eq!(context.get_segments(), NO_SEGMENTS);
}

#[test]
fn test_parse_single_segment() {
    let context = StripeContext::parse("a");
    assert_eq!(context.get_segments(), ["a"]);
}

#[test]
fn test_parse_multiple_segments() {
    let context = StripeContext::parse("a/b/c");
    assert_eq!(context.get_segments(), ["a", "b", "c"]);
}

#[test]
fn test_context_manipulation_pattern() {
    // Common usage: start with base context, add child contexts
    let base = StripeContext::parse("workspace_123");
    let child = base.push("account_456").unwrap();
    let grandchild = child.push("customer_789").unwrap();

    assert_eq!(base.to_string(), "workspace_123");
    assert_eq!(child.to_string(), "workspace_123/account_456");
    assert_eq!(grandchild.to_string(), "workspace_123/account_456/customer_789");

    // Go back up the hierarchy
    let back_to_child = grandchild.pop().unwrap();
    let back_to_base = back_to_child.pop().unwrap();

    assert_eq!(back_to_child.to_string(), "workspace_123/account_456");
    assert_eq!(back_to_base.to_string(), "workspace_123");
}

#[test]
fn test_context_immutability() {
    let original = StripeContext::new(["a", "b"]);

    // Multiple operations on the same context
    let pushed = original.push("c").unwrap();
    let popped = original.pop().unwrap();

    // Original remains unchanged
    assert_eq!(original.get_segments(), ["a", "b"]);
    assert_eq!(pushed.get_segments(), ["a", "b", "c"]);
    assert_eq!(popped.get_segments(), ["a"]);

    // All are different objects
    assert!(!std::ptr::eq(&original, &pushed));
    assert!(!std::ptr::eq(&original, &popped));
    assert!(!std::ptr::eq(&pushed, &popped));
}
