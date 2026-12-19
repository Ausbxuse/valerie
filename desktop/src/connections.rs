//! Resolve desktop origins once before any views or background connections are opened.
use std::sync::LazyLock;
use valerie_proto::connections::{self, Desktop};

pub fn settings() -> &'static Desktop {
    static CONFIG: LazyLock<Desktop> = LazyLock::new(|| {
        resolve().unwrap_or_else(|e| {
            eprintln!("valerie: connection settings: {e}");
            std::process::exit(2)
        })
    });
    &CONFIG
}

fn resolve() -> Result<Desktop, String> {
    let mut config = match std::env::var("VALERIE_SERVER") {
        Ok(hub) => Desktop {
            hub: Some(hub),
            local: None,
        },
        Err(std::env::VarError::NotPresent) => connections::load()?.desktop,
        Err(_) => return Err("invalid VALERIE_SERVER".into()),
    };
    if config.hub.is_some()
        && let Ok(url) = std::env::var("VALERIE_LOCAL")
    {
        config.local = Some(url).filter(|s| !s.is_empty());
    }
    config.validate()?;
    Ok(config)
}
