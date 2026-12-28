use anyhow::{anyhow, Result};
use async_trait::async_trait;
use tokio::sync::mpsc;

use super::{CaptureBackend, CaptureEvent, CaptureHandle};
use crate::types::TargetWindow;

/// Windows capture backend stub.
/// Planned implementation:
/// - Per-app Discord audio via WASAPI Application Loopback (`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`)
/// - Window frame capture via Windows Graphics Capture API (`Windows.Graphics.Capture`)
/// - Green-ring detection + Windows.Media.Ocr
pub struct WindowsCaptureBackend;

impl WindowsCaptureBackend {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl CaptureBackend for WindowsCaptureBackend {
    fn platform_name(&self) -> &'static str {
        "Windows WASAPI + WGC (planned)"
    }

    async fn list_targets(&self) -> Result<Vec<TargetWindow>> {
        Err(anyhow!(
            "Windows capture backend is not implemented yet. Use Demo mode to preview yupyup, or contribute a WASAPI backend in src-tauri/src/capture/windows.rs!"
        ))
    }

    async fn start(
        &self,
        _window_id: Option<u32>,
        _tx: mpsc::Sender<CaptureEvent>,
    ) -> Result<CaptureHandle> {
        Err(anyhow!(
            "Windows capture backend is not implemented yet (see src-tauri/src/capture/windows.rs)."
        ))
    }
}
