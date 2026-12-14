use std::collections::{BTreeSet, HashSet};

use crate::{
    Currency, CurrencyRegistry, Decimal, MAX_ALLOCATION_RATIOS, Money, MoneyCastCodec, MoneyError,
    RoundingMode::{self, HalfDown, HalfEven, HalfOdd, HalfUp},
};

fn decimal(text: &str) -> Decimal {
    text.parse().unwrap_or_else(|error| panic!("{text:?}: {error}"))
}

#[test]
fn decimal_exactness_and_normalization() -> Result<(), MoneyError> {
    assert_eq!(decimal("0.1").checked_add(decimal("0.2"))?, decimal("0.3"));
    let large = decimal("9007199254740993000.333333333333333333");
    assert_eq!(large.to_string(), "9007199254740993000.333333333333333333");
    assert_eq!(large.to_json_number().to_string(), large.to_string());
    assert_eq!(large.checked_sub(Decimal::ZERO)?, large);
    assert_eq!(decimal("1.00000000000000000000"), Decimal::ONE);
    let inputs = [decimal("0.000"), decimal("-0"), decimal("+00.0")];
    assert_eq!(HashSet::from(inputs).len(), 1);
    assert_eq!(BTreeSet::from(inputs).len(), 1);
    assert_eq!(decimal("1").format_fixed(2, ",", ".")?, "1,00");
    assert_eq!(decimal("-0.004").format_fixed(2, ".", ",")?, "0.00");
    assert_eq!(
        large.format_fixed(18, ".", ",")?,
        "9,007,199,254,740,993,000.333333333333333333"
    );
    assert!(large > decimal("9007199254740993000.333333333333333332"));
    Ok(())
}

#[test]
fn decimal_checked_boundaries() -> Result<(), MoneyError> {
    let max = Decimal::try_from(i128::MAX)?;
    let min = Decimal::try_from(i128::MIN)?;
    assert_eq!(max.checked_add(Decimal::ONE), Err(MoneyError::Overflow));
    assert_eq!(min.checked_sub(Decimal::ONE), Err(MoneyError::Overflow));
    assert_eq!(min.checked_abs(), Err(MoneyError::Overflow));
    assert_eq!(max.checked_mul(2.into()), Err(MoneyError::Overflow));
    assert_eq!(
        min.checked_div_rounded((-1).into(), 18, HalfUp),
        Err(MoneyError::Overflow)
    );
    assert_eq!(min.checked_sub(min)?, Decimal::ZERO);
    assert_eq!(max.checked_div_rounded(Decimal::ONE, 18, HalfUp)?, max);
    assert_eq!(
        decimal("0.000000000000000001").checked_mul(decimal("0.1")),
        Err(MoneyError::Overflow)
    );
    assert_eq!(decimal("-1").checked_mul_div_floor(Decimal::ONE, 3.into())?, -1);
    assert_eq!(max.checked_mul_div_floor(max, max)?, i128::MAX);
    assert_eq!(max.to_json_number().to_string(), i128::MAX.to_string());
    assert_eq!(min.to_string(), i128::MIN.to_string());
    assert_eq!(min.format_fixed(0, ".", "")?, i128::MIN.to_string());
    assert_eq!(
        Money::new(max, Currency::jpy())?.format_simple(),
        "170,141,183,460,469,231,731,687,303,715,884,105,727"
    );
    Ok(())
}

