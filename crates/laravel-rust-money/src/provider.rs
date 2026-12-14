use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::{MoneyConfig, MoneyManager};

/// Registers the configuration and money singleton as PHP's `Akaunting\Money\Provider` does.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_money::MoneyServiceProvider;
/// let _builder = Application::configure()
///     .with_providers(|providers| { providers.add(MoneyServiceProvider); });
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct MoneyServiceProvider;

impl ServiceProvider for MoneyServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);

        #[cfg(feature = "oxblade")]
        oxblade_laravel::try_register_blade_extensions(config, |builder, config| {
            crate::blade::register(builder, config.section::<MoneyConfig>().clone())
        });
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app: Container| async move {
            Ok(MoneyManager::from_config(
                app.config().section::<MoneyConfig>().clone(),
            )?)
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.config().section::<MoneyConfig>().validate()?;
        app.resolve::<MoneyManager>().await?;
        Ok(())
    }
}
