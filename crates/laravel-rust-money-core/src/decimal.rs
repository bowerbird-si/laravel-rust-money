use std::{cmp::Ordering, fmt, str::FromStr};

use num_bigint::{BigInt, Sign};
use serde_json::Number;

use crate::MoneyError;

/// Maximum byte length accepted by `Money::parseAmountFromString()` and decimal parsing.
pub const MAX_INPUT_LEN: usize = 128;

/// PHP `Money::ROUND_HALF_UP`.
pub const PHP_ROUND_HALF_UP: i64 = 1;
/// PHP `Money::ROUND_HALF_DOWN`.
pub const PHP_ROUND_HALF_DOWN: i64 = 2;
/// PHP `Money::ROUND_HALF_EVEN`.
pub const PHP_ROUND_HALF_EVEN: i64 = 3;
/// PHP `Money::ROUND_HALF_ODD`.
pub const PHP_ROUND_HALF_ODD: i64 = 4;

/// The midpoint policies supported by PHP `Money::round()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum RoundingMode {
    /// PHP `ROUND_HALF_UP` rounds ties away from zero.
    #[default]
    HalfUp,
    /// PHP `ROUND_HALF_DOWN` rounds ties toward zero.
    HalfDown,
    /// PHP `ROUND_HALF_EVEN` rounds ties to the even neighbor.
    HalfEven,
    /// PHP `ROUND_HALF_ODD` rounds ties to the odd neighbor.
    HalfOdd,
}

impl TryFrom<i64> for RoundingMode {
    type Error = MoneyError;

    fn try_from(mode: i64) -> Result<Self, Self::Error> {
        match mode {
            PHP_ROUND_HALF_UP => Ok(Self::HalfUp),
            PHP_ROUND_HALF_DOWN => Ok(Self::HalfDown),
            PHP_ROUND_HALF_EVEN => Ok(Self::HalfEven),
            PHP_ROUND_HALF_ODD => Ok(Self::HalfOdd),
            _ => Err(MoneyError::InvalidRoundingMode { mode }),
        }
    }
}

/// Exact replacement for PHP's numeric money amounts and exchange ratios.
///
/// ```
/// use laravel_rust_money_core::Decimal;
/// # fn main() -> Result<(), laravel_rust_money_core::MoneyError> {
/// let first: Decimal = "0.1".parse()?;
/// assert_eq!(first.checked_add("0.2".parse()?)?.to_string(), "0.3");
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal {
    mantissa: i128,
    scale: u8,
}

impl Decimal {
    /// Largest supported count of fractional decimal digits.
    pub const MAX_SCALE: u8 = 18;

    /// Exact decimal zero, with the sign normalized.
    pub const ZERO: Self = Self::integer(0);
    /// Exact decimal one, also the default PHP `Currency::getRate()`.
    pub const ONE: Self = Self::integer(1);

    pub(crate) const fn integer(mantissa: i128) -> Self {
        Self { mantissa, scale: 0 }
    }

    /// Whether the normalized value has no fractional digits.
    pub const fn is_integer(self) -> bool {
        self.scale == 0
    }

    pub(crate) fn scale(self) -> u8 {
        self.scale
    }

    pub(crate) fn scaled(self, scale: u8) -> BigInt {
        debug_assert!(scale >= self.scale);
        scale_up(self.mantissa.into(), scale - self.scale)
    }

    pub(crate) fn from_wide(mut mantissa: BigInt, mut scale: u8) -> Result<Self, MoneyError> {
        if mantissa.sign() == Sign::NoSign {
            return Ok(Self::ZERO);
        }
        while scale > 0 && (&mantissa % 10_u8).sign() == Sign::NoSign {
            mantissa /= 10_u8;
            scale -= 1;
        }
        if scale > Self::MAX_SCALE {
            return Err(MoneyError::Overflow);
        }
        let mantissa = i128::try_from(mantissa).map_err(|_| MoneyError::Overflow)?;
        Ok(Self { mantissa, scale })
    }

