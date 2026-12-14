#![no_main]

use std::sync::LazyLock;

use laravel_rust_money_core::{CurrencyRegistry, MoneyCastCodec};
use libfuzzer_sys::fuzz_target;

static REGISTRY: LazyLock<CurrencyRegistry> = LazyLock::new(CurrencyRegistry::default);

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data)
        && let Ok(money) = MoneyCastCodec::decode(text, &REGISTRY)
    {
        let encoded = MoneyCastCodec::encode(&money).unwrap_or_else(|error| panic!("encode failed: {error}"));
        let decoded = MoneyCastCodec::decode(&encoded, &REGISTRY)
            .unwrap_or_else(|error| panic!("round trip failed: {error}"));
        assert_eq!(decoded.amount(), money.amount());
        assert!(decoded.is_same_currency(&money));
    }
});
