//! User configuration (`~/.config/lterm/config.toml`).

use std::{fs, path::PathBuf};

use crate::platform;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Shell to spawn. Defaults to `$SHELL`.
    pub shell: Option<String>,
    /// Monospace font size in points.
    pub font_size: f32,
    /// Scrollback history (lines kept by the emulator).
    pub scrollback: usize,
    /// Padding around the terminal grid, in points.
    pub padding: f32,
    /// Optional path to a custom monospace font.
    pub font_path: Option<PathBuf>,
    /// How many scrollback lines are persisted per tab in the session file.
    pub scrollback_restore_lines: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shell: None,
            font_size: 14.0,
            scrollback: 10_000,
            padding: 6.0,
            font_path: None,
            scrollback_restore_lines: 200,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        platform::config_dir().join("lterm").join("config.toml")
    }

    /// Load the config, falling back to defaults on any error.
    pub fn load() -> Self {
        let path = Self::path();
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        match toml::from_str(&text) {
            Ok(config) => config,
            Err(err) => {
                eprintln!("lterm: invalid config at {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn shell(&self) -> String {
        self.shell.clone().unwrap_or_else(platform::default_shell)
    }
}
