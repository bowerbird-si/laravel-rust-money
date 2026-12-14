use std::{cmp::Ordering, collections::BTreeMap, fmt};

use num_bigint::{BigInt, Sign};
use serde::Serialize;
use serde_json::{Number, Value, json};

use crate::{
    Currency, Decimal, MAX_INPUT_LEN, MoneyError, RoundingMode, currency::CurrencyFields,
    decimal::input_too_long, php_json,
};

/// Maximum ratio count accepted by PHP `Money::allocate()` in this port.
pub const MAX_ALLOCATION_RATIOS: usize = 10_000;

/// An immutable exact monetary amount corresponding to PHP `Akaunting\Money\Money`.
///
/// ```
/// use laravel_rust_money_core::{Currency, Money};
/// let money = Money::from_minor(1234, Currency::usd());
/// assert_eq!(money.amount().to_string(), "1234");
/// assert_eq!(money.value().to_string(), "12.34");
/// ```
#[derive(Clone, Debug)]
pub struct Money {
    amount: Decimal,
    rounded_amount: Decimal,
    value: Decimal,
    currency: Currency,
}

impl Money {
    /// Constructs minor units like PHP `new Money($amount, $currency)`.
    pub fn new(amount: impl Into<Decimal>, currency: Currency) -> Result<Self, MoneyError> {
        Self::with_convert(amount, currency, false)
    }

    /// Constructs an integral minor amount like PHP `new Money(1234, $currency)`.
    pub fn from_minor(amount: i64, currency: Currency) -> Self {
        match Self::from_amount(amount.into(), currency) {
            Ok(money) => money,
            Err(_) => unreachable!("an i64 fits at every supported currency precision"),
        }
    }

    /// Converts major units to minor units like PHP `new Money($amount, $currency, true)`.
    pub fn from_major(amount: impl Into<Decimal>, currency: Currency) -> Result<Self, MoneyError> {
        Self::with_convert(amount, currency, true)
    }

    /// Constructs money with PHP's `$convert` constructor flag.
    pub fn with_convert(
        amount: impl Into<Decimal>,
        currency: Currency,
        convert: bool,
    ) -> Result<Self, MoneyError> {
        let factor = if convert {
            currency.subunit().into()
        } else {
            Decimal::ONE
        };
        let amount = amount
            .into()
            .mul_rounded(factor, currency.precision(), RoundingMode::HalfUp)?;
        Self::from_amount(amount, currency)
    }

    /// Parses text as PHP `Money::parseAmountFromString()`, for example `"$1,234.56"`.
    ///
    /// Accepts one leading ASCII sign and one currency symbol at either end.
    /// Input is limited to 128 bytes. Controls, Unicode dash and minus characters
    /// (Unicode `Pd`, soft hyphen, minus, superscript/subscript/heavy minus), and
    /// ASCII accounting parentheses are rejected. Like PHP, this parser skips other
    /// printable text. Use `Decimal::from_str` when the entire input must be a plain number.
    pub fn parse(input: &str, currency: Currency, convert: bool) -> Result<Self, MoneyError> {
        if input.len() > MAX_INPUT_LEN {
            return Err(input_too_long());
        }
        let invalid = || MoneyError::InvalidAmount { input: input.into() };
        if input.chars().any(|character| {
            character.is_control() || matches!(character, '(' | ')') || is_unicode_dash_or_minus(character)
        }) {
            return Err(invalid());
        }

        let trim = |character: char| character.is_ascii_whitespace();
        let symbol = currency.symbol();
        let mut rest = input.trim_matches(trim);
        let mut digits = String::with_capacity(rest.len());
        let signed = if let Some(sign @ ('+' | '-')) = rest.chars().next() {
            digits.push(sign);
            rest = rest[1..].trim_start_matches(trim);
            true
        } else {
            false
        };
        if !symbol.is_empty() {
            if let Some(after_symbol) = rest.strip_prefix(symbol) {
                rest = after_symbol.trim_start_matches(trim);
                if !signed && let Some(sign @ ('+' | '-')) = rest.chars().next() {
                    digits.push(sign);
                    rest = &rest[1..];
                }
            } else if let Some(before_symbol) = rest.strip_suffix(symbol) {
                rest = before_symbol.trim_end_matches(trim);
            }
            if rest.contains(symbol) {
                return Err(invalid());
            }
        }

        while let Some(character) = rest.chars().next() {
            if matches!(character, '+' | '-') {
                return Err(invalid());
            }
            if let Some(after_mark) = rest.strip_prefix(currency.decimal_mark()) {
                digits.push('.');
                rest = after_mark;
                continue;
            }
            if !currency.thousands_separator().is_empty()
                && let Some(after_separator) = rest.strip_prefix(currency.thousands_separator())
            {
                rest = after_separator;
                continue;
            }
            if character.is_ascii_digit() {
                digits.push(character);
            }
            rest = &rest[character.len_utf8()..];
        }

        let amount = digits.parse::<Decimal>().map_err(|error| match error {
            MoneyError::InvalidAmount { .. } => invalid(),
            error => error,
        })?;
        Self::with_convert(amount, currency, convert)
    }

