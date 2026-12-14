# Money core threat model

Amounts, currency codes, cast JSON, allocation ratios and locale names can come from untrusted callers. Applications control the currency registry, exchange rates and the use of formatted output. The crate performs no I/O and holds no global mutable currency or locale state.

| Risk | Control |
| --- | --- |
| Floating-point drift and penny shaving | Amounts and rates use normalized signed decimal mantissas. Arithmetic uses exact integer intermediates. Division compares the exact remainder against the midpoint and rounds once. Plain formatting and JSON preserve decimal digits. The locale bridge checks the numeric round trip and compares the formatter’s decimal digits with exact fixed-precision output. |
| Currency confusion | Addition, subtraction and comparison check the currency code. Use a single application-owned registry so each code has a consistent definition. Conversion takes an explicit ratio and rounds at the target currency's precision. The application supplies and validates the business meaning of the rate. |
| Allocation rounding loss | Negative weights are rejected. Zero-weight recipients always receive zero. The algorithm floors each exact share toward negative infinity and assigns up to one minor unit per positive-weight recipient in input order, preserving the exact total for signed or fractional amounts. |
| Unbounded inputs | Amount text is capped at 128 bytes and allocation at 10,000 ratios. The cast codecs cap input at 4,096 bytes at the borrowed `&str` boundary before parsing cast JSON or amounts. `CurrencyCast` checks borrowed strings before copying. Streaming JSON and SQL drivers can buffer payloads up to the application's request body or column size limit before reaching the codec. |
| Ambiguous amounts | `Money::parse` rejects controls, Unicode minus and dash variants, and accounting parentheses. It accepts a single leading ASCII sign before or after a prefix symbol, strips at most one affix symbol, and rejects embedded or repeated signs and symbols. Custom symbols and separators reject ASCII digits and signs, and symbols must differ from nonempty separators. |
| Cast schema ambiguity | Cast JSON rejects duplicate and unknown fields and accepts only strings or numbers for the amount. JSON numbers preserve the stored minor amount even when it has more fractional digits than the currency precision. Parse and cast fuzz targets exercise these boundaries. |
| Callable injection | Only typed Rust closures passed to the constructor are invoked. User-supplied strings go through the amount parser. |
| Integer overflow | Wide intermediates keep scaling, multiplication and ratio sums exact. Results that cannot fit a signed 128-bit mantissa or the supported scale return an error. |
| Negative zero display | Decimal zero has one representation. Values rounded to zero render without a minus sign. |
| Locale injection | Locale formatting selects a known ICU data table and rejects unknown locale identifiers. Locale input is bounded before lookup. |
| Template injection | Money Blade entry points reject non-finite floats, maps, sequences, booleans, null and oversized strings. The directives and components HTML-escape the rendered output. Escape plain-text output explicitly when embedding it outside Blade. |