#[test]
fn division_rounds_exact_remainders_once() -> Result<(), MoneyError> {
    assert_eq!(
        decimal("1.005").checked_div_rounded(Decimal::ONE, 2, HalfUp)?,
        decimal("1.01")
    );
    assert_eq!(
        decimal("1.004999999999999999").checked_div_rounded(Decimal::ONE, 2, HalfUp)?,
        decimal("1")
    );
    assert_eq!(
        decimal("1.005000000000000001").checked_div_rounded(Decimal::ONE, 2, HalfDown)?,
        decimal("1.01")
    );
    assert_eq!(
        decimal("-3").checked_div_rounded(2.into(), 0, HalfEven)?,
        decimal("-2")
    );
    assert_eq!(
        decimal("1").checked_div_rounded(Decimal::ZERO, 2, HalfUp),
        Err(MoneyError::DivisionByZero)
    );
    assert_eq!(
        Money::new(
            decimal("0.000000001"),
            Currency::from_definition("ABC", "Test currency", 999, None, 18, 1, "A", true, ".", ",",)?
        )?
        .multiply(decimal("0.0000000001"))?
        .amount(),
        Decimal::ZERO
    );
    Ok(())
}

#[test]
fn all_php_midpoint_modes() -> Result<(), MoneyError> {
    let modes = [HalfUp, HalfDown, HalfEven, HalfOdd];
    for (mode, php) in modes.into_iter().zip(1..=4) {
        assert_eq!(RoundingMode::try_from(php)?, mode);
    }
    assert_eq!(
        RoundingMode::try_from(5),
        Err(MoneyError::InvalidRoundingMode { mode: 5 })
    );

    for (number, precision, expected) in [
        ("0.5", 0, ["1", "0", "0", "1"]),
        ("1.5", 0, ["2", "1", "2", "1"]),
        ("2.5", 0, ["3", "2", "2", "3"]),
        ("3.5", 0, ["4", "3", "4", "3"]),
        ("1.005", 2, ["1.01", "1", "1", "1.01"]),
        ("1.015", 2, ["1.02", "1.01", "1.02", "1.01"]),
        ("1.025", 2, ["1.03", "1.02", "1.02", "1.03"]),
    ] {
        let amount = decimal(number);
        for (mode, rounded) in modes.into_iter().zip(expected.map(decimal)) {
            assert_eq!(amount.round(precision, mode)?, rounded);
            assert_eq!(
                amount.checked_neg()?.round(precision, mode)?,
                rounded.checked_neg()?
            );
        }
    }
    Ok(())
}

#[test]
fn allocation_conserves_exact_amounts() -> Result<(), MoneyError> {
    let ratio_groups: &[&[&str]] = &[
        &["1", "1", "1"],
        &["0.1", "0.2", "0.3"],
        &["2", "3", "7", "11"],
        &["0", "5", "2"],
        &["1"],
    ];
    for tenth in -150..=150 {
        let amount = Decimal::from(tenth).checked_div_rounded(10.into(), 1, HalfUp)?;
        let money = Money::new(amount, Currency::usd())?;
        for group in ratio_groups {
            let ratios: Vec<_> = group.iter().map(|ratio| decimal(ratio)).collect();
            let parts = money.allocate(&ratios)?;
            let sum = parts
                .iter()
                .try_fold(Decimal::ZERO, |sum, part| sum.checked_add(part.amount()))?;
            assert_eq!(sum, money.amount(), "{amount} across {group:?}");
            assert!(parts.iter().all(|part| money.is_same_currency(part)));
        }
    }

    let max = Decimal::try_from(i128::MAX)?;
    let money = Money::new(max, Currency::jpy())?;
    let parts = money.allocate(&[max, max])?;
    assert_eq!(parts[0].amount().checked_add(parts[1].amount())?, max);
    Ok(())
}

#[test]
fn allocation_rejects_bad_counts_and_zero_totals() {
    let money = Money::from_minor(100, Currency::usd());
    for ratios in [&[][..], &[1, -1], &[0, 0], &vec![1; MAX_ALLOCATION_RATIOS + 1]] {
        assert!(matches!(
            money.allocate_ints(ratios),
            Err(MoneyError::InvalidAllocationRatios { .. })
        ));
    }
}

