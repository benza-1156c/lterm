//! Session persistence: remembers open tabs across restarts.
//!
//! Stored as JSON in `~/.local/state/lterm/session.json`. Shell processes
//! cannot survive a reboot, so a restored tab is a fresh shell started in the
//! saved working directory with the saved scrollback replayed above it.

use std::{fs, path::PathBuf};

use crate::platform;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SessionState {
    #[serde(default)]
    pub window_size: Option<[f32; 2]>,
    #[serde(default)]
    pub active_tab: usize,
    #[serde(default)]
    pub tabs: Vec<TabState>,
    #[serde(default)]
    pub sidebar_open: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabState {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub scrollback: Vec<String>,
}

impl SessionState {
    pub fn path() -> PathBuf {
        platform::state_dir().join("lterm").join("session.json")
    }

    /// Load the previous session, returning an empty state if there is none.
    pub fn load() -> Self {
        let path = Self::path();
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|err| {
            eprintln!(
                "lterm: ignoring broken session file {}: {err}",
                path.display()
            );
            Self::default()
        })
    }

    /// Persist the session atomically (write to a temp file, then rename).
    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)
                .with_context(|| format!("failed to create {}", dir.display()))?;
        }
        let json = serde_json::to_string_pretty(self).context("failed to serialize session")?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).with_context(|| format!("failed to write {}", tmp.display()))?;
        fs::rename(&tmp, &path).with_context(|| format!("failed to replace {}", path.display()))?;
        Ok(())
    }
}
