//! Oxblade extensions corresponding to PHP's money and currency Blade directives and components.

use std::{fmt, sync::Arc};

use oxblade::{
    encode::e,
    engine::EnvironmentBuilder,
    error::{Error, ErrorKind, Result},
    extend::{ComponentContext, Output},
    loader::Loader,
    value::Value,
};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::{Decimal, Money, MoneyConfig, MoneyManager};

/// Installs PHP's `@money`, `@currency`, `<x-money>` and `<x-currency>` in an Oxblade environment.
/// Pass Oxblade's `None` to skip an optional argument, as in `@money(12.50, None, true)`.
///
/// ```
/// use laravel_rust_money::{MoneyConfig, blade};
/// use oxblade::{engine::Environment, loader::MemoryLoader};
/// let env = blade::register(Environment::builder(MemoryLoader::new()), MoneyConfig::default())?.build();
/// assert_eq!(env.render_str(r#"@money(500, "USD")"#, Default::default())?, "$5.00");
/// # Ok::<(), oxblade::error::Error>(())
/// ```
pub fn register<L: Loader>(
    builder: EnvironmentBuilder<L>,
    config: MoneyConfig,
) -> Result<EnvironmentBuilder<L>> {
    let manager = Arc::new(MoneyManager::from_config(config).map_err(render_error)?);
    let money = Arc::clone(&manager);
    let currency = Arc::clone(&manager);

    Ok(builder
        .helper(
            "money",
            Arc::new(move |args| money_helper(&money, args).map(Value::string)),
        )
        .helper(
            "currency",
            Arc::new(move |args| currency_helper(&currency, args).map(Value::string)),
        )
        .directive("money", "{{ money({args}) }}")?
        .directive("currency", "{{ currency({args}) }}")?
        .component_service(manager)
        .component_namespace(
            "laravel-rust-money",
            [
                MoneyComponent::OXBLADE_COMPONENT,
                CurrencyComponent::OXBLADE_COMPONENT,
            ],
        )
        .alias_component("laravel-rust-money::money", "money")
        .alias_component("laravel-rust-money::currency", "currency"))
}

fn money_helper(manager: &MoneyManager, args: &[Value<'_>]) -> Result<String> {
    let [amount, options @ ..] = args else {
        return Err(render_error("money expects an amount"));
    };
    let (currency, convert) = match options {
        [] => (None, None),
        [currency] => (code(currency)?, None),
        [currency, convert] => (code(currency)?, convert_flag(convert)?),
        _ => {
            return Err(render_error(
                "money expects an amount, optional currency and optional convert",
            ));
        }
    };
    let money = match amount {
        Value::Int(amount) => manager.money(*amount, currency, convert).map_err(render_error),
        Value::Float(amount) => {
            // Oxblade has already read the literal as a float. Use its decimal text
            // before doing amount arithmetic or interpreting currency separators.
            let amount = amount.to_string().parse::<Decimal>().map_err(render_error)?;
            manager.money(amount, currency, convert).map_err(render_error)
        }
        Value::Json(amount) => json_money(manager, amount, currency, convert),
        Value::Html(text) => manager.parse_money(text, currency, convert).map_err(render_error),
        value => manager
            .parse_money(value.as_str().ok_or_else(amount_error)?, currency, convert)
            .map_err(render_error),
    }?;
    Ok(money.format())
}

fn currency_helper(manager: &MoneyManager, args: &[Value<'_>]) -> Result<String> {
    let currency = match args {
        [] => None,
        [currency] => code(currency)?,
        _ => return Err(render_error("currency expects at most one code")),
    };
    manager
        .currency(currency)
        .map(|currency| currency.render())
        .map_err(render_error)
}

fn code<'a>(value: &'a Value<'_>) -> Result<Option<&'a str>> {
    match value {
        value if value.is_null() => Ok(None),
        Value::Html(text) => Ok(Some(text)),
        value => value
            .as_str()
            .map(Some)
            .ok_or_else(|| render_error("currency code must be a string or null")),
    }
}

fn convert_flag(value: &Value<'_>) -> Result<Option<bool>> {
    match value {
        value if value.is_null() => Ok(None),
        Value::Bool(flag) | Value::Json(Json::Bool(flag)) => Ok(Some(*flag)),
        _ => Err(render_error("convert must be a boolean or null")),
    }
}

fn json_money(
    manager: &MoneyManager,
    amount: &Json,
    currency: Option<&str>,
    convert: Option<bool>,
) -> Result<Money> {
    match amount {
        Json::Number(amount) => {
            let amount = Decimal::from_json_number(amount).map_err(render_error)?;
            manager.money(amount, currency, convert).map_err(render_error)
        }
        Json::String(amount) => manager
            .parse_money(amount, currency, convert)
            .map_err(render_error),
        _ => Err(amount_error()),
    }
}

fn amount_error() -> Error {
    render_error("money amount must be a number or string")
}

fn render_error(error: impl fmt::Display) -> Error {
    Error::new(ErrorKind::Render, error.to_string(), None)
}

#[derive(Deserialize, oxblade::Shape)]
struct MoneyComponent {
    #[serde(deserialize_with = "Json::deserialize")]
    amount: Json,
    currency: Option<String>,
    convert: Option<bool>,
}

#[oxblade::component("money")]
impl MoneyComponent {
    fn render(&self, cx: &ComponentContext<'_, '_>, out: &mut Output) -> Result<()> {
        let manager = cx.service::<Arc<MoneyManager>>()?;
        let money = json_money(&manager, &self.amount, self.currency.as_deref(), self.convert)?;
        out.raw(&e(&money.format()))
    }
}

#[derive(Deserialize, oxblade::Shape)]
struct CurrencyComponent {
    currency: String,
}

#[oxblade::component("currency")]
impl CurrencyComponent {
    fn render(&self, cx: &ComponentContext<'_, '_>, out: &mut Output) -> Result<()> {
        let manager = cx.service::<Arc<MoneyManager>>()?;
        let currency = manager.currency(Some(&self.currency)).map_err(render_error)?;
        out.raw(&e(&currency.render()))
    }
}
