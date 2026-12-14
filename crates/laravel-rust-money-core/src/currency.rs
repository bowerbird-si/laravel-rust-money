use std::{collections::BTreeMap, fmt};

use serde::Serialize;
use serde_json::{Number, Value, json};

use crate::{
    Decimal, Money, MoneyError,
    currencies::{BUILT_INS, BuiltinCurrency},
    php_json,
};

/// Currency metadata corresponding to PHP `Akaunting\Money\Currency`.
///
/// ```
/// use laravel_rust_money_core::Currency;
/// assert_eq!(Currency::jod().subunit(), 100);
/// assert_eq!(Currency::jod().precision(), 3);
/// ```
#[derive(Clone, Debug)]
pub struct Currency {
    code: String,
    name: String,
    numeric_code: u16,
    rate: Decimal,
    precision: u8,
    subunit: u32,
    symbol: String,
    symbol_first: bool,
    decimal_mark: String,
    thousands_separator: String,
}

impl Currency {
    /// Looks up a built-in currency as PHP `Currency::__construct()` does.
    ///
    /// For example, `" usd "` resolves to `"USD"`.
    pub fn new(code: &str) -> Result<Self, MoneyError> {
        let code = normalize_code(code)?;
        BUILT_INS
            .binary_search_by_key(&code.as_str(), |entry| entry.0)
            .map(|index| Self::from_builtin(&BUILT_INS[index]))
            .map_err(|_| MoneyError::UnknownCurrency { code })
    }

