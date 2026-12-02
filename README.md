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
- `StripeClient` with services; stripe-php's static resource API behind the
  `legacy-static-api` feature.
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

A service method returns a request that is sent when you `.await` it. Path IDs
are arguments, and so are the parameters of methods that create, update, list
or search; everything else is set on the request before it is awaited.

```rust,no_run
use stripe::{StripeClient, json};

# async fn run() -> stripe::Result<()> {
let client = StripeClient::new("sk_test_...")?;

// $client->customers->create([...])
let customer = client
    .customers()
    .create(json!({"email": "jenny@example.com", "metadata": {"plan": "pro"}}))
    .await?;
println!("{}", customer["id"]);

// $client->customers->retrieve($id, ['expand' => [...]], ['stripe_account' => ...])
let customer = client
    .customers()
    .retrieve("cus_123")
    .expand(["subscriptions"])
    .stripe_account("acct_123")
    .await?;
assert_eq!(customer["metadata"]["plan"], "pro");

// $client->customers->update($id, [...], ['idempotency_key' => ...])
client.customers().update("cus_123", json!({"name": "Jenny Rosen"})).idempotency_key("key_123").await?;

client.customers().delete("cus_123").await?;

// Namespaced services: $client->checkout->sessions
let session = client
    .checkout()
    .sessions()
    .create(json!({"mode": "subscription", "line_items": [{"price": "price_123", "quantity": 1}]}))
    .await?;
println!("{}", session["url"]);
# Ok(())
# }
```

On a request: `.params(...)`, `.expand([...])`, `.idempotency_key(...)`,
`.stripe_account(...)`, `.stripe_context(...)`, `.stripe_version(...)`,
`.api_key(...)`, `.api_base(...)`, `.max_network_retries(n)`,
`.header(name, value)`, and `.options(json!({...}))` for stripe-php's `$opts`
array as it is.

### Parameters

Parameters are anything that implements `serde::Serialize`: `json!`, `()` for
none, a map, or your own struct.

```rust,no_run
# async fn run(client: stripe::StripeClient) -> stripe::Result<()> {
use serde::Serialize;

#[derive(Serialize)]
struct CreateCustomer<'a> {
    email: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
}

let customer = client.customers().create(CreateCustomer { email: "jenny@example.com", name: None }).await?;
# let _ = customer;
# Ok(())
# }
```

A `None` that is not skipped is sent as `null`, which unsets the attribute in
the v1 API, as a `null` in `$params` does in stripe-php.

### Typed parameters

Every service method whose parameters stripe-php documents also has a
generated struct, so a misspelt key or a wrong type is a compile error. The
module is the accessor chain of the service, the struct is the method name:
`client.subscriptions().create(..)` takes `stripe::params::subscriptions::Create`.

```rust,no_run
# async fn run(client: stripe::StripeClient) -> stripe::Result<()> {
use stripe::params::subscriptions::{Create, CreateItems, SubscriptionCollectionMethod};

let subscription = client
    .subscriptions()
    .create(
        Create::new()
            .customer("cus_123")
            .items([CreateItems::new().price("price_123")])
            .collection_method(SubscriptionCollectionMethod::SendInvoice)
            .days_until_due(30)
            .trial_period_days(14)
            .metadata([("order", "6735")]),
    )
    .await?;
# let _ = subscription;
# Ok(())
# }
```

Required keys are arguments of `new(..)`; a key documented as nullable has an
`unset_<key>()` method that sends it empty. `json!` remains accepted
everywhere, and `Value::from(params)` turns a typed struct into a dynamic
value. See the [`stripe::params`](src/params.rs) module documentation.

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

### Typed fields

Every property stripe-php documents has a generated, read-only accessor named
after it, so a typo is a compile error and the value has a type:

