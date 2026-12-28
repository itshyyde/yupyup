use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetWindow {
    pub id: u32,
    pub app_name: String,
    pub bundle_id: String,
    pub title: String,
    pub width: i32,
    pub height: i32,
    pub is_discord: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActiveSpeaker {
    pub name: String,
    pub confidence: f32,
    pub x: f32,
    pub y: f32,
    pub layout: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerSpan {
    pub name: String,
    pub rel_start_ms: u64,
    pub rel_end_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerAttribution {
    pub display_label: String,
    pub spans: Vec<SpeakerSpan>,
    pub is_overlap: bool,
    pub prompt_hint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Utterance {
    pub id: u64,
    pub start_ts_ms: i64,
    pub end_ts_ms: i64,
    pub sample_rate: u32,
    pub pcm16: Vec<i16>,
    pub peak_rms: f32,
    pub attribution: SpeakerAttribution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionEvent {
    pub id: u64,
    pub ts_ms: i64,
    pub duration_ms: u64,
    pub speaker_label: String,
    pub is_overlap: bool,
    pub spans: Vec<SpeakerSpan>,
    pub translated_text: String,
    pub original_text: Option<String>,
    pub overlap_hint: Option<String>,
    pub backend: String,
    pub is_demo: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioLevelEvent {
    pub rms: f32,
    pub is_speech: bool,
    pub ts_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakersUpdateEvent {
    pub active: Vec<ActiveSpeaker>,
    pub ts_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureStatusEvent {
    pub state: String, // "idle" | "capturing" | "demo" | "error"
    pub message: String,
    pub target_title: Option<String>,
    pub backend: String,
}