    /// Copies the exact source amount, like PHP `new Money($otherMoney, $currency, $convert)`.
    pub fn from_money(other: &Self, currency: Currency, convert: bool) -> Result<Self, MoneyError> {
        let amount = if convert {
            other.amount.checked_mul(currency.subunit().into())?
        } else {
            other.amount
        };
        Self::from_amount(amount, currency)
    }

    /// Invokes a typed closure like PHP `new Money(fn () => 100, $currency)`.
    pub fn from_fn<T: Into<Decimal>>(
        amount: impl FnOnce() -> T,
        currency: Currency,
        convert: bool,
    ) -> Result<Self, MoneyError> {
        Self::with_convert(amount(), currency, convert)
    }

    /// Looks up a built-in currency and constructs money, like PHP's `money()` helper.
    ///
    /// A currency factory requires an amount at compile time.
    ///
    /// ```compile_fail
    /// use laravel_rust_money_core::Money;
    /// Money::usd();
    /// ```
    pub fn of(code: &str, amount: impl Into<Decimal>, convert: bool) -> Result<Self, MoneyError> {
        Self::with_convert(amount, Currency::new(code)?, convert)
    }

    pub(crate) fn from_amount(amount: Decimal, currency: Currency) -> Result<Self, MoneyError> {
        let precision = currency.precision();
        let rounded_amount = amount.round(precision, RoundingMode::HalfUp)?;
        let value = amount.checked_div_rounded(currency.subunit().into(), precision, RoundingMode::HalfUp)?;
        Ok(Self {
            amount,
            rounded_amount,
            value,
            currency,
        })
    }

    /// The exact stored minor amount from PHP `Money::getAmount()`.
    pub fn amount(&self) -> Decimal {
        self.amount
    }

    /// The minor amount rounded to the currency precision, as in PHP `Money::getRoundedAmount()`.
    pub fn rounded_amount(&self) -> Decimal {
        self.rounded_amount
    }

    /// The rounded major-unit value from PHP `Money::getValue()`.
    pub fn value(&self) -> Decimal {
        self.value
    }

    /// The currency metadata from PHP `Money::getCurrency()`.
    pub fn currency(&self) -> &Currency {
        &self.currency
    }

    /// Checks currency codes as PHP `Money::isSameCurrency()` does.
    pub fn is_same_currency(&self, other: &Self) -> bool {
        self.currency.equals(&other.currency)
    }

    /// Tests for exact zero, as in PHP `Money::isZero()`.
    pub fn is_zero(&self) -> bool {
        self.amount == Decimal::ZERO
    }

    /// Tests for a positive amount, as in PHP `Money::isPositive()`.
    pub fn is_positive(&self) -> bool {
        self.amount > Decimal::ZERO
    }