```rust
use stripe::{Expandable, StripeClass, Subscription, SubscriptionStatus, json};

let sub = Subscription::construct_from(
    json!({
        "id": "sub_123",
        "object": "subscription",
        "status": "past_due",
        "created": 1700000000,
        "cancel_at_period_end": false,
        "customer": "cus_123",
        "metadata": {"plan": "pro"},
        "automatic_tax": {"enabled": true, "liability": {"type": "self"}},
        "items": {"object": "list", "data": [{"id": "si_1", "object": "subscription_item", "quantity": 2}]},
    }),
    (),
);

assert_eq!(sub.id(), Some("sub_123"));
assert_eq!(sub.created(), Some(1700000000));                  // Option<i64>
assert_eq!(sub.cancel_at_period_end(), Some(false));          // Option<bool>
assert_eq!(sub.status(), Some(SubscriptionStatus::PastDue));  // enum from the STATUS_* constants
assert_eq!(sub.metadata().get("plan"), Some("pro"));          // map-like, iterates (&str, &str)
assert_eq!(sub.description(), None);                          // absent or null

// Nested objects are typed views with accessors of their own.
let tax = sub.automatic_tax().unwrap();                       // &SubscriptionAutomaticTax
assert_eq!(tax.enabled(), Some(true));
assert_eq!(tax.liability().and_then(|l| l.type_()), Some("self"));

// Lists of objects are typed collections.
let quantities: Vec<_> = sub.items().unwrap().iter().map(|item| item.quantity()).collect();
assert_eq!(quantities, [Some(2)]);

// Expandable fields: the ID is always there, the object only when expanded.
let customer = sub.customer().unwrap();                       // Expandable<'_, Customer>
assert_eq!(customer.id(), "cus_123");
assert!(matches!(customer, Expandable::Id(_)));
assert!(customer.object().is_none());
```

The rules:

- Accessors borrow from the object and never panic on API data. `None` (an
  empty `Vec` for lists, an empty map for `metadata`) means the field is
  absent, `null`, or not of the documented JSON type. As everywhere in this
  object model (and in stripe-php), an empty JSON object `{}` is
  indistinguishable from an empty list, so it reads as `None` too.
- The name is the property name. A Rust keyword gets a trailing underscore
  (`type_()`); a name that is already a method of the type gets the suffix
  `_field` (`object_field()`, `count_field()`, `from_field()`), and
  `src/generated/MANIFEST.txt` lists every such case. `id()` is
  `StripeObject::id()`.
- A string property for which the class has constants (`Subscription::STATUS_*`)
  returns a `#[non_exhaustive]` enum named `<Class><Property>` with `as_str()`,
  `Display`, `FromStr` and `TryFrom<&str>`. A value the library does not know
  yet reads as the enum's `Unknown` variant; `sub.str("status")` still has the
  raw string.
- `null|string|Customer` properties return `Expandable<'_, Customer>`
  (`Id(&str)` or `Object(&Customer)`, with `.id()` and `.object()`). A union
  of several classes returns `Expandable<'_, StripeObject>`; narrow it with
  `.downcast::<Card>()`.
- A nested view does not check the runtime class of the object it is a lens
  over; reading a field the object does not have is `None`.
- The accessors are read-only. Writing is still `set()`, and anything the
  accessors do not cover is still reachable as `obj["key"]`.

### Lists and pagination

```rust,no_run
# async fn run(client: stripe::StripeClient) -> stripe::Result<()> {
use stripe::json;

// $client->customers->all([...]): `all` is `list` here
let page = client.customers().list(json!({"limit": 10})).await?;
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

Every fallible call returns `stripe::Error`. It is a `std::error::Error`
(`Send + Sync + 'static`), so `?` takes it into `anyhow::Error` or a
`Box<dyn Error + Send + Sync>`, and it prints as one line: the message.

```rust,no_run
# async fn run(client: stripe::StripeClient) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
use stripe::json;

match client.payment_intents().create(json!({"amount": 2000, "currency": "usd", "confirm": true})).await {
    Ok(intent) => println!("{}", intent["id"]),
    Err(e) if e.is_card_error() => println!("declined: {e} ({:?})", e.decline_code()),
    Err(e) if e.is_retryable() => println!("try again: {e}"),
    Err(e) => {
        // status(), code(), request_id() and param() are there for the log line;
        // `{e:?}` prints them all.
        eprintln!("stripe: {e} (status {:?}, request {:?})", e.status(), e.request_id());
        return Err(e.into());
    }
}
# Ok(())
# }
```

