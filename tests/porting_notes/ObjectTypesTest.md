# tests/Stripe/Util/ObjectTypesTest.php -> tests/util_object_types_test.rs

The PHP test is ported. `ObjectTypes::mapping['charge']` is
`stripe::generated::object_types::mapping("charge")`, and `\Stripe\Charge::class`
is `Charge::CLASS` (the class's `ClassMeta`): `assertSame` compares the two by
identity and also checks the Rust class names.
