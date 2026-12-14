# Migrating from PHP

Map `akaunting/laravel-money` 6.1.0 classes, helpers, config keys, casts, validation rules, and Blade helpers to `laravel-rust-money`, and review every deliberate difference.

## API mapping

| PHP (`akaunting/laravel-money` 6.1.0) | Rust (`laravel-rust-money`) | Notes |
| --- | --- | --- |
| `new Currency('USD')` / `Currency::USD()` | `Currency::new("USD")?` / `Currency::usd()` | Case-insensitive, trimmed lookup in the 171-currency ISO 4217 table |
| `Currency::setCurrencies($map)` | `MoneyConfig::currencies(registry)` / `CurrencyRegistry` | Scoped per config or manager instead of global static state |
| `new Money(100, Currency::USD())` | `Money::from_minor(100, Currency::usd())` | Exact `Decimal` minor units |
| `new Money(100, Currency::USD(), true)` | `Money::from_major(100, Currency::usd())?` | Multiplies by `currency.subunit()` |
| `new Money('$1,234.56', Currency::USD(), true)` | `Money::parse("$1,234.56", Currency::usd(), true)?` | Bounded string parser; rejects control chars and Unicode minus |
| `new Money(fn () => 100, Currency::USD())` | `Money::from_fn(\|\| 100, Currency::usd(), false)?` | Typed closure only; strings are never executed as callables |
| `Money::USD(100)->add(Money::USD(50))` | `Money::usd(100, false)?.add(&Money::usd(50, false)?)?` | Returns `Result<Money, MoneyError>` |
| `$money->allocate([1, 1, 1])` | `money.allocate_ints(&[1, 1, 1])?` or `money.allocate(&[...])?` | Exact cent-preserving allocation |
| `$money->format()` / `formatSimple()` / `formatWithoutZeroes()` | `money.format()` / `format_simple()` / `format_without_zeroes()` | Same output, exact decimal formatting |
| `$money->formatLocale($loc, $cb)` | `money.format_locale(Some(loc))?` / `format_locale_with(...)` | Backed by `laravel-rust-format` with typed `LocaleFormatOptions` |
| `$money->formatForHumans($loc, $cb)` | `money.format_for_humans(Some(loc))?` / `format_for_humans_with(...)` | Backed by `laravel-rust-format` with typed `HumanFormatOptions` |
| `money($amount, $currency, $convert)` | `laravel_rust_money::money(amount, currency, convert)?` | Reads active `MoneyConfig` |
| `currency($code)` | `laravel_rust_money::currency(code)?` | Reads active `MoneyConfig` |
| `MoneyCast` / `CurrencyCast` | `MoneyCast` / `CurrencyCast` (or `MoneyCastCodec` / `CurrencyCastCodec`) | Optional `database-*` features add `Decode` / `Value` |
| `new CurrencyRule` | `CurrencyRule::new()` | Case-insensitive, message `money.invalid-currency` |
| `'currency_code'` validation rule | `CurrencyCode::new()` | Case-sensitive, message `validation.custom.invalid_currency` |
| `@money(...)` / `@currency(...)` | `@money(...)` / `@currency(...)` (`oxblade` feature) | HTML-escaped output |
| `<x-money ... />` / `<x-currency ... />` | `<x-money ... />` / `<x-currency ... />` (`oxblade` feature) | HTML-escaped output |

## Before and after

PHP:

```php
use Akaunting\Money\Currency;
use Akaunting\Money\Money;

$price = Money::USD(1250);
$shipping = new Money('2.50', Currency::USD(), true);
$total = $price->multiply(3)->add($shipping);
[$first, $second] = $total->allocate([2, 1]);
echo $total->formatLocale('fr_FR');
```

Rust:

```rust
use laravel_rust_money::{Currency, Decimal, Money, MoneyError};

fn run() -> Result<(), MoneyError> {
    let usd = Currency::usd();
    let price = Money::from_minor(1250, usd.clone());
    let shipping = Money::from_major("2.50".parse::<Decimal>()?, usd)?;
    let total = price.multiply(3)?.add(&shipping)?;
    let shares = total.allocate_ints(&[2, 1])?;
    let formatted = total.format_locale(Some("fr_FR"))?;
    assert_eq!(shares.len(), 2);
    assert_eq!(formatted, "40,00\u{a0}$US");
    Ok(())
}
```

## Deliberate differences from PHP

Four rows in [`parity.toml`](../parity.toml) are marked `diverged`:

1. **`money.mutability` (`mutable()`, `immutable()`, `isMutable()`, `isImmutable()`):** `Money` is always an immutable value type in Rust. Rebind a variable (`let total = total.add(&tax)?;`) instead of toggling a runtime flag.
2. **`money.macroable` and `currency.macroable` (`Macroable`):** Rust uses extension traits instead of runtime static macros.
3. **`provider.publish_config` (`vendor:publish --tag money`):** Laravel for Rust reads typed `MoneyConfig` from `MONEY_DEFAULTS_CURRENCY`, `MONEY_DEFAULTS_CONVERT`, `MONEY_LOCALE`, and Rust application code rather than publishing a PHP config file.

Additional safety and formatter differences:

- **Exact decimal math instead of `float`:** All arithmetic is checked exact `Decimal` math; overflow returns `MoneyError::Overflow`.
- **Locale options instead of `\NumberFormatter` closures:** `format_locale_with` and `format_for_humans_with` accept typed option structs (`LocaleFormatOptions`, `HumanFormatOptions`) backed by `laravel-rust-format`.
- **`format_for_humans` compact suffixes:** Built on `laravel-rust-format`'s powers-of-1000 abbreviation rules (`K`, `M`, `B`, `T`, `Q`) rather than ICU's localized compact-short words (for example Dutch `mln.` or East Asian myriad groupings).
- **Unicode minus rejection:** `Money::parse` and `MoneyCastCodec::decode` reject Unicode minus variants (`−`, `﹣`, `－`) instead of stripping them into positive amounts.
- **Strict cast JSON:** `MoneyCast` rejects payloads over 4096 bytes, unknown keys, and duplicate fields.
- **Escaped Blade output:** `@money`, `@currency`, `<x-money>`, and `<x-currency>` always HTML-escape rendered output.

## Migration traps

- **`CurrencyRule` vs `CurrencyCode`:** Just as in PHP, `CurrencyRule` accepts lowercase `"usd"`, while `CurrencyCode` requires exact uppercase `"USD"`.
- **Non-decimal subunits:** `MGA`, `MRO`, and `MRU` have `subunit = 5` (not `100`), and `JOD` has `precision = 3` with `subunit = 100`. Always construct major amounts through `Money::from_major` instead of multiplying by `100` manually.
- **Skipping optional arguments in Oxblade:** Write `@money(12.50, None, true)` (using Oxblade's `None`) when passing `convert = true` with the default currency.
