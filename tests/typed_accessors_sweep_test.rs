//! Generator self-check for the typed field accessors: calls every generated
//! accessor of every class and nested view type, on hostile values and on
//! everything stripe-mock can serve, to prove that none of them panics.
//!
//! The calls themselves are generated: `src/generated/accessor_sweep.rs` has
//! one function per class / view that invokes each accessor once (and walks
//! into nested views when they are present), and an `ENTRIES` table.
//!
//! Run with `--nocapture` to see the coverage numbers.

mod common;
use common::TestHelper;
use std::collections::{BTreeMap, BTreeSet};
use stripe::{ClassMeta, StripeObject, Value, api_resource, json};

/// Names of the classes / views whose sweep function ran.
type Seen = BTreeSet<&'static str>;

pub struct Entry {
    /// `stripe::Customer` for a class, `stripe::Customer::invoice_settings`
    /// for the view of a nested object.
    pub name: &'static str,
    /// The class description (`None` for views).
    pub class: Option<&'static ClassMeta>,
    /// The documented field names.
    pub fields: &'static [&'static str],
    /// Number of accessors the type has.
    pub accessors: usize,
    /// Calls every accessor of the type on the object.
    pub run: fn(&StripeObject, &mut Seen),
}

#[allow(non_snake_case, clippy::all)]
mod sweep {
    use super::{Entry, Seen};
    include!("../src/generated/accessor_sweep.rs");
}
use sweep::ENTRIES;

fn accessors_of(seen: &Seen) -> usize {
    ENTRIES.iter().filter(|e| seen.contains(e.name)).map(|e| e.accessors).sum()
}

/// Values no accessor expects where it finds them, plus the ones it does.
fn hostile_values() -> Vec<serde_json::Value> {
    vec![
        json!(null),
        json!("a string"),
        json!(""),
        json!(42),
        json!(-1),
        json!(1.5),
        json!(true),
        json!([]),
        json!({}),
        json!([1, "two", 3.5, null, true, [], {}, {"id": 7}, {"id": "x", "object": "customer"}]),
        json!(["a", "b"]),
        json!({"id": 5, "object": 6, "data": "nope", "type": [], "status": {}}),
        json!({"id": "obj_1", "object": "list", "data": [1, {"id": "x"}, "s"], "has_more": "maybe"}),
        json!({"object": "customer", "id": null, "metadata": [1, 2], "email": 5}),
        json!({"k": "v", "n": 1, "nested": {"k": "v"}}),
        json!("unknown"),
    ]
}

#[test]
fn test_every_accessor_survives_hostile_values() {
    let _t = TestHelper::set_up();
    let mut seen = Seen::new();
    let mut objects = 0usize;
    for entry in ENTRIES {
        // The empty object: every field absent.
        (entry.run)(&StripeObject::construct_from(json!({}), ()), &mut seen);
        for hostile in hostile_values() {
            let fields: serde_json::Map<String, serde_json::Value> = entry.fields.iter().map(|f| (f.to_string(), hostile.clone())).collect();
            let object = match entry.class {
                Some(class) => StripeObject::construct_from_class(class, serde_json::Value::Object(fields).into(), Default::default(), "v1"),
                None => StripeObject::construct_from(serde_json::Value::Object(fields), ()),
            };
            (entry.run)(&object, &mut seen);
            objects += 1;
        }
    }
    let classes = ENTRIES.iter().filter(|e| e.class.is_some()).count();
    let views = ENTRIES.len() - classes;
    let accessors: usize = ENTRIES.iter().map(|e| e.accessors).sum();
    println!("hostile sweep: {classes} classes, {views} view types, {accessors} accessors, {objects} objects");
    // Every class and view was exercised, i.e. every generated accessor ran.
    assert_eq!(seen.len(), ENTRIES.len());
    assert_eq!(accessors_of(&seen), accessors);
    assert!(classes >= 500 && accessors >= 10_000, "the sweep table looks truncated: {classes} classes, {accessors} accessors");
}

/// Runs the sweep of every object of a generated class in the tree below
/// `value` (the object itself included).
fn harvest(value: &Value, by_class: &BTreeMap<&'static str, &'static Entry>, seen: &mut Seen, objects: &mut usize) {
    match value {
        Value::Object(o) => harvest_object(o, by_class, seen, objects),
        Value::Array(a) => a.iter().for_each(|v| harvest(v, by_class, seen, objects)),
        Value::Map(m) => m.values().for_each(|v| harvest(v, by_class, seen, objects)),
        _ => {}
    }
}

