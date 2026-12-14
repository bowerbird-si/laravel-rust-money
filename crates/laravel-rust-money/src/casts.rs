//! Cast codecs check the 4,096-byte limit at the borrowed `&str` boundary before
//! parsing the cast JSON or amount. Streaming JSON and SQL drivers may buffer
//! input first, up to the application's request body or column size limit.

use std::{fmt, sync::LazyLock};

use laravel::context::Context;
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{Error, Visitor},
};
use serde_json::value::RawValue;

use crate::{Currency, CurrencyCastCodec, CurrencyRegistry, Money, MoneyCastCodec, MoneyConfig, MoneyError};

/// PHP's `Akaunting\Money\Casts\MoneyCast` for JSON objects stored in a text column.
///
/// ```
/// use laravel_rust_money::MoneyCast;
/// let cast = MoneyCast::from_stored(r#"{"amount":500,"currency":"USD"}"#)?;
/// assert_eq!(cast.as_money().format(), "$5.00");
/// # Ok::<(), laravel_rust_money::MoneyError>(())
/// ```
#[derive(Clone, Debug)]
pub struct MoneyCast(Money);

impl MoneyCast {
    /// Wraps a money value for PHP `MoneyCast::set()`, for example `Money::from_minor(500, Currency::usd())`.
    ///
    /// ```compile_fail
    /// laravel_rust_money::MoneyCast::new(1000);
    /// ```
    #[must_use]
    pub const fn new(money: Money) -> Self {
        Self(money)
    }

    /// Takes the money value returned by PHP `MoneyCast::get()`, for example to perform arithmetic.
    #[must_use]
    pub fn into_inner(self) -> Money {
        self.0
    }

    /// Borrows the value returned by PHP `MoneyCast::get()`, for example to format it.
    #[must_use]
    pub const fn as_money(&self) -> &Money {
        &self.0
    }

    /// Reads PHP `MoneyCast::get()` JSON, such as `{"amount":500,"currency":"USD"}`.
    /// Uses the application's registry when available and the built-in registry otherwise.
    pub fn from_stored(value: &str) -> Result<Self, MoneyError> {
        with_cast_registry(|registry| Self::from_stored_with(value, registry))
    }

    /// Reads PHP `MoneyCast::get()` JSON using an explicit registry, for example for a custom currency.
    pub fn from_stored_with(value: &str, registry: &CurrencyRegistry) -> Result<Self, MoneyError> {
        MoneyCastCodec::decode(value, registry).map(Self::new)
    }

    /// Writes PHP `MoneyCast::set()` JSON, such as `{"amount":500,"currency":"USD"}`.
    pub fn to_stored(&self) -> Result<String, MoneyError> {
        MoneyCastCodec::encode(&self.0)
    }
}

impl Serialize for MoneyCast {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let json = self.to_stored().map_err(serde::ser::Error::custom)?;
        RawValue::from_string(json)
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MoneyCast {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // RawValue retains the original JSON for strict decoding, including duplicate keys.
        // Note: serde deserialization materializes Box<RawValue> before the 4,096-byte check;
        // callers who already hold a `&str` can use `MoneyCast::from_stored` to reject oversized
        // payloads before parsing.
        let json = Box::<RawValue>::deserialize(deserializer)?;
        Self::from_stored(json.get()).map_err(serde::de::Error::custom)
    }
}

/// PHP's `Akaunting\Money\Casts\CurrencyCast` for alphabetic codes stored in a text column.
///
/// ```
/// use laravel_rust_money::CurrencyCast;
/// assert_eq!(CurrencyCast::from_stored("usd")?.to_stored(), "USD");
/// # Ok::<(), laravel_rust_money::MoneyError>(())
/// ```
#[derive(Clone, Debug)]
pub struct CurrencyCast(Currency);

impl CurrencyCast {
    /// Wraps a currency for PHP `CurrencyCast::set()`, for example `Currency::usd()`.
    ///
    /// ```compile_fail
    /// laravel_rust_money::CurrencyCast::new("USD");
    /// ```
    #[must_use]
    pub const fn new(currency: Currency) -> Self {
        Self(currency)
    }

