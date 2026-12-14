//! Exact money values for Laravel for Rust, ported from `akaunting/laravel-money`.
//!
//! Register [MoneyServiceProvider] to use application settings, casts and validation.
//! With the `oxblade` feature, the provider also registers Blade extensions.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(feature = "oxblade")]
pub mod blade;
mod casts;
mod config;
mod provider;
mod rules;
mod service;

pub use casts::{CurrencyCast, MoneyCast};
pub use config::MoneyConfig;
pub use laravel_rust_money_core as core;
pub use laravel_rust_money_core::{
    Currency, CurrencyCastCodec, CurrencyRegistry, DEFAULT_CONVERT, DEFAULT_CURRENCY, Decimal,
    HumanFormatOptions, IcuData, LocaleFormatOptions, Money, MoneyCastCodec, MoneyError, PHP_ROUND_HALF_DOWN,
    PHP_ROUND_HALF_EVEN, PHP_ROUND_HALF_ODD, PHP_ROUND_HALF_UP, RoundingMode, normalize_locale,
};
pub use provider::MoneyServiceProvider;
pub use rules::{CurrencyCode, CurrencyRule};
pub use service::MoneyManager;

/// PHP's `money()` helper using the application's configuration.
///
/// Call inside the Laravel application, for example `money(500, Some("USD"), None)`.
pub fn money(
    amount: impl Into<Decimal>,
    currency: Option<&str>,
    convert: Option<bool>,
) -> Result<Money, MoneyError> {
    service::money(
        laravel::config().section::<MoneyConfig>(),
        amount,
        currency,
        convert,
    )
}

/// PHP's `money()` helper for text input, using the application's configuration.
///
/// Call inside the Laravel application, for example `parse_money("$5.00", Some("USD"), Some(true))`.
pub fn parse_money(input: &str, currency: Option<&str>, convert: Option<bool>) -> Result<Money, MoneyError> {
    service::parse_money(
        laravel::config().section::<MoneyConfig>(),
        input,
        currency,
        convert,
    )
}

/// PHP's `currency()` helper using the application's registry.
///
/// Call inside the Laravel application, for example `currency(None)` for the default currency.
pub fn currency(code: Option<&str>) -> Result<Currency, MoneyError> {
    service::currency(laravel::config().section::<MoneyConfig>(), code)
}

/// Returns the crate version, for example `"0.1.0"`.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
