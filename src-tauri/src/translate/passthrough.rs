use anyhow::Result;
use async_trait::async_trait;

use super::TranslationBackend;
use crate::types::{CaptionEvent, Utterance};

/// Milestone 1 diagnostic backend: emits live speaker-attributed utterance cards
/// so you can verify Discord audio capture, VAD chunking, and green-ring overlap detection
/// before plugging in local Whisper/LLM or Cloud streaming in Milestone 2.
pub struct PassthroughBackend;

#[async_trait]
impl TranslationBackend for PassthroughBackend {
    fn name(&self) -> &'static str {
        "m1-capture-monitor"
    }

    async fn translate(&self, utterance: &Utterance) -> Result<CaptionEvent> {
        let duration_ms = utterance
            .end_ts_ms
            .saturating_sub(utterance.start_ts_ms) as u64;
        let secs = duration_ms as f64 / 1000.0;
        let db = 20.0 * utterance.peak_rms.max(1e-5).log10();

        let translated_text = if utterance.attribution.is_overlap {
            format!(
                "Captured {:.1}s overlapping speech ({:.0} dBFS) — ready for multi-speaker translation",
                secs, db
            )
        } else {
            format!(
                "Captured {:.1}s speech ({:.0} dBFS) — ready for PT-BR → EN backend",
                secs, db
            )
        };

        Ok(CaptionEvent {
            id: utterance.id,
            ts_ms: utterance.end_ts_ms,
            duration_ms,
            speaker_label: utterance.attribution.display_label.clone(),
            is_overlap: utterance.attribution.is_overlap,
            spans: utterance.attribution.spans.clone(),
            translated_text,
            original_text: None,
            overlap_hint: utterance.attribution.prompt_hint.clone(),
            backend: self.name().to_string(),
            is_demo: false,
        })
    }
}
