//! Construct, calculate, allocate and format money in USD.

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
