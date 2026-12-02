# stripe-rust

An async Rust port of [stripe-php](https://github.com/stripe/stripe-php) 23.1.0.

This is not an official Stripe library. It follows stripe-php class for class
and method for method, so code written against stripe-php (Laravel Cashier, for
one) can be ported to Rust close to line by line. If you are starting from
scratch and want compile-time-typed fields instead, look at
[async-stripe](https://github.com/arlyon/async-stripe).

- Every resource and service in stripe-php 23.1.0 (API version
  `2026-11-18.endive`): 527 resource classes and 162 services, generated from
  the PHP source.
- `StripeClient` with services, plus stripe-php's static resource API.
- Dirty tracking and `save()`, pagination with auto-paging, file uploads,
  retries with backoff, idempotency keys, OAuth.
- Webhook signature verification and v2 event notifications with a typed
  handler.
- Async only, on Tokio and reqwest (rustls).

## Status

All 1,207 tests of stripe-php's PHPUnit suite are ported and pass against
[stripe-mock](https://github.com/stripe/stripe-mock). An independent review
then compared the port with the PHP library on the wire and its findings are
fixed, with regression tests.

It has not been run against the live Stripe API, and it is not published to
crates.io.

## Install

```toml
[dependencies]
stripe = { package = "stripe-rust", git = "https://github.com/1994limited/stripe-rust" }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
```

Developed on Rust 1.97 (edition 2024).

## Usage

Parameters and options are dynamic, as in PHP: build them with `json!`. PHP's
optional arguments are always written out, and `()` stands for an omitted one.

```rust,no_run
use stripe::{StripeClient, json};

# async fn run() -> stripe::Result<()> {
let client = StripeClient::new("sk_test_...")?;

// $client->customers->create([...])
let customer = client
    .customers()
    .create(json!({"email": "jenny@example.com", "metadata": {"plan": "pro"}}), ())
    .await?;
println!("{}", customer["id"]);

// $client->customers->retrieve($id, ['expand' => [...]], ['stripe_account' => ...])
let customer = client
    .customers()
    .retrieve("cus_123", json!({"expand": ["subscriptions"]}), json!({"stripe_account": "acct_123"}))
    .await?;
assert_eq!(customer["metadata"]["plan"], "pro");

// Namespaced services: $client->checkout->sessions
let session = client
    .checkout()
    .sessions()
    .create(json!({"mode": "subscription", "line_items": [{"price": "price_123", "quantity": 1}]}), ())
    .await?;
println!("{}", session["url"]);
# Ok(())
# }
```

### Objects

Every API object is a `StripeObject` under a thin typed wrapper (`Customer`,
`Invoice`, `checkout::Session`). Attributes are read by name; a missing key
reads as `Value::Null`.

```rust
use stripe::{Customer, StripeClass, json};

let mut customer = Customer::construct_from(json!({"id": "cus_123", "name": "Jenny", "metadata": {"a": "b"}}), ());

assert_eq!(customer["name"], "Jenny");
assert_eq!(customer.str("name"), Some("Jenny"));
assert!(customer["nope"].is_null());
assert!(customer.is::<Customer>());

// $customer->name = 'Jenny Rosen';  $customer->metadata->a = 'c';
customer.set("name", "Jenny Rosen").unwrap();
customer.object_mut("metadata").unwrap().set("a", "c").unwrap();
```

### Lists and pagination

```rust,no_run
# async fn run(client: stripe::StripeClient) -> stripe::Result<()> {
use stripe::json;

let page = client.customers().all(json!({"limit": 10}), ()).await?;
for customer in &page {
    println!("{}", customer["email"]);
}

// Walks every page, fetching the next one only when needed.
let mut customers = page.auto_paging_iterator();
while let Some(customer) = customers.next().await? {
    println!("{}", customer["id"]);
}
# Ok(())
# }
```

### Errors

All `ApiErrorException` subclasses are one `ApiError` with a `kind`.

```rust,no_run
# async fn run(client: stripe::StripeClient) {
use stripe::{ApiErrorKind, Error, json};

match client.payment_intents().create(json!({"amount": 2000, "currency": "usd"}), ()).await {
    Ok(intent) => println!("{}", intent["id"]),
    Err(Error::Api(e)) if e.kind == ApiErrorKind::Card => {
        println!("declined: {:?} ({:?})", e.get_decline_code(), e.get_request_id());
    }
    Err(e) => println!("{}", e.message()),
}
# }
```

### Webhooks

```rust,no_run
# fn run(payload: &str, sig_header: &str) -> stripe::Result<()> {
use stripe::Webhook;

let event = Webhook::construct_event(payload, sig_header, "whsec_...", Webhook::DEFAULT_TOLERANCE)?;
if event["type"] == "invoice.paid" {
    let invoice = &event["data"]["object"];
    println!("{}", invoice["id"]);
}
# Ok(())
# }
```

v2 event notifications have a typed handler; see
`StripeEventNotificationHandler` in the API docs for an example.

## More than one Stripe account in a process

stripe-php keeps some state in statics, which is safe when a process serves one
request at a time. A Rust server shares one process between all requests, so:

- **Use one `StripeClient` per account.** Clients are cheap to clone and are
  `Send + Sync`. Requests made through a client use that client's key, never
  pick up the global account ID, and keep their telemetry on the client.
- **Do not use the static API** (`Stripe::set_api_key`, `Customer::retrieve`)
  with more than one account: the key it sets is shared by every task. To
  remove the global key, client ID and account ID setters altogether, depend
  on the crate with `default-features = false`.
- A client can have its own HTTP client, which is also how it gets its own TLS
  settings, proxy or timeouts:

```rust,no_run
# fn run() -> stripe::Result<()> {
use std::sync::Arc;
use stripe::base_stripe_client::ClientConfig;
use stripe::http_client::ReqwestClient;
use stripe::{StripeClient, json};

let config = ClientConfig::new(json!({"api_key": "sk_test_...", "max_network_retries": 2}))
    .http_client(Arc::new(ReqwestClient::new()));
let client = StripeClient::new(config)?;
# let _ = client;
# Ok(())
# }
```

Still process-wide, as in stripe-php: `Stripe::set_verify_ssl_certs` and
`Stripe::set_ca_bundle_path` (for clients using the default HTTP client), the
default app info and API version used when a client sets none, and instance
methods on returned objects (`customer.save()`, `refresh()`), which use the
object's own key but the process-wide HTTP client and API base.

## Differences from stripe-php

- Everything that touches the network is `async`.
- `$obj->foo = $v` is `obj.set("foo", v)?`; it returns a `Result` because it
  can throw in PHP.
- Class names in messages read `stripe::Customer`, not `Stripe\Customer`.
- The `User-Agent` says `RustBindings` and `lang: rust`.
- PHP `serialize()` has no counterpart; `to_serialized_form()` gives the same
  key-stripping round trip.
- A typed return (`Customer`) wraps whatever the API sent without checking it;
  `.is::<Customer>()` checks the runtime class.

`PORTING.md` has the full mapping, and `tests/porting_notes/` records, test by
test, where a PHP test could not be ported literally.

## Development

Tests need [stripe-mock](https://github.com/stripe/stripe-mock) on port 12111.
The script starts it if it is installed and not running.

```bash
go install github.com/stripe/stripe-mock@latest
```

```bash
scripts/test.sh
```

Resources, services and the generated example tests come from the stripe-php
source. To regenerate against a stripe-php checkout (PHP 8.3):

```bash
php tools/generate.php /path/to/stripe-php
```

```bash
php tools/transpile_generated_examples.php /path/to/stripe-php > tests/generated_examples_test.rs
```

## Credits

Ported from [stripe-php](https://github.com/stripe/stripe-php), © Stripe, Inc.

## License

MIT; see [LICENSE](LICENSE), which keeps stripe-php's copyright notice.
