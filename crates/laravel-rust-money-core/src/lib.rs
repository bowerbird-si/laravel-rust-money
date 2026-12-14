//! Framework-free exact money and currency values for `Akaunting\Money`.
//!
//! ```
//! use laravel_rust_money_core::{Currency, Money};
//! assert_eq!(Money::from_minor(1234, Currency::usd()).format(), "$12.34");
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod cast;
mod currencies;
mod currency;
mod decimal;
mod error;
mod locale;
mod money;

pub use cast::{CurrencyCastCodec, MoneyCastCodec};
pub use currency::{Currency, CurrencyRegistry};
pub use decimal::{
    Decimal, MAX_INPUT_LEN, PHP_ROUND_HALF_DOWN, PHP_ROUND_HALF_EVEN, PHP_ROUND_HALF_ODD, PHP_ROUND_HALF_UP,
    RoundingMode,
};
pub use error::MoneyError;
pub use laravel_rust_format_core::number::IcuData;
pub use locale::{HumanFormatOptions, LocaleFormatOptions, normalize_locale};
pub use money::{MAX_ALLOCATION_RATIOS, Money};

/// The PHP configuration default `money.defaults.currency`.
pub const DEFAULT_CURRENCY: &str = "USD";

/// The PHP configuration default `money.defaults.convert`.
pub const DEFAULT_CONVERT: bool = false;

// Compact JSON in PHP's default encoding, including escaped slashes and non-ASCII characters.
fn php_json(value: &impl serde::Serialize) -> Result<String, serde_json::Error> {
    use std::fmt::Write as _;

    let json = serde_json::to_string(value)?;
    let mut escaped = String::with_capacity(json.len());
    for character in json.chars() {
        match character {
            '/' => escaped.push_str("\\/"),
            ascii if ascii.is_ascii() => escaped.push(ascii),
            unicode => {
                for unit in unicode.encode_utf16(&mut [0; 2]) {
                    let _ = write!(escaped, "\\u{unit:04x}");
                }
            }
        }
    }
    Ok(escaped)
}

#[cfg(test)]
mod tests;
