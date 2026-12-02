# tests/Stripe/AccountTest.php -> tests/account_test.rs

All 38 PHP tests are ported. `Util\Util::convertToStripeObject($values, null)` is a local `convert()` helper over `util::convert_to_stripe_object`; PHP array literals that hold `StripeObject`s are built as `Value::Map`s (`json!` cannot hold objects). The following differ from the PHP test:

- `testIsRejectable`: `assertSame($resource, $account)` (object identity) is `std::ptr::eq` between the `&mut Account` that `reject()` returns and the account it was called on.
- `testPersons`: PHP calls the static `allPersons()` through the instance (`$account->allPersons(...)`); Rust has no instance syntax for associated functions, so it is `Account::all_persons(...)`.
- `testSerializeAddAdditionalOwners`: `$obj['legal_entity']->additional_owners[2] = [...]` writes through the reference `__get` returns; here it is a `push` on the array reached with `get_mut("additional_owners")` (untracked in both). The expected PHP array `[2 => [...]]` is the map `{"2": {...}}`.
- `testSerializePartiallyChangedAdditionalOwners`: the nested owner is reached with `get_mut(...).as_array_mut()[1].as_object_mut()`; the expected `[1 => [...]]` is the map `{"1": {...}}`.
- `testSerializeAdditionalOwnersDeletedItem`: `unset($arr[0])` leaves the PHP array `[1 => Jane]`; a Rust `Vec` cannot keep that key, so the test replaces the list with the map `{"1": Jane}` before serializing.
