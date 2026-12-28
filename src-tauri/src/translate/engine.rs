use std::sync::Arc;

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use base64::Engine as _;
use reqwest::multipart;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::RwLock;

use super::passthrough::PassthroughBackend;
use super::wav::encode_pcm16_wav;
use super::TranslationBackend;
use crate::settings::{language_display_name, AppSettings};
use crate::types::{CaptionEvent, Utterance};

pub struct ConfigurableTranslator {
    settings: Arc<RwLock<AppSettings>>,
    client: reqwest::Client,
    monitor: PassthroughBackend,
}

impl ConfigurableTranslator {
    pub fn new(settings: Arc<RwLock<AppSettings>>) -> Self {
        Self {
            settings,
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .expect("failed to build reqwest client"),
            monitor: PassthroughBackend,
        }
    }

    async fn translate_gemini(
        &self,
        utterance: &Utterance,
        cfg: &AppSettings,
    ) -> Result<CaptionEvent> {
        if cfg.gemini_api_key.trim().is_empty() {
            return Ok(make_setup_caption(
                utterance,
                "gemini",
                "Add your Gemini API key in Settings (⚙) to enable live translation.",
            ));
        }

        let wav = encode_pcm16_wav(&utterance.pcm16, utterance.sample_rate);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&wav);

        let src_name = language_display_name(&cfg.source_lang);
        let dst_name = language_display_name(&cfg.target_lang);
        let overlap_clause = utterance
            .attribution
            .prompt_hint
            .as_deref()
            .map(|h| format!("\nSpeaker timing hint: {h}"))
            .unwrap_or_default();

        let prompt = format!(
            "You are a live Discord voice-call subtitle translator.\n\
             Listen to this short voice-chat clip in {src_name} and translate it naturally into casual, colloquial {dst_name} (preserve slang, jokes, and gaming/chat tone; do not be stiff or overly formal).\n\
             If the clip is only background noise, breathing, laughter without words, or unintelligible silence, return {{\"translated\": \"\", \"original\": \"\"}}.{overlap_clause}\n\
             Respond ONLY with valid JSON: {{\"translated\": \"...\", \"original\": \"...\"}}"
        );