Predicates for what billing code branches on: `is_card_error()`,
`is_invalid_request()`, `is_resource_missing()`, `is_rate_limited()`,
`is_idempotency_error()`, `is_authentication_error()`, `is_permission_error()`,
`is_connection_error()` and `is_retryable()` (connection errors, 409, 429 and
5xx, unless Stripe says otherwise in `Stripe-Should-Retry`). A connection
error's `source()` is the transport failure (`stripe::NetworkError`). For
anything finer, `Error::Api(e)` holds the `ApiError` with its `kind`
(`ApiErrorKind`, one per `ApiErrorException` subclass), `error_object()`,
`http_body()` and `http_headers()`.

### Testing your application

With the `testing` feature, `stripe::testing::fake()` gives you a Stripe that
never touches the network: register responses, hand `fake.client()` to the
code under test, assert on what was sent.

```toml
[dev-dependencies]
stripe = { package = "stripe-rust", git = "https://github.com/1994limited/stripe-rust", features = ["testing"] }
```

```rust
# tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
use stripe::json;

let stripe = stripe::testing::fake();
stripe.respond("POST", "/v1/customers", json!({"id": "cus_1", "object": "customer"}));
stripe.on("POST", "/v1/payment_intents").error(402, json!({"type": "card_error", "code": "card_declined", "message": "Your card was declined."}));

let client = stripe.client(); // a StripeClient; nothing process-wide is touched
let customer = client.customers().create(json!({"email": "a@b.c"})).await.unwrap();
let declined = client.payment_intents().create(json!({"amount": 2000, "currency": "usd", "customer": customer.id()})).await.unwrap_err();

assert!(declined.is_card_error());
stripe.assert_sent(|req| req.method == "POST" && req.path == "/v1/customers" && req.params["email"] == "a@b.c");
stripe.assert_sent_count(2);
# });
```

Paths take `*` for a segment (`/v1/customers/*`) and `**` for the rest;
`.sequence([...])` answers one response per request (pages, or a failure and
then a success), `.respond_using(|req| ...)` decides from the request, and
`.fail_connection()` simulates an outage. A request no response matches is a
stray request: it fails the test with the request and the registered
responses in the message, and is never sent anywhere. See the
`stripe::testing` module docs.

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

stripe-php keeps credentials and its HTTP client in statics, which is safe
when a process serves one request at a time. A Rust server shares one process
between all requests, so here everything hangs off the client:

- **Use one `StripeClient` per account.** Clients are cheap to clone and are
  `Send + Sync`. A request made through a client uses that client's key, API
  bases, HTTP client, app info and retry count, keeps its telemetry on the
  client, and never picks up anything process-wide.
- **Objects belong to the client that fetched them.** `customer.save()`,
  `refresh()`, `delete()`, instance methods, `next_page()` and auto-paging on
  an object returned by a client go through that same client, and so does
  everything nested in or derived from it. Serializing an object
  (`to_serialized_form()`, serde) drops the client along with the key.
- **The static API is off by default.** stripe-php's process-wide credentials
  (`Stripe::set_api_key`, `set_client_id`, `set_account_id`), the `OAuth`
  helper and resource-level static calls that rely on them are behind the
  `legacy-static-api` cargo feature, for code being ported line by line from
  PHP. Leave it off in a server that handles more than one account.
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

Still process-wide, as in stripe-php: the logger and warning handler,
`Stripe::set_verify_ssl_certs` and `Stripe::set_ca_bundle_path` (for clients
using the default HTTP client, which they share unless given their own), and
the default app info used when a client sets none.

## Differences from stripe-php

- Everything that touches the network is `async`.
- `$obj->foo = $v` is `obj.set("foo", v)?`; it returns a `Result` because it
  can throw in PHP.
- Class names in messages read `stripe::Customer`, not `Stripe\Customer`.
- The `User-Agent` says `RustBindings` and `lang: rust`.
- PHP `serialize()` has no counterpart; `to_serialized_form()` gives the same
  key-stripping round trip.
- A service method checks what it returns: the API sending another known
  class than the method's return type is an `Error::UnexpectedValue`. An
  object the library does not recognise is returned as the expected type.
  Methods that can return several classes return a `StripeObject`;
  `.is::<Customer>()` checks its runtime class.
- Service methods take no `$opts` and return a request to `.await` (see
  Usage); `all` and `allFoo` are `list` and `list_foo`; `accounts.retrieve()`
  without an ID is `accounts().retrieve_current()`.
- `Value`, `StripeObject` and the typed wrappers implement `Serialize` and
  `Deserialize`. Serializing an object writes its attributes and never its
  API key.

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
