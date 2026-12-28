use anyhow::Result;
use async_trait::async_trait;

use crate::types::{CaptionEvent, Utterance};

pub mod passthrough;

/// Swappable translation backend trait.
/// Milestone 1: `PassthroughBackend` (verifies audio VAD + green-ring speaker attribution end-to-end).
/// Milestone 2: `LocalMlxBackend` (whisper.cpp / MLX) and `CloudStreamingBackend` (Gemini Live / Deepgram).
#[async_trait]
pub trait TranslationBackend: Send + Sync {
    fn name(&self) -> &'static str;
    async fn translate(&self, utterance: &Utterance) -> Result<CaptionEvent>;
}
