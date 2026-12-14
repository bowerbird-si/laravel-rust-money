# Money core threat model

Amounts, currency codes, cast JSON, allocation ratios and locale names can come from untrusted callers. Applications control the currency registry, exchange rates and the use of formatted output. The crate performs no I/O and holds no global mutable currency or locale state.

| Risk | Control |
| --- | --- |
| Floating-point drift and penny shaving | Amounts and rates use normalized signed decimal mantissas. Arithmetic uses exact integer intermediates. Division compares the exact remainder against the midpoint and rounds once. Plain formatting and JSON preserve decimal digits. The locale display bridge checks the round trip through the formatter's numeric type. |
| Currency confusion | Addition, subtraction and comparison check the currency code. Use a single application-owned registry so each code has a consistent definition. Conversion takes an explicit ratio and rounds at the target currency's precision. The application supplies and validates the business meaning of the rate. |
| Allocation rounding loss | The algorithm floors each exact share, then assigns at most one minor unit per recipient in input order until the exact remainder is exhausted. It preserves fractional remainders and handles negative amounts using floor toward negative infinity. |
| Expensive or ambiguous input | Decimal and formatted amount input is capped at 128 bytes, cast payloads at 4096 bytes, and allocations at 10,000 ratios. Cast JSON has a typed schema with duplicate and unknown fields rejected. Formatted amounts reject control characters before filtering currency punctuation. Custom symbols and separators are bounded and reject controls. Parse and cast fuzz targets exercise these boundaries. |
| Callable injection | Only typed Rust closures passed to the constructor are invoked. User-supplied strings go through the amount parser. |
| Integer overflow | Wide intermediates keep scaling, multiplication and ratio sums exact. Results that cannot fit a signed 128-bit mantissa or the supported scale return an error. |
| Negative zero display | Decimal zero has one representation. Values rounded to zero render without a minus sign. |
| Locale injection | Locale formatting selects a known ICU data table and rejects unknown locale identifiers. Locale input is bounded before lookup. |
| Template injection | Currency symbols and render output are plain text. Escape them at the HTML or Blade output boundary, including when currency definitions come from app configuration. |