    /// Tests for a negative amount, as in PHP `Money::isNegative()`.
    pub fn is_negative(&self) -> bool {
        self.amount < Decimal::ZERO
    }

    fn check_currency(&self, other: &Self) -> Result<(), MoneyError> {
        if self.is_same_currency(other) {
            Ok(())
        } else {
            Err(MoneyError::CurrencyMismatch {
                left: self.currency.currency().into(),
                right: other.currency.currency().into(),
            })
        }
    }

    /// Returns `-1`, `0` or `1` for like currencies, as PHP `Money::compare()` does.
    pub fn compare(&self, other: &Self) -> Result<i8, MoneyError> {
        self.check_currency(other)?;
        Ok(match self.amount.cmp(&other.amount) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        })
    }

    /// Checks equality like PHP `Money::equals()`, returning an error for different codes.
    pub fn equals(&self, other: &Self) -> Result<bool, MoneyError> {
        Ok(self.compare(other)? == 0)
    }

    /// Compares amounts like PHP `Money::greaterThan()`.
    pub fn greater_than(&self, other: &Self) -> Result<bool, MoneyError> {
        Ok(self.compare(other)? > 0)
    }

    /// Compares amounts like PHP `Money::greaterThanOrEqual()`.
    pub fn greater_than_or_equal(&self, other: &Self) -> Result<bool, MoneyError> {
        Ok(self.compare(other)? >= 0)
    }

    /// Compares amounts like PHP `Money::lessThan()`.
    pub fn less_than(&self, other: &Self) -> Result<bool, MoneyError> {
        Ok(self.compare(other)? < 0)
    }

    /// Compares amounts like PHP `Money::lessThanOrEqual()`.
    pub fn less_than_or_equal(&self, other: &Self) -> Result<bool, MoneyError> {
        Ok(self.compare(other)? <= 0)
    }

    /// Adds two like currencies with PHP `Money::add()` and its default half-up mode.
    pub fn add(&self, other: &Self) -> Result<Self, MoneyError> {
        self.add_with(other, RoundingMode::HalfUp)
    }

    /// Adds two like currencies with the explicit PHP `Money::add()` rounding mode.
    pub fn add_with(&self, other: &Self, mode: RoundingMode) -> Result<Self, MoneyError> {
        self.check_currency(other)?;
        self.add_amount(other.amount, mode)
    }

    /// Adds minor units and rounds like PHP `Money::add($number, $roundingMode)`.
    pub fn add_amount(&self, amount: impl Into<Decimal>, mode: RoundingMode) -> Result<Self, MoneyError> {
        self.change_amount(amount.into(), false, mode)
    }

    /// Subtracts two like currencies with PHP `Money::subtract()` and its default half-up mode.
    pub fn subtract(&self, other: &Self) -> Result<Self, MoneyError> {
        self.subtract_with(other, RoundingMode::HalfUp)
    }

    /// Subtracts two like currencies with the explicit PHP `Money::subtract()` rounding mode.
    pub fn subtract_with(&self, other: &Self, mode: RoundingMode) -> Result<Self, MoneyError> {
        self.check_currency(other)?;
        self.subtract_amount(other.amount, mode)
    }

    /// Subtracts minor units and rounds like PHP `Money::subtract($number, $roundingMode)`.
    pub fn subtract_amount(
        &self,
        amount: impl Into<Decimal>,
        mode: RoundingMode,
    ) -> Result<Self, MoneyError> {
        self.change_amount(amount.into(), true, mode)
    }

    fn change_amount(&self, amount: Decimal, subtract: bool, mode: RoundingMode) -> Result<Self, MoneyError> {
        let amount = self
            .amount
            .add_sub_rounded(amount, subtract, self.currency.precision(), mode)?;
        Self::from_amount(amount, self.currency.clone())
    }

    /// Multiplies with the default half-up mode of PHP `Money::multiply()`.
    pub fn multiply(&self, factor: impl Into<Decimal>) -> Result<Self, MoneyError> {
        self.multiply_with(factor, RoundingMode::HalfUp)
    }

    /// Multiplies with the explicit rounding mode of PHP `Money::multiply()`.
    pub fn multiply_with(&self, factor: impl Into<Decimal>, mode: RoundingMode) -> Result<Self, MoneyError> {
        self.convert_with(self.currency.clone(), factor, mode)
    }

    /// Divides with the default half-up mode of PHP `Money::divide()`.
    pub fn divide(&self, divisor: impl Into<Decimal>) -> Result<Self, MoneyError> {
        self.divide_with(divisor, RoundingMode::HalfUp)
    }

    /// Divides with the explicit rounding mode of PHP `Money::divide()`.
    pub fn divide_with(&self, divisor: impl Into<Decimal>, mode: RoundingMode) -> Result<Self, MoneyError> {
        let amount = self
            .amount
            .checked_div_rounded(divisor.into(), self.currency.precision(), mode)?;
        Self::from_amount(amount, self.currency.clone())
    }

    /// Multiplies by the supplied ratio as PHP `Money::convert()` does, rounding at target precision.
    pub fn convert(&self, currency: Currency, ratio: impl Into<Decimal>) -> Result<Self, MoneyError> {
        self.convert_with(currency, ratio, RoundingMode::HalfUp)
    }

    /// Converts with the explicit rounding mode of PHP `Money::convert()`.
    pub fn convert_with(
        &self,
        currency: Currency,
        ratio: impl Into<Decimal>,
        mode: RoundingMode,
    ) -> Result<Self, MoneyError> {
        let amount = self
            .amount
            .mul_rounded(ratio.into(), currency.precision(), mode)?;
        Self::from_amount(amount, currency)
    }

    /// Rounds an amount at this currency's precision, as PHP `Money::round()` does.
    pub fn round_amount(
        &self,
        amount: impl Into<Decimal>,
        mode: RoundingMode,
    ) -> Result<Decimal, MoneyError> {
        amount.into().round(self.currency.precision(), mode)
    }

    /// Allocates exact minor units using PHP `Money::allocate()` and its input-order remainder rule.
    ///
    /// Allocating 100 across `[1, 1, 1]` yields `[34, 33, 33]`. Zero weights receive
    /// zero, and negative weights are rejected.
    pub fn allocate(&self, ratios: &[Decimal]) -> Result<Vec<Self>, MoneyError> {
        validate_ratio_count(ratios.len())?;
        if ratios.iter().any(|ratio| *ratio < Decimal::ZERO) {
            return Err(MoneyError::InvalidAllocationRatios {
                reason: "ratios must not be negative",
            });
        }

        let scale = Decimal::MAX_SCALE;
        let ratios: Vec<_> = ratios.iter().map(|ratio| ratio.scaled(scale)).collect();
        let denominator: BigInt = ratios.iter().sum();
        if denominator.sign() == Sign::NoSign {
            return Err(MoneyError::InvalidAllocationRatios {
                reason: "ratios sum to zero",
            });
        }

        let shares = ratios
            .iter()
            .map(|ratio| self.amount.mul_div_floor_wide(ratio, &denominator))
            .collect::<Result<Vec<_>, _>>()?;
        let unit = Decimal::ONE.scaled(scale);
        let mut remainder = self.amount.scaled(scale) - shares.iter().sum::<BigInt>() * &unit;

        // Each positive-weight share lies less than one unit above its floor.
        // Zero-weight shares are exact, so one pass over positive weights suffices.
        shares
            .into_iter()
            .zip(ratios)
            .map(|(share, ratio)| {
                if ratio.sign() == Sign::NoSign {
                    return Self::from_amount(Decimal::ZERO, self.currency.clone());
                }
                let increment = (&remainder).min(&unit).clone();
                remainder -= &increment;
                let share = Decimal::from_wide(share * &unit + increment, scale)?;
                Self::from_amount(share, self.currency.clone())
            })
            .collect()
    }

    /// Allocates using integer ratios, for example PHP `Money::allocate([3, 7])`.
    pub fn allocate_ints(&self, ratios: &[i64]) -> Result<Vec<Self>, MoneyError> {
        validate_ratio_count(ratios.len())?;
        let ratios: Vec<_> = ratios.iter().copied().map(Decimal::from).collect();
        self.allocate(&ratios)
    }

    /// Formats money and its symbol as PHP `Money::format()`, for example `"-$0.01"`.
    pub fn format(&self) -> String {
        self.decorate(&self.format_simple())
    }

    /// Formats the number alone as PHP `Money::formatSimple()`, for example `"1,234.56"`.
    pub fn format_simple(&self) -> String {
        self.format_value(self.currency.precision())
    }

    /// Omits fraction digits for whole values, as PHP `Money::formatWithoutZeroes()` does.
    pub fn format_without_zeroes(&self) -> String {
        let precision = if self.value.is_integer() {
            0
        } else {
            self.currency.precision()
        };
        self.decorate(&self.format_value(precision))
    }

    fn format_value(&self, precision: u8) -> String {
        self.value.format_rounded(
            precision,
            self.currency.decimal_mark(),
            self.currency.thousands_separator(),
        )
    }

    pub(crate) fn decorate(&self, formatted: &str) -> String {
        let (sign, digits) = formatted
            .strip_prefix('-')
            .map_or(("", formatted), |rest| ("-", rest));
        format!(
            "{sign}{}{digits}{}",
            self.currency.prefix(),
            self.currency.suffix()
        )
    }

    /// Renders the value as PHP `Money::render()`, equivalent to `format()`.
    pub fn render(&self) -> String {
        self.format()
    }

    /// Returns PHP `Money::toArray()` with exact number values and nested currency metadata.
    pub fn to_json_value(&self) -> Value {
        json!(self.json_fields())
    }

    /// Encodes the value as PHP `Money::toJson()` with exact JSON numbers.
    pub fn to_json(&self) -> Result<String, MoneyError> {
        php_json(&self.json_fields()).map_err(|error| MoneyError::Format {
            message: error.to_string(),
        })
    }

    fn json_fields(&self) -> MoneyFields<'_> {
        MoneyFields {
            amount: self.amount.to_json_number(),
            value: self.value.to_json_number(),
            currency: self.currency.json_fields(),
        }
    }
}

