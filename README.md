# yupyup

Bot-free real-time Discord call translator with screen-based speaker detection and a floating translucent live-caption overlay.

Built with **Rust + Tauri v2** so ~90% of the engine (audio ring buffer, VAD speech chunking, speaker timeline & overlap tracking, translation backend trait, and overlay UI) is cross-platform, with a small OS-specific `CaptureBackend` per platform.

## Architecture

- **`src-tauri/src/capture/`** — Cross-platform `CaptureBackend` trait:
  - `macos.rs` + `native/macos/yupyup-capture.swift`: ScreenCaptureKit per-app Discord audio + low-FPS window capture, `#23a55a` green speaking-ring detector, and Apple Vision OCR.
  - `linux.rs`: Stub for PipeWire per-app audio + Wayland/X11 capture (PRs welcome!).
  - `windows.rs`: Stub for WASAPI application loopback + Windows Graphics Capture (PRs welcome!).
- **`src-tauri/src/audio/`** — 16 kHz mono ring buffer + energy/VAD speech segmenter (ready for Silero VAD).
- **`src-tauri/src/speaker/`** — Speaker timeline tracker that correlates active green-ring windows with speech utterances and detects overlapping speakers (`[Lucas & Pedro]` with per-speaker time spans).
- **`src-tauri/src/translate/`** — Swappable `TranslationBackend` trait (Milestone 1 ships with an utterance passthrough/diagnostic backend; Milestone 2 plugs in local `whisper.cpp` / MLX and cloud streaming APIs).
- **`src/`** — Always-on-top translucent floating subtitle overlay with click-through toggle, live speaker pills, audio level meter, and Demo mode.

## Quick Start (macOS 14.2+)

```bash
pnpm install
pnpm tauri dev
```

Grant **Screen & System Audio Recording** permission when macOS prompts, open a Discord voice channel, and click **Live Discord** (or **Demo** to preview the overlay and overlap tracking without being in a call).
