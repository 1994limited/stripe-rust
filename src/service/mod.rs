//! Port of the `Stripe\Service` namespace.
//!
//! The services and service factories themselves are generated (see
//! `src/generated/services/`); [`abstract_service`] holds the shared request
//! logic and `ext` the few service methods stripe-php writes by hand.

pub mod abstract_service;
mod ext;

pub use crate::generated::services::*;
