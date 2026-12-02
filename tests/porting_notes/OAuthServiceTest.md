# tests/Stripe/Service/OAuthServiceTest.php -> tests/service_oauth_service_test.rs

All 6 PHP tests are ported. `setUpService()` / `setUpServiceWithNoClientId()` return `(client, service)`; `$this->client->oauth` is `client.oauth()`. The following differ from the PHP test:

- `testAuthorizeUrl`: PHP's `parse_url()` + `parse_str()` are a small local helper (`parse_url`, the same one as in `tests/oauth_test.rs`) that splits the URL and decodes the query string into a nested map (`stripe_user[email]` becomes `params["stripe_user"]["email"]`).
- `testAuthorizeUrlRaisesInvalidArgumentExceptionWhenConnectBase`: service methods take no `$opts`; `authorizeUrl` builds a URL rather than a request, so its options go through `authorize_url_with_options(params, opts)`.
