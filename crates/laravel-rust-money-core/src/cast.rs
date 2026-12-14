use serde::{Deserialize, Serialize};
use serde_json::{Number, value::RawValue};

use crate::{Currency, CurrencyRegistry, Decimal, Money, MoneyError, php_json};

const MAX_CAST_BYTES: usize = 4096;

/// Framework-free codec for PHP `Akaunting\Money\Casts\MoneyCast`.
///
/// ```
/// use laravel_rust_money_core::{Currency, Money, MoneyCastCodec};
/// let money = Money::from_minor(1200, Currency::usd());
/// assert_eq!(MoneyCastCodec::encode(&money).as_deref().ok(), Some(r#"{"amount":1200,"currency":"USD"}"#));
/// ```
pub struct MoneyCastCodec;

impl MoneyCastCodec {
    /// Writes the exact minor amount and alphabetic code as PHP `MoneyCast::set()` does.
    ///
    /// ```compile_fail
    /// use laravel_rust_money_core::MoneyCastCodec;
    /// MoneyCastCodec::encode(&1000);
    /// ```
    pub fn encode(money: &Money) -> Result<String, MoneyError> {
        #[derive(Serialize)]
        struct Payload<'a> {
            amount: Number,
            currency: &'a str,
        }

        php_json(&Payload {
            amount: money.amount().to_json_number(),
            currency: money.currency().currency(),
        })
        .map_err(|error| invalid_payload(error.to_string()))
    }

    /// Reads a bounded JSON object as PHP `MoneyCast::get()` does.
    ///
    /// The object must have exactly an `amount` number or string and a `currency` string.
    pub fn decode(raw: &str, registry: &CurrencyRegistry) -> Result<Money, MoneyError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Payload<'a> {
            #[serde(borrow)]
            amount: &'a RawValue,
            currency: String,
        }

        if raw.len() > MAX_CAST_BYTES {
            return Err(invalid_payload("payload exceeds 4096 bytes"));
        }
        if !raw.trim_start().starts_with('{') {
            return Err(invalid_payload("expected a JSON object"));
        }
        let payload: Payload<'_> =
            serde_json::from_str(raw).map_err(|error| invalid_payload(error.to_string()))?;
        let currency = CurrencyCastCodec::decode(&payload.currency, registry)?;
        let amount = payload.amount.get();
        match amount.as_bytes().first() {
            Some(b'"') => {
                let input: String =
                    serde_json::from_str(amount).map_err(|error| invalid_payload(error.to_string()))?;
                Money::parse(&input, currency, false)
            }
            Some(b'-' | b'0'..=b'9') => Money::from_amount(Decimal::parse_json_number(amount)?, currency),
            _ => Err(invalid_payload("amount must be a number or a string")),
        }
    }
}

/// Framework-free codec for PHP `Akaunting\Money\Casts\CurrencyCast`.
pub struct CurrencyCastCodec;

impl CurrencyCastCodec {
    /// Returns the alphabetic code as PHP `CurrencyCast::set()` does, for example `"USD"`.
    ///
    /// ```compile_fail
    /// use laravel_rust_money_core::CurrencyCastCodec;
    /// CurrencyCastCodec::encode("USD");
    /// ```
    pub fn encode(currency: &Currency) -> &str {
        currency.currency()
    }

    /// Looks up a code as PHP `CurrencyCast::get()` does, for example `"usd"`.
    pub fn decode(raw: &str, registry: &CurrencyRegistry) -> Result<Currency, MoneyError> {
        if raw.len() > MAX_CAST_BYTES {
            return Err(invalid_payload("currency code exceeds 4096 bytes"));
        }
        if raw.chars().any(char::is_control) {
            return Err(invalid_payload("currency code contains control characters"));
        }
        registry.get(raw).cloned()
    }
}

fn invalid_payload(reason: impl Into<String>) -> MoneyError {
    MoneyError::InvalidCastPayload {
        reason: reason.into(),
    }
}
