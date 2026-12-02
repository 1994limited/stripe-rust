//! Port of `Stripe\ApiResource` and the `Stripe\ApiOperations\*` traits.
//!
//! PHP mixes these in through inheritance and traits. Here they are free
//! functions over [`StripeObject`] + [`ClassMeta`]; the generated resource
//! types expose them as inherent methods (`Customer::retrieve`, `.save()`...).

use crate::api_requestor::ApiRequestor;
use crate::api_response::ApiResponse;
use crate::error::{Error, Result};
use crate::http_client::ReadBodyChunk;
use crate::stripe::Stripe;
use crate::stripe_object::{ClassMeta, StripeObject};
use crate::util::request_options::{Opts, RequestOptions};
use crate::util::util;
use crate::value::Value;
use std::sync::Arc;

/// `static::baseUrl()`: the base URL for the given class.
pub fn base_url(class: &ClassMeta) -> String {
    match class.base_url {
        Some(f) => f(),
        None => Stripe::api_base(),
    }
}

/// `static::classUrl()`: the endpoint URL for the given class.
pub fn class_url(class: &ClassMeta) -> Result<String> {
    if let Some(f) = class.class_url {
        return f();
    }
    // Replace dots with slashes for namespaced resources, e.g. if the object's
    // name is "foo.bar", then its URL will be "/v1/foo/bars".
    let base = class.object_name.unwrap_or("").replace('.', "/");
    Ok(format!("/v1/{base}s"))
}

/// `static::resourceUrl($id)`: the instance endpoint URL for the given class.
pub fn resource_url(class: &ClassMeta, id: Option<&Value>) -> Result<String> {
    let id = match id {
        Some(v) if !v.is_null() => v.to_php_string(),
        _ => {
            let message = format!("Could not determine which URL to request: {} instance has invalid ID: ", class.name);
            return Err(Error::unexpected_value(message));
        }
    };
    let base = class_url(class)?;
    let extn = util::php_urlencode(&id);
    Ok(format!("{base}/{extn}"))
}

/// `$this->instanceUrl()`: the full API URL for this API resource.
pub fn instance_url(obj: &StripeObject) -> Result<String> {
    if let Some(f) = obj.class().instance_url {
        return f(obj);
    }
    resource_url(obj.class(), obj.get("id"))
}

/// The requestor and retry count for a request made with `opts`.
///
/// Options that belong to a client (see [`RequestOptions::is_client_bound`])
/// get that client's HTTP client, telemetry, app info and retry count, and
/// never the process-wide key or account. `base` is the base URL to use for
/// such a request when the options name none: `None` for the client's API
/// base. Unbound options behave like stripe-php's static API: the
/// process-wide HTTP client and `default_base`.
fn requestor_for(opts: &RequestOptions, bound_base: Option<String>, default_base: impl FnOnce() -> String) -> (ApiRequestor, Option<i64>) {
    match &opts.client {
        Some(client) => {
            let base = bound_base.filter(|b| !b.is_empty()).unwrap_or_else(|| client.api_base.clone());
            (ApiRequestor::for_client(opts.api_key.clone(), Some(base), client.app_info.clone(), client.scope.clone()), opts.max_network_retries)
        }
        None => (ApiRequestor::new(opts.api_key.clone(), Some(default_base()), None), None),
    }
}

/// `$this->refresh()`.
pub async fn refresh(obj: &mut StripeObject) -> Result<()> {
    let (requestor, retries) = requestor_for(&obj.opts, None, || base_url(obj.class()));
    let url = instance_url(obj)?;

    let (response, api_key) = requestor.request("get", &url, Some(obj.retrieve_options.clone()), Some(obj.opts.headers.clone()), "v1", &[], retries).await?;
    obj.opts.api_key = Some(api_key);
    let json = response.json.clone();
    obj.set_last_response(response);
    let opts = obj.opts.clone();
    obj.refresh_from(json, opts, false, "v1");
    Ok(())
}

/// Port of `_validateParams`.
pub fn validate_params(params: &Value) -> Result<()> {
    if params.is_truthy() && !params.is_array() {
        let message = "You must pass an array as the first argument to Stripe API \
                       method calls.  (HINT: an example call to create a charge \
                       would be: \"Stripe\\Charge::create(['amount' => 100, \
                       'currency' => 'usd', 'source' => 'tok_1234'])\")";
        return Err(Error::invalid_argument(message));
    }
    Ok(())
}

