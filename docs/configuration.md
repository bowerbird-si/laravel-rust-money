# Configuration, casts, and validation

Configure default currency, unit conversion, locale, custom currencies, model casts, and currency validation rules in a Laravel for Rust application.

## Environment variables

`MoneyServiceProvider` discovers `MoneyConfig` from the `money` configuration section and reads these environment variables:

| Variable | Default | Effect |
| --- | --- | --- |
| `MONEY_DEFAULTS_CURRENCY` | `USD` | Default alphabetic currency code used by `money()`, `currency()`, `MoneyManager`, and Blade helpers |
| `MONEY_DEFAULTS_CONVERT` | `false` | When `true`, numeric and string amounts passed without an explicit `convert` flag are treated as major units |
| `MONEY_LOCALE` | `APP_LOCALE` or `en_GB` | Default locale for `MoneyManager::format_locale` and `MoneyManager::format_for_humans`; hyphens normalize to underscores |

`MoneyServiceProvider::boot()` validates `MoneyConfig` at startup. An unknown `MONEY_DEFAULTS_CURRENCY` or unsupported `MONEY_LOCALE` fails boot immediately instead of failing at request time.

## Custom currencies and ISO 4217 subunits

`CurrencyRegistry::default()` reproduces the 171-currency ISO 4217-based snapshot shipped by `akaunting/laravel-money` 6.1.0. The definitions match field for field, including these subunits.

| Code | Precision | Subunit | Example (`50` minor units) |
| --- | --- | --- | --- |
| `JPY` | `0` | `1` | `¥50` |
| `MGA`, `MRO`, `MRU` | `2` | `5` | `Ar10.00` / `10.00 UM` |
| `JOD` | `3` | `100` | `د.ا0.500` |
| `KWD`, `BHD`, `OMR` | `3` | `1000` | `د.ك0.050` |

To add or replace currencies per application without global mutable state, configure `MoneyConfig`:

```rust
use laravel_rust_money::{Currency, CurrencyRegistry, MoneyConfig, MoneyError};

fn custom_config() -> Result<MoneyConfig, MoneyError> {
    let points = Currency::from_definition("PTS", "Reward Points", 999, None, 0, 1, "pts", false, ".", ",")?;
    let mut registry = CurrencyRegistry::default();
    registry.insert(points);
    Ok(MoneyConfig::default()
        .default_currency("PTS")
        .currencies(registry))
}
```

Custom definitions require a three-letter ASCII code, `subunit >= 1`, and `precision <= 18`. Symbols and separators cannot contain controls, ASCII digits, ASCII signs, or Unicode dash/minus characters. The decimal mark must be nonempty. The decimal mark and a nonempty grouping separator must be distinct, and neither can contain the other. A nonempty symbol cannot be contained in either separator. Use `CurrencyRegistry::get` and `MoneyManager::money` for custom codes.

## Model casts (`MoneyCast` and `CurrencyCast`)

Declare `MoneyCast` and `CurrencyCast` on model fields for JSON serialization, text storage, and database columns. These types replace Eloquent cast discovery.

- `MoneyCast::to_stored` writes exact JSON matching PHP's `MoneyCast::set()`: `{"amount":1200,"currency":"USD"}`.
- `MoneyCast::from_stored` / `from_stored_with` requires a JSON object with exactly `amount` (integer, decimal number, or string) and `currency` (string), capped at 4096 bytes.
- Numeric JSON `amount` values preserve exact fractional minor units even when finer than the currency's display precision (for example `{"amount":1.25,"currency":"JPY"}` from `Money::from_money` reloads with exact minor amount `1.25`). String JSON `amount` values go through `Money::parse` and round at the currency's precision.
- `CurrencyCast::to_stored` writes the uppercase code (`"USD"`), and `CurrencyCast::from_stored` accepts case-insensitive codes (`"usd"` -> `USD`).

Enable `database-sqlite`, `database-postgres`, or `database-mysql` to implement `laravel::db::Decode` and `Into<laravel::db::Value>` for both cast types so they bind and decode directly on text columns.

## Validation rules (`CurrencyRule` vs `CurrencyCode`)

PHP's `akaunting/laravel-money` ships two validation rules with different case-sensitivity behaviour, and this port preserves both:

| Rust rule | PHP equivalent | Case handling | Default message key |
| --- | --- | --- | --- |
| `CurrencyRule` | `Akaunting\Money\Rules\CurrencyRule` | Case-insensitive (`"usd"` passes) | `money.invalid-currency` |
| `CurrencyCode` | `currency_code` validator extension | Case-sensitive (`"usd"` fails, `"USD"` passes) | `validation.custom.invalid_currency` |

Both rules reject non-string inputs (integers, booleans, arrays) and read from the registered `MoneyManager`'s currency registry, or from an explicit registry via `with_registry(...)`. Add these as typed rules on the field. To supply a localized message, resolve it in your application and pass it to `.with_message(...)` or `.message(...)`.