    /// Adds exactly, before the rounding done by PHP `Money::add()`.
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyError> {
        self.add_sub_rounded(other, false, Self::MAX_SCALE, RoundingMode::HalfUp)
    }

    /// Subtracts exactly, before the rounding done by PHP `Money::subtract()`.
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyError> {
        self.add_sub_rounded(other, true, Self::MAX_SCALE, RoundingMode::HalfUp)
    }

    pub(crate) fn add_sub_rounded(
        self,
        other: Self,
        subtract: bool,
        precision: u8,
        mode: RoundingMode,
    ) -> Result<Self, MoneyError> {
        let scale = self.scale.max(other.scale);
        let right = other.scaled(scale);
        let mantissa = self.scaled(scale) + if subtract { -right } else { right };
        Self::round_wide(mantissa, scale, precision, mode)
    }

    /// Multiplies exactly, before the rounding done by PHP `Money::multiply()`.
    pub fn checked_mul(self, other: Self) -> Result<Self, MoneyError> {
        Self::from_wide(
            BigInt::from(self.mantissa) * other.mantissa,
            self.scale + other.scale,
        )
    }

    pub(crate) fn mul_rounded(
        self,
        other: Self,
        precision: u8,
        mode: RoundingMode,
    ) -> Result<Self, MoneyError> {
        Self::round_wide(
            BigInt::from(self.mantissa) * other.mantissa,
            self.scale + other.scale,
            precision,
            mode,
        )
    }

    /// Changes the sign, returning an error for an unrepresentable result.
    pub fn checked_neg(self) -> Result<Self, MoneyError> {
        let mantissa = self.mantissa.checked_neg().ok_or(MoneyError::Overflow)?;
        Ok(Self { mantissa, ..self })
    }

    /// Returns the absolute value, as PHP's `abs()` does for formattable money.
    pub fn checked_abs(self) -> Result<Self, MoneyError> {
        if self.mantissa < 0 {
            self.checked_neg()
        } else {
            Ok(self)
        }
    }

    /// Rounds once at the requested precision, like PHP `Money::round()`.
    pub fn round(self, precision: u8, mode: RoundingMode) -> Result<Self, MoneyError> {
        validate_precision(precision)?;
        if self.scale <= precision {
            return Ok(self);
        }
        Self::round_wide(self.mantissa.into(), self.scale, precision, mode)
    }

    fn round_wide(
        mantissa: BigInt,
        scale: u8,
        precision: u8,
        mode: RoundingMode,
    ) -> Result<Self, MoneyError> {
        if scale <= precision {
            return Self::from_wide(mantissa, scale);
        }
        let divisor = scale_up(1.into(), scale - precision);
        Self::from_wide(rounded_ratio(mantissa, divisor, mode), precision)
    }

    /// Divides and rounds once using the exact remainder, as PHP `Money::divide()` intends.
    pub fn checked_div_rounded(
        self,
        divisor: Self,
        precision: u8,
        mode: RoundingMode,
    ) -> Result<Self, MoneyError> {
        validate_precision(precision)?;
        if divisor == Self::ZERO {
            return Err(MoneyError::DivisionByZero);
        }
        let top_scale = divisor.scale + precision;
        let numerator = scale_up(self.mantissa.into(), top_scale.saturating_sub(self.scale));
        let denominator = scale_up(divisor.mantissa.into(), self.scale.saturating_sub(top_scale));
        Self::from_wide(rounded_ratio(numerator, denominator, mode), precision)
    }

    /// Returns `floor(self * numerator / denominator)`, as in PHP `Money::allocate()`.
    pub fn checked_mul_div_floor(self, numerator: Self, denominator: Self) -> Result<i128, MoneyError> {
        let scale = numerator.scale.max(denominator.scale);
        let floor = self.mul_div_floor_wide(&numerator.scaled(scale), &denominator.scaled(scale))?;
        i128::try_from(floor).map_err(|_| MoneyError::Overflow)
    }

