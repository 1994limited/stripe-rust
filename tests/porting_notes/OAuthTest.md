# tests/Stripe/OAuthTest.php -> tests/oauth_test.rs

All 4 PHP tests are ported. `OAuth::authorizeUrl($params, $opts)` is `OAuth::authorize_url(params, opts)` (a `Result`, since it can throw); `$opts` is a plain `Value` because the only key it reads is `connect_base`.

- `testAuthorizeUrl`: PHP's `parse_url()` + `parse_str()` are a small local helper (`parse_url`) that splits the URL and decodes the query string into a nested map (`stripe_user[email]` becomes `params["stripe_user"]["email"]`).