    /// Builds a validated entry of the kind accepted by PHP `Currency::setCurrencies()`.
    ///
    /// Use a three-letter code such as `"ABC"` and pass `None` for the default rate of one.
    #[allow(clippy::too_many_arguments)]
    pub fn from_definition(
        code: &str,
        name: &str,
        numeric_code: u16,
        rate: Option<Decimal>,
        precision: u8,
        subunit: u32,
        symbol: &str,
        symbol_first: bool,
        decimal_mark: &str,
        thousands_separator: &str,
    ) -> Result<Self, MoneyError> {
        let invalid = |reason: &str| MoneyError::InvalidCurrencyDefinition {
            code: code.chars().take(32).collect(),
            reason: reason.into(),
        };
        let code = normalize_code(code).map_err(|_| invalid("expected three ASCII letters"))?;
        let rate = rate.unwrap_or(Decimal::ONE);
        if name.trim().is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
            return Err(invalid(
                "expected a nonempty name of at most 128 bytes without controls",
            ));
        }
        if numeric_code > 999 || subunit == 0 || precision > Decimal::MAX_SCALE || rate <= Decimal::ZERO {
            return Err(invalid("invalid numeric code, subunit, precision or rate"));
        }
        let valid_affix = |text: &str| {
            text.len() <= 32
                && !text.chars().any(|character| {
                    character.is_ascii_digit()
                        || character.is_control()
                        || matches!(character, '+' | '-')
                        || crate::money::is_unicode_dash_or_minus(character)
                })
        };
        if !valid_affix(symbol)
            || (!symbol.is_empty()
                && (decimal_mark.contains(symbol)
                    || (!thousands_separator.is_empty() && thousands_separator.contains(symbol))))
        {
            return Err(invalid(
                "expected a symbol of at most 32 bytes not contained in separators and without controls, digits, signs or dashes",
            ));
        }
        if decimal_mark.is_empty()
            || !valid_affix(decimal_mark)
            || !valid_affix(thousands_separator)
            || (!thousands_separator.is_empty()
                && (decimal_mark.contains(thousands_separator) || thousands_separator.contains(decimal_mark)))
        {
            return Err(invalid(
                "expected distinct, unambiguous decimal and grouping separators",
            ));
        }
        Ok(Self {
            code,
            name: name.into(),
            numeric_code,
            rate,
            precision,
            subunit,
            symbol: symbol.into(),
            symbol_first,
            decimal_mark: decimal_mark.into(),
            thousands_separator: thousands_separator.into(),
        })
    }

    fn from_builtin(entry: &BuiltinCurrency) -> Self {
        Self {
            code: entry.0.into(),
            name: entry.1.into(),
            numeric_code: entry.2,
            rate: Decimal::ONE,
            precision: entry.3,
            subunit: entry.4,
            symbol: entry.5.into(),
            symbol_first: entry.6,
            decimal_mark: entry.7.into(),
            thousands_separator: entry.8.into(),
        }
    }

    /// The alphabetic code from PHP `Currency::getCurrency()`, such as `"USD"`.
    pub fn currency(&self) -> &str {
        &self.code
    }

    /// The display name from PHP `Currency::getName()`, such as `"US Dollar"`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The numeric code from PHP `Currency::getCode()`, such as `840` for USD.
    pub fn code(&self) -> u16 {
        self.numeric_code
    }

    /// The exact rate from PHP `Currency::getRate()`, defaulting to one.
    pub fn rate(&self) -> Decimal {
        self.rate
    }

    /// The fractional digits from PHP `Currency::getPrecision()`, such as zero for JPY.
    pub fn precision(&self) -> u8 {
        self.precision
    }

    /// Minor units per major unit from PHP `Currency::getSubunit()`, such as five for MGA.
    pub fn subunit(&self) -> u32 {
        self.subunit
    }

    /// The symbol from PHP `Currency::getSymbol()`, such as `"$"` for USD.
    pub fn symbol(&self) -> &str {
        &self.symbol
    }

    /// Whether the symbol leads the number, as in PHP `Currency::isSymbolFirst()`.
    pub fn is_symbol_first(&self) -> bool {
        self.symbol_first
    }

    /// The decimal punctuation from PHP `Currency::getDecimalMark()`, such as `","` for EUR.
    pub fn decimal_mark(&self) -> &str {
        &self.decimal_mark
    }

    /// The grouping separator from PHP `Currency::getThousandsSeparator()`, such as a space for AUD.
    pub fn thousands_separator(&self) -> &str {
        &self.thousands_separator
    }

    /// The leading symbol from PHP `Currency::getPrefix()`, or an empty string.
    pub fn prefix(&self) -> &str {
        if self.symbol_first { &self.symbol } else { "" }
    }

    /// The space-prefixed trailing symbol from PHP `Currency::getSuffix()`, such as `" Fr"`.
    pub fn suffix(&self) -> String {
        if self.symbol_first {
            String::new()
        } else {
            format!(" {}", self.symbol)
        }
    }

    /// Compares the alphabetic codes, as PHP `Currency::equals()` does.
    pub fn equals(&self, other: &Self) -> bool {
        self.code == other.code
    }

    /// Returns PHP `Currency::render()`, such as `"USD (US Dollar)"`.
    pub fn render(&self) -> String {
        self.to_string()
    }

    /// The code-keyed JSON object from PHP `Currency::toArray()`.
    pub fn to_json_value(&self) -> Value {
        json!(self.json_fields())
    }

    /// Encodes the code-keyed object as PHP `Currency::toJson()` does.
    pub fn to_json(&self) -> Result<String, MoneyError> {
        php_json(&self.json_fields()).map_err(|error| MoneyError::Format {
            message: error.to_string(),
        })
    }

    pub(crate) fn json_fields(&self) -> BTreeMap<&str, CurrencyFields<'_>> {
        BTreeMap::from([(
            self.currency(),
            CurrencyFields {
                name: self.name(),
                code: self.code(),
                rate: self.rate().to_json_number(),
                precision: self.precision(),
                subunit: self.subunit(),
                symbol: self.symbol(),
                symbol_first: self.is_symbol_first(),
                decimal_mark: self.decimal_mark(),
                thousands_separator: self.thousands_separator(),
                prefix: self.prefix(),
                suffix: self.suffix(),
            },
        )])
    }
}

#[derive(Serialize)]
pub(crate) struct CurrencyFields<'a> {
    name: &'a str,
    code: u16,
    rate: Number,
    precision: u8,
    subunit: u32,
    symbol: &'a str,
    symbol_first: bool,
    decimal_mark: &'a str,
    thousands_separator: &'a str,
    prefix: &'a str,
    suffix: String,
}

impl fmt::Display for Currency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({})", self.code, self.name)
    }
}

pub(crate) fn normalize_code(code: &str) -> Result<String, MoneyError> {
    let code = code.trim();
    if code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err(MoneyError::UnknownCurrency {
            code: code.chars().take(32).collect::<String>().to_ascii_uppercase(),
        });
    }
    Ok(code.to_ascii_uppercase())
}