    /// Takes the value returned by PHP `CurrencyCast::get()`, for example to construct a money value.
    #[must_use]
    pub fn into_inner(self) -> Currency {
        self.0
    }

    /// Borrows the value returned by PHP `CurrencyCast::get()`, for example to read its symbol.
    #[must_use]
    pub const fn as_currency(&self) -> &Currency {
        &self.0
    }

    /// Reads a stored code as PHP `CurrencyCast::get()` does, for example `"usd"`.
    /// Uses the application's registry when available and the built-in registry otherwise.
    pub fn from_stored(value: &str) -> Result<Self, MoneyError> {
        with_cast_registry(|registry| Self::from_stored_with(value, registry))
    }

    /// Reads a PHP `CurrencyCast::get()` code using an explicit registry, for example `"ABC"`.
    pub fn from_stored_with(value: &str, registry: &CurrencyRegistry) -> Result<Self, MoneyError> {
        CurrencyCastCodec::decode(value, registry).map(Self::new)
    }

    /// Returns the canonical code as PHP `CurrencyCast::set()` does, for example `"USD"`.
    #[must_use]
    pub fn to_stored(&self) -> &str {
        CurrencyCastCodec::encode(&self.0)
    }
}

impl Serialize for CurrencyCast {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.to_stored())
    }
}

impl<'de> Deserialize<'de> for CurrencyCast {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CurrencyVisitor;

        impl Visitor<'_> for CurrencyVisitor {
            type Value = CurrencyCast;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a currency code string")
            }

            fn visit_str<E: Error>(self, code: &str) -> Result<Self::Value, E> {
                CurrencyCast::from_stored(code).map_err(E::custom)
            }
        }

        deserializer.deserialize_str(CurrencyVisitor)
    }
}

fn with_cast_registry<T>(read: impl FnOnce(&CurrencyRegistry) -> T) -> T {
    static BUILT_INS: LazyLock<CurrencyRegistry> = LazyLock::new(CurrencyRegistry::default);
    if Context::current().is_some()
        && let Some(config) = laravel::config().get::<MoneyConfig>()
    {
        return read(&config.currencies);
    }
    read(&BUILT_INS)
}

#[cfg(any(
    feature = "database-mysql",
    feature = "database-postgres",
    feature = "database-sqlite"
))]
mod database {
    use std::borrow::Cow;

    use laravel::db::{Decode, Row, Value};

    use super::{CurrencyCast, MoneyCast};

    impl Decode for MoneyCast {
        fn decode(row: &Row, index: usize) -> laravel::Result<Self> {
            Ok(Self::from_stored(&String::decode(row, index)?)?)
        }
    }

    impl From<&MoneyCast> for Value<'_> {
        fn from(cast: &MoneyCast) -> Self {
            match cast.to_stored() {
                Ok(text) => Value::Text(Some(Cow::Owned(text))),
                // The codec writes a finite decimal and an ASCII currency code to an in-memory string.
                Err(error) => unreachable!("a validated money value is JSON-encodable: {error}"),
            }
        }
    }

    impl From<MoneyCast> for Value<'static> {
        fn from(cast: MoneyCast) -> Self {
            <Self as From<&MoneyCast>>::from(&cast)
        }
    }

    impl Decode for CurrencyCast {
        fn decode(row: &Row, index: usize) -> laravel::Result<Self> {
            Ok(Self::from_stored(&String::decode(row, index)?)?)
        }
    }

    impl<'a> From<&'a CurrencyCast> for Value<'a> {
        fn from(cast: &'a CurrencyCast) -> Self {
            Self::Text(Some(Cow::Borrowed(cast.to_stored())))
        }
    }

    impl From<CurrencyCast> for Value<'static> {
        fn from(cast: CurrencyCast) -> Self {
            Self::Text(Some(Cow::Owned(cast.to_stored().to_owned())))
        }
    }
}
