---
tags: [yupyup, moc, index]
updated: 2026-12-27
---

# yupyup — Project Vault

**yupyup** is a bot-free, real-time Discord call translator (starting with Brazilian Portuguese → English) built with **Rust + Tauri v2**. It captures Discord's per-app audio locally, watches Discord's `#23a55a` green speaking rings + OCR to know who is talking (even when speakers overlap), and renders a floating translucent live-caption overlay.

## Index
- [[01-Architecture]] — System design, traits, macOS ScreenCaptureKit helper, and data flow
- [[02-Roadmap]] — Milestones 1 → 3 (Core, Local/Cloud Translation, Voiceprints & Cross-Platform)
- [[03-Decisions]] — Key engineering decisions & trade-offs (ADR log)
- [[04-Session-Log]] — Running dev log for future sessions & AI context

## Quick Commands
```bash
# Install deps
pnpm install

# Run floating overlay in dev mode
export PATH="$HOME/.cargo/bin:$PATH"
pnpm tauri dev

# Build frontend + run Rust unit tests
pnpm build && (cd src-tauri && cargo test)
```
