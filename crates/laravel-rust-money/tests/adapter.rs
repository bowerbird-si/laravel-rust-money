//! Exercise configuration, application boot, validation and storage through the adapter.

mod support;

use laravel::validation::{Rule, Rules, ValidationError};
use laravel_rust_money::{
    Currency, CurrencyCast, CurrencyCode, CurrencyRegistry, CurrencyRule, Decimal, Money, MoneyCast,
    MoneyConfig, MoneyError, MoneyManager, currency, money, parse_money,
};
use serde_json::{Value, json};

#[tokio::test]
async fn provider_registers_and_boots_with_php_defaults() -> laravel::Result<()> {
    let app = support::builder().create();
    app.boot().await?;
    let first = app.resolve::<MoneyManager>().await;
    let second = app.resolve::<MoneyManager>().await;
    assert!(std::ptr::eq(&*first, &*second));
    assert_eq!(first.default_locale(), "en_GB");
    first.config().validate()?;

    let fixture: Value =
        serde_json::from_str(include_str!("../../../conformance/fixtures/config-defaults.json"))?;
    let cases = fixture["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("missing config cases"));
    let expected = |id: &str| {
        &cases
            .iter()
            .find(|case| case["id"] == id)
            .unwrap_or_else(|| panic!("missing {id}"))["out"]["value"]
    };
    let default_money = first.money(1, None, None)?;
    assert_eq!(
        json!(first.currency(None)?.currency()),
        *expected("config-default-currency")
    );
    assert_eq!(default_money.amount().to_string(), "1");
    assert_eq!(*expected("config-default-convert"), false);
    assert_eq!(
        json!(first.registry().len()),
        *expected("config-currencies-count")
    );
    Ok(())
}

#[tokio::test]
async fn environment_controls_currency_convert_and_locale() -> laravel::Result<()> {
    let app = support::builder()
        .with_envs([
            ("MONEY_DEFAULTS_CURRENCY", "GBP"),
            ("MONEY_DEFAULTS_CONVERT", "true"),
            ("MONEY_LOCALE", "fr-FR"),
            ("APP_LOCALE", "de-DE"),
        ])
        .create();
    app.boot().await?;
    let manager = app.resolve::<MoneyManager>().await;
    assert_eq!(manager.default_locale(), "fr_FR");
    assert_eq!(manager.config().locale.as_deref(), Some("fr_FR"));
    let value = manager.money(1000, None, None)?;
    assert_eq!(value.format(), "£1,000.00");
    assert_eq!(
        manager.format_locale(&value, None)?,
        value.format_locale(Some("fr_FR"))?
    );
    assert_eq!(manager.format_locale(&value, Some("en_GB"))?, "£1,000.00");
    assert_eq!(
        manager.format_for_humans(&value, None)?,
        value.format_for_humans(Some("fr_FR"))?
    );

    app.scope(async || -> Result<(), MoneyError> {
        assert_eq!(money(1000, None, Some(false))?.format(), "£10.00");
        assert_eq!(parse_money("£1,234.56", None, None)?.format(), "£1,234.56");
        assert_eq!(currency(None)?.currency(), "GBP");
        assert_eq!(currency(Some("usd"))?.currency(), "USD");
        Ok(())
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn uses_app_locale_when_money_locale_is_absent() -> laravel::Result<()> {
    let app = support::builder().with_env("APP_LOCALE", "nl-BE").create();
    app.boot().await?;
    assert_eq!(app.resolve::<MoneyManager>().await.default_locale(), "nl_BE");
    Ok(())
}

#[tokio::test]
async fn invalid_currency_and_locale_are_rejected_on_boot() {
    for (variable, value) in [
        ("MONEY_DEFAULTS_CURRENCY", "XYZ"),
        ("MONEY_LOCALE", "not-a-locale"),
    ] {
        let app = support::builder().with_env(variable, value).create();
        let Err(error) = app.boot().await else {
            panic!("bad money settings must prevent boot");
        };
        assert!(
            format!("{error:#}").contains(value) || format!("{error:#}").contains(&value.replace('-', "_"))
        );
    }
}

#[tokio::test]
async fn custom_registry_reaches_helpers_rules_and_casts() -> laravel::Result<()> {
    let custom = Currency::from_definition("ABC", "Test Currency", 999, None, 2, 100, "~", true, ".", ",")?;
    let registry = CurrencyRegistry::from_currencies([custom.clone()]);
    let app = support::builder()
        .with_config(move |config, _| {
            config.set(
                MoneyConfig::default()
                    .currencies(registry)
                    .default_currency("ABC"),
            );
        })
        .create();
    app.boot().await?;
    app.scope(async || -> laravel::Result<()> {
        assert_eq!(money(123, None, None)?.format(), "~1.23");
        assert!(currency(Some("USD")).is_err());
        assert_eq!(CurrencyCast::from_stored("abc")?.as_currency().symbol(), "~");
        assert_eq!(
            MoneyCast::from_stored(r#"{"amount":123,"currency":"ABC"}"#)?
                .as_money()
                .format(),
            "~1.23"
        );
        assert!(validate(CurrencyRule::new().into(), json!("abc")).await.is_ok());
        assert!(validate(CurrencyCode::new().into(), json!("ABC")).await.is_ok());
        assert!(validate(CurrencyCode::new().into(), json!("abc")).await.is_err());
        assert!(validate(CurrencyRule::new().into(), json!("USD")).await.is_err());
        Ok(())
    })
    .await?;

    let explicit = CurrencyRule::with_registry(CurrencyRegistry::from_currencies([custom]));
    assert!(validate(explicit.into(), json!("abc")).await.is_ok());
    Ok(())
}

#[tokio::test]
async fn currency_rules_respect_case_input_type_and_custom_messages() -> laravel::Result<()> {
    let app = support::builder().create();
    app.boot().await?;
    app.scope(async || {
        assert!(validate(CurrencyRule::new().into(), json!("usd")).await.is_ok());
        assert!(validate(CurrencyCode::new().into(), json!("USD")).await.is_ok());
        for value in [
            Value::Null,
            json!(840),
            json!(true),
            json!(["USD"]),
            json!({"code": "USD"}),
        ] {
            assert!(validate(CurrencyRule::new().into(), value.clone()).await.is_err());
            assert!(validate(CurrencyCode::new().into(), value).await.is_err());
        }
        assert_message(
            CurrencyRule::new().with_message("Unknown :attribute.").into(),
            "XYZ",
            "Unknown currency",
        )
        .await;
        assert_message(
            CurrencyRule::new().message("Check :attribute."),
            "XYZ",
            "Check currency",
        )
        .await;
        assert_message(
            CurrencyCode::new()
                .with_message("Use uppercase :attribute.")
                .into(),
            "usd",
            "Use uppercase currency",
        )
        .await;
        assert_message(
            CurrencyCode::new().message("Check casing of :attribute."),
            "usd",
            "Check casing of currency",
        )
        .await;
    })
    .await;
    Ok(())
}

#[test]
fn casts_round_trip_exact_json_and_reject_invalid_payloads() -> Result<(), Box<dyn std::error::Error>> {
    let stored = r#"{"amount":9007199254740993.25,"currency":"USD"}"#;
    let cast = MoneyCast::from_stored(stored)?;
    let serialized = serde_json::to_string(&cast)?;
    assert_eq!(serialized, stored);
    let model_value = serde_json::to_value(&cast)?;
    assert_eq!(
        serde_json::from_value::<MoneyCast>(model_value)?.to_stored()?,
        stored
    );
    assert_eq!(
        serde_json::from_str::<MoneyCast>(&serialized)?
            .into_inner()
            .amount(),
        cast.as_money().amount()
    );

    let code = CurrencyCast::from_stored("usd")?;
    assert_eq!(serde_json::to_string(&code)?, r#""USD""#);
    assert_eq!(
        serde_json::from_str::<CurrencyCast>(r#""USD""#)?
            .into_inner()
            .currency(),
        "USD"
    );
    for invalid in [
        "null",
        "[]",
        "123",
        r#""USD""#,
        r#"{"amount":123}"#,
        r#"{"amount":true,"currency":"USD"}"#,
        r#"{"amount":123,"currency":"XYZ"}"#,
        r#"{"amount":123,"amount":42,"currency":"USD"}"#,
        r#"{"amount":123,"currency":"USD","extra":0}"#,
    ] {
        assert!(serde_json::from_str::<MoneyCast>(invalid).is_err(), "{invalid}");
    }
    for invalid in ["null", "123", r#""XYZ""#, r#""US\nD""#] {
        assert!(
            serde_json::from_str::<CurrencyCast>(invalid).is_err(),
            "{invalid}"
        );
    }
    for (value, currency) in [
        (format!(r#""USD{}""#, " ".repeat(4094)), true),
        (
            format!(r#"{{"amount":1,"currency":"USD{}"}}"#, " ".repeat(4096)),
            false,
        ),
    ] {
        let error = if currency {
            serde_json::from_str::<CurrencyCast>(&value).err()
        } else {
            serde_json::from_str::<MoneyCast>(&value).err()
        };
        assert!(error.is_some_and(|error| error.to_string().contains("exceeds 4096 bytes")));
    }
    Ok(())
}

#[test]
fn money_cast_serde_preserves_copied_fractional_minor_amounts() -> Result<(), Box<dyn std::error::Error>> {
    for text in ["0.5", "1.25"] {
        let amount: Decimal = text.parse()?;
        let source = Money::new(amount, Currency::usd())?;
        let money = Money::from_money(&source, Currency::jpy(), false)?;
        let serialized = serde_json::to_string(&MoneyCast::new(money))?;
        let decoded: MoneyCast = serde_json::from_str(&serialized)?;
        assert_eq!(decoded.as_money().amount(), amount);
        assert_eq!(decoded.as_money().currency().currency(), "JPY");
    }
    Ok(())
}

#[cfg(feature = "database-sqlite")]
#[tokio::test]
async fn sqlite_casts_bind_and_decode_text_columns() -> laravel::Result<()> {
    use laravel::{
        config::database::{ConnectionConfig, Database},
        db::DatabaseManager,
    };

    let db = DatabaseManager::new(&Database::default(), env!("CARGO_MANIFEST_DIR"))
        .connect(ConnectionConfig::new("sqlite::memory:"))?;
    db.query("create table prices (money text, currency text)")
        .statement()
        .await?;
    let stored = r#"{"amount":9007199254740993.25,"currency":"USD"}"#;
    let cast = MoneyCast::from_stored(stored)?;
    let currency = CurrencyCast::from_stored("usd")?;
    db.query("insert into prices values (?, ?)")
        .bind(&cast)
        .bind(currency)
        .statement()
        .await?;
    let row = db
        .query("select * from prices")
        .select_one()
        .await?
        .unwrap_or_else(|| panic!("inserted row missing"));
    assert_eq!(row.try_get::<MoneyCast>("money")?.to_stored()?, stored);
    assert_eq!(row.try_get::<CurrencyCast>("currency")?.to_stored(), "USD");
    for text in ["0.5", "1.25"] {
        let amount: Decimal = text.parse()?;
        let source = Money::new(amount, Currency::usd())?;
        let money = Money::from_money(&source, Currency::jpy(), false)?;
        db.query("insert into prices values (?, 'JPY')")
            .bind(MoneyCast::new(money))
            .statement()
            .await?;
        let row = db
            .query("select * from prices order by rowid desc limit 1")
            .select_one()
            .await?
            .unwrap_or_else(|| panic!("inserted row missing"));
        let decoded = row.try_get::<MoneyCast>("money")?;
        assert_eq!(decoded.as_money().amount(), amount);
        assert_eq!(decoded.as_money().currency().currency(), "JPY");
    }
    Ok(())
}

async fn validate(rule: Rule, value: Value) -> Result<(), ValidationError> {
    Rules::new()
        .field("currency", [rule])
        .validate(&serde_json::Map::from_iter([("currency".to_owned(), value)]))
        .await
}

async fn assert_message(rule: Rule, value: &str, message: &str) {
    match validate(rule, json!(value)).await {
        Err(ValidationError::Invalid(errors)) => {
            assert_eq!(errors.errors()["currency"], [format!("{message}.")]);
        }
        result => panic!("expected field error, found {result:?}"),
    }
}
