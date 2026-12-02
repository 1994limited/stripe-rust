//! Hand-written parts of `Stripe\Account`.

use crate::api_resource;
use crate::error::{Error, Result};
use crate::generated::resources::Person;
use crate::stripe_object::StripeObject;
use crate::value::{Map, Value};

/// `Account::instanceUrl()`: an account without an ID is the account the
/// API key belongs to.
pub fn instance_url(obj: &StripeObject) -> Result<String> {
    if obj["id"].is_null() {
        return Ok("/v1/account".to_string());
    }
    api_resource::resource_url(obj.class(), obj.get("id"))
}

/// `Account::serializeParameters()`.
pub fn serialize_parameters(obj: &StripeObject, force: bool) -> Result<Value> {
    let mut update = match obj.serialize_parameters_default(force)? {
        Value::Map(m) => m,
        _ => Map::new(),
    };
    if let Some(Value::Object(entity)) = obj.get("legal_entity") {
        if entity.isset("additional_owners") {
            let owners = &entity["additional_owners"];
            let mut entity_update = match update.get("legal_entity") {
                Some(Value::Map(m)) => m.clone(),
                _ => Map::new(),
            };
            entity_update.insert("additional_owners".to_string(), serialize_additional_owners(entity, owners)?);
            update.insert("legal_entity".to_string(), Value::Map(entity_update));
        }
    }
    if let Some(Value::Object(individual)) = obj.get("individual") {
        let has_update = update.get("individual").is_some_and(|v| !v.is_null());
        if individual.is::<Person>() && !has_update {
            update.insert("individual".to_string(), individual.serialize_parameters(force)?);
        }
    }
    Ok(Value::Map(update))
}

fn entries(v: &Value) -> Vec<(String, &Value)> {
    match v {
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        Value::Map(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Object(o) => o.debug_info().iter().map(|(k, v)| (k.clone(), v)).collect(),
        _ => vec![],
    }
}

fn serialize_additional_owners(legal_entity: &StripeObject, additional_owners: &Value) -> Result<Value> {
    let empty = Value::Array(vec![]);
    let original_value = match legal_entity.original_values().get("additional_owners") {
        Some(v) if !v.is_null() => v,
        _ => &empty,
    };
    let original = entries(original_value);
    let owners = entries(additional_owners);
    if original_value.is_truthy() && original.len() > owners.len() {
        return Err(Error::invalid_argument("You cannot delete an item from an array, you must instead set a new array"));
    }

    let mut update_arr = Map::new();
    for (i, v) in owners {
        let update = match v {
            Value::Object(o) => o.serialize_parameters(false)?,
            other => other.clone(),
        };
        if update.is_array() && update.is_empty() {
            continue;
        }
        let original_item = original.iter().find(|(k, _)| *k == i).map(|(_, v)| *v);
        let changed = match original_item {
            _ if !original_value.is_truthy() => true,
            None => true,
            Some(item) => legal_entity.serialize_params_value(item, None, false, true, None)?.as_ref() != Some(&update),
        };
        if changed {
            update_arr.insert(i, update);
        }
    }
    // PHP arrays keyed 0..n-1 are lists.
    if update_arr.keys().enumerate().all(|(n, k)| *k == n.to_string()) {
        return Ok(Value::Array(update_arr.into_values().collect()));
    }
    Ok(Value::Map(update_arr))
}

/// The static entry points, driven by the process-wide configuration.
#[cfg(feature = "legacy-static-api")]
mod legacy_static_api {
    use crate::api_resource;
    use crate::error::Result;
    use crate::generated::resources::Account;
    use crate::stripe_object::{StripeClass, StripeObject};
    use crate::util::request_options::Opts;
    use crate::value::{Map, Value};

    impl Account {
        /// Retrieves the details of an account. Without an ID, retrieves the
        /// account the API key belongs to.
        ///
        /// `id` is the ID of the account to retrieve, or an options array
        /// containing an `id` key; `opts` may be an API key string. For
        /// backwards compatibility an `sk_...` string passed as the only
        /// argument is taken to be the API key.
        pub async fn retrieve(id: impl Into<Value>, opts: impl Into<Opts>) -> Result<Self> {
            let mut id = id.into();
            let mut opts = opts.into();
            let opts_falsy = match &opts {
                Opts::Value(v) => !v.is_truthy(),
                Opts::Options(_) => false,
            };
            if opts_falsy && id.as_str().is_some_and(|s| s.starts_with("sk_")) {
                opts = Opts::Value(id);
                id = Value::Null;
            }
            api_resource::retrieve(Self::CLASS, id, opts).await.map(StripeClass::from_object)
        }

        /// Disconnects this account from your platform.
        ///
        /// `client_id` is the client ID of the platform (`()` for the global
        /// one); `opts` may carry a `connect_base`.
        pub async fn deauthorize(&self, client_id: impl Into<Value>, opts: impl Into<Value>) -> Result<StripeObject> {
            let mut params = Map::new();
            params.insert("client_id".to_string(), client_id.into());
            params.insert("stripe_user_id".to_string(), self["id"].clone());
            crate::oauth::OAuth::deauthorize(Value::Map(params), opts).await
        }
    }
}
