use crate::{Currency, CurrencyRegistry, Decimal, Money, MoneyConfig, MoneyError};

/// Application-scoped defaults and currency registry for PHP's `money()` and `currency()`.
///
/// ```
/// use laravel_rust_money::{MoneyConfig, MoneyManager};
/// let manager = MoneyManager::from_config(MoneyConfig::default())?;
/// assert_eq!(manager.money(500, None, None)?.format(), "$5.00");
/// # Ok::<(), laravel_rust_money::MoneyError>(())
/// ```
#[derive(Clone, Debug)]
pub struct MoneyManager {
    config: MoneyConfig,
    locale: String,
}

impl MoneyManager {
    /// Validates and retains the settings supplied by PHP's `config/money.php`.
    /// For example, pass `MoneyConfig::default()` for USD and minor-unit input.
    pub fn from_config(config: MoneyConfig) -> Result<Self, MoneyError> {
        config.currencies.get(&config.default_currency)?;
        let locale = config.validated_locale()?;
        Ok(Self { config, locale })
    }

    /// Constructs an exact amount as PHP's `money()` does, for example `manager.money(500, None, None)`.
    pub fn money(
        &self,
        amount: impl Into<Decimal>,
        currency: Option<&str>,
        convert: Option<bool>,
    ) -> Result<Money, MoneyError> {
        money(&self.config, amount, currency, convert)
    }

    /// Parses text as PHP's `money()` does, for example `manager.parse_money("$5.00", None, Some(true))`.
    pub fn parse_money(
        &self,
        input: &str,
        currency: Option<&str>,
        convert: Option<bool>,
    ) -> Result<Money, MoneyError> {
        parse_money(&self.config, input, currency, convert)
    }

    /// Looks up a code as PHP's `currency()` does. Pass `None` to resolve the configured default.
    pub fn currency(&self, code: Option<&str>) -> Result<Currency, MoneyError> {
        currency(&self.config, code)
    }

    /// Formats like PHP's `Money::formatLocale()`. Pass `None` for the configured default locale.
    pub fn format_locale(&self, money: &Money, locale: Option<&str>) -> Result<String, MoneyError> {
        money.format_locale(locale.or(Some(self.default_locale())))
    }

    /// Abbreviates like PHP's `Money::formatForHumans()`, for example as `"$1.55K"`.
    pub fn format_for_humans(&self, money: &Money, locale: Option<&str>) -> Result<String, MoneyError> {
        money.format_for_humans(locale.or(Some(self.default_locale())))
    }

    /// Returns PHP's `money.currencies` registry, for example to check whether it contains `"USD"`.
    #[must_use]
    pub fn registry(&self) -> &CurrencyRegistry {
        &self.config.currencies
    }

    /// Returns settings corresponding to PHP's `config('money')`, for example for validation.
    #[must_use]
    pub fn config(&self) -> &MoneyConfig {
        &self.config
    }

    /// Returns the effective PHP `Money::getLocale()` locale, for example `"en_GB"`.
    #[must_use]
    pub fn default_locale(&self) -> &str {
        &self.locale
    }
}

pub(crate) fn money(
    config: &MoneyConfig,
    amount: impl Into<Decimal>,
    code: Option<&str>,
    convert: Option<bool>,
) -> Result<Money, MoneyError> {
    Money::with_convert(
        amount,
        currency(config, code)?,
        convert.unwrap_or(config.default_convert),
    )
}

pub(crate) fn parse_money(
    config: &MoneyConfig,
    input: &str,
    code: Option<&str>,
    convert: Option<bool>,
) -> Result<Money, MoneyError> {
    Money::parse(
        input,
        currency(config, code)?,
        convert.unwrap_or(config.default_convert),
    )
}

pub(crate) fn currency(config: &MoneyConfig, code: Option<&str>) -> Result<Currency, MoneyError> {
    config
        .currencies
        .get(code.unwrap_or(&config.default_currency))
        .cloned()
}