    pub(crate) fn mul_div_floor_wide(
        self,
        numerator: &BigInt,
        denominator: &BigInt,
    ) -> Result<BigInt, MoneyError> {
        if denominator.sign() == Sign::NoSign {
            return Err(MoneyError::DivisionByZero);
        }
        let top = self.mantissa * numerator;
        let bottom = scale_up(denominator.clone(), self.scale);
        let quotient = &top / &bottom;
        let remainder = &top % &bottom;
        let round_down = remainder.sign() != Sign::NoSign && top.sign() != bottom.sign();
        Ok(quotient - u8::from(round_down))
    }

    /// Formats exact digits with grouping and fixed precision, like PHP `number_format()`.
    ///
    /// The precision is limited to 18 and each separator to 32 bytes.
    pub fn format_fixed(
        self,
        precision: u8,
        decimal_mark: &str,
        thousands_separator: &str,
    ) -> Result<String, MoneyError> {
        if decimal_mark.len() > 32 || thousands_separator.len() > 32 {
            return Err(MoneyError::Format {
                message: "separator exceeds 32 bytes".into(),
            });
        }
        let rounded = self.round(precision, RoundingMode::HalfUp)?;
        Ok(rounded.format_rounded(precision, decimal_mark, thousands_separator))
    }

    pub(crate) fn format_rounded(
        self,
        precision: u8,
        decimal_mark: &str,
        thousands_separator: &str,
    ) -> String {
        debug_assert!(precision >= self.scale);
        let absolute = self.mantissa.unsigned_abs();
        let denominator = 10_u128.pow(u32::from(self.scale));
        let integer = (absolute / denominator).to_string();
        let mut result = String::new();
        if self.mantissa < 0 {
            result.push('-');
        }
        for (index, digit) in integer.chars().enumerate() {
            if index != 0 && (integer.len() - index).is_multiple_of(3) {
                result.push_str(thousands_separator);
            }
            result.push(digit);
        }
        if precision > 0 {
            result.push_str(decimal_mark);
            if self.scale > 0 {
                use fmt::Write as _;
                let _ = write!(
                    result,
                    "{:0width$}",
                    absolute % denominator,
                    width = usize::from(self.scale)
                );
            }
            result.extend(std::iter::repeat_n('0', usize::from(precision - self.scale)));
        }
        result
    }

    /// Returns a JSON number with all digits preserved, like PHP `json_encode()`.
    pub fn to_json_number(self) -> Number {
        if self.is_integer()
            && let Some(number) = Number::from_i128(self.mantissa)
        {
            return number;
        }
        match self.to_string().parse() {
            Ok(number) => number,
            Err(_) => unreachable!("a normalized decimal renders as a valid JSON number"),
        }
    }

    /// Reads an exact JSON number, including exponent notation, as from PHP `json_decode()`.
    ///
    /// ```
    /// use laravel_rust_money_core::Decimal;
    /// let number = "1.25e2".parse::<serde_json::Number>()?;
    /// assert_eq!(Decimal::from_json_number(&number)?.to_string(), "125");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn from_json_number(number: &Number) -> Result<Self, MoneyError> {
        Self::parse_json_number(number.as_str())
    }

    // JSON numeric tokens allow an exponent. Formatted user input has its own strict grammar.
    pub(crate) fn parse_json_number(input: &str) -> Result<Self, MoneyError> {
        if input.len() > MAX_INPUT_LEN {
            return Err(input_too_long());
        }
        let (digits, exponent) = match input.split_once(['e', 'E']) {
            Some((digits, exponent)) => {
                let exponent = exponent.parse::<i32>().map_err(|_| MoneyError::Overflow)?;
                (digits, exponent)
            }
            None => (input, 0),
        };
        parse_digits(digits, exponent, input)
    }
}

