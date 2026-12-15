use laravel::validation::{Field, InputValue, Rule, RuleError, ValidationRule};

use crate::{CurrencyRegistry, MoneyManager};

/// Case-insensitive PHP `Akaunting\Money\Rules\CurrencyRule`, accepting strings such as `"usd"`.
///
/// ```
/// use laravel::validation::Rules;
/// use laravel_rust_money::CurrencyRule;
/// let _rules = Rules::new().field("currency", [CurrencyRule::new().message("Unknown :attribute.")]);
/// ```
#[derive(Clone, Debug, Default)]
pub struct CurrencyRule {
    registry: Option<CurrencyRegistry>,
    message: Option<String>,
}

impl CurrencyRule {
    /// Creates PHP's `CurrencyRule` using the active money manager, for example in an input rule list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Uses an explicit registry for PHP's `CurrencyRule`, for example in a standalone validator.
    #[must_use]
    pub fn with_registry(registry: CurrencyRegistry) -> Self {
        Self {
            registry: Some(registry),
            ..Self::default()
        }
    }

    /// Sets the PHP `CurrencyRule::message()` template, for example `"Unknown :attribute."`.
    #[must_use]
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Creates a Laravel rule with a custom PHP `CurrencyRule::message()` template.
    /// For example, use `CurrencyRule::new().message("Unknown :attribute.")`.
    #[must_use]
    pub fn message(self, message: impl Into<String>) -> Rule {
        Rule::from(self).message(message)
    }
}

impl From<CurrencyRule> for Rule {
    fn from(rule: CurrencyRule) -> Self {
        Self::custom(rule)
    }
}

impl ValidationRule for CurrencyRule {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let reject = || field.reject(self.message.as_deref().unwrap_or("money.invalid-currency"));
        let Some(code) = field.value.and_then(InputValue::as_str) else {
            return Err(reject());
        };
        let valid = match &self.registry {
            Some(registry) => registry.contains_case_insensitive(code),
            None => laravel::resolve::<MoneyManager>()
                .await?
                .registry()
                .contains_case_insensitive(code),
        };
        valid.then_some(()).ok_or_else(reject)
    }
}

/// Case-sensitive PHP `currency_code` rule, accepting strings such as `"USD"`.
///
/// ```
/// use laravel::validation::{Rule, Rules};
/// use laravel_rust_money::CurrencyCode;
/// let _rules = Rules::new().field("currency", [Rule::from(CurrencyCode::new())]);
/// ```
#[derive(Clone, Debug, Default)]
pub struct CurrencyCode {
    registry: Option<CurrencyRegistry>,
    message: Option<String>,
}

impl CurrencyCode {
    /// Creates PHP's `currency_code` rule for the active registry, for example for an ISO code field.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Uses an explicit registry for PHP's `currency_code` rule, for example in a standalone validator.
    #[must_use]
    pub fn with_registry(registry: CurrencyRegistry) -> Self {
        Self {
            registry: Some(registry),
            ..Self::default()
        }
    }

    /// Sets the PHP `currency_code` failure template, for example `"Use an uppercase :attribute."`.
    #[must_use]
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Creates a Laravel rule with a custom PHP `currency_code` failure message.
    /// For example, use `CurrencyCode::new().message("Use an uppercase :attribute.")`.
    #[must_use]
    pub fn message(self, message: impl Into<String>) -> Rule {
        Rule::from(self).message(message)
    }
}

impl From<CurrencyCode> for Rule {
    fn from(rule: CurrencyCode) -> Self {
        Self::custom(rule)
    }
}

impl ValidationRule for CurrencyCode {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let reject = || {
            field.reject(
                self.message
                    .as_deref()
                    .unwrap_or("validation.custom.invalid_currency"),
            )
        };
        let Some(code) = field.value.and_then(InputValue::as_str) else {
            return Err(reject());
        };
        let valid = match &self.registry {
            Some(registry) => registry.contains_case_sensitive(code),
            None => laravel::resolve::<MoneyManager>()
                .await?
                .registry()
                .contains_case_sensitive(code),
        };
        valid.then_some(()).ok_or_else(reject)
    }
}
