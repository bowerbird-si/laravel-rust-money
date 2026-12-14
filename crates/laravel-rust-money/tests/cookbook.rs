//! Compiles and asserts every recipe from `docs/cookbook.md` and `docs/home.toml`.

use laravel::validation::Rules;
use laravel_rust_money::{
    Currency, CurrencyCode, CurrencyRegistry, CurrencyRule, Decimal, IcuData, LocaleFormatOptions, Money,
    MoneyCast, MoneyConfig, MoneyError, MoneyManager, RoundingMode,
};
use serde_json::{Map, json};

#[test]
fn cookbook_checkout_payout() -> Result<(), MoneyError> {
    let usd = Currency::usd();
    let unit_price = Money::from_minor(1999, usd.clone());
    let subtotal = unit_price.multiply(3)?;
    let tax_rate: Decimal = "0.0825".parse()?;
    let tax = subtotal.multiply_with(tax_rate, RoundingMode::HalfEven)?;
    let shipping = Money::from_major("5.00".parse::<Decimal>()?, usd)?;
    let grand_total = subtotal.add(&tax)?.add(&shipping)?;

    let shares = grand_total.allocate_ints(&[85, 15])?;
    let summed = shares[0].add(&shares[1])?;
    assert!(summed.equals(&grand_total)?);
    assert_eq!(grand_total.format(), "$69.92");
    assert_eq!(shares[0].format(), "$59.43");
    assert_eq!(shares[1].format(), "$10.49");
    Ok(())
}

#[test]
fn cookbook_convert_invoice() -> Result<(), MoneyError> {
    let usd_total = Money::parse("$1,548.48", Currency::usd(), true)?;
    let rate: Decimal = "154.25".parse()?;
    let jpy_total = usd_total.convert(Currency::jpy(), rate)?;

    let us_display = usd_total.format_locale(Some("en_US"))?;
    let jp_display = jpy_total.format_locale_with(
        Some("ja_JP"),
        LocaleFormatOptions::default().with_icu(IcuData::Icu72),
    )?;
    let summary = usd_total.format_for_humans(Some("en_US"))?;

    assert_eq!(us_display, "$1,548.48");
    assert_eq!(jp_display, "￥23,885,304");
    assert_eq!(summary, "$1.55K");
    Ok(())
}

#[tokio::test]
async fn cookbook_validate_and_store() -> laravel::Result<()> {
    let registry = CurrencyRegistry::default();
    let rules = Rules::new()
        .field(
            "display_currency",
            [CurrencyRule::with_registry(registry.clone())],
        )
        .field(
            "settlement_currency",
            [CurrencyCode::with_registry(registry.clone())],
        );

    let input = Map::from_iter([
        ("display_currency".to_owned(), json!("eur")),
        ("settlement_currency".to_owned(), json!("EUR")),
    ]);
    rules.validate(&input).await?;

    let cast = MoneyCast::new(Money::from_minor(4995, Currency::eur()));
    let stored = cast.to_stored()?;
    assert_eq!(stored, r#"{"amount":4995,"currency":"EUR"}"#);

    let restored = MoneyCast::from_stored_with(&stored, &registry)?;
    assert_eq!(restored.into_inner().format(), "€49,95");
    Ok(())
}

#[cfg(feature = "oxblade")]
#[test]
fn cookbook_render_receipt() -> oxblade::error::Result<()> {
    use laravel_rust_money::blade;
    use oxblade::{engine::Environment, loader::MemoryLoader};

    let config = MoneyConfig::default().default_currency("USD");
    let env = blade::register(Environment::builder(MemoryLoader::new()), config)?.build();
    let html = env.render_str(
        r#"<p>@money(1995, "USD") (@currency("USD"))</p><p><x-money amount="1000" currency="GBP" convert /></p>"#,
        Default::default(),
    )?;
    assert_eq!(html, "<p>$19.95 (USD (US Dollar))</p><p>£1,000.00</p>");
    Ok(())
}

#[test]
fn cookbook_credit_balance() -> Result<(), MoneyError> {
    let credits = Currency::from_definition("CRD", "Store Credit", 999, None, 2, 100, "CR", false, ".", ",")?;
    let mut registry = CurrencyRegistry::empty();
    registry.insert(credits);

    let config = MoneyConfig::default()
        .default_currency("CRD")
        .currencies(registry);
    let manager = MoneyManager::from_config(config)?;
    let balance = manager.money(2550, None, None)?;
    assert_eq!(balance.format(), "25.50 CR");
    Ok(())
}

#[test]
fn home_toml_and_guide_examples() -> Result<(), MoneyError> {
    let usd = Currency::usd();
    let item = Money::from_minor(1250, usd.clone());
    let shipping = Money::from_major("2.50".parse::<Decimal>()?, usd)?;
    let total = item.multiply(3)?.add(&shipping)?;
    assert_eq!(total.format(), "$40.00");
    assert_eq!(total.format_locale(Some("fr_FR"))?, "40,00\u{a0}$US");

    let shares = total.allocate(&[2.into(), 1.into()])?;
    assert_eq!(shares[0].format(), "$26.67");
    assert_eq!(shares[1].format(), "$13.33");

    let price = Money::from_minor(5, Currency::jpy());
    assert_eq!(
        price.divide_with(2, RoundingMode::HalfUp)?.amount(),
        Decimal::from(3)
    );
    assert_eq!(
        price.divide_with(2, RoundingMode::HalfEven)?.amount(),
        Decimal::from(2)
    );

    let converted =
        Money::from_minor(100, Currency::usd()).convert(Currency::jpy(), "1.555".parse::<Decimal>()?)?;
    assert_eq!(converted.amount(), Decimal::from(156));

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
