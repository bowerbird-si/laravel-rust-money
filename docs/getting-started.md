# Getting started

Install `laravel-rust-money`, construct exact monetary values, register the Laravel for Rust service provider, and enable optional Blade or database features.

## Prerequisites

- Rust 1.99 or newer (edition 2024).
- A `laravel-rust` 0.3 application for the adapter crate, or any Rust project when using `laravel-rust-money-core` standalone.
- When compiling `laravel-rust-format-core` without system `libpcre2`, set `PCRE2_SYS_STATIC=1`.

## Install

Add the adapter crate to your project:

```shellscript
cargo add --git https://github.com/bowerbird-si/laravel-rust-money laravel-rust-money
```

For framework-free usage without `laravel-rust`, install the core crate instead:

```shellscript
cargo add --git https://github.com/bowerbird-si/laravel-rust-money laravel-rust-money-core
```

Enable optional Cargo features when needed:

- `oxblade`: registers `@money`, `@currency`, `<x-money>`, and `<x-currency>` with `oxblade` and `oxblade-laravel`.
- `database-sqlite`, `database-postgres`, `database-mysql`: implements `laravel::db::Decode` and `Into<laravel::db::Value>` for `MoneyCast` and `CurrencyCast`.

## Minimal example

Construct minor and major amounts, run exact checked arithmetic, split a total without losing a cent, and format for display:

```rust
use laravel_rust_money::{Currency, Decimal, Money, MoneyError};

fn main() -> Result<(), MoneyError> {
    let usd = Currency::usd();
    let item = Money::from_minor(1250, usd.clone());
    let shipping = Money::from_major("2.50".parse::<Decimal>()?, usd)?;

    let total = item.multiply(3)?.add(&shipping)?;
    println!("Total: {}", total.format());
    println!("French locale: {}", total.format_locale(Some("fr_FR"))?);

    for share in total.allocate(&[2.into(), 1.into()])? {
        println!("Share: {}", share.format());
    }
    Ok(())
}
```

Output:

```text
Total: $40.00
French locale: 40,00 $US
Share: $26.67
Share: $13.33
```

The same program lives in [`crates/laravel-rust-money/examples/quickstart.rs`](../crates/laravel-rust-money/examples/quickstart.rs).

## Laravel for Rust setup

Register `MoneyServiceProvider` on your application builder:

```rust
use laravel::Application;
use laravel_rust_money::MoneyServiceProvider;

let _builder = Application::configure().with_providers(|providers| {
    providers.add(MoneyServiceProvider);
});
```

On boot, `MoneyServiceProvider` loads `MoneyConfig` from `MONEY_DEFAULTS_CURRENCY`, `MONEY_DEFAULTS_CONVERT`, and `MONEY_LOCALE`, validates the configured currency and locale, and registers `MoneyManager` as a singleton. For Blade templates, enable the `oxblade` Cargo feature and register `oxblade_laravel::BladeServiceProvider` alongside `MoneyServiceProvider`.

## Next

- Learn how exact decimals, rounding modes, and allocation behave in [Arithmetic and allocation](arithmetic-and-allocation.md).
- Configure custom currencies, model casts, and validation rules in [Configuration, casts, and validation](configuration.md).
- Browse end-to-end patterns in the [Cookbook](cookbook.md).
