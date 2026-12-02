# tests/Stripe/DiscriminatedUnionTest.php -> tests/discriminated_union_test.rs

All 10 PHP tests are ported with the same assertions; nothing needed a
substitute. For reference: PHP array params are `stripe::Value`s built with
`json!`, `assertArrayHasKey($k, $a)` is `a.get(k).is_some()`,
`Util::convertToStripeObject($resp, null)` takes `&RequestOptions::default()`
for the `null` options, and `$obj->model` is `obj.prop("model")`.
