#![no_main]

use std::sync::LazyLock;

use laravel_rust_money_core::{Currency, CurrencyCastCodec, CurrencyRegistry, Money, MoneyCastCodec};
use libfuzzer_sys::fuzz_target;

static REGISTRY: LazyLock<CurrencyRegistry> = LazyLock::new(CurrencyRegistry::default);

fn assert_round_trip(money: &Money) {
    let encoded = MoneyCastCodec::encode(money).unwrap_or_else(|error| panic!("encode failed: {error}"));
    let decoded = MoneyCastCodec::decode(&encoded, &REGISTRY)
        .unwrap_or_else(|error| panic!("round trip failed: {error}"));
    assert_eq!(decoded.amount(), money.amount());
    assert!(decoded.is_same_currency(money));
}

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(currency) = CurrencyCastCodec::decode(text, &REGISTRY) {
            let encoded = CurrencyCastCodec::encode(&currency);
            let decoded = CurrencyCastCodec::decode(encoded, &REGISTRY)
                .unwrap_or_else(|error| panic!("currency round trip failed: {error}"));
            assert_eq!(decoded.currency(), currency.currency());
        }
        if let Ok(money) = MoneyCastCodec::decode(text, &REGISTRY) {
            assert_round_trip(&money);
            if let Ok(copied) = Money::from_money(&money, Currency::jpy(), false) {
                assert_round_trip(&copied);
            }
        }
    }
});
