/// Checked failures corresponding to exceptions from `Akaunting\Money` and its casts.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MoneyError {
    /// PHP `Currency::__construct()` could not find the code.
    #[error("Invalid currency {code:?}")]
    UnknownCurrency {
        /// The unrecognized currency code.
        code: String,
    },
    /// A custom entry for PHP's `Currency::setCurrencies()` failed validation.
    #[error("Invalid definition for currency {code:?}: {reason}")]
    InvalidCurrencyDefinition {
        /// The code being defined.
        code: String,
        /// The definition constraint that failed.
        reason: String,
    },
    /// PHP `UnexpectedAmountException` for malformed amount text.
    #[error("Invalid amount {input:?}")]
    InvalidAmount {
        /// The input or a bounded description of it.
        input: String,
    },
    /// PHP `Money::assertSameCurrency()` failed.
    #[error("Different currencies {left:?} and {right:?}")]
    CurrencyMismatch {
        /// The left currency code.
        left: String,
        /// The right currency code.
        right: String,
    },
    /// PHP `Money::divide()` rejected a zero divisor.
    #[error("Division by zero")]
    DivisionByZero,
    /// PHP `Money::assertRoundingMode()` rejected the numeric mode.
    #[error("Invalid PHP rounding mode {mode}; expected 1 through 4")]
    InvalidRoundingMode {
        /// The supplied PHP mode.
        mode: i64,
    },
    /// PHP `Money::allocate()` ratios did not satisfy the allocation constraints.
    #[error("Invalid allocation ratios: {reason}")]
    InvalidAllocationRatios {
        /// The allocation constraint that failed.
        reason: &'static str,
    },
    /// The exact result or display bridge exceeds its supported range.
    #[error("Money amount exceeds the supported range or precision")]
    Overflow,
    /// The ICU data for PHP `Money::formatLocale()` does not support this locale.
    #[error("Unsupported locale {locale:?}")]
    UnsupportedLocale {
        /// The requested locale.
        locale: String,
    },
    /// PHP's `UnexpectedValueException` for an invalid cast payload.
    #[error("Invalid cast payload: {reason}")]
    InvalidCastPayload {
        /// The cast constraint that failed.
        reason: String,
    },
    /// A PHP `Money::formatLocale()` or JSON formatter operation failed.
    #[error("Formatting failed: {message}")]
    Format {
        /// The formatter's diagnostic.
        message: String,
    },
}
