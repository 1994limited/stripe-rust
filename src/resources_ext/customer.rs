//! Hand-written parts of `Stripe\Customer`.

use crate::api_resource;
use crate::error::Result;
use crate::generated::resources::{CashBalance, Customer};
use crate::stripe_object::StripeClass;
use crate::util::request_options::Opts;
use crate::value::Value;

/// The options argument of the legacy call shape, reinterpreted as request
/// parameters (see [`Customer::retrieve_cash_balance`]).
fn opts_as_params(opts: Opts) -> Value {
    match opts {
        Opts::Value(v) => v,
        Opts::Options(_) => Value::Null,
    }
}

impl Customer {
    /// Retrieves a customer's cash balance.
    ///
    /// stripe-php declares this as `retrieveCashBalance($id, $cashBalanceId,
    /// $params, $opts)` but forwards only `($id, PATH, $params, $opts)` to
    /// the nested-resource helper, which takes them as `($id, $nestedPath,
    /// $nestedId, $params)`. So `$cashBalanceId` is ignored, `$params` ends
    /// up as the nested ID in the URL (nothing is appended when it is null),
    /// `$opts` is sent as the request parameters, and the request itself
    /// runs with default options. This port keeps that behaviour.
    pub async fn retrieve_cash_balance(id: impl Into<Value>, _cash_balance_id: impl Into<Value>, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<CashBalance> {
        api_resource::retrieve_nested_resource(Self::CLASS, id.into(), Self::PATH_CASH_BALANCE, params.into(), opts_as_params(opts.into()), Opts::default())
            .await
            .map(StripeClass::from_object)
    }

    /// Changes the settings on a customer's cash balance.
    ///
    /// The arguments are forwarded the same shifted way as in
    /// [`Customer::retrieve_cash_balance`]: `params` becomes the nested ID
    /// and `opts` the request parameters.
    pub async fn update_cash_balance(id: impl Into<Value>, _cash_balance_id: impl Into<Value>, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<CashBalance> {
        api_resource::update_nested_resource(Self::CLASS, id.into(), Self::PATH_CASH_BALANCE, params.into(), opts_as_params(opts.into()), Opts::default())
            .await
            .map(StripeClass::from_object)
    }
}