#[test]
fn allocation_skips_zero_weights_and_rejects_negative_weights() -> Result<(), MoneyError> {
    for (amount, expected) in [(1, [0, 1, 0]), (-1, [0, 0, -1]), (100, [0, 50, 50])] {
        let shares = Money::from_minor(amount, Currency::usd()).allocate_ints(&[0, 1, 1])?;
        assert!(shares.iter().map(Money::amount).eq(expected.map(Decimal::from)));
    }
    for ratios in [[-1, 3], [1, -1], [-2, -3]] {
        assert!(matches!(
            Money::from_minor(100, Currency::usd()).allocate_ints(&ratios),
            Err(MoneyError::InvalidAllocationRatios {
                reason: "ratios must not be negative"
            })
        ));
    }
    Ok(())
}

#[test]
fn currency_table_and_definition_limits() -> Result<(), MoneyError> {
    let registry = CurrencyRegistry::default();
    assert_eq!(registry.len(), 171);
    for code in registry.codes() {
        let currency = registry.get(code)?;
        assert_eq!(currency.currency(), code);
        assert!(currency.subunit() >= 1);
        let definition = Currency::from_definition(
            code,
            currency.name(),
            currency.code(),
            Some(currency.rate()),
            currency.precision(),
            currency.subunit(),
            currency.symbol(),
            currency.is_symbol_first(),
            currency.decimal_mark(),
            currency.thousands_separator(),
        )?;
        assert_eq!(definition.to_json_value(), currency.to_json_value(), "{code}");
    }
    for currency in [Currency::mga(), Currency::mro(), Currency::mru()] {
        assert_eq!((currency.precision(), currency.subunit()), (2, 5));
    }
    for currency in [Currency::bhd(), Currency::kwd()] {
        assert_eq!((currency.precision(), currency.subunit()), (3, 1000));
    }
    assert!(matches!(
        Currency::from_definition("ABC", "Test currency", 999, None, 2, 0, "A", true, ".", ","),
        Err(MoneyError::InvalidCurrencyDefinition { .. })
    ));
    Ok(())
}

#[test]
fn custom_currency_rejects_ambiguous_symbols_and_separators() {
    for (symbol, mark, grouping) in [
        ("-", ".", ","),
        ("+A", ".", ","),
        ("1", ".", ","),
        (".", ".", ","),
        (",", ".", ","),
        ("A", "", ","),
        ("A", "+", ","),
        ("A", "1", ","),
        ("A", "-", ","),
        ("A", ".", "."),
        ("A", ".", "+"),
        ("A", ".", "-"),
        ("A", ".", "1"),
    ] {
        assert!(matches!(
            Currency::from_definition(
                "ABC",
                "Test currency",
                999,
                None,
                2,
                100,
                symbol,
                true,
                mark,
                grouping
            ),
            Err(MoneyError::InvalidCurrencyDefinition { .. })
        ));
    }
}

#[test]
fn untrusted_amount_parsing_is_bounded_and_exact() -> Result<(), MoneyError> {
    for input in [
        "", "foo", "phpinfo", "1.2.3", "++1", "1-", ".1", "1.", "12\0", "12\n",
    ] {
        assert!(
            matches!(
                Money::parse(input, Currency::usd(), false),
                Err(MoneyError::InvalidAmount { .. })
            ),
            "{input:?}"
        );
    }
    assert!(matches!(
        Money::parse(&"1".repeat(129), Currency::usd(), false),
        Err(MoneyError::InvalidAmount { .. })
    ));
    for input in ["Inf", "-NaN", "1e2", "1.2.", ".5", "5."] {
        assert!(matches!(
            input.parse::<Decimal>(),
            Err(MoneyError::InvalidAmount { .. })
        ));
    }
    assert_eq!(
        Money::parse("€1.234,56", Currency::eur(), true)?.amount(),
        123_456.into()
    );
    assert_eq!(
        Money::parse("123456789.321", Currency::usd(), true)?.amount(),
        decimal("12345678932.1")
    );
    Ok(())
}

