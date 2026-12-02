# tests/Stripe/Util/Int64Test.php -> tests/util_int64_test.rs

All 57 PHP tests are ported with the same assertions. `assertSame` on scalars keeps its type strictness: `Value` comparisons do not juggle types (`Value::Int(100) != "100"`).

- `testCoerceRequestParamsDiscriminatedUnionThrowsForNonStringDiscriminator`: `var_export($discriminator, true)` in the failure message is the `Debug` form of the value.
- `testCoerceRequestParams*ForDecimalField` (float cases): PHP floats are `f64`; `(string) $float` (14 significant digits) and `var_export` (shortest round-trip digits) are reimplemented in `src/util/int64.rs`, and were additionally compared against PHP 8.3 on 60,000 random doubles with no differences.
