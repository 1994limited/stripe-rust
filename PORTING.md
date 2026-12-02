# Porting stripe-php to Rust: conventions

This crate is a port of stripe-php **v23.1.0** (reference checkout:
`/home/user/vendor-src/stripe-php`). The goal is behavioural parity, verified
by porting stripe-php's own PHPUnit suite. Read this before touching code.

## Shape of the port

| stripe-php | here |
|---|---|
| PHP arrays, `$params`, `$opts`, attribute values | `stripe::Value` (`src/value.rs`). Build with `json!({...})` + `.into()` or `stripe::value!({...})`. `Value::Map` is an assoc array, `Value::Array` a list, `Value::Object` a nested `StripeObject`, `Value::File` an upload. The empty map equals the empty list (PHP has one `[]`). |
| `StripeObject` and every subclass | one concrete `stripe::StripeObject` (`src/stripe_object.rs`) carrying a `&'static ClassMeta` (its "class"). `obj.is::<Customer>()` is `instanceof`; `obj.class_name()` is `static::class` and reads like `stripe::Customer` / `stripe::checkout::Session`. |
| `class Customer extends ApiResource` | `stripe::Customer`, a `#[repr(transparent)]` newtype over `StripeObject` declared with `stripe_class!`, `Deref`s to `StripeObject`. Implements `StripeClass`. |
| `$obj->foo`, `$obj['foo']` | `obj["foo"]` (missing key gives `Value::Null`), `obj.get("foo")` (`Option`), `obj.prop("foo")` (the magic `__get`, logs on undefined). |
| `@property` docblocks, `STATUS_*`-style constants | generated typed read-only accessors: `customer.email()`, `sub.status()` (`Option<SubscriptionStatus>`), `sub.customer()` (`Option<Expandable<'_, Customer>>`), nested views (`customer.address()`), `metadata()`. Never panic; `None` is absent, null or wrong-typed. Support code in `src/typed.rs` and `src/expandable.rs`, rules in README "Typed fields" and `tools/resource_accessors.php`, renames in `src/generated/MANIFEST.txt`. |
| `$obj->foo = $v` | `obj.set("foo", v)?` (returns `Result`: it can throw in PHP). |
| `isset($obj->foo)` / `unset($obj->foo)` | `obj.isset("foo")` / `obj.unset("foo")`. |
| `$obj->metadata->x = 1` | `obj.object_mut("metadata").unwrap().set("x", 1)?` |
| exceptions | `stripe::Error` (`src/error.rs`). All `ApiErrorException` subclasses are `Error::Api(ApiError { kind: ApiErrorKind::…, .. })`. `InvalidArgumentException` is `Error::InvalidArgument(msg)`, etc. |
| `Stripe::setApiKey()` / `Stripe::$apiBase` | `Stripe::set_api_key()` / `Stripe::api_base()` + `Stripe::set_api_base()` (`src/stripe.rs`). Nullable setters take a string, an `Option`, or `()` for `null`. |
| `trigger_error(..., E_USER_WARNING)` | `Stripe::trigger_warning(msg)`; tests read them via `TestHelper::warnings()`. |
| `RequestOptions::parse($opts)` | `RequestOptions::parse(opts, strict)`. Anything `impl Into<Opts>`: `()`, `"sk_key"`, `json!({...})`, a `RequestOptions`. |
| `HttpClient\ClientInterface`, `CurlClient` | `http_client::ClientInterface` (async trait), `http_client::ReqwestClient`. |
| `ApiRequestor`, `ApiResource`, `ApiOperations\*` | `src/api_requestor.rs`, `src/api_resource.rs` (free functions over `StripeObject` + `ClassMeta`; resource types expose them as inherent methods). |
| `BaseStripeClient` / `StripeClient` | `BaseStripeClient` / `StripeClient` (derefs to the base client). |
| `V2\Core\EventNotification` and the `Events\*EventNotification` subclasses (not `StripeObject`s) | one concrete `stripe::v2::core::EventNotification` (public fields; `src/v2/event_notification.rs`) carrying its class, plus a typed wrapper per subclass (`stripe::events::V1…EventNotification`, generated, `Deref`s to the base) with the typed `fetch_event()` / `fetch_related_object()`. `notification.is::<T>()` is `instanceof`, `notification.downcast::<T>()` narrows. |
| `StripeEventNotificationHandler` (+ `…WithoutVerification`) | same names; both deref to `AbstractEventNotificationHandler`, which has the generated `on_<event>` methods. Callbacks are async closures returning `HandlerResult`; `handle()` is async. |

