# Arithmetic and allocation

Learn how `Decimal` and `Money` avoid binary floating-point drift, how the four PHP rounding modes behave on midpoints, and how `allocate` splits totals without losing a cent.

## Exact decimal model

`Money` stores its minor-unit amount as a normalized signed `Decimal` backed by an `i128` mantissa and a scale up to 18 fractional digits. Arithmetic uses wide integer intermediates and checked bounds instead of `f64`.

- `Money::from_minor(1250, Currency::usd())` constructs `$12.50` infallibly from integer minor units.
- `Money::from_major("12.50".parse::<Decimal>()?, Currency::usd())` multiplies by `currency.subunit()` (`100` for USD, `1` for JPY, `5` for MGA) and rounds at `currency.precision()` with `RoundingMode::HalfUp`.
- `Money::with_convert(amount, currency, convert)` mirrors PHP's `new Money($amount, $currency, $convert)`.
- `Money::parse("$1,234.56", Currency::usd(), true)` strips the currency symbol and thousands separator, normalizes the decimal mark, and parses an exact `Decimal`.
- `Money::from_money(&other, target_currency, convert)` copies `other.amount()` directly without rounding to the target precision, matching PHP.

Every arithmetic method returns a new immutable `Money` wrapped in `Result<Money, MoneyError>` and returns `MoneyError::Overflow` rather than wrapping silently.

## Rounding modes

`RoundingMode` implements all four PHP `Money::ROUND_*` constants:

| Rust variant | PHP constant | `2.5` (prec 0) | `-2.5` (prec 0) | `3.5` (prec 0) |
| --- | --- | --- | --- | --- |
| `RoundingMode::HalfUp` (default) | `PHP_ROUND_HALF_UP` (`1`) | `3` | `-3` | `4` |
| `RoundingMode::HalfDown` | `PHP_ROUND_HALF_DOWN` (`2`) | `2` | `-2` | `3` |
| `RoundingMode::HalfEven` | `PHP_ROUND_HALF_EVEN` (`3`) | `2` | `-2` | `4` |
| `RoundingMode::HalfOdd` | `PHP_ROUND_HALF_ODD` (`4`) | `3` | `-3` | `3` |

Use `RoundingMode::try_from(integer)` to validate PHP numeric modes (`1..=4`); any other integer returns `MoneyError::InvalidRoundingMode`.

## Addition, subtraction, multiplication, division, and conversion

- `add` / `add_with` and `subtract` / `subtract_with` compare currency codes first and return `MoneyError::CurrencyMismatch` when currencies differ.
- `add_amount` and `subtract_amount` accept a scalar `Decimal` minor-unit delta and an explicit `RoundingMode`.
- `multiply` / `multiply_with` and `divide` / `divide_with` scale the stored minor amount and round once at `currency.precision()`. Division by zero returns `MoneyError::DivisionByZero`.
- `convert(target, ratio)` and `convert_with(target, ratio, mode)` take target minor units per source minor unit and round at the target currency precision. For USD to JPY at 155.5 yen per dollar, use a ratio of `1.555` yen per cent. Converting 100 cents gives 156 yen.

```rust
use laravel_rust_money::{Currency, Decimal, Money, MoneyError, RoundingMode};

fn calculate() -> Result<(), MoneyError> {
    let price = Money::from_minor(5, Currency::jpy());
    let half_up = price.divide_with(2, RoundingMode::HalfUp)?;
    let half_even = price.divide_with(2, RoundingMode::HalfEven)?;
    assert_eq!(half_up.amount(), Decimal::from(3));
    assert_eq!(half_even.amount(), Decimal::from(2));

    let converted = Money::from_minor(100, Currency::usd())
        .convert(Currency::jpy(), "1.555".parse::<Decimal>()?)?;
    assert_eq!(converted.amount(), Decimal::from(156));
    Ok(())
}
```

## Comparisons and predicates

- `compare`, `equals`, `greater_than`, `greater_than_or_equal`, `less_than`, and `less_than_or_equal` require matching currencies and return `MoneyError::CurrencyMismatch` otherwise.
- `is_same_currency(&other)` checks currency code equality without comparing amounts.
- `is_zero()`, `is_positive()`, and `is_negative()` inspect the exact stored amount.

## Cent-preserving allocation

`Money::allocate(&[Decimal])` and `Money::allocate_ints(&[i64])` distribute the stored amount across a ratio list without losing a cent:

1. Return `MoneyError::InvalidAllocationRatios` for empty slices, more than `MAX_ALLOCATION_RATIOS` (`10_000`) ratios, any negative ratio, or an all-zero list.
2. Compute each base share with exact floor toward negative infinity: `floor(amount * ratio_i / total)`.
3. Track the exact remainder `amount - sum(shares)`.
4. Add up to one minor unit to each positive-weight share in input order until the remainder reaches zero. Zero-weight recipients always receive zero.

Because intermediates are exact, `sum(parts) == original.amount()` holds for positive, negative, and fractional minor-unit amounts:

```rust
use laravel_rust_money::{Currency, Money, MoneyError};

fn split_total() -> Result<(), MoneyError> {
    let total = Money::from_minor(100, Currency::usd());
    let equal = total.allocate_ints(&[1, 1, 1])?;
    assert_eq!(equal[0].format(), "$0.34");
    assert_eq!(equal[1].format(), "$0.33");
    assert_eq!(equal[2].format(), "$0.33");

    let negative = Money::from_minor(-100, Currency::usd()).allocate_ints(&[1, 1, 1])?;
    assert_eq!(negative[0].format(), "-$0.33");
    assert_eq!(negative[1].format(), "-$0.33");
    assert_eq!(negative[2].format(), "-$0.34");
    Ok(())
}
```

Ratio order decides which recipients receive the remainder cents: `allocate_ints(&[3, 7])` on 5 cents yields `[2, 3]`, while `allocate_ints(&[7, 3])` yields `[4, 1]`.
