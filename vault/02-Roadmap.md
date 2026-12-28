---
tags: [yupyup, roadmap]
updated: 2026-12-27
---

# Roadmap

## Milestone 1 — Core Capture, Speaker Timeline & Overlay (Done)
- [x] Rust + Tauri v2 scaffold (`yupyup`)
- [x] macOS `ScreenCaptureKit` per-app audio + 10 fps window capture helper
- [x] `#23a55a` green-ring cluster detector (sidebar avatars + grid tile borders) + cached Apple Vision OCR
- [x] Cross-platform `CaptureBackend` trait (`macos.rs`, plus `linux.rs` & `windows.rs` contributor stubs)
- [x] Energy/hangover `SpeechSegmenter` + `SpeakerTimeline` with Level 1 overlap hints
- [x] Always-on-top translucent floating overlay with live speaker pills, RMS meter, window picker & Demo mode

## Milestone 2 — Swappable Translation Backends (Next)
- [ ] Upgrade `audio/vad.rs` with Silero VAD (`ort` / ONNX Runtime) for cleaner speech gating
- [ ] **Cloud Streaming Backend**: Gemini Live API or Deepgram Nova-3 + fast LLM (best PT-BR slang + lowest latency + native overlap separation via `prompt_hint`)
- [ ] **Local Backend (Free, $0)**: `whisper-rs` (`large-v3-turbo` on Metal) + small local 4-bit LLM (Qwen 2.5 3B / Gemma 3 4B) tuned for casual Brazilian Portuguese slang
- [ ] UI backend toggle + API key storage + language pair selector

## Milestone 3 — Overlapping Speech v2 & Cross-Platform
- [ ] **Level 2 Auto-Learned Voiceprints**: Capture speaker embeddings (WeSpeaker) during solo speech; disambiguate simultaneous speakers
- [ ] **Level 3 On-Demand Separation** (optional): MossFormer2 triggered only when 2+ green rings overlap heavily
- [ ] Click-through overlay toggle + hotkey (`Cmd+Shift+Y`)
- [ ] Linux (`PipeWire` + Wayland/X11) and Windows (`WASAPI` loopback + WGC) `CaptureBackend` implementations