fn harvest_object(o: &StripeObject, by_class: &BTreeMap<&'static str, &'static Entry>, seen: &mut Seen, objects: &mut usize) {
    if let Some(entry) = by_class.get(o.class_name()) {
        (entry.run)(o, seen);
        *objects += 1;
    }
    for v in o.values() {
        harvest(v, by_class, seen, objects);
    }
}

const NESTED_LISTS: &[(&str, &str)] = &[
    ("/v1/accounts/acct_123/capabilities", "{}"),
    ("/v1/accounts/acct_123/persons", "{}"),
    ("/v1/accounts/acct_123/external_accounts", "{}"),
    ("/v1/application_fees/fee_123/refunds", "{}"),
    ("/v1/checkout/sessions/cs_123/line_items", "{}"),
    ("/v1/credit_notes/cn_123/lines", "{}"),
    ("/v1/customers/cus_123/balance_transactions", "{}"),
    ("/v1/customers/cus_123/cash_balance_transactions", "{}"),
    ("/v1/customers/cus_123/sources", "{}"),
    ("/v1/customers/cus_123/tax_ids", "{}"),
    ("/v1/invoices/in_123/lines", "{}"),
    ("/v1/payment_intents/pi_123/amount_details_line_items", "{}"),
    ("/v1/products/prod_123/features", "{}"),
    ("/v1/setup_attempts", r#"{"setup_intent": "seti_123"}"#),
    ("/v1/sources/src_123/source_transactions", "{}"),
    ("/v1/tax/calculations/taxcalc_123/line_items", "{}"),
    ("/v1/tax/transactions/tax_123/line_items", "{}"),
    ("/v1/transfers/tr_123/reversals", "{}"),
    ("/v1/treasury/transaction_entries", r#"{"financial_account": "fa_123"}"#),
    ("/v1/entitlements/active_entitlements", r#"{"customer": "cus_123"}"#),
    ("/v1/financial_connections/accounts/fca_123/owners", r#"{"ownership": "fcaowns_123"}"#),
    ("/v1/quotes/qt_123/line_items", "{}"),
    ("/v1/subscription_items", r#"{"subscription": "sub_123"}"#),
];

/// Fetches an instance (and a list) of every API resource class stripe-mock
/// serves, and calls every accessor on each object in the responses,
/// expanded or nested objects included.
#[tokio::test]
async fn test_every_accessor_survives_stripe_mock_objects() {
    let _t = TestHelper::set_up();
    let by_class: BTreeMap<&'static str, &'static Entry> = ENTRIES.iter().filter(|e| e.class.is_some()).map(|e| (e.name, e)).collect();
    let mut seen = Seen::new();
    let mut objects = 0usize;
    let mut served = BTreeSet::new();
    for entry in ENTRIES {
        let Some(class) = entry.class else { continue };
        if !class.is_api_resource {
            continue;
        }
        let responses = [
            api_resource::retrieve(class, Value::from("id_123"), ()).await,
            api_resource::singleton_retrieve(class, ()).await,
            api_resource::all(class, json!({"limit": 3}).into(), ()).await,
        ];
        if std::env::var_os("SWEEP_DEBUG").is_some() && responses.iter().all(|r| r.is_err()) {
            println!("not served: {} ({})", entry.name, responses[0].as_ref().err().map(|e| e.to_string()).unwrap_or_default());
        }
        for object in responses.into_iter().flatten() {
            served.insert(entry.name);
            harvest_object(&object, &by_class, &mut seen, &mut objects);
        }
    }
    // Resources that only exist below another one (or need a filter): their
    // list endpoints, fetched as plain collections.
    for (path, params) in NESTED_LISTS {
        let params: Value = serde_json::from_str::<serde_json::Value>(params).unwrap().into();
        match api_resource::request_page(&stripe::collection::COLLECTION, path, &stripe::collection::COLLECTION, params, (), &[]).await {
            Ok(list) => harvest_object(&list, &by_class, &mut seen, &mut objects),
            Err(e) => panic!("stripe-mock did not serve {path}: {e}"),
        }
    }
    let classes = seen.iter().filter(|n| by_class.contains_key(*n)).count();
    let views = seen.len() - classes;
    let accessors = accessors_of(&seen);
    println!(
        "stripe-mock sweep: {} resource classes served; accessors called on {objects} objects of {classes} classes and {views} nested view types = {accessors} distinct accessors",
        served.len()
    );
    // Lower bounds a little under what stripe-mock serves today, so that a
    // regression in the harvest (or an unreachable stripe-mock) fails loudly.
    assert!(served.len() >= 100, "only {} classes served by stripe-mock", served.len());
    assert!(classes >= 100 && accessors >= 3_000, "{classes} classes, {accessors} accessors");
}
