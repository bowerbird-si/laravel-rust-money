# Troubleshooting and FAQ

Diagnose every `MoneyError` variant, common Laravel for Rust setup issues, and recurring questions about exact decimals, locale formatting, and Oxblade templates.

## Error reference

| Error variant | Cause | Fix |
| --- | --- | --- |
| `MoneyError::UnknownCurrency { code }` | Currency code is not in the built-in 171-currency table or the active `CurrencyRegistry` | Check the 3-letter ISO 4217 spelling or register custom currencies on `MoneyConfig::currencies` |
| `MoneyError::InvalidCurrencyDefinition { code, reason }` | Custom currency has empty code, `subunit == 0`, `precision > 18`, oversized strings, or control characters | Provide valid positive `subunit`, `precision <= 18`, and printable symbols/separators |
| `MoneyError::InvalidAmount { input }` | Empty, non-numeric, oversized (> 128 bytes), control-character, or Unicode-minus (`−`) input passed to `Decimal::from_str` or `Money::parse` | Normalize valid ASCII `-` signs before parsing or validate user input earlier |
| `MoneyError::CurrencyMismatch { left, right }` | Calling `add`, `subtract`, or any comparison method on two `Money` values with different currency codes | Convert one value first with `convert(target_currency, rate)` |
| `MoneyError::DivisionByZero` | Passing `0` to `Money::divide` or `divide_with` | Guard zero divisors before dividing |
| `MoneyError::InvalidRoundingMode { mode }` | Calling `RoundingMode::try_from(n)` with an integer outside `1..=4` | Pass `RoundingMode::HalfUp`, `HalfDown`, `HalfEven`, or `HalfOdd` directly |
| `MoneyError::InvalidAllocationRatios { reason }` | Empty or all-zero ratio slice, a negative ratio, or more than `10_000` ratios | Supply nonnegative ratios with at least one positive weight |
| `MoneyError::Overflow` | Exact arithmetic exceeded `i128` / scale bounds, or a value cannot round-trip into `laravel-rust-format` without losing digits | Keep amounts within 128-bit decimal bounds; use `format()` or `format_simple()` for values beyond 53-bit float precision |
| `MoneyError::UnsupportedLocale { locale }` | Locale identifier exceeds 64 bytes, contains control characters, or is absent from the formatter’s ICU tables | Use a valid locale code such as `"en_GB"`, `"en_US"`, `"de_DE"`, `"fr_FR"`, or `"nl_NL"` |
| `MoneyError::InvalidCastPayload { reason }` | Cast JSON is not an object, exceeds 4096 bytes, has unknown/duplicate keys, or has an invalid `amount` or `currency` | Store values produced by `MoneyCast::to_stored()` (`{"amount":1200,"currency":"USD"}`) |
| `MoneyError::Format { message }` | Locale formatter could not format the currency code | Check that the currency uses a valid 3-letter ASCII alphabetic code when calling `format_locale()` |

## Common issues

### Application fails to boot after adding `MoneyServiceProvider`

- **Cause:** `MoneyServiceProvider::boot()` validates `MONEY_DEFAULTS_CURRENCY` and `MONEY_LOCALE` (or `APP_LOCALE`).
- **Fix:** Ensure `MONEY_DEFAULTS_CURRENCY` exists in the configured `CurrencyRegistry` and `MONEY_LOCALE` is a supported ICU locale. An empty locale string falls back to `en_GB`.

### `CurrencyCode` rejects `"usd"` while `CurrencyRule` accepts it

- **Cause:** This matches `akaunting/laravel-money` 6.1.0, where `CurrencyRule` uppercases input while `currency_code` checks exact array keys.
- **Fix:** Use `CurrencyRule` for case-insensitive user input and `CurrencyCode` when strict uppercase ISO codes are required.

### `format_locale` differs between local ICU 76 and Debian Bookworm ICU 72

- **Cause:** `laravel-rust-format` defaults to ICU 72.1 (`IcuData::Icu72`), matching Debian Bookworm containers.
- **Fix:** Select `LocaleFormatOptions::default().with_icu(IcuData::Icu76)` if you need ICU 76.1 output.

### Linking fails for `pcre2-sys` on a fresh Linux machine

- **Cause:** `laravel-rust-format-core` uses `pcre2`, which looks for system `libpcre2` unless built statically.
- **Fix:** Build with `PCRE2_SYS_STATIC=1` to compile the bundled PCRE2 library.

## FAQ

**Does `Money` ever use `f64` for arithmetic?**
No. Storage, parsing, addition, subtraction, multiplication, division, conversion, allocation, `format()`, `format_simple()`, `format_without_zeroes()`, and JSON casts all use exact signed decimal integers. Locale and compact display bridge into `laravel-rust-format` through a floating-point representation. Both reject values that fail the numeric round trip. `format_locale` also rejects values whose formatter digits differ from the exact decimal.

**Why does `allocate_ints(&[1, 1, 1])` on `-100` return `[-33, -33, -34]`?**
Each base share uses mathematical floor toward negative infinity (`floor(-33.333...) = -34`), leaving a positive remainder of `+2` that is distributed `+1` each to the first two slots, matching PHP `akaunting/laravel-money` 6.1.0 and keeping the exact sum `-100`.
