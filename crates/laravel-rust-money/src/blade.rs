//! Oxblade extensions corresponding to PHP's money and currency Blade directives and components.

use std::{fmt, sync::Arc};

use oxblade::{
    Shape,
    encode::e,
    engine::EnvironmentBuilder,
    error::{Error, ErrorKind, Result},
    extend::{ComponentContext, Output},
    loader::Loader,
    render::components::{
        ClassComponent, ComponentInstance, ComponentRegistration, ComponentRender, ComponentServices,
        construct,
    },
    value::{Value, ValueMap},
};
use serde::{
    Deserialize, Deserializer,
    de::{self, Visitor},
};
use serde_json::Value as Json;

use crate::{Decimal, Money, MoneyConfig, MoneyManager, core::MAX_INPUT_LEN};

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
                ComponentRegistration {
                    name: "money",
                    fields: MoneyComponent::<ComponentAmount>::deserialize_shape,
                    construct: construct_money_component,
                },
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
            let amount = finite_decimal(*amount).map_err(render_error)?;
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

fn finite_decimal(amount: f64) -> Result<Decimal> {
    if !amount.is_finite() {
        return Err(amount_error());
    }
    amount.to_string().parse::<Decimal>().map_err(render_error)
}

enum ComponentAmount {
    Int(i64),
    Number(Decimal),
    DecimalStr(String),
}

impl<'de> Deserialize<'de> for ComponentAmount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct AmountVisitor;

        impl<'de> Visitor<'de> for AmountVisitor {
            type Value = ComponentAmount;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a finite number or an amount string of at most 128 bytes")
            }

            fn visit_i64<E: de::Error>(self, amount: i64) -> std::result::Result<Self::Value, E> {
                Ok(ComponentAmount::Int(amount))
            }

            fn visit_u64<E: de::Error>(self, amount: u64) -> std::result::Result<Self::Value, E> {
                self.visit_i128(i128::from(amount))
            }

            fn visit_i128<E: de::Error>(self, amount: i128) -> std::result::Result<Self::Value, E> {
                Decimal::try_from(amount)
                    .map(ComponentAmount::Number)
                    .map_err(E::custom)
            }

            fn visit_u128<E: de::Error>(self, amount: u128) -> std::result::Result<Self::Value, E> {
                self.visit_i128(i128::try_from(amount).map_err(E::custom)?)
            }

            fn visit_f64<E: de::Error>(self, amount: f64) -> std::result::Result<Self::Value, E> {
                finite_decimal(amount)
                    .map(ComponentAmount::Number)
                    .map_err(E::custom)
            }

            fn visit_str<E: de::Error>(self, amount: &str) -> std::result::Result<Self::Value, E> {
                if amount.len() > MAX_INPUT_LEN {
                    return Err(E::invalid_length(amount.len(), &self));
                }
                Ok(ComponentAmount::DecimalStr(amount.to_owned()))
            }

            fn visit_string<E: de::Error>(self, amount: String) -> std::result::Result<Self::Value, E> {
                if amount.len() > MAX_INPUT_LEN {
                    return Err(E::invalid_length(amount.len(), &self));
                }
                Ok(ComponentAmount::DecimalStr(amount))
            }

            fn visit_map<M: de::MapAccess<'de>>(self, _: M) -> std::result::Result<Self::Value, M::Error> {
                Err(de::Error::invalid_type(de::Unexpected::Map, &self))
            }

            fn visit_seq<S: de::SeqAccess<'de>>(self, _: S) -> std::result::Result<Self::Value, S::Error> {
                Err(de::Error::invalid_type(de::Unexpected::Seq, &self))
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> std::result::Result<Self::Value, E> {
                Err(E::invalid_type(de::Unexpected::Bool(value), &self))
            }

            fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
                Err(E::invalid_type(de::Unexpected::Unit, &self))
            }
        }

        deserializer.deserialize_any(AmountVisitor)
    }
}

impl Shape for ComponentAmount {
    fn describe(
        _: &mut oxblade::shape::TypeRegistry,
        _: oxblade::shape::Direction,
    ) -> oxblade::shape::TypeDesc {
        use oxblade::shape::TypeDesc;
        TypeDesc::Union(vec![TypeDesc::Int, TypeDesc::Float, TypeDesc::String])
    }
}

impl AsRef<ComponentAmount> for ComponentAmount {
    fn as_ref(&self) -> &ComponentAmount {
        self
    }
}

struct JsonNumberAmount(ComponentAmount);

impl<'de> Deserialize<'de> for JsonNumberAmount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let amount = text.parse::<Decimal>().map_err(de::Error::custom)?;
        Ok(Self(ComponentAmount::Number(amount)))
    }
}

impl Shape for JsonNumberAmount {
    fn describe(
        registry: &mut oxblade::shape::TypeRegistry,
        direction: oxblade::shape::Direction,
    ) -> oxblade::shape::TypeDesc {
        String::describe(registry, direction)
    }
}

impl AsRef<ComponentAmount> for JsonNumberAmount {
    fn as_ref(&self) -> &ComponentAmount {
        &self.0
    }
}

#[derive(Deserialize, Shape)]
struct MoneyComponent<A> {
    amount: A,
    currency: Option<String>,
    convert: Option<bool>,
}

fn construct_money_component(
    mut input: ValueMap<'_>,
    services: &ComponentServices,
) -> Result<Option<Box<dyn ComponentInstance>>> {
    if let Some(Value::Json(Json::Number(number))) = input.get("amount") {
        // Oxblade passes arbitrary-precision JSON numbers through Serde's map
        // representation. Only a genuine JSON number can take this path.
        let exact = Decimal::from_json_number(number).map_err(render_error)?;
        input.insert("amount".into(), Value::string(exact.to_string()));
        return construct::<MoneyComponent<JsonNumberAmount>>(input, services);
    }
    construct::<MoneyComponent<ComponentAmount>>(input, services)
}

impl<A> ClassComponent for MoneyComponent<A>
where
    A: de::DeserializeOwned + AsRef<ComponentAmount> + Shape + 'static,
{
    fn fields<'a>(&self) -> Result<ValueMap<'a>> {
        let amount = match self.amount.as_ref() {
            ComponentAmount::Int(amount) => Value::Int(*amount),
            ComponentAmount::Number(amount) => Value::string(amount.to_string()),
            ComponentAmount::DecimalStr(amount) => Value::string(amount.clone()),
        };
        Ok(ValueMap::from([
            ("amount".into(), amount),
            (
                "currency".into(),
                self.currency.clone().map_or(Value::Null, Value::string),
            ),
            ("convert".into(), self.convert.map_or(Value::Null, Value::Bool)),
        ]))
    }

    fn render(&self, cx: &ComponentContext<'_, '_>, out: &mut Output) -> Result<ComponentRender> {
        let manager = cx.service::<Arc<MoneyManager>>()?;
        let currency = self.currency.as_deref();
        let money = match self.amount.as_ref() {
            ComponentAmount::Int(amount) => manager.money(*amount, currency, self.convert),
            ComponentAmount::Number(amount) => manager.money(*amount, currency, self.convert),
            ComponentAmount::DecimalStr(amount) => manager.parse_money(amount, currency, self.convert),
        }
        .map_err(render_error)?;
        out.raw(&e(&money.format()))?;
        Ok(ComponentRender::Direct)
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
