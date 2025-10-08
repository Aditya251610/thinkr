use serde::Deserialize;
use config::{Config, ConfigError, Environment, File};
use std::env;

#[derive(Debug, Deserialize, Clone)]
pub struct Settings {
    pub app_name: String,
    pub environment: String,
    pub log_level: String,
    pub port: u16,
    pub database_url: Option<String>, // future use
}

impl Settings {
    pub fn load() -> Result<Self, ConfigError> {
        let env = env::var("APP_ENV").unwrap_or_else(|_| "development".into());

        let mut builder = Config::builder()
            .add_source(File::with_name("config/default").required(false))
            .add_source(File::with_name(&format!("config/{}", env)).required(false))
            .add_source(Environment::default().separator("__"));

        let config = builder.build()?;
        config.try_deserialize::<Settings>()
    }
}
