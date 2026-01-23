use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Include README.md content in the initial system message
    #[serde(default)]
    pub include_readme_in_context: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            include_readme_in_context: false,
        }
    }
}

impl Settings {
    /// Load settings from settings.json file
    pub fn load() -> Result<Self> {
        let settings_path = "settings.json";

        if Path::new(settings_path).exists() {
            let content = fs::read_to_string(settings_path)?;
            let settings: Settings = serde_json::from_str(&content)?;
            Ok(settings)
        } else {
            // No settings file, use defaults
            Ok(Settings::default())
        }
    }

    /// Read README.md content if it exists
    pub fn read_readme() -> Option<String> {
        let readme_path = "README.md";

        if Path::new(readme_path).exists() {
            fs::read_to_string(readme_path).ok()
        } else {
            None
        }
    }
}
