# Formatting and Blade

Format exact money values with currency metadata, delegate locale-aware currency and compact output to `laravel-rust-format`, and render money in Oxblade templates.

## Currency-metadata formatting

Three methods format using the currency's own `symbol`, `symbol_first`, `precision`, `decimal_mark`, and `thousands_separator` without consulting ICU locale tables:

| Method | PHP equivalent | `Money::from_minor(10000, Currency::usd())` | `Money::from_minor(-1234, Currency::cdf())` |
| --- | --- | --- | --- |
| `format()` / `render()` / `Display` | `format()` / `__toString()` | `"$100.00"` | `"-12.34 Fr"` |
| `format_simple()` | `formatSimple()` | `"100.00"` | `"-12.34"` |
| `format_without_zeroes()` | `formatWithoutZeroes()` | `"$100"` | `"-12.34 Fr"` |

All three normalize values that round to zero so tiny negative amounts such as `-0.4` USD cents display as `"$0.00"`, `"0.00"`, and `"$0"` rather than `-$0.00`.

## Locale formatting with `laravel-rust-format`

Locale-aware output delegates locale lookup, symbol placement, spacing, and abbreviation to [`laravel-rust-format`](https://oss.bowerbird.si/format/) (`laravel-rust-format-core::number::Locale`):

- `format_locale(locale)` and `format_locale_with(locale, LocaleFormatOptions)` reproduce PHP's `Money::formatLocale()`. Passing `None` uses `en_GB` (or `MoneyManager`'s configured default locale when called through `MoneyManager::format_locale`).
- `format_for_humans(locale)` and `format_for_humans_with(locale, HumanFormatOptions)` abbreviate magnitudes (`K`, `M`, `B`, `T`, `Q`) using the locale's formatting and the currency's separators and prefix/suffix.

```rust
use laravel_rust_money::{Currency, IcuData, LocaleFormatOptions, Money, MoneyError};

fn display_locales() -> Result<(), MoneyError> {
    let eur = Money::from_minor(154_848, Currency::eur());
    assert_eq!(eur.format_locale(Some("de_DE"))?, "1.548,48\u{a0}€");
    assert_eq!(eur.format_locale(Some("nl_NL"))?, "€\u{a0}1.548,48");
    assert_eq!(eur.format_for_humans(Some("nl_NL"))?, "€1,55K");

    let one_cent = Money::from_minor(1, Currency::usd());
    let opts = LocaleFormatOptions::default()
        .with_icu(IcuData::Icu72)
        .with_max_fraction_digits(Some(0));
    assert_eq!(one_cent.format_locale_with(Some("en_GB"), opts)?, "US$0");
    Ok(())
}
```

Use `LocaleFormatOptions::with_icu(IcuData::Icu76)` to select ICU 76.1 data. The default uses ICU 72.1. Pass a locale per call or configure it through `MoneyManager`. The typed options cover ICU data and fraction digits. Compact formatting uses powers-of-1000 abbreviations and shows rounded zero without a sign, including with localized digits. `format_locale` returns `MoneyError::Overflow` if the formatter would display digits that differ from the rounded decimal.

## Optional Oxblade helpers and components

Enable the `oxblade` Cargo feature to install PHP's Blade directives and components in [`oxblade`](https://oss.bowerbird.si/oxblade/):

```toml
[dependencies]
laravel-rust-money = { git = "https://github.com/bowerbird-si/laravel-rust-money", features = ["oxblade"] }
```

When `MoneyServiceProvider` and `oxblade_laravel::BladeServiceProvider` are both registered, `MoneyServiceProvider` automatically installs the extensions with your application's `MoneyConfig`. For standalone Oxblade environments, call `laravel_rust_money::blade::register`:

```rust
use laravel_rust_money::{MoneyConfig, blade};
use oxblade::{engine::Environment, loader::MemoryLoader};

let env = blade::register(Environment::builder(MemoryLoader::new()), MoneyConfig::default())?
    .build();
assert_eq!(env.render_str(r#"@money(500, "USD")"#, Default::default())?, "$5.00");
assert_eq!(env.render_str(r#"@currency("USD")"#, Default::default())?, "USD (US Dollar)");
```

Supported template syntax:

- `@money(500)` — uses configured default currency and convert flag (`$5.00`).
- `@money(500, "USD")` — explicit currency code (`$5.00`).
- `@money(12.50, None, true)` — skips the optional currency argument using Oxblade's `None` and sets `convert = true`.
- `@currency("USD")` or `@currency()` — renders `USD (US Dollar)` or the configured default currency.
- `<x-money amount="1000" />`, `<x-money amount="1000" convert />`, `<x-money amount="1000" currency="GBP" convert />`.
- `<x-currency currency="USD" />`.

The money helper and component accept finite numbers and amount strings up to 128 bytes. Maps, arrays, booleans and null produce render errors. All directives, helpers, and components HTML-escape their rendered text so custom currency symbols containing `<`, `>`, `&`, or quotes cannot inject markup.