fn scale_up(mantissa: BigInt, digits: u8) -> BigInt {
    mantissa * BigInt::from(10_u8).pow(u32::from(digits))
}

fn validate_precision(precision: u8) -> Result<(), MoneyError> {
    if precision <= Decimal::MAX_SCALE {
        Ok(())
    } else {
        Err(MoneyError::Overflow)
    }
}

fn rounded_ratio(top: BigInt, bottom: BigInt, mode: RoundingMode) -> BigInt {
    let mut quotient = &top / &bottom;
    let remainder = &top % &bottom;
    let double_remainder = remainder.magnitude() << 1_u8;
    let increment = match double_remainder.cmp(bottom.magnitude()) {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => match mode {
            RoundingMode::HalfUp => true,
            RoundingMode::HalfDown => false,
            RoundingMode::HalfEven => quotient.magnitude().bit(0),
            RoundingMode::HalfOdd => !quotient.magnitude().bit(0),
        },
    };
    if increment {
        quotient += if top.sign() == bottom.sign() { 1 } else { -1 };
    }
    quotient
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.scale == other.scale {
            return self.mantissa.cmp(&other.mantissa);
        }
        let scale = self.scale.max(other.scale);
        self.scaled(scale).cmp(&other.scaled(scale))
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.format_rounded(self.scale, ".", ""))
    }
}

pub(crate) fn input_too_long() -> MoneyError {
    MoneyError::InvalidAmount {
        input: "input exceeds 128 bytes".into(),
    }
}

impl FromStr for Decimal {
    type Err = MoneyError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        if input.len() > MAX_INPUT_LEN {
            return Err(input_too_long());
        }
        parse_digits(input, 0, input)
    }
}

fn parse_digits(digits: &str, exponent: i32, original: &str) -> Result<Decimal, MoneyError> {
    let unsigned = digits.strip_prefix(['+', '-']).unwrap_or(digits);
    let (integer, fraction) = match unsigned.split_once('.') {
        Some((integer, fraction)) if !fraction.is_empty() => (integer, fraction),
        _ => (unsigned, ""),
    };
    if integer.is_empty()
        || !integer
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return Err(MoneyError::InvalidAmount {
            input: original.into(),
        });
    }

    let fraction = fraction.trim_end_matches('0');
    let combined = format!("{integer}{fraction}");
    let significant = combined.trim_start_matches('0');
    if significant.is_empty() {
        return Ok(Decimal::ZERO);
    }
    let scale = i32::try_from(fraction.len()).map_err(|_| MoneyError::Overflow)?;
    let scale = scale.checked_sub(exponent).ok_or(MoneyError::Overflow)?;
    if !(-38..=i32::from(Decimal::MAX_SCALE) + 128).contains(&scale) {
        return Err(MoneyError::Overflow);
    }

    let signed = if digits.starts_with('-') {
        format!("-{significant}")
    } else {
        significant.into()
    };
    let mantissa: BigInt = signed.parse().map_err(|_| MoneyError::Overflow)?;
    if scale < 0 {
        return Decimal::from_wide(scale_up(mantissa, scale.unsigned_abs() as u8), 0);
    }
    Decimal::from_wide(mantissa, scale as u8)
}

macro_rules! from_integer {
    ($($kind:ty),+ $(,)?) => {$(
        impl From<$kind> for Decimal {
            fn from(value: $kind) -> Self {
                Self::integer(i128::from(value))
            }
        }
    )+};
}

from_integer!(i8, i16, i32, i64, u8, u16, u32, u64);

// Keep a fallible conversion signature consistent with callers converting wider integers.
#[allow(clippy::infallible_try_from)]
impl TryFrom<i128> for Decimal {
    type Error = MoneyError;

    fn try_from(value: i128) -> Result<Self, Self::Error> {
        Ok(Self::integer(value))
    }
}
