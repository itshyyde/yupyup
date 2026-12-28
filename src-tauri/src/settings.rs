use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Source spoken language code (e.g. "pt-BR", "es", "ja", "fr", "de", "auto")
    pub source_lang: String,
    /// Target subtitle language code (e.g. "en", "pt-BR", "es")
    pub target_lang: String,
    /// Active backend: "claude" | "gemini" | "openai" | "local_whisper" | "monitor"
    pub provider: String,
    pub anthropic_api_key: String,
    pub claude_model: String,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub openai_api_key: String,
    pub vad_threshold: f32,
}

impl Default for AppSettings {
    fn default() -> Self {
        let anthropic_key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_default();
        let gemini_key = std::env::var("GEMINI_API_KEY").unwrap_or_default();
        let openai_key = std::env::var("OPENAI_API_KEY").unwrap_or_default();
        let provider = if !anthropic_key.is_empty() {
            "claude".to_string()
        } else if !openai_key.is_empty() {
            "openai".to_string()
        } else if !gemini_key.is_empty() {
            "gemini".to_string()
        } else {
            "claude".to_string()
        };

        Self {
            source_lang: "pt-BR".to_string(),
            target_lang: "en".to_string(),
            provider,
            anthropic_api_key: anthropic_key,
            claude_model: "claude-haiku-4-5-20251001".to_string(),
            gemini_api_key: gemini_key,
            gemini_model: "gemini-2.5-flash".to_string(),
            openai_api_key: openai_key,
            vad_threshold: 0.012,
        }
    }
}

impl AppSettings {
    pub fn config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home)
            .join(".config")
            .join("yupyup")
            .join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw) {
                if parsed.anthropic_api_key.is_empty() {
                    if let Ok(env_key) = std::env::var("ANTHROPIC_API_KEY") {
                        parsed.anthropic_api_key = env_key;
                    }
                }
                if parsed.gemini_api_key.is_empty() {
                    if let Ok(env_key) = std::env::var("GEMINI_API_KEY") {
                        parsed.gemini_api_key = env_key;
                    }
                }
                if parsed.openai_api_key.is_empty() {
                    if let Ok(env_key) = std::env::var("OPENAI_API_KEY") {
                        parsed.openai_api_key = env_key;
                    }
                }
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(&path, json)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }

        Ok(())
    }
}

pub fn language_display_name(code: &str) -> &'static str {
    match code {
        "pt-BR" => "Brazilian Portuguese",
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "ja" => "Japanese",
        "ko" => "Korean",
        "zh" => "Chinese",
        "ru" => "Russian",
        "auto" => "the spoken language (auto-detect)",
        _ => "the spoken language",
    }
}
