use laravel::config::{Env, Section};
use laravel_rust_format_core::number::Locale;

use crate::{
    Currency, CurrencyRegistry, DEFAULT_CONVERT, DEFAULT_CURRENCY, IcuData, MoneyError, normalize_locale,
};

/// Application settings corresponding to PHP's `config/money.php` and translator locale.
///
/// ```
/// use laravel_rust_money::MoneyConfig;
/// let config = MoneyConfig::default().default_currency("GBP").default_convert(true);
/// config.validate()?;
/// # Ok::<(), laravel_rust_money::MoneyError>(())
/// ```
#[derive(Clone, Debug, Section)]
pub struct MoneyConfig {
    /// PHP `money.defaults.currency`, for example `"USD"`.
    #[env("MONEY_DEFAULTS_CURRENCY", default = DEFAULT_CURRENCY.to_owned())]
    pub default_currency: String,
    /// PHP `money.defaults.convert`. Use `true` for amounts in major units.
    #[env("MONEY_DEFAULTS_CONVERT", default = DEFAULT_CONVERT)]
    pub default_convert: bool,
    /// PHP translator locale override, for example `Some("en-GB".into())`.
    #[env(with = locale_from_env)]
    pub locale: Option<String>,
    /// PHP `money.currencies`, initially the built-in currency registry.
    pub currencies: CurrencyRegistry,
}

impl MoneyConfig {
    /// Sets PHP's `money.defaults.currency`, for example `"GBP"`.
    #[must_use]
    pub fn default_currency(mut self, code: impl Into<String>) -> Self {
        self.default_currency = code.into();
        self
    }

    /// Sets PHP's `money.defaults.convert`. Pass `true` for amounts in major units.
    #[must_use]
    pub fn default_convert(mut self, convert: bool) -> Self {
        self.default_convert = convert;
        self
    }

    /// Sets the locale used like PHP's `Money::setLocale()`, for example `"en-GB"`.
    #[must_use]
    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        let locale = locale.into();
        self.locale = Some(normalize_locale(Some(&locale)));
        self
    }

    /// Replaces PHP's `money.currencies` table, for example with a registry containing just USD.
    #[must_use]
    pub fn currencies(mut self, registry: CurrencyRegistry) -> Self {
        self.currencies = registry;
        self
    }

    /// Adds or replaces a definition in PHP's `money.currencies` table, for example `Currency::usd()`.
    #[must_use]
    pub fn with_currency(mut self, currency: Currency) -> Self {
        self.currencies.insert(currency);
        self
    }

    /// Checks the default code from PHP's `money.defaults.currency` and the formatting locale.
    ///
    /// For example, a default code of `"XYZ"` fails when the registry has no such entry.
    pub fn validate(&self) -> Result<(), MoneyError> {
        self.currencies.get(&self.default_currency)?;
        self.validated_locale()?;
        Ok(())
    }

    pub(crate) fn validated_locale(&self) -> Result<String, MoneyError> {
        if let Some(locale) = &self.locale
            && (locale.len() > 64 || locale.chars().any(char::is_control))
        {
            return Err(MoneyError::UnsupportedLocale {
                locale: locale.chars().take(64).collect(),
            });
        }
        let locale = normalize_locale(self.locale.as_deref());
        if Locale::new(&locale, IcuData::default()).is_err() {
            return Err(MoneyError::UnsupportedLocale { locale });
        }
        Ok(locale)
    }
}

fn locale_from_env(env: &Env) -> Option<String> {
    env.get::<String>("MONEY_LOCALE")
        .filter(|locale| !locale.is_empty())
        .or_else(|| env.get("APP_LOCALE"))
        .map(|locale| normalize_locale(Some(&locale)))
}
