#![no_main]

use std::sync::LazyLock;

use laravel_rust_money_core::{Currency, CurrencyRegistry, Money};
use libfuzzer_sys::fuzz_target;

static CURRENCIES: LazyLock<Vec<Currency>> = LazyLock::new(|| {
    let registry = CurrencyRegistry::default();
    registry
        .codes()
        .filter_map(|code| registry.get(code).ok().cloned())
        .collect()
});

fuzz_target!(|data: &[u8]| {
    let Some((&selector, bytes)) = data.split_first() else {
        return;
    };
    if let Ok(text) = std::str::from_utf8(bytes) {
        let currency = &CURRENCIES[usize::from(selector) % CURRENCIES.len()];
        for convert in [false, true] {
            if let Ok(money) = Money::parse(text, currency.clone(), convert) {
                assert_eq!(money.currency().currency(), currency.currency());
                let _ = money.format();
                let _ = money.format_simple();
            }
        }
    }
});
