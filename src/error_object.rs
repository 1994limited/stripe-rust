//! Construction helpers for `ErrorObject` and `OAuthErrorObject`.

use crate::stripe_object::StripeObject;
use crate::util::request_options::RequestOptions;
use crate::value::Value;

/// `ErrorObject::constructFrom($values)`.
pub fn error_object_from(values: &Value) -> StripeObject {
    StripeObject::construct_from_class(crate::object_types::error_object_class(), values.clone(), RequestOptions::default(), "v1")
}

/// `OAuthErrorObject::constructFrom($values)`.
pub fn oauth_error_object_from(values: &Value) -> StripeObject {
    StripeObject::construct_from_class(crate::object_types::oauth_error_object_class(), values.clone(), RequestOptions::default(), "v1")
}

use crate::stripe_object::ClassMeta;

/// Class of `Stripe\ErrorObject`.
pub static ERROR_OBJECT: ClassMeta = ClassMeta {
    name: "stripe::ErrorObject",
    parents: &["stripe::StripeObject"],
    default_null_keys: &[
        "advice_code",
        "charge",
        "code",
        "decline_code",
        "doc_url",
        "message",
        "network_advice_code",
        "network_decline_code",
        "param",
        "payment_intent",
        "payment_method",
        "payment_method_type",
        "request_log_url",
        "setup_intent",
        "source",
        "type",
        "user_message",
    ],
    ..ClassMeta::DEFAULT
};

/// Class of `Stripe\OAuthErrorObject`.
pub static OAUTH_ERROR_OBJECT: ClassMeta =
    ClassMeta { name: "stripe::OAuthErrorObject", parents: &["stripe::StripeObject"], default_null_keys: &["error", "error_description"], ..ClassMeta::DEFAULT };

crate::stripe_class!(
    /// Port of `Stripe\ErrorObject`.
    ErrorObject,
    &ERROR_OBJECT
);
crate::stripe_class!(
    /// Port of `Stripe\OAuthErrorObject`.
    OAuthErrorObject,
    &OAUTH_ERROR_OBJECT
);