Everything that does I/O is `async` (Tokio). There is no blocking API.

## Deliberate differences from stripe-php: process-wide state

A PHP process serves one request at a time, so stripe-php's static state is
effectively per request. A Rust server shares one process between every
tenant, so requests made through a `StripeClient` are scoped to that client:

- they never pick up `Stripe::$accountId` (the client has `stripe_account`);
- last-request telemetry is kept on the client (`client.request_telemetry()`),
  not in the `ApiRequestor` static;
- a client can be given its own HTTP client with
  `ClientConfig::http_client(...)`, which is also how one client gets its own
  TLS settings, proxy or timeouts; without one it uses the process-wide
  client set by `ApiRequestor::set_http_client`.

Objects returned by a client belong to it: their `RequestOptions` carry the
client (not part of equality or `Debug`, dropped by `to_serialized_form()`),
and `save()`, `refresh()`, `delete()`, instance methods, `Collection::all` /
`next_page` / auto-paging and `fetch_related_object` use that client's HTTP
client, API base (files base for streamed downloads), app info, retry count
and telemetry. Objects built without a client (`construct_from`, the static
API, a reattached key) behave as in stripe-php.

The static resource API (`Customer::retrieve`, `Stripe::set_api_key`) keeps
stripe-php's global behaviour and is behind the `legacy-static-api` cargo
feature, which is off by default: it provides the global key, client ID and
account ID setters and getters, `OAuth`, and the hand-written static entry
points. The ported tests need it on; `cargo test` turns it on (together with
`testing`) through the crate's dev-dependency on itself.

## Errors

`Display` of an error is the message on one line, not stripe-php's
`__toString()`; that format is `ApiError::to_php_string()`. `message()` is
the message without the `[request id]` prefix `getMessage()` has (that is
`get_message()`). Errors capture no backtrace. The `get_*` accessors remain
as hidden aliases of `status()`, `code()`, `request_id()`, `param()`,
`decline_code()`, `error_object()`.

## Test support

stripe-php's `TestHelper` mock (`expectsRequest`, `stubRequest`) is
`stripe::testing::MockClient` (cargo feature `testing`), with
`tests/common/mod.rs` as the `TestHelper` on top of it. `stripe::testing::fake()`
is new: a pattern-matching, recording fake for application tests.

## Naming

- Namespaces become modules, lower snake case: `Stripe\Checkout\Session` is
  `stripe::checkout::Session`; `Stripe\Customer` is `stripe::Customer`;
  `Stripe\Service\Checkout\SessionService` is
  `stripe::service::checkout::SessionService`.
- Methods and properties become snake case: `allCapabilities` is
  `all_capabilities` (on a resource; `list_capabilities` on a service, see
  below), `$client->accountLinks` is `client.account_links()`,
  `$client->v1->checkout->sessions` is `client.v1().checkout().sessions()`.
  A name that is a Rust keyword gets a trailing underscore.
- Class constants become associated consts: `Customer::TAX_EXEMPT_NONE`.
- Service methods return a `stripe::Request<T>` builder (`src/request.rs`)
  that is sent when awaited. The signature follows mechanically from the PHP
  method: path IDs first (`&str`), then `params: impl IntoParams` only for
  POST methods and for list/search methods (`requestCollection` /
  `requestSearchResult`). GET-one and DELETE methods take no parameters
  argument (use `.params(...)` / `.expand([...])`). There is no `$opts`
  argument: use `.idempotency_key()`, `.stripe_account()`,
  `.stripe_context()`, `.stripe_version()`, `.api_key()`, `.api_base()`,
  `.max_network_retries()`, `.header()`, or `.options(json!({...}))` for the
  PHP array as it is.
  `client.customers().create(json!({"email": "a@b.c"})).await?`,
  `client.customers().retrieve("cus_1").expand(["subscriptions"]).await?`.
