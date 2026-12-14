//! Replays the pinned PHP fixtures against the framework-free API.

use laravel_rust_money_core::{
    Currency, CurrencyCastCodec, CurrencyRegistry, DEFAULT_CONVERT, DEFAULT_CURRENCY, Decimal,
    HumanFormatOptions, IcuData, LocaleFormatOptions, Money, MoneyCastCodec, MoneyError, RoundingMode,
    normalize_locale,
};
use serde_json::{Value, json};

const REGISTRY_COUNT: usize = 171;

#[test]
fn config_defaults() {
    replay_group(
        include_str!("../../../conformance/fixtures/config-defaults.json"),
        "config-defaults",
        config_case,
    );
}

#[test]
fn currencies() {
    replay_group(
        include_str!("../../../conformance/fixtures/currency.json"),
        "currency",
        currency_case,
    );
}

#[test]
fn money_construction() {
    replay_group(
        include_str!("../../../conformance/fixtures/money-construct.json"),
        "money-construct",
        construct_case,
    );
}

#[test]
fn money_arithmetic() {
    replay_group(
        include_str!("../../../conformance/fixtures/money-arithmetic.json"),
        "money-arithmetic",
        arithmetic_case,
    );
}

#[test]
fn money_formatting() {
    replay_group(
        include_str!("../../../conformance/fixtures/money-format.json"),
        "money-format",
        format_case,
    );
}

#[test]
fn laravel_core_behaviors() {
    replay_group(
        include_str!("../../../conformance/fixtures/laravel-integration.json"),
        "laravel-integration",
        integration_case,
    );
}

type CaseResult = Result<Value, MoneyError>;

struct FixtureContext {
    registry: CurrencyRegistry,
    icu: IcuData,
}

fn replay_group(fixture: &str, group: &str, replay: fn(&Value, &FixtureContext) -> CaseResult) {
    let fixture: Value = fixture.parse().unwrap_or_else(|error| panic!("{group}: {error}"));
    assert_eq!(fixture["group"], group);
    let version = string(&fixture["generated_by"]["icu"]);
    let icu = version
        .split('.')
        .next()
        .and_then(|major| major.parse().ok())
        .and_then(IcuData::from_major)
        .unwrap_or_else(|| panic!("unsupported fixture ICU version {version}"));
    let context = FixtureContext {
        registry: CurrencyRegistry::default(),
        icu,
    };
    let cases = array(&fixture["cases"]);
    assert!(!cases.is_empty());
    for case in cases {
        let id = string(&case["id"]);
        let input = &case["in"];
        let expected = &case["out"];
        if let Some(exception) = compile_time_case(input) {
            // The matching compile-fail doctests check the API boundary.
            assert_eq!(expected["ok"], false, "{id}");
            assert_eq!(expected["exception"], exception, "{id}");
            continue;
        }
        match replay(input, &context) {
            Ok(actual) => {
                assert_eq!(expected["ok"], true, "{id} unexpectedly succeeded: {actual}");
                assert_eq!(actual, expected["value"], "{id}");
            }
            Err(error) => {
                assert_eq!(expected["ok"], false, "{id}: {error}");
                assert_eq!(expected["exception"], php_exception(&error), "{id}: {error}");
            }
        }
    }
}

fn compile_time_case(input: &Value) -> Option<&'static str> {
    match string(&input["fn"]) {
        "money.static_factory_missing" => Some(r"Akaunting\Money\Exceptions\UnexpectedAmountException"),
        "cast.money_set_invalid" | "cast.currency_set_invalid" => Some("UnexpectedValueException"),
        _ => None,
    }
}

fn php_exception(error: &MoneyError) -> &'static str {
    match error {
        MoneyError::UnknownCurrency { .. } | MoneyError::InvalidRoundingMode { .. } => "OutOfBoundsException",
        MoneyError::CurrencyMismatch { .. }
        | MoneyError::DivisionByZero
        | MoneyError::InvalidAllocationRatios { .. } => "InvalidArgumentException",
        MoneyError::InvalidAmount { .. } => r"Akaunting\Money\Exceptions\UnexpectedAmountException",
        MoneyError::InvalidCastPayload { .. } => "UnexpectedValueException",
        _ => panic!("unexpected failure: {error}"),
    }
}

fn string(value: &Value) -> &str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("fixture requires a string, found {value}"))
}

fn array(value: &Value) -> &[Value] {
    value
        .as_array()
        .unwrap_or_else(|| panic!("fixture requires an array, found {value}"))
}

fn decimal(value: &Value) -> Result<Decimal, MoneyError> {
    match value {
        Value::Number(number) => number.to_string().parse(),
        _ => Err(MoneyError::InvalidAmount {
            input: value.to_string(),
        }),
    }
}