#[test]
fn formatted_parser_requires_one_sign_and_one_symbol_in_affix_positions() -> Result<(), MoneyError> {
    for input in [
        "–100", "‒100", "—100", "($100)", "−100", "42(50)", "1$00", "$$100", "$100$", "-$-100", "a-100",
    ] {
        assert!(
            matches!(
                Money::parse(input, Currency::usd(), false),
                Err(MoneyError::InvalidAmount { .. })
            ),
            "{input}"
        );
    }
    for (input, currency, expected) in [
        ("  -$42.50  ", Currency::usd(), "-42.5"),
        ("$-42.50", Currency::usd(), "-42.5"),
        ("-42.50 Fr", Currency::cdf(), "-42.5"),
        ("42.50 Fr", Currency::cdf(), "42.5"),
        ("$1,234.56", Currency::usd(), "1234.56"),
        ("+50", Currency::usd(), "50"),
        ("Bs.42.50", Currency::new("BOB")?, "42.5"),
        ("42.50 դր.", Currency::new("AMD")?, "42.5"),
        ("42.50 B/.", Currency::new("PAB")?, "42.5"),
        ("S/42.50", Currency::new("PEN")?, "42.5"),
        ("42,50 ₽", Currency::new("RUB")?, "42.5"),
        (
            "S/.42.50",
            Currency::from_definition("PEN", "Sol", 604, None, 2, 100, "S/.", true, ".", ",")?,
            "42.5",
        ),
        (
            "42,50 р.",
            Currency::from_definition("RUB", "Russian Ruble", 643, None, 2, 100, "р.", false, ",", ".")?,
            "42.5",
        ),
    ] {
        assert_eq!(
            Money::parse(input, currency, false)?.amount(),
            decimal(expected),
            "{input}"
        );
    }
    Ok(())
}

#[test]
fn cast_round_trips_fractional_minor_amounts_copied_to_jpy() -> Result<(), MoneyError> {
    let registry = CurrencyRegistry::default();
    for amount in [decimal("0.5"), decimal("1.25")] {
        let source = Money::new(amount, Currency::usd())?;
        let copied = Money::from_money(&source, Currency::jpy(), false)?;
        let decoded = MoneyCastCodec::decode(&MoneyCastCodec::encode(&copied)?, &registry)?;
        assert_eq!(decoded.amount(), amount);
        assert!(decoded.is_same_currency(&copied));
    }
    Ok(())
}

