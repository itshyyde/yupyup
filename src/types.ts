export interface TargetWindow {
  id: number;
  app_name: string;
  bundle_id: string;
  title: string;
  width: number;
  height: number;
  is_discord: boolean;
}

export interface ActiveSpeaker {
  name: string;
  confidence: number;
  x: number;
  y: number;
  layout: string;
}

export interface SpeakerSpan {
  name: string;
  rel_start_ms: number;
  rel_end_ms: number;
}

export interface CaptionEvent {
  id: number;
  ts_ms: number;
  duration_ms: number;
  speaker_label: string;
  is_overlap: boolean;
  spans: SpeakerSpan[];
  translated_text: string;
  original_text: string | null;
  overlap_hint: string | null;
  backend: string;
  is_demo: boolean;
}

export interface AudioLevelEvent {
  rms: number;
  is_speech: boolean;
  ts_ms: number;
}

export interface SpeakersUpdateEvent {
  active: ActiveSpeaker[];
  ts_ms: number;
}

export interface CaptureStatusEvent {
  state: "idle" | "capturing" | "demo" | "error" | string;
  message: string;
  target_title: string | null;
  backend: string;
}

export interface AppSettings {
  source_lang: string;
  target_lang: string;
  provider: "claude" | "gemini" | "openai" | "local_whisper" | "monitor" | string;
  anthropic_api_key: string;
  claude_model: string;
  gemini_api_key: string;
  gemini_model: string;
  openai_api_key: string;
  vad_threshold: number;
}
