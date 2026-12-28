use anyhow::Result;
use async_trait::async_trait;

use crate::types::{CaptionEvent, Utterance};

pub mod engine;
pub mod passthrough;
pub mod wav;

/// Swappable translation backend trait.
#[async_trait]
pub trait TranslationBackend: Send + Sync {
    fn name(&self) -> &'static str;
    async fn translate(&self, utterance: &Utterance) -> Result<CaptionEvent>;
}
