# tests/Stripe/FileCreationTest.php -> tests/file_creation_test.rs

Both PHP tests are ported. `setUpUploadBase` (`@before`) is a local `set_up_upload_base()` called after `TestHelper::set_up()`; `tearDownUploadBase` is covered by `TestHelper`'s `Drop`, which restores both bases. The following differ from the PHP test:

- `testIsCreatableWithFileHandle`: `Stripe::$apiBase = null` has no counterpart (`Stripe::api_base()` is a non-nullable `String`), so the API base is set to an unresolvable host (`http://api-base-unset.invalid`): the request can still only succeed through the upload base. `fopen($path, 'rb')` is `FileParam::from_resource(path)`.
- `testIsCreatableWithCURLFile`: same `Stripe::$apiBase = null` stand-in. `new \CURLFile($path)` is `FileParam::new(path)`.