/// A caller-owned equivalent of PHP's `Currency::getCurrencies()` table.
///
/// ```
/// use laravel_rust_money_core::CurrencyRegistry;
/// let currencies = CurrencyRegistry::default();
/// assert!(currencies.contains_case_insensitive("usd"));
/// ```
#[derive(Clone, Debug)]
pub struct CurrencyRegistry {
    currencies: BTreeMap<String, Currency>,
}

impl Default for CurrencyRegistry {
    fn default() -> Self {
        Self::from_currencies(BUILT_INS.iter().map(Currency::from_builtin))
    }
}

impl CurrencyRegistry {
    /// Creates an empty table, equivalent to PHP `Currency::setCurrencies([])`.
    pub const fn empty() -> Self {
        Self {
            currencies: BTreeMap::new(),
        }
    }

    /// Builds a scoped table in place of PHP's global `Currency::setCurrencies()`.
    ///
    /// If a code occurs more than once, the last entry wins.
    pub fn from_currencies(currencies: impl IntoIterator<Item = Currency>) -> Self {
        Self {
            currencies: currencies
                .into_iter()
                .map(|currency| (currency.code.clone(), currency))
                .collect(),
        }
    }

    /// Inserts a definition in this registry, returning the old entry for the same code.
    pub fn insert(&mut self, currency: Currency) -> Option<Currency> {
        self.currencies.insert(currency.code.clone(), currency)
    }

    /// Looks up a trimmed, case-insensitive code like PHP `Currency::__construct()`.
    pub fn get(&self, code: &str) -> Result<&Currency, MoneyError> {
        let code = normalize_code(code)?;
        self.currencies
            .get(&code)
            .ok_or(MoneyError::UnknownCurrency { code })
    }

    /// Implements the PHP `currency_code` rule for strings. For example, `"usd"` fails.
    pub fn contains_case_sensitive(&self, code: &str) -> bool {
        self.currencies.contains_key(code)
    }

    /// Implements PHP `CurrencyRule` for strings. For example, `"usd"` passes.
    pub fn contains_case_insensitive(&self, code: &str) -> bool {
        code.len() == 3 && self.currencies.contains_key(&code.to_ascii_uppercase())
    }

    /// Iterates codes in alphabetic order, like the keys of PHP `Currency::getCurrencies()`.
    pub fn codes(&self) -> impl ExactSizeIterator<Item = &str> {
        self.currencies.keys().map(String::as_str)
    }

    /// Returns the number of entries, like counting PHP `Currency::getCurrencies()`.
    pub fn len(&self) -> usize {
        self.currencies.len()
    }

    /// Whether the registry contains no currency definitions.
    pub fn is_empty(&self) -> bool {
        self.currencies.is_empty()
    }

    /// Constructs money from a registered code, like PHP's `money()` helper.
    pub fn money(&self, code: &str, amount: impl Into<Decimal>, convert: bool) -> Result<Money, MoneyError> {
        Money::with_convert(amount, self.get(code)?.clone(), convert)
    }
}

macro_rules! currency_factories {
    ($($method:ident => $code:literal),+ $(,)?) => {
        impl Currency {
            $(
                #[doc = concat!("Returns the built-in currency, like PHP `Currency::", $code, "()`.")]
                pub fn $method() -> Self {
                    match Self::new($code) {
                        Ok(currency) => currency,
                        Err(_) => unreachable!("built-in factory code is in the currency table"),
                    }
                }
            )+
        }

        impl Money {
            $(
                #[doc = concat!("Creates a value like PHP `Money::", $code, "($amount, $convert)`.")]
                pub fn $method(amount: impl Into<Decimal>, convert: bool) -> Result<Self, MoneyError> {
                    Self::with_convert(amount, Currency::$method(), convert)
                }
            )+
        }
    };
}

currency_factories!(
    usd => "USD", eur => "EUR", gbp => "GBP", jpy => "JPY", chf => "CHF", cad => "CAD",
    aud => "AUD", cny => "CNY", inr => "INR", brl => "BRL", try_lira => "TRY", kwd => "KWD",
    jod => "JOD", mga => "MGA", cdf => "CDF", bhd => "BHD", mro => "MRO", mru => "MRU",
    nzd => "NZD", krw => "KRW", mxn => "MXN", sgd => "SGD", hkd => "HKD", zar => "ZAR",
);
