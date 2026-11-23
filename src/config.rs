use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryMode {
    #[default]
    Persistent,
    Session,
    Disabled,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CookieMode {
    #[default]
    Persistent,
    Session,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub homepage: String,
    pub search_engine: String,
    pub user_agent: Option<String>,
    pub private_mode: bool,
    #[serde(default)]
    pub history_mode: HistoryMode,
    #[serde(default)]
    pub cookie_mode: CookieMode,
    #[serde(default = "default_block_redirects")]
    pub block_redirects: bool,
    #[serde(default = "default_video_fullscreen")]
    pub video_fullscreen: bool,
}

fn default_block_redirects() -> bool {
    true
}

fn default_video_fullscreen() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            homepage: "about:blank".to_string(),
            search_engine: "https://duckduckgo.com/?q={query}".to_string(),
            user_agent: None,
            private_mode: false,
            history_mode: HistoryMode::Persistent,
            cookie_mode: CookieMode::Persistent,
            block_redirects: true,
            video_fullscreen: true,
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

    #[test]
    fn missing_history_mode_defaults_to_persistent() {
        let text = r#"
homepage = "about:blank"
search_engine = "https://duckduckgo.com/?q={query}"
user_agent = "owwrs"
private_mode = false
"#;
        let config: Config = toml::from_str(text).expect("configuración válida");
        assert_eq!(config.history_mode, HistoryMode::Persistent);
    }

    #[test]
    fn history_mode_serializes_lowercase() {
        let config = Config {
            history_mode: HistoryMode::Session,
            ..Config::default()
        };
        let text = toml::to_string(&config).expect("configuración serializable");
        assert!(text.contains("history_mode = \"session\""));
    }

    #[test]
    fn missing_cookie_mode_defaults_to_persistent() {
        let text = r#"
homepage = "about:blank"
search_engine = "https://duckduckgo.com/?q={query}"
user_agent = "owwrs"
private_mode = false
"#;
        let config: Config = toml::from_str(text).expect("configuración válida");
        assert_eq!(config.cookie_mode, CookieMode::Persistent);
    }

    #[test]
    fn cookie_mode_serializes_lowercase() {
        let config = Config {
            cookie_mode: CookieMode::Session,
            ..Config::default()
        };
        let text = toml::to_string(&config).expect("configuración serializable");
        assert!(text.contains("cookie_mode = \"session\""));
    }
}
