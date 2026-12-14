# Security

Review the trust boundaries, arithmetic and input controls enforced by `laravel-rust-money`, and what applications must still validate themselves.

For vulnerability disclosure and supported version timelines, see [SECURITY.md](../SECURITY.md). For the full threat analysis, see [design/threat-model.md](../design/threat-model.md).

## Trust boundaries

- **Untrusted inputs:** User-supplied amounts (`Money::parse`, `Decimal::from_str`), currency codes (`Currency::new`, `CurrencyRule`, `CurrencyCode`), serialized cast payloads (`MoneyCast`, `CurrencyCast`), allocation ratios, and locale tags.
- **Application-controlled inputs:** `MoneyConfig`, `CurrencyRegistry` definitions, exchange rates passed to `Money::convert`, and how formatted text is embedded in non-Blade outputs.
- **No network or disk I/O:** Neither crate opens files, makes HTTP calls, or stores mutable global currency or locale state. Both crates enforce `#![forbid(unsafe_code)]`.

## What the package enforces

- **No floating-point drift:** Exact decimal arithmetic with wide integer intermediates and checked overflow prevents penny shaving and silent wraparound.
- **Cross-currency isolation:** `add`, `subtract`, and all comparison methods fail with `MoneyError::CurrencyMismatch` when currency codes differ.
- **Input limits.** Amount text is capped at 128 bytes (`MAX_INPUT_LEN`), locale identifiers at 64 bytes, and allocation at 10,000 ratios (`MAX_ALLOCATION_RATIOS`).
- **Amount signs and affixes.** `Money::parse` rejects control characters, Unicode dash and minus characters (Unicode `Pd`, soft hyphen, minus, superscript/subscript/heavy minus), and ASCII accounting parentheses. After trimming outer ASCII whitespace, it accepts one ASCII sign at the start or immediately after a prefix currency symbol, with optional spaces. It strips at most one currency symbol at the prefix or suffix and rejects embedded or repeated signs and symbols. Custom symbols and separators cannot contain ASCII digits, ASCII signs, or Unicode dash/minus characters, and a nonempty symbol cannot be contained in either separator.
- **Cast boundary.** The 4,096-byte limit applies at the borrowed `&str` codec boundary (`MoneyCast::from_stored`, `MoneyCastCodec::decode`) before JSON or amount parsing. `CurrencyCast` checks borrowed strings before copying; `serde_json::from_str::<MoneyCast>` materializes a `Box<RawValue>` first before calling `from_stored`. Money casts require an object with exactly `amount` and `currency` and reject duplicate keys.
- **Allocation.** Negative ratios return `MoneyError::InvalidAllocationRatios`. Zero-weight recipients receive zero, including during remainder distribution for negative amounts.
- **Typed closures.** `Money::from_fn` invokes typed Rust closures. String amounts go through the parser.
- **Blade inputs and outputs.** Money helpers and components accept finite numbers or bounded amount strings and reject maps, sequences, booleans and null. Rendered money and currency output is HTML-escaped.
- **Fuzzed parsers:** Two `libFuzzer` targets (`parse_money` and `decode_money_cast`) with committed seed corpora exercise untrusted string and JSON parsing.

## What your application must still do

- **Limit driver buffering.** Set application request-body and database column size limits. Streaming JSON and SQL drivers can buffer the payload up to those limits before handing it to the cast codec.
- **Validate business rules on inputs:** `Money::parse` follows PHP's printable-text filtering for currency symbols and separators. When accepting plain numeric API fields, parse with `Decimal::from_str` and enforce sign and range bounds (such as rejecting negative order prices).
- **Source and validate exchange rates:** `Money::convert` accepts any `Decimal` ratio you pass. Verify that rates are positive, fresh, and from a trusted source before converting funds.
- **Use one currency registry per context:** Keep currency definitions consistent across services so the same code does not carry different subunits or precisions.
- **Escape formatted text outside Blade:** `Money::format()` and `Currency::render()` return plain strings. Escape them when rendering into raw HTML, CSV, or email templates outside Oxblade.