fn validate_ratio_count(count: usize) -> Result<(), MoneyError> {
    match count {
        0 => Err(MoneyError::InvalidAllocationRatios {
            reason: "ratios are empty",
        }),
        1..=MAX_ALLOCATION_RATIOS => Ok(()),
        _ => Err(MoneyError::InvalidAllocationRatios {
            reason: "more than 10,000 ratios",
        }),
    }
}

#[derive(Serialize)]
struct MoneyFields<'a> {
    amount: Number,
    value: Number,
    currency: BTreeMap<&'a str, CurrencyFields<'a>>,
}

impl fmt::Display for Money {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.format())
    }
}

/// Returns true for non-ASCII Unicode dash punctuation (`Pd`), soft hyphen, and minus symbols
/// that could look like a negative sign if silently stripped.
pub(crate) const fn is_unicode_dash_or_minus(character: char) -> bool {
    matches!(
        character,
        '\u{00ad}' | '\u{058a}' | '\u{05be}' | '\u{1400}' | '\u{1806}' | '\u{2010}'
            ..='\u{2015}'
                | '\u{207b}'
                | '\u{208b}'
                | '\u{2212}'
                | '\u{2796}'
                | '\u{2e17}'
                | '\u{2e1a}'
                | '\u{2e3a}'
                | '\u{2e3b}'
                | '\u{2e40}'
                | '\u{301c}'
                | '\u{3030}'
                | '\u{30a0}'
                | '\u{fe31}'
                | '\u{fe32}'
                | '\u{fe58}'
                | '\u{fe63}'
                | '\u{ff0d}'
                | '\u{10ead}'
    )
}