        let model = if cfg.gemini_model.trim().is_empty() {
            "gemini-2.5-flash"
        } else {
            cfg.gemini_model.trim()
        };

        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={}",
            cfg.gemini_api_key.trim()
        );

        let body = json!({
            "contents": [{
                "parts": [
                    { "text": prompt },
                    {
                        "inline_data": {
                            "mime_type": "audio/wav",
                            "data": b64
                        }
                    }
                ]
            }],
            "generationConfig": {
                "temperature": 0.2,
                "responseMimeType": "application/json"
            }
        });

        let resp = self.client.post(&url).json(&body).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let err_text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Gemini API {status}: {err_text}"));
        }

        let parsed: serde_json::Value = resp.json().await?;
        let text = parsed["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or("")
            .trim();

        #[derive(Deserialize)]
        struct Pair {
            translated: String,
            original: Option<String>,
        }

        let (translated, original) = if let Ok(pair) = serde_json::from_str::<Pair>(text) {
            (pair.translated.trim().to_string(), pair.original.map(|s| s.trim().to_string()))
        } else {
            (text.to_string(), None)
        };

        Ok(build_caption(
            utterance,
            format!("gemini:{model}"),
            translated,
            original.filter(|s| !s.is_empty()),
        ))
    }

    async fn translate_openai(
        &self,
        utterance: &Utterance,
        cfg: &AppSettings,
    ) -> Result<CaptionEvent> {
        if cfg.openai_api_key.trim().is_empty() {
            return Ok(make_setup_caption(
                utterance,
                "openai",
                "Add your OpenAI API key in Settings (⚙) to enable live translation.",
            ));
        }

        let wav = encode_pcm16_wav(&utterance.pcm16, utterance.sample_rate);
        let file_part = multipart::Part::bytes(wav)
            .file_name("chunk.wav")
            .mime_str("audio/wav")?;

        let mut form = multipart::Form::new()
            .part("file", file_part)
            .text("model", "whisper-1");

        if cfg.source_lang != "auto" {
            let iso = cfg.source_lang.split('-').next().unwrap_or("pt").to_string();
            form = form.text("language", iso);
        }

        let stt_resp = self
            .client
            .post("https://api.openai.com/v1/audio/transcriptions")
            .bearer_auth(cfg.openai_api_key.trim())
            .multipart(form)
            .send()
            .await?;

        if !stt_resp.status().is_success() {
            let status = stt_resp.status();
            let err_text = stt_resp.text().await.unwrap_or_default();
            return Err(anyhow!("OpenAI Whisper {status}: {err_text}"));
        }

        let stt_json: serde_json::Value = stt_resp.json().await?;
        let original = stt_json["text"].as_str().unwrap_or("").trim().to_string();
        if original.is_empty() {
            return Ok(build_caption(utterance, "openai".to_string(), String::new(), None));
        }

        // Same-language caption mode (e.g. EN -> EN): skip chat translation
        if cfg.source_lang == cfg.target_lang {
            return Ok(build_caption(
                utterance,
                "openai:whisper (captions)".to_string(),
                original,
                None,
            ));
        }

        let src_name = language_display_name(&cfg.source_lang);
        let dst_name = language_display_name(&cfg.target_lang);

        let chat_body = json!({
            "model": "gpt-4o-mini",
            "temperature": 0.2,
            "messages": [
                {
                    "role": "system",
                    "content": format!("Translate casual Discord voice chat from {src_name} into natural, colloquial {dst_name}. Keep slang and tone natural. Output ONLY the translation.")
                },
                { "role": "user", "content": original }
            ]
        });

        let tr_resp = self
            .client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(cfg.openai_api_key.trim())
            .json(&chat_body)
            .send()
            .await?;

        if !tr_resp.status().is_success() {
            let status = tr_resp.status();
            let err_text = tr_resp.text().await.unwrap_or_default();
            return Err(anyhow!("OpenAI Translate {status}: {err_text}"));
        }

        let tr_json: serde_json::Value = tr_resp.json().await?;
        let translated = tr_json["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();

        Ok(build_caption(
            utterance,
            "openai:whisper+4o-mini".to_string(),
            translated,
            Some(original),
        ))
    }

    async fn run_local_whisper_stt(
        &self,
        utterance: &Utterance,
        cfg: &AppSettings,
        task: &str,
    ) -> Result<Option<String>> {
        let mlx_bin = resolve_mlx_whisper_bin().await;
        let Some(bin) = mlx_bin else {
            return Ok(None);
        };

        let tmp_dir = std::env::temp_dir();
        let stem = format!("yupyup_chunk_{}", utterance.id);
        let tmp_wav = tmp_dir.join(format!("{stem}.wav"));
        let tmp_txt = tmp_dir.join(format!("{stem}.txt"));
        let wav = encode_pcm16_wav(&utterance.pcm16, utterance.sample_rate);
        tokio::fs::write(&tmp_wav, wav).await?;

        let iso = if cfg.source_lang == "auto" {
            None
        } else {
            Some(cfg.source_lang.split('-').next().unwrap_or("pt").to_string())
        };

        let mut cmd = tokio::process::Command::new(bin);
        cmd.arg(&tmp_wav)
            .args(["--model", "mlx-community/whisper-large-v3-turbo"])
            .args(["--task", task])
            .args(["--output-dir", tmp_dir.to_string_lossy().as_ref()])
            .args(["--output-name", &stem])
            .args(["--output-format", "txt"])
            .args(["--verbose", "False"]);
        if let Some(lang) = iso {
            cmd.args(["--language", &lang]);
        }

        let out = cmd.output().await?;
        let _ = tokio::fs::remove_file(&tmp_wav).await;

        let text = match tokio::fs::read_to_string(&tmp_txt).await {
            Ok(content) => {
                let _ = tokio::fs::remove_file(&tmp_txt).await;
                content.lines().map(|l| l.trim()).collect::<Vec<_>>().join(" ").trim().to_string()
            }
            Err(_) => {
                if !out.status.success() {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    return Err(anyhow!("mlx_whisper failed: {}", stderr.trim()));
                }
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            }
        };

        Ok(Some(text))
    }

    async fn translate_claude(
        &self,
        utterance: &Utterance,
        cfg: &AppSettings,
    ) -> Result<CaptionEvent> {
        if cfg.anthropic_api_key.trim().is_empty() {
            return Ok(make_setup_caption(
                utterance,
                "claude",
                "Add your Claude (Anthropic) API key in Settings (⚙) to enable live translation.",
            ));
        }

        // Step 1: Speech-to-Text via free local mlx_whisper (or OpenAI Whisper if key provided & mlx missing)
        let original = match self.run_local_whisper_stt(utterance, cfg, "transcribe").await? {
            Some(text) => text,
            None if !cfg.openai_api_key.trim().is_empty() => {
                // Fallback to OpenAI Whisper STT if user hasn't installed mlx-whisper yet
                let wav = encode_pcm16_wav(&utterance.pcm16, utterance.sample_rate);
                let file_part = multipart::Part::bytes(wav)
                    .file_name("chunk.wav")
                    .mime_str("audio/wav")?;
                let mut form = multipart::Form::new()
                    .part("file", file_part)
                    .text("model", "whisper-1");
                if cfg.source_lang != "auto" {
                    let iso = cfg.source_lang.split('-').next().unwrap_or("pt").to_string();
                    form = form.text("language", iso);
                }
                let stt_resp = self
                    .client
                    .post("https://api.openai.com/v1/audio/transcriptions")
                    .bearer_auth(cfg.openai_api_key.trim())
                    .multipart(form)
                    .send()
                    .await?;
                if !stt_resp.status().is_success() {
                    let status = stt_resp.status();
                    let err_text = stt_resp.text().await.unwrap_or_default();
                    return Err(anyhow!("OpenAI Whisper STT {status}: {err_text}"));
                }
                let stt_json: serde_json::Value = stt_resp.json().await?;
                stt_json["text"].as_str().unwrap_or("").trim().to_string()
            }
            None => {
                return Ok(make_setup_caption(
                    utterance,
                    "claude",
                    "Install free local STT (`uv tool install mlx-whisper`) or add an OpenAI key for Whisper STT + Claude translation.",
                ));
            }
        };

        if original.is_empty() {
            return Ok(build_caption(utterance, "claude".to_string(), String::new(), None));
        }

        // Same-language caption mode (e.g. EN -> EN): skip LLM translation for $0 cost & lowest latency
        if cfg.source_lang == cfg.target_lang {
            return Ok(build_caption(
                utterance,
                "local:mlx-whisper (captions)".to_string(),
                original,
                None,
            ));
        }

        // Step 2: Translate with Claude Haiku (slang-aware, ultra fast)
        let src_name = language_display_name(&cfg.source_lang);
        let dst_name = language_display_name(&cfg.target_lang);
        let model = if cfg.claude_model.trim().is_empty() {
            "claude-haiku-4-5-20251001"
        } else {
            cfg.claude_model.trim()
        };
        let overlap_clause = utterance
            .attribution
            .prompt_hint
            .as_deref()
            .map(|h| format!(" {h}"))
            .unwrap_or_default();

        let body = json!({
            "model": model,
            "max_tokens": 256,
            "temperature": 0.2,
            "system": format!(
                "You translate live Discord voice chat from {src_name} into natural, casual {dst_name}. \
                 Preserve Brazilian slang, humor, and gaming banter. Output ONLY the translated text with no quotes or preamble.{overlap_clause}"
            ),
            "messages": [
                { "role": "user", "content": original }
            ]
        });

        let resp = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", cfg.anthropic_api_key.trim())
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Claude API {status}: {err_text}"));
        }

        let parsed: serde_json::Value = resp.json().await?;
        let translated = parsed["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();

        Ok(build_caption(
            utterance,
            format!("claude:{model}"),
            translated,
            Some(original),
        ))
    }

    async fn translate_local_whisper(
        &self,
        utterance: &Utterance,
        cfg: &AppSettings,
    ) -> Result<CaptionEvent> {
        let task = if cfg.target_lang == "en" && cfg.source_lang != "en" {
            "translate"
        } else {
            "transcribe"
        };
        match self.run_local_whisper_stt(utterance, cfg, task).await? {
            Some(line) => Ok(build_caption(
                utterance,
                "local:mlx-whisper".to_string(),
                line,
                None,
            )),
            None => Ok(make_setup_caption(
                utterance,
                "local_whisper",
                "Local Whisper not installed yet. Run `uv tool install mlx-whisper` (free on Apple Silicon) or switch to OpenAI/Gemini in Settings (⚙).",
            )),
        }
    }
}

