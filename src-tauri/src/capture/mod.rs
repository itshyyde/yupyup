use anyhow::Result;
use async_trait::async_trait;
use tokio::sync::mpsc;

use crate::types::{ActiveSpeaker, TargetWindow};

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

#[derive(Debug, Clone)]
pub enum CaptureEvent {
    Audio {
        ts_ms: i64,
        sample_rate: u32,
        rms: f32,
        pcm16: Vec<i16>,
    },
    Speakers {
        ts_ms: i64,
        active: Vec<ActiveSpeaker>,
    },
    Status {
        state: String,
        message: String,
        target_title: Option<String>,
    },
    Error(String),
}

/// Cross-platform OS capture backend trait.
/// Implement this for each OS (macOS ScreenCaptureKit, Linux PipeWire+Wayland/X11, Windows WASAPI+WGC).
#[async_trait]
pub trait CaptureBackend: Send + Sync {
    fn platform_name(&self) -> &'static str;
    async fn list_targets(&self) -> Result<Vec<TargetWindow>>;
    async fn start(
        &self,
        window_id: Option<u32>,
        tx: mpsc::Sender<CaptureEvent>,
    ) -> Result<CaptureHandle>;
}

pub struct CaptureHandle {
    stop_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

impl CaptureHandle {
    pub fn new(stop_tx: tokio::sync::oneshot::Sender<()>) -> Self {
        Self {
            stop_tx: Some(stop_tx),
        }
    }

    pub fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn default_backend() -> Box<dyn CaptureBackend> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacOsCaptureBackend::new())
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxCaptureBackend::new())
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsCaptureBackend::new())
    }
}