fn params_opt(params: Value) -> Option<Value> {
    if params.is_null() { None } else { Some(params) }
}

/// Port of `_staticRequest`.
pub async fn static_request(class: &ClassMeta, method: &str, url: &str, params: Value, options: impl Into<Opts>, usage: &[&str], api_mode: &str) -> Result<(ApiResponse, RequestOptions)> {
    let mut opts = RequestOptions::parse(options, false)?;
    let (requestor, retries) = requestor_for(&opts, opts.api_base.clone(), || opts.api_base.clone().unwrap_or_else(|| base_url(class)));
    let (response, api_key) = requestor.request(method, url, params_opt(params), Some(opts.headers.clone()), api_mode, usage, retries).await?;
    opts.api_key = Some(api_key);
    opts.discard_non_persistent_headers();
    Ok((response, opts))
}

/// Port of `_staticStreamingRequest`.
pub async fn static_streaming_request(class: &ClassMeta, method: &str, url: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, options: impl Into<Opts>, usage: &[&str]) -> Result<()> {
    let opts = RequestOptions::parse(options, false)?;
    let (requestor, retries) = requestor_for(&opts, opts.api_base.clone(), || opts.api_base.clone().unwrap_or_else(|| base_url(class)));
    requestor.request_stream(method, url, read_body_chunk, params_opt(params), Some(opts.headers.clone()), "v1", usage, retries).await
}

/// Port of the instance `_request`: returns the decoded JSON and the options.
pub async fn instance_request(obj: &mut StripeObject, method: &str, url: &str, params: Value, options: impl Into<Opts>, usage: &[&str], api_mode: &str) -> Result<(Value, RequestOptions)> {
    let opts = obj.opts.merge(options, false)?;
    let (resp, options) = static_request(obj.class(), method, url, params, opts, usage, api_mode).await?;
    let json = resp.json.clone();
    obj.set_last_response(resp);
    Ok((json, options))
}

/// Port of the instance `_requestStream`.
pub async fn instance_request_stream(obj: &mut StripeObject, method: &str, url: &str, read_body_chunk: ReadBodyChunk<'_>, params: Value, options: impl Into<Opts>, usage: &[&str]) -> Result<()> {
    let opts = obj.opts.merge(options, false)?;
    static_streaming_request(obj.class(), method, url, read_body_chunk, params, opts, usage).await
}

/// Converts a response into an object and records the response on it.
pub fn object_from_response(response: ApiResponse, opts: &RequestOptions) -> StripeObject {
    let mut obj = match util::convert_to_stripe_object(response.json.clone(), opts, "v1", false) {
        Value::Object(o) => *o,
        _ => StripeObject::new(),
    };
    obj.set_last_response_arc(Arc::new(response));
    obj
}

/// Port of `_requestPage`: a list or search request.
pub async fn request_page(class: &ClassMeta, url: &str, result_class: &ClassMeta, params: Value, options: impl Into<Opts>, usage: &[&str]) -> Result<StripeObject> {
    validate_params(&params)?;
    let (response, opts) = static_request(class, "get", url, params.clone(), options, usage, "v1").await?;
    let converted = util::convert_to_stripe_object(response.json.clone(), &opts, "v1", false);
    let mut obj = match converted {
        Value::Object(o) if o.class().is_a(result_class) => *o,
        Value::Object(o) => {
            return Err(Error::unexpected_value(format!("Expected type {}, got \"{}\" instead.", result_class.name, o.class_name())));
        }
        other => {
            return Err(Error::unexpected_value(format!("Expected type {}, got \"{}\" instead.", result_class.name, other.type_name())));
        }
    };
    obj.set_last_response(response);
    obj.set_filters(params);
    Ok(obj)
}

/// `ApiOperations\All::all`.
pub async fn all(class: &ClassMeta, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
    let url = class_url(class)?;
    request_page(class, &url, crate::object_types::collection_class(), params, opts, &[]).await
}

/// `ApiOperations\Create::create`.
pub async fn create(class: &ClassMeta, params: Value, options: impl Into<Opts>) -> Result<StripeObject> {
    validate_params(&params)?;
    let url = class_url(class)?;
    let (response, opts) = static_request(class, "post", &url, params, options, &[], "v1").await?;
    Ok(object_from_response(response, &opts))
}

