//! Hand-written parts of the generated resources.
//!
//! `tools/generate.php` ports every method of the stripe-php resource classes
//! whose body follows one of the generated shapes. What is irregular in
//! stripe-php (overrides of `instanceUrl()`, `serializeParameters()`,
//! `refreshFrom()`, and a few hand-written methods) is ported here by hand:
//! extra inherent `impl` blocks on the generated types and the override
//! functions the generated [`ClassMeta`](crate::ClassMeta) statics point to.
//! `src/generated/MANIFEST.txt` lists every item the generated code expects
//! to find here.

pub mod helpers;

pub mod account;
pub mod application_fee_refund;
pub mod bank_account;
pub mod capability;
pub mod card;
pub mod cash_balance;
#[cfg(feature = "legacy-static-api")]
pub mod customer;
pub mod customer_balance_transaction;
pub mod ephemeral_key;
pub mod file;
pub mod person;
pub mod source;
pub mod transfer_reversal;
pub mod v2_core_event;
