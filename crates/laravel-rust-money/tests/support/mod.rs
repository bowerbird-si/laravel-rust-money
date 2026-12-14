//! Test applications using the production money provider.

use laravel::{Application, foundation::ApplicationBuilder};
use laravel_rust_money::MoneyServiceProvider;

pub fn builder() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(MoneyServiceProvider);
        })
}