/// `ApiOperations\Delete::delete`.
pub async fn delete(obj: &mut StripeObject, params: Value, opts: impl Into<Opts>) -> Result<()> {
    validate_params(&params)?;
    let url = instance_url(obj)?;
    let (response, opts) = instance_request(obj, "delete", &url, params, opts, &[], "v1").await?;
    obj.refresh_from(response, opts, false, "v1");
    Ok(())
}

/// `ApiOperations\Retrieve::retrieve`.
pub async fn retrieve(class: &'static ClassMeta, id: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
    let opts = RequestOptions::parse(opts, false)?;
    let mut instance = StripeObject::new_with_class(class, id, opts)?;
    refresh(&mut instance).await?;
    Ok(instance)
}

/// `ApiOperations\SingletonRetrieve::retrieve`.
pub async fn singleton_retrieve(class: &'static ClassMeta, opts: impl Into<Opts>) -> Result<StripeObject> {
    let opts = RequestOptions::parse(opts, false)?;
    let mut instance = StripeObject::new_with_class(class, Value::Null, opts)?;
    refresh(&mut instance).await?;
    Ok(instance)
}

/// `ApiOperations\Update::update`.
pub async fn update(class: &ClassMeta, id: Value, params: Value, opts: impl Into<Opts>) -> Result<StripeObject> {
    validate_params(&params)?;
    let url = resource_url(class, Some(&id))?;
    let (response, opts) = static_request(class, "post", &url, params, opts, &[], "v1").await?;
    Ok(object_from_response(response, &opts))
}

/// `ApiOperations\Update::save`.
pub async fn save(obj: &mut StripeObject, opts: impl Into<Opts>) -> Result<()> {
    let params = obj.serialize_parameters(false)?;
    if !params.is_empty() {
        let url = instance_url(obj)?;
        let (response, opts) = instance_request(obj, "post", &url, params, opts, &["save"], "v1").await?;
        obj.refresh_from(response, opts, false, "v1");
    }
    Ok(())
}

// -- ApiOperations\NestedResource -------------------------------------------

pub async fn nested_resource_operation(class: &ClassMeta, method: &str, url: &str, params: Value, options: impl Into<Opts>) -> Result<StripeObject> {
    validate_params(&params)?;
    let (response, opts) = static_request(class, method, url, params, options, &[], "v1").await?;
    Ok(object_from_response(response, &opts))
}

pub fn nested_resource_url(class: &ClassMeta, id: &Value, nested_path: &str, nested_id: Option<&Value>) -> Result<String> {
    let mut url = format!("{}{}", resource_url(class, Some(id))?, nested_path);
    if let Some(nested_id) = nested_id.filter(|v| !v.is_null()) {
        url.push('/');
        url.push_str(&util::php_urlencode(&nested_id.to_php_string()));
    }
    Ok(url)
}

pub async fn create_nested_resource(class: &ClassMeta, id: Value, nested_path: &str, params: Value, options: impl Into<Opts>) -> Result<StripeObject> {
    let url = nested_resource_url(class, &id, nested_path, None)?;
    nested_resource_operation(class, "post", &url, params, options).await
}

pub async fn retrieve_nested_resource(class: &ClassMeta, id: Value, nested_path: &str, nested_id: Value, params: Value, options: impl Into<Opts>) -> Result<StripeObject> {
    let url = nested_resource_url(class, &id, nested_path, Some(&nested_id))?;
    nested_resource_operation(class, "get", &url, params, options).await
}

pub async fn update_nested_resource(class: &ClassMeta, id: Value, nested_path: &str, nested_id: Value, params: Value, options: impl Into<Opts>) -> Result<StripeObject> {
    let url = nested_resource_url(class, &id, nested_path, Some(&nested_id))?;
    nested_resource_operation(class, "post", &url, params, options).await
}

pub async fn delete_nested_resource(class: &ClassMeta, id: Value, nested_path: &str, nested_id: Value, params: Value, options: impl Into<Opts>) -> Result<StripeObject> {
    let url = nested_resource_url(class, &id, nested_path, Some(&nested_id))?;
    nested_resource_operation(class, "delete", &url, params, options).await
}

pub async fn all_nested_resources(class: &ClassMeta, id: Value, nested_path: &str, params: Value, options: impl Into<Opts>) -> Result<StripeObject> {
    let url = nested_resource_url(class, &id, nested_path, None)?;
    nested_resource_operation(class, "get", &url, params, options).await
}
