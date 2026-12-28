use anyhow::{anyhow, Result};
use async_trait::async_trait;
use tokio::sync::mpsc;

use super::{CaptureBackend, CaptureEvent, CaptureHandle};
use crate::types::TargetWindow;

/// Linux capture backend stub.
/// Planned implementation:
/// - Per-app Discord audio via PipeWire (`libpipewire` / `pw-record` targeting Discord's node)
/// - Window frame capture via xdg-desktop-portal ScreenCast (Wayland) or X11 SHM
/// - Green-ring detection + lightweight OCR (Tesseract / PaddleOCR)
pub struct LinuxCaptureBackend;

impl LinuxCaptureBackend {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl CaptureBackend for LinuxCaptureBackend {
    fn platform_name(&self) -> &'static str {
        "Linux PipeWire + Wayland/X11 (planned)"
    }

    async fn list_targets(&self) -> Result<Vec<TargetWindow>> {
        Err(anyhow!(
            "Linux capture backend is not implemented yet. Use Demo mode to preview yupyup, or contribute a PipeWire backend in src-tauri/src/capture/linux.rs!"
        ))
    }

    async fn start(
        &self,
        _window_id: Option<u32>,
        _tx: mpsc::Sender<CaptureEvent>,
    ) -> Result<CaptureHandle> {
        Err(anyhow!(
            "Linux capture backend is not implemented yet (see src-tauri/src/capture/linux.rs)."
        ))
    }
}
