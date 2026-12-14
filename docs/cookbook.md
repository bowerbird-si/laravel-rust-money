# Cookbook

End-to-end recipes for checkout totals, multi-currency invoice conversion, database persistence with validation, Oxblade rendering, and custom currency registries.

Every code pattern on this page is compile-checked and asserted in [`crates/laravel-rust-money/tests/cookbook.rs`](../crates/laravel-rust-money/tests/cookbook.rs).

## 1. Checkout subtotal, tax, and exact split allocation

**Goal:** Calculate a line-item subtotal, add rounded tax and shipping in exact decimal math, and split the total across merchant and platform payout shares without losing a cent.

**Setup:** Default features of `laravel-rust-money`.

```rust
use laravel_rust_money::{Currency, Decimal, Money, MoneyError, RoundingMode};

fn checkout_payout() -> Result<(String, Vec<String>), MoneyError> {
    let usd = Currency::usd();
    let unit_price = Money::from_minor(1999, usd.clone());
    let subtotal = unit_price.multiply(3)?;
    let tax_rate: Decimal = "0.0825".parse()?;
    let tax = subtotal.multiply_with(tax_rate, RoundingMode::HalfEven)?;
    let shipping = Money::from_major("5.00".parse::<Decimal>()?, usd)?;
    let grand_total = subtotal.add(&tax)?.add(&shipping)?;

    // Split 85% merchant / 15% platform without losing any cent.
    let shares = grand_total.allocate_ints(&[85, 15])?;
    let summed = shares[0].add(&shares[1])?;
    assert!(summed.equals(&grand_total)?);

    Ok((
        grand_total.format(),
        shares.iter().map(Money::format).collect(),
    ))
}
```

**How it works and pitfalls:** Every intermediate stays exact in `Decimal`. Pass `RoundingMode` explicitly when tax rules specify half-even or half-up rounding. Always keep the currency matched; `add` returns `MoneyError::CurrencyMismatch` if two line items use different currencies.

## 2. Multi-currency invoice conversion and locale display

**Goal:** Convert a USD invoice into JPY using an explicit exchange rate and format both amounts for customer locales.

**Setup:** Default features of `laravel-rust-money`.

```rust
use laravel_rust_money::{Currency, Decimal, IcuData, LocaleFormatOptions, Money, MoneyError};

fn convert_invoice() -> Result<(String, String, String), MoneyError> {
    let usd_total = Money::parse("$1,548.48", Currency::usd(), true)?;
    let rate: Decimal = "154.25".parse()?;
    let jpy_total = usd_total.convert(Currency::jpy(), rate)?;

    let us_display = usd_total.format_locale(Some("en_US"))?;
    let jp_display = jpy_total.format_locale_with(
        Some("ja_JP"),
        LocaleFormatOptions::default().with_icu(IcuData::Icu72),
    )?;
    let summary = usd_total.format_for_humans(Some("en_US"))?;
    Ok((us_display, jp_display, summary))
}
```

**How it works and pitfalls:** `convert()` rounds at the target currency's precision (`0` for JPY). Exchange rates are supplied by your application; `Currency::rate()` is informational metadata unless you pass it explicitly. `format_locale()` returns `MoneyError::UnsupportedLocale` for unknown locale identifiers and `MoneyError::Overflow` if a value cannot round-trip cleanly into `laravel-rust-format`.

## 3. Validate input currencies and persist with `MoneyCast`

**Goal:** Validate incoming API payloads with strict uppercase ISO codes (`CurrencyCode`) or case-insensitive codes (`CurrencyRule`), then serialize and reload amounts through `MoneyCast`.

**Setup:** Register `MoneyServiceProvider` in your `laravel::Application`. Enable `database-sqlite`, `database-postgres`, or `database-mysql` to bind `MoneyCast` directly to SQL columns.

```rust
use laravel::validation::Rules;
use laravel_rust_money::{Currency, CurrencyCode, CurrencyRegistry, CurrencyRule, Money, MoneyCast};
use serde_json::{Map, json};

async fn validate_and_store() -> laravel::Result<Money> {
    let registry = CurrencyRegistry::default();
    let rules = Rules::new()
        .field("display_currency", [CurrencyRule::with_registry(registry.clone())])
        .field("settlement_currency", [CurrencyCode::with_registry(registry.clone())]);

    let input = Map::from_iter([
        ("display_currency".to_owned(), json!("eur")),
        ("settlement_currency".to_owned(), json!("EUR")),
    ]);
    rules.validate(&input).await?;

    let cast = MoneyCast::new(Money::from_minor(4995, Currency::eur()));
    let stored = cast.to_stored()?;
    assert_eq!(stored, r#"{"amount":4995,"currency":"EUR"}"#);

    let restored = MoneyCast::from_stored_with(&stored, &registry)?;
    Ok(restored.into_inner())
}
```

**How it works and pitfalls:** `CurrencyRule` accepts `"eur"` while `CurrencyCode` rejects lowercase `"eur"` and accepts only `"EUR"`, matching PHP. `MoneyCast::from_stored` rejects payloads over 4096 bytes, unknown JSON keys, and duplicate fields.

## 4. Render invoice totals safely in Oxblade

**Goal:** Format money and currency labels in Blade templates using `@money`, `@currency`, `<x-money>`, and `<x-currency>` with HTML escaping.

**Setup:** Enable the `oxblade` feature and register both `oxblade_laravel::BladeServiceProvider` and `MoneyServiceProvider` (or call `blade::register` on a standalone `EnvironmentBuilder`).

```rust
use laravel_rust_money::{MoneyConfig, blade};
use oxblade::{engine::Environment, loader::MemoryLoader};

fn render_receipt() -> oxblade::error::Result<String> {
    let config = MoneyConfig::default().default_currency("USD");
    let env = blade::register(Environment::builder(MemoryLoader::new()), config)?.build();
    env.render_str(
        r#"<p>@money(1995, "USD") (@currency("USD"))</p><p><x-money amount="1000" currency="GBP" convert /></p>"#,
        Default::default(),
    )
}
```

**How it works and pitfalls:** Invalid currency codes or malformed amounts return an `oxblade::error::Error` at render time. Custom currency symbols containing HTML special characters are escaped automatically in directives, helpers, and components.

## 5. Run a custom currency registry for internal credits

**Goal:** Add a non-ISO currency (`CRD`) without mutating global state so isolated tests and multi-tenant services never interfere with each other.

**Setup:** Configure `MoneyConfig` and build a `MoneyManager`.

```rust
use laravel_rust_money::{Currency, CurrencyRegistry, MoneyConfig, MoneyError, MoneyManager};

fn credit_balance() -> Result<String, MoneyError> {
    let credits = Currency::from_definition("CRD", "Store Credit", 999, None, 2, 100, "CR", false, ".", ",")?;
    let mut registry = CurrencyRegistry::empty();
    registry.insert(credits);

    let config = MoneyConfig::default()
        .default_currency("CRD")
        .currencies(registry);
    let manager = MoneyManager::from_config(config)?;
    let balance = manager.money(2550, None, None)?;
    Ok(balance.format())
}
```

**How it works and pitfalls:** Unlike PHP's static `Currency::setCurrencies(...)`, `CurrencyRegistry` is owned per `MoneyConfig` / `MoneyManager`, so parallel tests and multiple applications in one process never clobber each other's currencies.