#[async_trait]
impl TranslationBackend for ConfigurableTranslator {
    fn name(&self) -> &'static str {
        "configurable-translator"
    }

    async fn translate(&self, utterance: &Utterance) -> Result<CaptionEvent> {
        let cfg = self.settings.read().await.clone();
        match cfg.provider.as_str() {
            "claude" => self.translate_claude(utterance, &cfg).await,
            "gemini" => self.translate_gemini(utterance, &cfg).await,
            "openai" => self.translate_openai(utterance, &cfg).await,
            "local_whisper" => self.translate_local_whisper(utterance, &cfg).await,
            _ => self.monitor.translate(utterance).await,
        }
    }
}

fn build_caption(
    utterance: &Utterance,
    backend: String,
    translated_text: String,
    original_text: Option<String>,
) -> CaptionEvent {
    let duration_ms = utterance
        .end_ts_ms
        .saturating_sub(utterance.start_ts_ms) as u64;
    CaptionEvent {
        id: utterance.id,
        ts_ms: utterance.end_ts_ms,
        duration_ms,
        speaker_label: utterance.attribution.display_label.clone(),
        is_overlap: utterance.attribution.is_overlap,
        spans: utterance.attribution.spans.clone(),
        translated_text,
        original_text,
        overlap_hint: utterance.attribution.prompt_hint.clone(),
        backend,
        is_demo: false,
    }
}

async fn resolve_mlx_whisper_bin() -> Option<String> {
    if tokio::process::Command::new("which")
        .arg("mlx_whisper")
        .output()
        .await
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Some("mlx_whisper".to_string());
    }
    if let Ok(home) = std::env::var("HOME") {
        let candidates = [
            format!("{home}/.local/bin/mlx_whisper"),
            format!("{home}/.pyenv/shims/mlx_whisper"),
            "/opt/homebrew/bin/mlx_whisper".to_string(),
        ];
        for c in candidates {
            if std::path::Path::new(&c).exists() {
                return Some(c);
            }
        }
    }
    None
}

fn make_setup_caption(utterance: &Utterance, backend: &str, msg: &str) -> CaptionEvent {
    build_caption(
        utterance,
        backend.to_string(),
        msg.to_string(),
        None,
    )
}
