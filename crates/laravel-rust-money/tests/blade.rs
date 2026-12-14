//! Exercise the Blade registrations directly and in a Laravel application.

#![cfg(feature = "oxblade")]

mod support;

use laravel::view::view;
use laravel_rust_money::{Currency, MoneyConfig, blade};
use oxblade::{engine::Environment, error::ErrorKind, loader::MemoryLoader};
use oxblade_laravel::{BladeEngine, BladeServiceProvider};
use serde_json::Value;

fn environment(config: MoneyConfig) -> oxblade::error::Result<Environment<MemoryLoader>> {
    Ok(blade::register(Environment::builder(MemoryLoader::new()), config)?.build())
}

fn php_render(id: &str) -> String {
    let fixtures: Value = serde_json::from_str(include_str!(
        "../../../conformance/fixtures/laravel-integration.json"
    ))
    .unwrap_or_else(|error| panic!("invalid integration fixtures: {error}"));
    fixtures["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|case| case["id"] == id)
        .and_then(|case| case["out"]["value"]["render"].as_str())
        .unwrap_or_else(|| panic!("missing rendering for {id}"))
        .to_owned()
}

#[test]
fn directives_render_money_and_currency() -> oxblade::error::Result<()> {
    let env = environment(MoneyConfig::default())?;
    for (template, expected) in [
        (r#"@money(500, "USD")"#, "$5.00".to_owned()),
        (r#"@money(1000, "GBP", true)"#, php_render("helper-money-convert")),
        (r#"@currency("USD")"#, php_render("helper-currency-default")),
        ("@currency()", php_render("helper-currency-default")),
        (r#"{{ money("$1,000.00", None, true) }}"#, "$1,000.00".to_owned()),
        ("@money(12.34, None, true)", "$12.34".to_owned()),
    ] {
        assert_eq!(
            env.render_str(template, Default::default())?,
            expected,
            "{template}"
        );
    }
    Ok(())
}

#[test]
fn components_render_money_and_currency() -> oxblade::error::Result<()> {
    let env = environment(MoneyConfig::default())?;
    for (template, expected) in [
        (r#"<x-money amount="1000" />"#, php_render("cast-money-get-valid")),
        (r#"<x-money amount="1000" convert />"#, "$1,000.00".to_owned()),
        (
            r#"<x-money amount="1000" currency="GBP" convert />"#,
            php_render("helper-money-convert"),
        ),
        (
            r#"<x-currency currency="USD" />"#,
            php_render("helper-currency-default"),
        ),
        (
            r#"<x-money :amount="12.34" :convert="true" />"#,
            "$12.34".to_owned(),
        ),
    ] {
        assert_eq!(
            env.render_str(template, Default::default())?,
            expected,
            "{template}"
        );
    }
    Ok(())
}

#[test]
fn bound_json_numbers_keep_their_decimal_digits() -> Result<(), Box<dyn std::error::Error>> {
    let env = environment(MoneyConfig::default())?;
    let amount: Value = serde_json::from_str("900719925474099325e-2")?;
    let data = oxblade::value::ValueMap::from([("amount".into(), oxblade::value::Value::Json(&amount))]);
    assert_eq!(
        env.render_str(r#"@money(amount)|<x-money :amount="amount" />"#, data,)?,
        "$90,071,992,547,409.93|$90,071,992,547,409.93",
    );
    Ok(())
}

#[test]
fn templates_apply_config_defaults_and_explicit_overrides() -> oxblade::error::Result<()> {
    let env = environment(
        MoneyConfig::default()
            .default_currency("GBP")
            .default_convert(true),
    )?;
    assert_eq!(
        env.render_str(
            r#"@money(1000)|@money(1000, None, false)|@money(1000, "USD", None)|<x-money amount="1000" />|<x-money amount="1000" :convert="false" />"#,
            Default::default(),
        )?,
        "£1,000.00|£10.00|$1,000.00|£1,000.00|£10.00",
    );
    Ok(())
}

#[test]
fn invalid_template_inputs_fail_rendering() -> oxblade::error::Result<()> {
    let env = environment(MoneyConfig::default())?;
    for template in [
        "@money()",
        "@money(false)",
        r#"@money("invalid")"#,
        r#"@money(100, "XYZ")"#,
        "@money(100, None, 1)",
        "@money(100, None, true, true)",
        "@currency(false)",
        r#"@currency("USD", "GBP")"#,
        r#"<x-money amount="invalid" />"#,
        r#"<x-money amount="100" :convert="1" />"#,
        r#"<x-currency currency="XYZ" />"#,
    ] {
        match env.render_str(template, Default::default()) {
            Err(error) => assert_eq!(error.kind, ErrorKind::Render, "{template}: {error}"),
            Ok(output) => panic!("{template} unexpectedly rendered as {output}"),
        }
    }
    Ok(())
}

#[test]
fn directives_and_components_reject_non_scalar_and_oversized_amounts() -> oxblade::error::Result<()> {
    use oxblade::value::{Value as BladeValue, ValueMap};
    use serde_json::json;

    let env = environment(MoneyConfig::default())?;
    let inputs = [
        json!({"amount": 100}),
        json!({"$serde_json::private::Number": "100"}),
        json!([100]),
        json!(true),
        Value::Null,
        json!("1".repeat(129)),
    ];
    let values = inputs.iter().map(BladeValue::Json).chain([
        BladeValue::Float(f64::NAN),
        BladeValue::Float(f64::INFINITY),
        BladeValue::Float(f64::NEG_INFINITY),
    ]);
    for value in values {
        for template in [r#"@money(amount)"#, r#"<x-money :amount="amount" />"#] {
            let data = ValueMap::from([("amount".into(), value.clone())]);
            match env.render_str(template, data) {
                Err(error) => assert_eq!(error.kind, ErrorKind::Render, "{template}: {error}"),
                Ok(output) => panic!("{template} unexpectedly rendered as {output}"),
            }
        }
    }
    Ok(())
}

#[test]
fn custom_currency_markup_is_escaped_in_every_entry_point() -> Result<(), Box<dyn std::error::Error>> {
    let custom = Currency::from_definition("ABC", "<script>", 999, None, 2, 100, "<script>", true, ".", ",")?;
    let env = environment(
        MoneyConfig::default()
            .with_currency(custom)
            .default_currency("ABC"),
    )?;
    let html = env.render_str(
        r#"{{ money(500) }}|@money(500)|<x-money amount="500" />|{{ currency() }}|@currency()|<x-currency currency="ABC" />"#,
        Default::default(),
    )?;
    assert_eq!(
        html,
        "&lt;script&gt;5.00|&lt;script&gt;5.00|&lt;script&gt;5.00|ABC (&lt;script&gt;)|ABC (&lt;script&gt;)|ABC (&lt;script&gt;)",
    );
    Ok(())
}

#[tokio::test]
async fn provider_renders_with_final_laravel_configuration() -> laravel::Result<()> {
    let app = support::builder()
        .with_providers(|providers| {
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_config(|config, _| {
            config.set(
                MoneyConfig::default()
                    .default_currency("GBP")
                    .default_convert(true),
            );
        })
        .with_views(|views, _| {
            views.namespace("money-test", laravel::embed!("tests/views"));
        })
        .create();
    app.boot().await?;
    let html = app
        .scope(async || view("money-test::money", ()).render())
        .await?
        .into_string();
    assert_eq!(
        html.trim(),
        "£1,000.00|£1,000.00|GBP (Pound Sterling)|USD (US Dollar)"
    );
    Ok(())
}
