# laravel-rust-money

Rust port of `akaunting/laravel-money` 6.1.0 for Laravel for Rust: exact decimal money value objects, 171 ISO 4217 currencies, allocation, locale formatting, casts, validation rules, and optional Oxblade helpers.

Community package, not affiliated with Laravel.

## Reading order

| If you want to... | Read |
| --- | --- |
| Install the crate and format your first amount | [Getting started](getting-started.md) |
| Understand exact decimals, rounding modes, conversion, and allocation | [Arithmetic and allocation](arithmetic-and-allocation.md) |
| Format amounts for users, locales, and Oxblade templates | [Formatting and Blade](formatting-and-blade.md) |
| Configure defaults, custom currencies, casts, and validation rules | [Configuration, casts, and validation](configuration.md) |
| Follow end-to-end recipes for checkout, invoices, storage, and templates | [Cookbook](cookbook.md) |
| Map PHP `akaunting/laravel-money` calls and differences to Rust | [Migrating from PHP](migrating-from-php.md) |
| Diagnose `MoneyError` variants and common mistakes | [Troubleshooting and FAQ](troubleshooting.md) |
| Review trust boundaries, input limits, and escaping guarantees | [Security](security.md) |

## Crates in this repository

- `laravel-rust-money-core`: framework-free exact `Decimal`, `Currency`, `CurrencyRegistry`, `Money`, locale formatting via `laravel-rust-format-core`, and JSON cast codecs.
- `laravel-rust-money`: Laravel for Rust 0.3 adapter with `MoneyServiceProvider`, `MoneyConfig`, `MoneyManager`, `money()` and `currency()` helpers, `MoneyCast`, `CurrencyCast`, `CurrencyRule`, `CurrencyCode`, optional `database-*` column codecs, and optional `oxblade` directives and components.
