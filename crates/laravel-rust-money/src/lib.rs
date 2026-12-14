//! Rust port of akaunting/laravel-money: exact decimal money value objects, currencies, allocation, formatting, casts and Blade helpers.
//!
//! Upstream: <https://github.com/akaunting/laravel-money>
//!
//! ```
//! assert_eq!(laravel_rust_money::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_money::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
