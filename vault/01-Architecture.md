---
tags: [yupyup, architecture]
updated: 2026-12-27
---

# Architecture

## High-Level Split (~90% Cross-Platform Rust / ~10% OS Capture)

```
Discord Window (macOS ScreenCaptureKit)
  ├── Per-app audio (16 kHz mono PCM16, excludes own mic)
  └── Window frames (~10 fps) → #23a55a green-ring detector → cached Apple Vision OCR
        │
        ▼ (NDJSON over stdout from native/macos/yupyup-capture.swift)
Rust Core (src-tauri/src/)
  ├── capture/mod.rs       — CaptureBackend trait (macos.rs implemented; linux.rs & windows.rs stubs)
  ├── audio/vad.rs         — SpeechSegmenter (hangover silence + max-duration chunking; ready for Silero VAD)
  ├── speaker/timeline.rs  — Correlates green-ring windows with utterances; generates Level 1 overlap hints
  └── translate/mod.rs     — Swappable TranslationBackend trait (Passthrough in M1; Local & Cloud in M2)
        │
        ▼ (Tauri v2 events: yupyup://status, yupyup://audio-level, yupyup://speakers, yupyup://caption)
Floating Overlay UI (src/)
  └── Always-on-top, frameless, translucent dark-glass window with live speaker pills, RMS meter & Demo mode
```

## Key File Map
- `src-tauri/native/macos/yupyup-capture.swift` — Compiled automatically by `src-tauri/build.rs` into `src-tauri/bin/yupyup-capture` (238 KB native ARM64 binary).
- `src-tauri/src/capture/` — `CaptureBackend` trait + OS implementations.
- `src-tauri/src/audio/vad.rs` — Speech segmentation & unit tests.
- `src-tauri/src/speaker/timeline.rs` — Speaker attribution, overlap detection & unit tests.
- `src-tauri/src/translate/` — `TranslationBackend` trait + `passthrough.rs`.
- `src-tauri/src/lib.rs` — Tauri commands (`get_status`, `list_windows`, `start_capture`, `stop_capture`, `start_demo`) and async event pipeline.
- `src/App.tsx` & `src/styles.css` — Floating translucent subtitle overlay.

## Target Hardware Budget (M4 Mac mini, 16 GB RAM)
- Core + Overlay: ~50–100 MB RAM
- Local MLX/whisper.cpp mode (M2): ~4.5–5 GB RAM total (target ~1.0–1.8s latency)
- Cloud streaming mode (M2): <300 MB RAM total (target ~0.5–1.2s latency)
