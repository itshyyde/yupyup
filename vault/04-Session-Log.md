---
tags: [yupyup, log]
updated: 2026-12-27
---

# Session Log

## 2026-12-27 — Project Kickoff & Milestone 1
- Named the project **`yupyup`**.
- Installed Rust `1.101.0` (`aarch64-apple-darwin`) and npm deps via `pnpm`.
- Built and compiled `src-tauri/native/macos/yupyup-capture.swift` (238 KB native ARM64 binary).
- Implemented Rust core: `capture/` (`macos.rs`, `linux.rs`, `windows.rs`), `audio/vad.rs`, `speaker/timeline.rs`, `translate/passthrough.rs`, and Tauri commands/events in `lib.rs`.
- Built translucent floating overlay UI (`src/App.tsx`, `src/styles.css`) with live speaker pills, RMS meter, window picker, and Demo mode.
- Created this Obsidian project vault in `vault/` for persistent architecture notes, ADRs, and future coding sessions.

### Next Session Starting Point
- Run `pnpm tauri dev`, test **Demo** mode and **Live Discord** capture (grant macOS Screen & System Audio Recording permission).
- Start Milestone 2: wire up either Cloud streaming (Gemini Live / Deepgram Nova-3) or Local (`whisper-rs` Metal + local LLM) into `src-tauri/src/translate/`.
