use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub homepage: String,
    pub search_engine: String,
    pub user_agent: Option<String>,
    pub private_mode: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            homepage: "about:blank".to_string(),
            search_engine: "https://duckduckgo.com/?q={query}".to_string(),
            user_agent: None,
            private_mode: false,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        gtk4::glib::user_config_dir()
            .join("owwrs")
            .join("config.toml")
    }

    pub fn load() -> Result<Self> {
        let path = Self::path();
        if !path.exists() {
            let config = Self::default();
            config
                .save()
                .context("no se pudo crear la configuración inicial")?;
            return Ok(config);
        }

        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("no se pudo leer {}", path.display()))?;
        toml::from_str(&text)
            .with_context(|| format!("configuración inválida en {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("no se pudo crear {}", parent.display()))?;
        }

        let text =
            toml::to_string_pretty(self).context("no se pudo serializar la configuración")?;
        std::fs::write(&path, text)
            .with_context(|| format!("no se pudo escribir {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duckduckgo_is_the_default_search_engine() {
        let config = Config::default();
        assert_eq!(config.search_engine, "https://duckduckgo.com/?q={query}");
    }
}