#[test]
fn cast_requires_bounded_typed_objects() -> Result<(), MoneyError> {
    let registry = CurrencyRegistry::default();
    for invalid in [
        r#"[1,"USD"]"#,
        r#"{"amount":1,"currency":"USD","extra":0}"#,
        r#"{"amount":1,"amount":2,"currency":"USD"}"#,
        r#"{"amount":true,"currency":"USD"}"#,
        r#"{"amount":{"$serde_json::private::Number":"100"},"currency":"USD"}"#,
        r#"{"amount":1,"currency":13}"#,
        r#"{"amount":1,"currency":"\u0000USD"}"#,
    ] {
        assert!(
            matches!(
                MoneyCastCodec::decode(invalid, &registry),
                Err(MoneyError::InvalidCastPayload { .. })
            ),
            "{invalid}"
        );
    }
    assert!(matches!(
        MoneyCastCodec::decode(&" ".repeat(4097), &registry),
        Err(MoneyError::InvalidCastPayload { .. })
    ));
    assert!(matches!(
        MoneyCastCodec::decode(r#"{"amount":1,"currency":"ZZZ"}"#, &registry),
        Err(MoneyError::UnknownCurrency { .. })
    ));
    let money = MoneyCastCodec::decode(r#"{"amount":900719925474099325e-2,"currency":"USD"}"#, &registry)?;
    assert_eq!(
        MoneyCastCodec::encode(&money)?,
        r#"{"amount":9007199254740993.25,"currency":"USD"}"#
    );
    for minus in [
        "\u{2011}100",
        "\u{207b}100",
        "\u{208b}100",
        "\u{2212}100",
        "\u{fe58}100",
        "\u{fe63}100",
        "\u{ff0d}100",
        "($100)",
    ] {
        assert!(matches!(
            Money::parse(minus, Currency::usd(), false),
            Err(MoneyError::InvalidAmount { .. })
        ));
        let json = format!(r#"{{"amount":"{minus}","currency":"USD"}}"#);
        assert!(matches!(
            MoneyCastCodec::decode(&json, &registry),
            Err(MoneyError::InvalidAmount { .. })
        ));
    }
    assert!(matches!(
        Currency::from_definition("TST", "Dot", 999, None, 2, 100, ".", true, "..", ","),
        Err(MoneyError::InvalidCurrencyDefinition { .. })
    ));
    assert!(matches!(
        Currency::from_definition("TST", "Dash", 999, None, 2, 100, "\u{2011}", true, ".", ","),
        Err(MoneyError::InvalidCurrencyDefinition { .. })
    ));
    let bs = Currency::from_definition("TST", "Bolivar", 999, None, 2, 100, "Bs.", true, ".", ",")?;
    assert_eq!(Money::parse("Bs.12.50", bs, true)?.amount(), Decimal::from(1250));
    Ok(())
}

#[test]
fn locale_bridge_rejects_unknown_locale_and_lost_digits() -> Result<(), MoneyError> {
    let money = Money::from_minor(1, Currency::usd());
    assert!(matches!(
        money.format_locale(Some("unknown_LOCALE")),
        Err(MoneyError::UnsupportedLocale { .. })
    ));
    assert!(matches!(
        money.format_for_humans(Some("en_US\0")),
        Err(MoneyError::UnsupportedLocale { .. })
    ));
    let large = Money::from_minor(9_007_199_254_740_993, Currency::jpy());
    assert_eq!(large.format_locale(Some("ja_JP")), Err(MoneyError::Overflow));
    assert_eq!(large.format_for_humans(Some("ja_JP")), Err(MoneyError::Overflow));
    assert_eq!(large.format_simple(), "9,007,199,254,740,993");
    let usd = Money::from_minor(1000, Currency::usd());
    let options = crate::LocaleFormatOptions::default().with_max_fraction_digits(Some(3));
    assert_eq!(usd.format_locale_with(Some("en_US"), options)?, "$10.00");
    assert_eq!(
        Money::from_minor(50, Currency::mga()).format_locale(Some("en_GB"))?,
        "MGA\u{a0}10"
    );
    assert_eq!(
        Money::from_minor(50, Currency::jod()).format_locale(Some("en_GB"))?,
        "JOD\u{a0}0.500"
    );

    assert_eq!(
        Money::from_minor(-123_456, Currency::try_lira()).format_for_humans(Some("en_US"))?,
        "-₺1,23K"
    );
    Ok(())
}

#[test]
fn locale_bridge_rejects_formatter_digit_loss() {
    for amount in [7_036_874_417_766_413, -7_036_874_417_766_413] {
        assert_eq!(
            Money::from_minor(amount, Currency::usd()).format_locale(Some("en_US")),
            Err(MoneyError::Overflow)
        );
    }
}

#[test]
fn compact_format_renders_unsigned_localized_rounded_zero() -> Result<(), MoneyError> {
    let money = Money::from_minor(-1, Currency::usd());
    let options = crate::HumanFormatOptions::default().with_max_fraction_digits(Some(0));
    for (locale, expected) in [("en_US", "$0"), ("bn_BD", "$০"), ("ar_EG", "$٠")] {
        assert_eq!(
            money.format_for_humans_with(Some(locale), options)?,
            expected,
            "{locale}"
        );
    }
    Ok(())
}
