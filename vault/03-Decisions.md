---
tags: [yupyup, decisions, adr]
updated: 2026-12-27
---

# Engineering Decisions

## ADR-001: Rust + Tauri v2 over Pure Swift
- **Context:** Primary machine is an M4 Mac mini (16 GB), but we want to share the repo on GitHub so Linux and Windows friends can use or contribute to it.
- **Decision:** Keep ~90% of the app in cross-platform Rust + Tauri v2, isolating OS capture behind `CaptureBackend`.
- **Consequence:** Native speed and tiny RAM footprint on macOS, while Linux (`PipeWire`) and Windows (`WASAPI`) drop into `src-tauri/src/capture/`.

## ADR-002: Native Swift Helper (`yupyup-capture.swift`) Compiled via `build.rs`
- **Context:** Rust FFI wrappers around Apple's `ScreenCaptureKit` and `Vision` frameworks frequently lag behind macOS SDK updates.
- **Decision:** Write a ~380-line Swift helper using first-party `ScreenCaptureKit` + `Vision` (`VNRecognizeTextRequest`), compiled automatically by `build.rs` into a 238 KB ARM64 binary, streaming NDJSON (`PCM16` audio + green-ring speaker events) to Rust.
- **Consequence:** Zero FFI breakage on macOS 27.2+, ~10ms Neural Engine OCR, and dead-simple debugging.

## ADR-003: Screen-Based Speaker Attribution + Overlap Timeline Hints
- **Context:** Without a Discord bot, Discord mixes all voice participants into one audio stream.
- **Decision:** Watch Discord's green speaking ring (`#23a55a`) at 10 fps, cache Vision OCR labels per spatial bucket (3.5s TTL), and correlate active speaker timestamps with VAD speech segments. When 2+ rings overlap, emit a `prompt_hint` with exact per-speaker time spans (Level 1) so translation models can untangle both voices.
