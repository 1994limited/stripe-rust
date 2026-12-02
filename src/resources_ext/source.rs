//! Hand-written parts of `Stripe\Source`.

use super::helpers::{interpolate, url_part};
use crate::api_resource;
use crate::error::{Error, Result};
use crate::generated::resources::{CUSTOMER, Source};
use crate::util::request_options::Opts;
use crate::value::Value;

impl Source {
    /// Delete a specified source for a given customer.
    pub async fn detach(&mut self, params: impl Into<Value>, opts: impl Into<Opts>) -> Result<&mut Self> {
        let params = params.into();
        api_resource::validate_params(&params)?;

        let id = self["id"].clone();
        if !id.is_truthy() {
            let class = self.class_name();
            return Err(Error::unexpected_value(format!("Could not determine which URL to request: {class} instance has invalid ID: {}", interpolate(&id))));
        }

        if self["customer"].is_truthy() {
            let base = api_resource::class_url(&CUSTOMER)?;
            let url = format!("{base}/{}/sources/{}", url_part(&self["customer"]), url_part(&id));
            let (response, opts) = api_resource::instance_request(&mut self.0, "delete", &url, params, opts.into(), &[], "v1").await?;
            self.0.refresh_from(response, opts, false, "v1");
            return Ok(self);
        }

        Err(Error::unexpected_value("This source object does not appear to be currently attached to a customer object."))
    }
}
