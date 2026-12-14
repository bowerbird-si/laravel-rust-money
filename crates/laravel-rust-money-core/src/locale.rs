use laravel_rust_format_core::{
    PhpNumber,
    number::{IcuData, Locale, Precision, format_with},
};

use crate::{Decimal, Money, MoneyError};

/// Resolves the locale as PHP `Money::setLocale()` and `Money::getLocale()` do.
///
/// ```
/// use laravel_rust_money_core::normalize_locale;
/// assert_eq!(normalize_locale(Some("en-US")), "en_US");
/// assert_eq!(normalize_locale(None), "en_GB");
/// ```
pub fn normalize_locale(locale: Option<&str>) -> String {
    locale
        .filter(|locale| !locale.is_empty())
        .unwrap_or("en_GB")
        .replace('-', "_")
}

macro_rules! options {
    ($name:ident, $description:literal) => {
        #[doc = $description]
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name {
            icu: IcuData,
            max_fraction_digits: Option<u8>,
        }

        impl $name {
            /// Selects ICU locale data, for example `IcuData::Icu76` to match PHP on ICU 76.
            #[must_use]
            pub fn with_icu(mut self, icu: IcuData) -> Self {
                self.icu = icu;
                self
            }

            /// Sets PHP `NumberFormatter::MAX_FRACTION_DIGITS`, for example `Some(0)`.
            #[must_use]
            pub fn with_max_fraction_digits(mut self, digits: Option<u8>) -> Self {
                self.max_fraction_digits = digits;
                self
            }
        }
    };
}

options!(
    LocaleFormatOptions,
    "Display options for PHP `Money::formatLocale()`."
);
options!(
    HumanFormatOptions,
    "Compact display options for PHP `Money::formatForHumans()`."
);

impl Money {
    /// Formats with ICU currency patterns as PHP `Money::formatLocale()` does.
    pub fn format_locale(&self, locale: Option<&str>) -> Result<String, MoneyError> {
        self.format_locale_with(locale, LocaleFormatOptions::default())
    }

    /// Formats with the locale data and precision options for PHP `Money::formatLocale()`.
    pub fn format_locale_with(
        &self,
        locale: Option<&str>,
        options: LocaleFormatOptions,
    ) -> Result<String, MoneyError> {
        let locale = lookup(locale, options.icu)?;
        let max_digits = options.max_fraction_digits.unwrap_or(self.currency().precision());
        let value = self
            .value()
            .round(max_digits.min(Decimal::MAX_SCALE), crate::RoundingMode::HalfEven)?;
        let code = Some(self.currency().currency());
        let format = |value, precision| {
            locale
                .currency(value, code, precision)
                .ok_or_else(|| MoneyError::Format {
                    message: "unsupported currency for locale formatting".into(),
                })
        };

        // PHP caps the locale's usual minimum when MAX_FRACTION_DIGITS is lower.
        // Query the currency pattern with zero so symbols and digits stay locale-owned.
        let default_zero = format(PhpNumber::Int(0), None)?;
        let whole_zero = format(PhpNumber::Int(0), Some(0))?;
        let count_digits = |text: &str| text.chars().filter(|character| character.is_numeric()).count();
        let minimum = count_digits(&default_zero).saturating_sub(count_digits(&whole_zero));
        let digits = minimum
            .min(usize::from(max_digits))
            .max(usize::from(value.scale()));
        let digits = digits as u8;
        let binary = php_number(value)?;
        if format_with(binary, Precision::Exact(i64::from(digits))) != value.format_fixed(digits, ".", ",")? {
            return Err(MoneyError::Overflow);
        }
        format(binary, Some(i64::from(digits)))
    }

    /// Formats an abbreviated value as in PHP `Money::formatForHumans()`, for example `"$1.55K"`.
    pub fn format_for_humans(&self, locale: Option<&str>) -> Result<String, MoneyError> {
        self.format_for_humans_with(locale, HumanFormatOptions::default())
    }

    /// Abbreviates with explicit options for PHP `Money::formatForHumans()`.
    pub fn format_for_humans_with(
        &self,
        locale: Option<&str>,
        options: HumanFormatOptions,
    ) -> Result<String, MoneyError> {
        let locale = lookup(locale, options.icu)?;
        let digits = options.max_fraction_digits.unwrap_or(self.currency().precision());
        let value = self.value();
        let precision = Precision::Max(i64::from(digits));
        let formatted = if value < Decimal::ZERO
            && value.round(digits.min(Decimal::MAX_SCALE), crate::RoundingMode::HalfEven)? == Decimal::ZERO
        {
            locale.format(0, Some(precision))
        } else {
            locale.abbreviate(php_number(value)?, 0, Some(i64::from(digits)))
        };
        let formatted = apply_currency_separators(&locale, &formatted, self);
        Ok(self.decorate(&formatted))
    }
}

fn lookup(locale: Option<&str>, icu: IcuData) -> Result<Locale<'static>, MoneyError> {
    if let Some(locale) = locale
        && (locale.len() > 64 || locale.chars().any(char::is_control))
    {
        return Err(MoneyError::UnsupportedLocale {
            locale: locale.chars().take(64).collect(),
        });
    }
    let locale = normalize_locale(locale);
    Locale::new(&locale, icu).map_err(|_| MoneyError::UnsupportedLocale { locale })
}

fn php_number(value: Decimal) -> Result<PhpNumber, MoneyError> {
    let binary = value
        .to_string()
        .parse::<f64>()
        .map_err(|_| MoneyError::Overflow)?;
    if !binary.is_finite() || binary.to_string().parse::<Decimal>().ok() != Some(value) {
        return Err(MoneyError::Overflow);
    }
    if value.is_integer() && Decimal::try_from(binary as i128).ok() != Some(value) {
        return Err(MoneyError::Overflow);
    }
    Ok(PhpNumber::Float(binary))
}

// The locale owns digits and patterns. A probe identifies just its decimal and grouping
// punctuation so PHP's currency-specific separator overrides can be applied in a single pass.
fn apply_currency_separators(locale: &Locale<'_>, formatted: &str, money: &Money) -> String {
    let probe = locale.format(123_456_789.5, Some(Precision::Exact(1)));
    let digits = probe.trim_matches(|character: char| !character.is_numeric());
    let mut separators = digits.split(char::is_numeric).filter(|part| !part.is_empty());
    let decimal = separators.next_back();
    let grouping = separators.next();
    let mut rest = formatted;
    let mut result = String::new();
    while let Some(character) = rest.chars().next() {
        if let Some(after) = decimal.and_then(|separator| rest.strip_prefix(separator)) {
            result.push_str(money.currency().decimal_mark());
            rest = after;
        } else if let Some(after) = grouping.and_then(|separator| rest.strip_prefix(separator)) {
            result.push_str(money.currency().thousands_separator());
            rest = after;
        } else {
            result.push(character);
            rest = &rest[character.len_utf8()..];
        }
    }
    result
}