- `all` is `list` and `allFoo` is `list_foo` on services.
  `$client->accounts->retrieve()` (no ID) is `accounts().retrieve_current()`.
- Parameters are anything `Serialize` (`IntoParams`, `src/params.rs`):
  `json!`, `()`, a `Value`, a `#[derive(Serialize)]` struct. The conversion
  to `Value` is lossless (`src/serde_impls.rs`).
- Typed parameters (`stripe::params::<accessor chain>::<Method>`, e.g.
  `params::checkout::sessions::Create`) are generated from the array shape of
  `$params` in the service docblocks by the typed-params section of
  `tools/generate.php` (`tools/params_shapes.php`). Service methods keep
  taking `impl IntoParams`: a typed struct is just another `Serialize`, and
  must convert to the `Value` the equivalent `json!` converts to
  (`tests/generated_params_test.rs`, written by
  `tools/transpile_generated_examples.php --typed-params` from the same shape
  table, checks that for every example of stripe-php that passes parameters).
  The naming rules, the fields typed as `Value` and every renamed item are
  in `src/generated/MANIFEST.txt`.
- `T` is taken from the PHP `@return` type: `Customer`,
  `Collection<Customer>`, `SearchResult<Customer>`, `v2::Collection<…>`,
  `v2::DeletedObject`; a union is `StripeObject`. The response's runtime
  class is checked against `T` (`request::into_class`): `T` or a subclass is
  wrapped, a plain `StripeObject` is re-classed as `T`, any other class is
  `Error::UnexpectedValue`.
- The static resource API keeps PHP's shape: optional arguments are spelled
  out, in PHP order, with `()` for an omitted/`null` `$params` or `$opts`.
  IDs are `&str`.

## Tests

- One Rust integration test file per PHP test file, flat in `tests/`:
  `tests/Stripe/AccountTest.php` is `tests/account_test.rs`,
  `tests/Stripe/Util/Int64Test.php` is `tests/util_int64_test.rs`,
  `tests/Stripe/V2/CollectionTest.php` is `tests/v2_collection_test.rs`.
- One Rust test per PHP test method, same name in snake case
  (`testIsDeleted` is `fn test_is_deleted`). Data-provider tests may loop
  over the cases inside one function.
- `tests/common/mod.rs` is the port of `tests/TestHelper.php`. A PHP test
  class that `use TestHelper` starts each test with
  `let t = TestHelper::set_up();` (this also serialises tests, which mutate
  global state). `expectsRequest` is `t.expects_request(method, path)` /
  `t.expects_request_with(...)`; `stubRequest` is `t.stub_request(...)`.
  Expectations are a FIFO queue and each must be consumed exactly once.
- `assertInstanceOf(X::class, $r)` is `assert!(r.is::<X>())`.
  `expectException(Foo::class)` + message is an assertion on the returned
  `Err` (kind and `err.message()`).
- stripe-mock must be running on `localhost:12111`
  (`~/go/bin/stripe-mock -http-port 12111`).
- A PHP test is never silently dropped. If something genuinely cannot exist
  in Rust (PHP `serialize()`, `var_export`, curl option constants, magic
  methods the type system makes unrepresentable), port the closest meaningful
  behaviour and record the test in `tests/porting_notes/<PhpTestFile>.md`
  with one line saying what differs and why.
- Tests assert the same things the PHP tests assert. Do not weaken an
  assertion to make it pass; fix the library instead.

## Working in this tree

Several people work here at once.

- Keep `cargo build` green at all times; make edits in small complete steps.
- Only edit the files you own. If a shared core file needs a change, make it
  minimal and additive.
- If the build is broken in a file that is not yours, wait a minute and
  retry rather than fixing it.
- Run only your own tests: `cargo test --test <file_stem>`.
- Do not `git commit`, `git stash`, `git checkout` or `git reset`.
- Generated code lives in `src/generated/` and is produced by `tools/`;
  never edit it by hand.