fn fixture_money(input: &Value, currency: Currency, convert: bool) -> Result<Money, MoneyError> {
    if let Some(input) = input.as_str() {
        Money::parse(input, currency, convert)
    } else {
        Money::with_convert(decimal(input)?, currency, convert)
    }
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

fn config_case(input: &Value, context: &FixtureContext) -> CaseResult {
    Ok(match string(&input["fn"]) {
        "config.default_currency" => json!(DEFAULT_CURRENCY),
        "config.default_convert" => json!(DEFAULT_CONVERT),
        "config.currencies_count" => {
            assert_eq!(context.registry.len(), REGISTRY_COUNT);
            json!(context.registry.len())
        }
        "config.currency" => {
            let code = string(&input["code"]);
            let currency = context.registry.get(code)?;
            json!({
                "name": currency.name(),
                "code": currency.code(),
                "precision": currency.precision(),
                "subunit": currency.subunit(),
                "symbol": currency.symbol(),
                "symbol_first": currency.is_symbol_first(),
                "decimal_mark": currency.decimal_mark(),
                "thousands_separator": currency.thousands_separator(),
            })
        }
        function => panic!("unhandled config case {function}"),
    })
}

fn currency_case(input: &Value, _: &FixtureContext) -> CaseResult {
    let get = || Currency::new(string(&input["code"]));
    Ok(match string(&input["fn"]) {
        "currency.inspect" => inspect_currency(&get()?),
        "currency.static_factory" => {
            let currency = match string(&input["code"]) {
                "USD" => Currency::usd(),
                "TRY" => Currency::try_lira(),
                other => panic!("unhandled currency factory {other}"),
            };
            inspect_currency(&currency)
        }
        "currency.equals" => {
            json!(Currency::new(string(&input["a"]))?.equals(&Currency::new(string(&input["b"]))?))
        }
        "currency.render" => {
            let currency = get()?;
            json!({"render": currency.render(), "to_string": currency.to_string()})
        }
        "currency.to_array" => get()?.to_json_value(),
        "currency.to_json" => json!(get()?.to_json()?),
        "currency.custom_registry" => {
            let code = string(&input["code"]);
            let custom =
                Currency::from_definition(code, "Custom Currency", 999, None, 2, 100, "A", true, ".", ",")?;
            let mut registry = CurrencyRegistry::empty();
            assert!(registry.is_empty());
            assert!(registry.insert(custom).is_none());
            json!({
                "keys": registry.codes().collect::<Vec<_>>(),
                "custom": inspect_currency(registry.get(code)?),
                "missing_rejected": matches!(
                    registry.get(string(&input["lookup_missing"])),
                    Err(MoneyError::UnknownCurrency { .. })
                ),
            })
        }
        function => panic!("unhandled currency case {function}"),
    })
}

fn construct_case(input: &Value, _: &FixtureContext) -> CaseResult {
    let currency = || Currency::new(string(&input["currency"]));
    let convert = input["convert"].as_bool().unwrap_or(DEFAULT_CONVERT);
    let build = || fixture_money(&input["amount"], currency()?, convert);
    Ok(match string(&input["fn"]) {
        "money.construct" => inspect_money(&build()?),
        "money.from_money" => {
            let original = fixture_money(&input["amount"], currency()?, false)?;
            inspect_money(&Money::from_money(&original, currency()?, convert)?)
        }
        "money.from_closure" => {
            let value = decimal(&input["amount"])?;
            inspect_money(&Money::from_fn(|| value, currency()?, convert)?)
        }
        "money.static_factory" => {
            assert_eq!(input["currency"], "USD");
            inspect_money(&Money::usd(decimal(&input["amount"])?, convert)?)
        }
        "money.locale" => json!(normalize_locale(input["set"].as_str())),
        "money.same_currency" => {
            let a = Money::of(string(&input["a"]), 100, false)?;
            let b = Money::of(string(&input["b"]), 100, false)?;
            json!(a.is_same_currency(&b))
        }
        "money.to_array" => build()?.to_json_value(),
        "money.to_json" => json!(build()?.to_json()?),
        function => panic!("unhandled construction case {function}"),
    })
}

fn arithmetic_case(input: &Value, _: &FixtureContext) -> CaseResult {
    let mode = || {
        RoundingMode::try_from(
            input["mode"]
                .as_i64()
                .unwrap_or_else(|| panic!("missing rounding mode")),
        )
    };
    let build =
        |value: &str, code: &str| fixture_money(&input[value], Currency::new(string(&input[code]))?, false);
    let binary = || Ok::<_, MoneyError>((build("a", "currency_a")?, build("b", "currency_b")?));
    Ok(match string(&input["fn"]) {
        "money.compare" => {
            let (a, b) = binary()?;
            json!({
                "compare": a.compare(&b)?,
                "equals": a.equals(&b)?,
                "greater_than": a.greater_than(&b)?,
                "greater_than_or_equal": a.greater_than_or_equal(&b)?,
                "less_than": a.less_than(&b)?,
                "less_than_or_equal": a.less_than_or_equal(&b)?,
            })
        }
        "money.predicates" => {
            let money = build("amount", "currency")?;
            json!({"is_zero": money.is_zero(), "is_positive": money.is_positive(), "is_negative": money.is_negative()})
        }
        "money.add" => {
            let (a, b) = binary()?;
            inspect_money(&a.add(&b)?)
        }
        "money.subtract" => {
            let (a, b) = binary()?;
            inspect_money(&a.subtract(&b)?)
        }
        "money.add_scalar" => {
            inspect_money(&build("a", "currency")?.add_amount(decimal(&input["b"])?, mode()?)?)
        }
        "money.subtract_scalar" => {
            inspect_money(&build("a", "currency")?.subtract_amount(decimal(&input["b"])?, mode()?)?)
        }
        "money.multiply" => {
            inspect_money(&build("a", "currency")?.multiply_with(decimal(&input["factor"])?, mode()?)?)
        }
        "money.divide" => {
            inspect_money(&build("a", "currency")?.divide_with(decimal(&input["divisor"])?, mode()?)?)
        }
        "money.convert" => inspect_money(&build("a", "from")?.convert_with(
            Currency::new(string(&input["to"]))?,
            decimal(&input["ratio"])?,
            mode()?,
        )?),
        "money.round" => {
            let money = Money::of(string(&input["currency"]), 0, false)?;
            json!(
                money
                    .round_amount(decimal(&input["value"])?, mode()?)?
                    .to_json_number()
            )
        }
        "money.allocate" => {
            let ratios = array(&input["ratios"])
                .iter()
                .map(decimal)
                .collect::<Result<Vec<_>, _>>()?;
            let parts = build("amount", "currency")?.allocate(&ratios)?;
            json!(parts.iter().map(inspect_money).collect::<Vec<_>>())
        }
        function => panic!("unhandled arithmetic case {function}"),
    })
}

fn format_case(input: &Value, context: &FixtureContext) -> CaseResult {
    let money = fixture_money(
        &input["amount"],
        Currency::new(string(&input["currency"]))?,
        input["convert"].as_bool().unwrap_or(DEFAULT_CONVERT),
    )?;
    let locale = input["locale"].as_str();
    let digits = input["max_fraction_digits"].as_u64().map(|digits| {
        u8::try_from(digits).unwrap_or_else(|_| panic!("fixture precision out of range: {digits}"))
    });
    let text = match string(&input["fn"]) {
        "money.format" => money.format(),
        "money.format_simple" => money.format_simple(),
        "money.format_without_zeroes" => money.format_without_zeroes(),
        "money.format_for_humans" => money.format_for_humans_with(
            locale,
            HumanFormatOptions::default()
                .with_icu(context.icu)
                .with_max_fraction_digits(digits),
        )?,
        "money.format_locale" => money.format_locale_with(
            locale,
            LocaleFormatOptions::default()
                .with_icu(context.icu)
                .with_max_fraction_digits(digits),
        )?,
        function => panic!("unhandled formatting case {function}"),
    };
    Ok(json!(text))
}

fn integration_case(input: &Value, context: &FixtureContext) -> CaseResult {
    let cast_value = || {
        input["value"]
            .as_str()
            .ok_or_else(|| MoneyError::InvalidCastPayload {
                reason: "PHP cast input must be a string".into(),
            })
    };
    let currency = || Currency::new(input["currency"].as_str().unwrap_or(DEFAULT_CURRENCY));
    Ok(match string(&input["fn"]) {
        "cast.money_get" => inspect_money(&MoneyCastCodec::decode(cast_value()?, &context.registry)?),
        "cast.money_set" => json!(MoneyCastCodec::encode(&fixture_money(
            &input["amount"],
            currency()?,
            false
        )?)?),
        "cast.currency_get" => {
            inspect_currency(&CurrencyCastCodec::decode(cast_value()?, &context.registry)?)
        }
        "cast.currency_set" => json!(CurrencyCastCodec::encode(&currency()?)),
        "rule.currency_rule" => json!({
            "passes": input["value"].as_str().is_some_and(|code| context.registry.contains_case_insensitive(code)),
            "message": "money.invalid-currency",
        }),
        "rule.currency_code" => json!({
            "passes": input["value"].as_str().is_some_and(|code| context.registry.contains_case_sensitive(code)),
        }),
        "helper.money" => inspect_money(&context.registry.money(
            input["currency"].as_str().unwrap_or(DEFAULT_CURRENCY),
            decimal(&input["amount"])?,
            input["convert"].as_bool().unwrap_or(DEFAULT_CONVERT),
        )?),
        "helper.currency" => inspect_currency(&currency()?),
        function => panic!("unhandled integration case {function}"),
    })
}