impl ErrorObject {
    // Possible string representations of an error's code.
    pub const CODE_ACCOUNT_CLOSED: &'static str = "account_closed";
    pub const CODE_ACCOUNT_COUNTRY_INVALID_ADDRESS: &'static str = "account_country_invalid_address";
    pub const CODE_ACCOUNT_ERROR_COUNTRY_CHANGE_REQUIRES_ADDITIONAL_STEPS: &'static str = "account_error_country_change_requires_additional_steps";
    pub const CODE_ACCOUNT_INFORMATION_MISMATCH: &'static str = "account_information_mismatch";
    pub const CODE_ACCOUNT_INVALID: &'static str = "account_invalid";
    pub const CODE_ACCOUNT_NUMBER_INVALID: &'static str = "account_number_invalid";
    pub const CODE_ACCOUNT_TOKEN_REQUIRED_FOR_V2_ACCOUNT: &'static str = "account_token_required_for_v2_account";
    pub const CODE_ACSS_DEBIT_SESSION_INCOMPLETE: &'static str = "acss_debit_session_incomplete";
    pub const CODE_ACTION_BLOCKED: &'static str = "action_blocked";
    pub const CODE_ALIPAY_UPGRADE_REQUIRED: &'static str = "alipay_upgrade_required";
    pub const CODE_AMOUNT_TOO_LARGE: &'static str = "amount_too_large";
    pub const CODE_AMOUNT_TOO_SMALL: &'static str = "amount_too_small";
    pub const CODE_ANOMALOUS_MONEY_MOVEMENT_REQUEST: &'static str = "anomalous_money_movement_request";
    pub const CODE_API_KEY_EXPIRED: &'static str = "api_key_expired";
    pub const CODE_APPLICATION_FEES_NOT_ALLOWED: &'static str = "application_fees_not_allowed";
    pub const CODE_APPROVAL_REQUIRED: &'static str = "approval_required";
    pub const CODE_AUTHENTICATION_FAILURE: &'static str = "authentication_failure";
    pub const CODE_AUTHENTICATION_REQUIRED: &'static str = "authentication_required";
    pub const CODE_BALANCE_INSUFFICIENT: &'static str = "balance_insufficient";
    pub const CODE_BALANCE_INVALID_PARAMETER: &'static str = "balance_invalid_parameter";
    pub const CODE_BANK_ACCOUNT_BAD_ROUTING_NUMBERS: &'static str = "bank_account_bad_routing_numbers";
    pub const CODE_BANK_ACCOUNT_DECLINED: &'static str = "bank_account_declined";
    pub const CODE_BANK_ACCOUNT_EXISTS: &'static str = "bank_account_exists";
    pub const CODE_BANK_ACCOUNT_RESTRICTED: &'static str = "bank_account_restricted";
    pub const CODE_BANK_ACCOUNT_UNUSABLE: &'static str = "bank_account_unusable";
    pub const CODE_BANK_ACCOUNT_UNVERIFIED: &'static str = "bank_account_unverified";
    pub const CODE_BANK_ACCOUNT_VERIFICATION_FAILED: &'static str = "bank_account_verification_failed";
    pub const CODE_BILLING_INVALID_MANDATE: &'static str = "billing_invalid_mandate";
    pub const CODE_BITCOIN_UPGRADE_REQUIRED: &'static str = "bitcoin_upgrade_required";
    pub const CODE_CAPABILITY_NOT_ACTIVE: &'static str = "capability_not_active";
    pub const CODE_CAPTURE_CHARGE_AUTHORIZATION_EXPIRED: &'static str = "capture_charge_authorization_expired";
    pub const CODE_CAPTURE_UNAUTHORIZED_PAYMENT: &'static str = "capture_unauthorized_payment";
    pub const CODE_CARD_DECLINE_RATE_LIMIT_EXCEEDED: &'static str = "card_decline_rate_limit_exceeded";
    pub const CODE_CARD_DECLINED: &'static str = "card_declined";
    pub const CODE_CARDHOLDER_PHONE_NUMBER_REQUIRED: &'static str = "cardholder_phone_number_required";
    pub const CODE_CHARGE_ALREADY_CAPTURED: &'static str = "charge_already_captured";
    pub const CODE_CHARGE_ALREADY_REFUNDED: &'static str = "charge_already_refunded";
    pub const CODE_CHARGE_DISPUTED: &'static str = "charge_disputed";
    pub const CODE_CHARGE_EXCEEDS_SOURCE_LIMIT: &'static str = "charge_exceeds_source_limit";
    pub const CODE_CHARGE_EXCEEDS_TRANSACTION_LIMIT: &'static str = "charge_exceeds_transaction_limit";
    pub const CODE_CHARGE_EXPIRED_FOR_CAPTURE: &'static str = "charge_expired_for_capture";
    pub const CODE_CHARGE_INVALID_PARAMETER: &'static str = "charge_invalid_parameter";
    pub const CODE_CHARGE_NOT_REFUNDABLE: &'static str = "charge_not_refundable";
    pub const CODE_CLEARING_CODE_UNSUPPORTED: &'static str = "clearing_code_unsupported";
    pub const CODE_COUNTRY_CODE_INVALID: &'static str = "country_code_invalid";
    pub const CODE_COUNTRY_UNSUPPORTED: &'static str = "country_unsupported";
    pub const CODE_COUPON_EXPIRED: &'static str = "coupon_expired";
    pub const CODE_CUSTOMER_MAX_PAYMENT_METHODS: &'static str = "customer_max_payment_methods";
    pub const CODE_CUSTOMER_MAX_SUBSCRIPTIONS: &'static str = "customer_max_subscriptions";
    pub const CODE_CUSTOMER_SESSION_EXPIRED: &'static str = "customer_session_expired";
    pub const CODE_CUSTOMER_TAX_LOCATION_INVALID: &'static str = "customer_tax_location_invalid";
    pub const CODE_DEBIT_NOT_AUTHORIZED: &'static str = "debit_not_authorized";
    pub const CODE_DISPUTE_EVIDENCE_PAGE_LIMIT_EXCEEDED: &'static str = "dispute_evidence_page_limit_exceeded";
    pub const CODE_EMAIL_INVALID: &'static str = "email_invalid";
    pub const CODE_EXPIRED_CARD: &'static str = "expired_card";
    pub const CODE_EXPIRED_PAYMENT_METHOD: &'static str = "expired_payment_method";
    pub const CODE_FAILED_TAX_CALCULATION: &'static str = "failed_tax_calculation";
    pub const CODE_FINANCIAL_ACCOUNT_BALANCE_DOES_NOT_SUPPORT_CURRENCY: &'static str = "financial_account_balance_does_not_support_currency";
    pub const CODE_FINANCIAL_ACCOUNT_CAPABILITY_NOT_ENABLED: &'static str = "financial_account_capability_not_enabled";
    pub const CODE_FINANCIAL_ACCOUNT_CAPABILITY_RESTRICTED: &'static str = "financial_account_capability_restricted";
    pub const CODE_FINANCIAL_CONNECTIONS_ACCOUNT_INACTIVE: &'static str = "financial_connections_account_inactive";
    pub const CODE_FINANCIAL_CONNECTIONS_ACCOUNT_PENDING_ACCOUNT_NUMBERS: &'static str = "financial_connections_account_pending_account_numbers";
    pub const CODE_FINANCIAL_CONNECTIONS_ACCOUNT_UNAVAILABLE_ACCOUNT_NUMBERS: &'static str = "financial_connections_account_unavailable_account_numbers";
    pub const CODE_FINANCIAL_CONNECTIONS_CONSENT_LOCALE_INVALID: &'static str = "financial_connections_consent_locale_invalid";
    pub const CODE_FINANCIAL_CONNECTIONS_CONSENT_LOCALE_UNSUPPORTED: &'static str = "financial_connections_consent_locale_unsupported";
    pub const CODE_FINANCIAL_CONNECTIONS_NO_SUCCESSFUL_TRANSACTION_REFRESH: &'static str = "financial_connections_no_successful_transaction_refresh";
    pub const CODE_FORWARDING_API_INACTIVE: &'static str = "forwarding_api_inactive";
    pub const CODE_FORWARDING_API_INVALID_PARAMETER: &'static str = "forwarding_api_invalid_parameter";
    pub const CODE_FORWARDING_API_RETRYABLE_UPSTREAM_ERROR: &'static str = "forwarding_api_retryable_upstream_error";
    pub const CODE_FORWARDING_API_UPSTREAM_CONNECTION_ERROR: &'static str = "forwarding_api_upstream_connection_error";
    pub const CODE_FORWARDING_API_UPSTREAM_CONNECTION_TIMEOUT: &'static str = "forwarding_api_upstream_connection_timeout";
    pub const CODE_FORWARDING_API_UPSTREAM_ERROR: &'static str = "forwarding_api_upstream_error";
    pub const CODE_IDEMPOTENCY_KEY_IN_USE: &'static str = "idempotency_key_in_use";
    pub const CODE_INACTIVE_API_OPERATION_CONFIRMATION_REQUIRED: &'static str = "inactive_api_operation_confirmation_required";
    pub const CODE_INCORRECT_ADDRESS: &'static str = "incorrect_address";
    pub const CODE_INCORRECT_CVC: &'static str = "incorrect_cvc";
    pub const CODE_INCORRECT_NUMBER: &'static str = "incorrect_number";
    pub const CODE_INCORRECT_POSTAL_CODE: &'static str = "incorrect_postal_code";
    pub const CODE_INCORRECT_ZIP: &'static str = "incorrect_zip";
    pub const CODE_INDIA_RECURRING_PAYMENT_MANDATE_CANCELED: &'static str = "india_recurring_payment_mandate_canceled";
    pub const CODE_INSTANT_PAYOUTS_CONFIG_DISABLED: &'static str = "instant_payouts_config_disabled";
    pub const CODE_INSTANT_PAYOUTS_CURRENCY_DISABLED: &'static str = "instant_payouts_currency_disabled";
    pub const CODE_INSTANT_PAYOUTS_LIMIT_EXCEEDED: &'static str = "instant_payouts_limit_exceeded";
    pub const CODE_INSTANT_PAYOUTS_UNSUPPORTED: &'static str = "instant_payouts_unsupported";
    pub const CODE_INSUFFICIENT_FUNDS: &'static str = "insufficient_funds";
    pub const CODE_INTENT_INVALID_STATE: &'static str = "intent_invalid_state";
    pub const CODE_INTENT_VERIFICATION_METHOD_MISSING: &'static str = "intent_verification_method_missing";
    pub const CODE_INVALID_CANCELED_SUBSCRIPTION_FIELDS: &'static str = "invalid_canceled_subscription_fields";
    pub const CODE_INVALID_CARD_TYPE: &'static str = "invalid_card_type";
    pub const CODE_INVALID_CHARACTERS: &'static str = "invalid_characters";
    pub const CODE_INVALID_CHARGE_AMOUNT: &'static str = "invalid_charge_amount";
    pub const CODE_INVALID_CVC: &'static str = "invalid_cvc";
    pub const CODE_INVALID_EXPIRY_MONTH: &'static str = "invalid_expiry_month";
    pub const CODE_INVALID_EXPIRY_YEAR: &'static str = "invalid_expiry_year";
    pub const CODE_INVALID_MANDATE_REFERENCE_PREFIX_FORMAT: &'static str = "invalid_mandate_reference_prefix_format";
    pub const CODE_INVALID_NUMBER: &'static str = "invalid_number";
    pub const CODE_INVALID_SOURCE_USAGE: &'static str = "invalid_source_usage";
    pub const CODE_INVALID_TAX_LOCATION: &'static str = "invalid_tax_location";
    pub const CODE_INVOICE_NO_CUSTOMER_LINE_ITEMS: &'static str = "invoice_no_customer_line_items";
    pub const CODE_INVOICE_NO_PAYMENT_METHOD_TYPES: &'static str = "invoice_no_payment_method_types";
    pub const CODE_INVOICE_NO_SUBSCRIPTION_LINE_ITEMS: &'static str = "invoice_no_subscription_line_items";
    pub const CODE_INVOICE_NOT_EDITABLE: &'static str = "invoice_not_editable";
    pub const CODE_INVOICE_ON_BEHALF_OF_NOT_EDITABLE: &'static str = "invoice_on_behalf_of_not_editable";
    pub const CODE_INVOICE_PAYMENT_INTENT_REQUIRES_ACTION: &'static str = "invoice_payment_intent_requires_action";
    pub const CODE_INVOICE_UPCOMING_NONE: &'static str = "invoice_upcoming_none";
    pub const CODE_LIVEMODE_MISMATCH: &'static str = "livemode_mismatch";
    pub const CODE_LOCK_TIMEOUT: &'static str = "lock_timeout";
    pub const CODE_MISSING: &'static str = "missing";
    pub const CODE_NO_ACCOUNT: &'static str = "no_account";
    pub const CODE_NOT_ALLOWED_ON_STANDARD_ACCOUNT: &'static str = "not_allowed_on_standard_account";
    pub const CODE_OUT_OF_INVENTORY: &'static str = "out_of_inventory";
    pub const CODE_OWNERSHIP_DECLARATION_NOT_ALLOWED: &'static str = "ownership_declaration_not_allowed";
    pub const CODE_PARAMETER_INVALID_EMPTY: &'static str = "parameter_invalid_empty";
    pub const CODE_PARAMETER_INVALID_INTEGER: &'static str = "parameter_invalid_integer";
    pub const CODE_PARAMETER_INVALID_STRING_BLANK: &'static str = "parameter_invalid_string_blank";
    pub const CODE_PARAMETER_INVALID_STRING_EMPTY: &'static str = "parameter_invalid_string_empty";
    pub const CODE_PARAMETER_MISSING: &'static str = "parameter_missing";
    pub const CODE_PARAMETER_UNKNOWN: &'static str = "parameter_unknown";
    pub const CODE_PARAMETERS_EXCLUSIVE: &'static str = "parameters_exclusive";
    pub const CODE_PAYMENT_EVALUATION_ON_API_VERSION_NOT_SUPPORTED: &'static str = "payment_evaluation_on_api_version_not_supported";
    pub const CODE_PAYMENT_INTENT_ACTION_REQUIRED: &'static str = "payment_intent_action_required";
    pub const CODE_PAYMENT_INTENT_AUTHENTICATION_FAILURE: &'static str = "payment_intent_authentication_failure";
    pub const CODE_PAYMENT_INTENT_INCOMPATIBLE_PAYMENT_METHOD: &'static str = "payment_intent_incompatible_payment_method";
    pub const CODE_PAYMENT_INTENT_INVALID_PARAMETER: &'static str = "payment_intent_invalid_parameter";
    pub const CODE_PAYMENT_INTENT_KONBINI_REJECTED_CONFIRMATION_NUMBER: &'static str = "payment_intent_konbini_rejected_confirmation_number";
    pub const CODE_PAYMENT_INTENT_MANDATE_INVALID: &'static str = "payment_intent_mandate_invalid";
    pub const CODE_PAYMENT_INTENT_PAYMENT_ATTEMPT_EXPIRED: &'static str = "payment_intent_payment_attempt_expired";
    pub const CODE_PAYMENT_INTENT_PAYMENT_ATTEMPT_FAILED: &'static str = "payment_intent_payment_attempt_failed";
    pub const CODE_PAYMENT_INTENT_RATE_LIMIT_EXCEEDED: &'static str = "payment_intent_rate_limit_exceeded";
    pub const CODE_PAYMENT_INTENT_UNEXPECTED_STATE: &'static str = "payment_intent_unexpected_state";
    pub const CODE_PAYMENT_METHOD_BANK_ACCOUNT_ALREADY_VERIFIED: &'static str = "payment_method_bank_account_already_verified";
    pub const CODE_PAYMENT_METHOD_BANK_ACCOUNT_BLOCKED: &'static str = "payment_method_bank_account_blocked";
    pub const CODE_PAYMENT_METHOD_BILLING_DETAILS_ADDRESS_MISSING: &'static str = "payment_method_billing_details_address_missing";
    pub const CODE_PAYMENT_METHOD_CONFIGURATION_FAILURES: &'static str = "payment_method_configuration_failures";
    pub const CODE_PAYMENT_METHOD_CURRENCY_MISMATCH: &'static str = "payment_method_currency_mismatch";
    pub const CODE_PAYMENT_METHOD_CUSTOMER_DECLINE: &'static str = "payment_method_customer_decline";
    pub const CODE_PAYMENT_METHOD_INVALID_PARAMETER: &'static str = "payment_method_invalid_parameter";
    pub const CODE_PAYMENT_METHOD_INVALID_PARAMETER_TESTMODE: &'static str = "payment_method_invalid_parameter_testmode";
    pub const CODE_PAYMENT_METHOD_MICRODEPOSIT_FAILED: &'static str = "payment_method_microdeposit_failed";
    pub const CODE_PAYMENT_METHOD_MICRODEPOSIT_PROCESSING_ERROR: &'static str = "payment_method_microdeposit_processing_error";
    pub const CODE_PAYMENT_METHOD_MICRODEPOSIT_VERIFICATION_AMOUNTS_INVALID: &'static str = "payment_method_microdeposit_verification_amounts_invalid";
    pub const CODE_PAYMENT_METHOD_MICRODEPOSIT_VERIFICATION_AMOUNTS_MISMATCH: &'static str = "payment_method_microdeposit_verification_amounts_mismatch";
    pub const CODE_PAYMENT_METHOD_MICRODEPOSIT_VERIFICATION_ATTEMPTS_EXCEEDED: &'static str = "payment_method_microdeposit_verification_attempts_exceeded";
    pub const CODE_PAYMENT_METHOD_MICRODEPOSIT_VERIFICATION_DESCRIPTOR_CODE_MISMATCH: &'static str = "payment_method_microdeposit_verification_descriptor_code_mismatch";
    pub const CODE_PAYMENT_METHOD_MICRODEPOSIT_VERIFICATION_TIMEOUT: &'static str = "payment_method_microdeposit_verification_timeout";
    pub const CODE_PAYMENT_METHOD_NOT_AVAILABLE: &'static str = "payment_method_not_available";
    pub const CODE_PAYMENT_METHOD_PROVIDER_DECLINE: &'static str = "payment_method_provider_decline";
    pub const CODE_PAYMENT_METHOD_PROVIDER_TIMEOUT: &'static str = "payment_method_provider_timeout";
    pub const CODE_PAYMENT_METHOD_RESTRICTED: &'static str = "payment_method_restricted";
    pub const CODE_PAYMENT_METHOD_UNACTIVATED: &'static str = "payment_method_unactivated";
    pub const CODE_PAYMENT_METHOD_UNEXPECTED_STATE: &'static str = "payment_method_unexpected_state";
    pub const CODE_PAYMENT_METHOD_UNSUPPORTED_TYPE: &'static str = "payment_method_unsupported_type";
    pub const CODE_PAYOUT_RECONCILIATION_NOT_READY: &'static str = "payout_reconciliation_not_ready";
    pub const CODE_PAYOUTS_LIMIT_EXCEEDED: &'static str = "payouts_limit_exceeded";
    pub const CODE_PAYOUTS_NOT_ALLOWED: &'static str = "payouts_not_allowed";
    pub const CODE_PLATFORM_ACCOUNT_REQUIRED: &'static str = "platform_account_required";
    pub const CODE_PLATFORM_API_KEY_EXPIRED: &'static str = "platform_api_key_expired";
    pub const CODE_POSTAL_CODE_INVALID: &'static str = "postal_code_invalid";
    pub const CODE_PROCESSING_ERROR: &'static str = "processing_error";
    pub const CODE_PRODUCT_INACTIVE: &'static str = "product_inactive";
    pub const CODE_PROGRESSIVE_ONBOARDING_LIMIT_EXCEEDED: &'static str = "progressive_onboarding_limit_exceeded";
    pub const CODE_RATE_LIMIT: &'static str = "rate_limit";
    pub const CODE_REFER_TO_CUSTOMER: &'static str = "refer_to_customer";
    pub const CODE_REFUND_DISPUTED_PAYMENT: &'static str = "refund_disputed_payment";
    pub const CODE_REQUEST_BLOCKED: &'static str = "request_blocked";
    pub const CODE_RESOURCE_ALREADY_EXISTS: &'static str = "resource_already_exists";
    pub const CODE_RESOURCE_MISSING: &'static str = "resource_missing";
    pub const CODE_RETURN_INTENT_ALREADY_PROCESSED: &'static str = "return_intent_already_processed";
    pub const CODE_ROUTING_NUMBER_INVALID: &'static str = "routing_number_invalid";
    pub const CODE_SECRET_KEY_REQUIRED: &'static str = "secret_key_required";
    pub const CODE_SEPA_UNSUPPORTED_ACCOUNT: &'static str = "sepa_unsupported_account";
    pub const CODE_SERVICE_PERIOD_COUPON_WITH_METERED_TIERED_ITEM_UNSUPPORTED: &'static str = "service_period_coupon_with_metered_tiered_item_unsupported";
    pub const CODE_SETUP_ATTEMPT_FAILED: &'static str = "setup_attempt_failed";
    pub const CODE_SETUP_INTENT_AUTHENTICATION_FAILURE: &'static str = "setup_intent_authentication_failure";
    pub const CODE_SETUP_INTENT_INVALID_PARAMETER: &'static str = "setup_intent_invalid_parameter";
    pub const CODE_SETUP_INTENT_MANDATE_INVALID: &'static str = "setup_intent_mandate_invalid";
    pub const CODE_SETUP_INTENT_MOBILE_WALLET_UNSUPPORTED: &'static str = "setup_intent_mobile_wallet_unsupported";
    pub const CODE_SETUP_INTENT_SETUP_ATTEMPT_EXPIRED: &'static str = "setup_intent_setup_attempt_expired";
    pub const CODE_SETUP_INTENT_UNEXPECTED_STATE: &'static str = "setup_intent_unexpected_state";
    pub const CODE_SHIPPING_ADDRESS_INVALID: &'static str = "shipping_address_invalid";
    pub const CODE_SHIPPING_CALCULATION_FAILED: &'static str = "shipping_calculation_failed";
    pub const CODE_SIRET_INVALID: &'static str = "siret_invalid";
    pub const CODE_SKU_INACTIVE: &'static str = "sku_inactive";
    pub const CODE_SMART_DISPUTES_NOT_AVAILABLE: &'static str = "smart_disputes_not_available";
    pub const CODE_STATE_UNSUPPORTED: &'static str = "state_unsupported";
    pub const CODE_STATUS_TRANSITION_INVALID: &'static str = "status_transition_invalid";
    pub const CODE_STORER_CAPABILITY_MISSING: &'static str = "storer_capability_missing";
    pub const CODE_STORER_CAPABILITY_NOT_ACTIVE: &'static str = "storer_capability_not_active";
    pub const CODE_STRIPE_TAX_INACTIVE: &'static str = "stripe_tax_inactive";
    pub const CODE_SUBSCRIPTION_UPDATE_TRIAL_AFTER_BILLING_CYCLE_ANCHOR: &'static str = "subscription_update_trial_after_billing_cycle_anchor";
    pub const CODE_TAX_ID_INVALID: &'static str = "tax_id_invalid";
    pub const CODE_TAX_ID_PROHIBITED: &'static str = "tax_id_prohibited";
    pub const CODE_TAXES_CALCULATION_FAILED: &'static str = "taxes_calculation_failed";
    pub const CODE_TERMINAL_LOCATION_COUNTRY_UNSUPPORTED: &'static str = "terminal_location_country_unsupported";
    pub const CODE_TERMINAL_READER_BUSY: &'static str = "terminal_reader_busy";
    pub const CODE_TERMINAL_READER_HARDWARE_FAULT: &'static str = "terminal_reader_hardware_fault";
    pub const CODE_TERMINAL_READER_INVALID_LOCATION_FOR_ACTIVATION: &'static str = "terminal_reader_invalid_location_for_activation";
    pub const CODE_TERMINAL_READER_INVALID_LOCATION_FOR_PAYMENT: &'static str = "terminal_reader_invalid_location_for_payment";
    pub const CODE_TERMINAL_READER_OFFLINE: &'static str = "terminal_reader_offline";
    pub const CODE_TERMINAL_READER_TIMEOUT: &'static str = "terminal_reader_timeout";
    pub const CODE_TESTMODE_CHARGES_ONLY: &'static str = "testmode_charges_only";
    pub const CODE_THREE_D_SECURE_AUTHENTICATION_NOT_SUPPORTED: &'static str = "three_d_secure_authentication_not_supported";
    pub const CODE_THREE_D_SECURE_AUTHENTICATION_UPSTREAM_ERROR: &'static str = "three_d_secure_authentication_upstream_error";
    pub const CODE_TLS_VERSION_UNSUPPORTED: &'static str = "tls_version_unsupported";
    pub const CODE_TOKEN_ALREADY_USED: &'static str = "token_already_used";
    pub const CODE_TOKEN_CARD_NETWORK_INVALID: &'static str = "token_card_network_invalid";
    pub const CODE_TOKEN_IN_USE: &'static str = "token_in_use";
    pub const CODE_TRANSFER_SOURCE_BALANCE_PARAMETERS_MISMATCH: &'static str = "transfer_source_balance_parameters_mismatch";
    pub const CODE_TRANSFERS_NOT_ALLOWED: &'static str = "transfers_not_allowed";
    pub const CODE_URL_INVALID: &'static str = "url_invalid";
}
