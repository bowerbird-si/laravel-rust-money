//! Replay PHP's integration fixtures inside a real Laravel application.

mod support;

use laravel::validation::{Rule, Rules, ValidationError};
use laravel_rust_money::{
    Currency, CurrencyCast, CurrencyCode, CurrencyRule, Decimal, Money, MoneyCast, MoneyError,
};
use serde_json::{Value, json};

#[tokio::test]
async fn laravel_integration_fixtures() -> laravel::Result<()> {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../conformance/fixtures/laravel-integration.json"
    ))?;
    assert_eq!(fixture["group"], "laravel-integration");
    let cases = fixture["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("missing cases"));
    assert!(!cases.is_empty());

    let app = support::builder().create();
    app.boot().await?;
    app.scope(async || {
        for case in cases {
            let input = &case["in"];
            let expected = &case["out"];
            let id = string(&case["id"]);
            match string(&input["fn"]) {
                "cast.money_set_invalid" | "cast.currency_set_invalid" => {
                    // Compile-fail examples exercise this boundary on the cast constructors.
                    assert_eq!(expected["ok"], false, "{id}");
                    assert_eq!(expected["exception"], "UnexpectedValueException", "{id}");
                }
                "rule.currency_rule" => {
                    assert_eq!(expected["ok"], true, "{id}");
                    let error = validate(CurrencyRule::new().into(), &input["value"]).await;
                    assert_eq!(error.is_none(), expected["value"]["passes"], "{id}");
                    if let Some(message) = error {
                        assert_eq!(message, expected["value"]["message"], "{id}");
                    }
                }
                "rule.currency_code" => {
                    assert_eq!(expected["ok"], true, "{id}");
                    let error = validate(CurrencyCode::new().into(), &input["value"]).await;
                    assert_eq!(error.is_none(), expected["value"]["passes"], "{id}");
                    if let Some(message) = error {
                        assert_eq!(message, "validation.custom.invalid_currency", "{id}");
                    }
                }
                _ => match replay_value(input) {
                    Ok(actual) => {
                        assert_eq!(expected["ok"], true, "{id}");
                        assert_eq!(actual, expected["value"], "{id}");
                    }
                    Err(error) => {
                        assert_eq!(expected["ok"], false, "{id}: {error}");
                        assert!(
                            matches!(error, MoneyError::InvalidCastPayload { .. }),
                            "{id}: {error}"
                        );
                        assert_eq!(expected["exception"], "UnexpectedValueException", "{id}");
                    }
                },
            }
        }
    })
    .await;
    Ok(())
}

async fn validate(rule: Rule, value: &Value) -> Option<String> {
    let input = serde_json::Map::from_iter([("currency".to_owned(), value.clone())]);
    match Rules::new().field("currency", [rule]).validate(&input).await {
        Ok(()) => None,
        Err(ValidationError::Invalid(errors)) => {
            let messages = &errors.errors()["currency"];
            assert_eq!(messages.len(), 1);
            messages.first().cloned()
        }
        Err(error) => panic!("validation did not finish: {error}"),
    }
}

fn replay_value(input: &Value) -> Result<Value, MoneyError> {
    let code = input["currency"].as_str();
    let amount = || match &input["amount"] {
        Value::Number(number) => Decimal::from_json_number(number),
        Value::String(number) => number.parse(),
        value => panic!("expected fixture amount, found {value}"),
    };
    let stored = || {
        input["value"]
            .as_str()
            .ok_or_else(|| MoneyError::InvalidCastPayload {
                reason: "expected a stored string".to_owned(),
            })
    };
    Ok(match string(&input["fn"]) {
        "cast.money_get" => inspect_money(MoneyCast::from_stored(stored()?)?.as_money()),
        "cast.money_set" => {
            json!(MoneyCast::new(laravel_rust_money::money(amount()?, code, Some(false))?).to_stored()?)
        }
        "cast.currency_get" => inspect_currency(CurrencyCast::from_stored(stored()?)?.as_currency()),
        "cast.currency_set" => json!(CurrencyCast::new(laravel_rust_money::currency(code)?).to_stored()),
        "helper.money" => inspect_money(&laravel_rust_money::money(
            amount()?,
            code,
            input["convert"].as_bool(),
        )?),
        "helper.currency" => inspect_currency(&laravel_rust_money::currency(code)?),
        other => panic!("unhandled integration fixture {other}"),
    })
}

fn string(value: &Value) -> &str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("expected fixture text, found {value}"))
}

fn inspect_money(money: &Money) -> Value {
    json!({
        "amount": money.amount().to_json_number(),
        "rounded_amount": money.rounded_amount().to_json_number(),
        "value": money.value().to_json_number(),
        "currency": money.currency().currency(),
        "formatted": money.format(),
        "render": money.render(),
    })
}

fn inspect_currency(currency: &Currency) -> Value {
    json!({
        "currency": currency.currency(),
        "name": currency.name(),
        "code": currency.code(),
        "rate": currency.rate().to_json_number(),
        "precision": currency.precision(),
        "subunit": currency.subunit(),
        "symbol": currency.symbol(),
        "symbol_first": currency.is_symbol_first(),
        "decimal_mark": currency.decimal_mark(),
        "thousands_separator": currency.thousands_separator(),
        "prefix": currency.prefix(),
        "suffix": currency.suffix(),
        "render": currency.render(),
    })
}
