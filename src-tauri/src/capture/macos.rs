use std::path::PathBuf;
use std::process::Stdio;

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use base64::Engine as _;
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

use super::{CaptureBackend, CaptureEvent, CaptureHandle};
use crate::types::{ActiveSpeaker, TargetWindow};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum HelperMessage {
    Audio {
        ts_ms: i64,
        sample_rate: u32,
        rms: f32,
        pcm16_b64: String,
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
    Error {
        message: String,
    },
}

pub struct MacOsCaptureBackend {
    helper_path: PathBuf,
}

impl MacOsCaptureBackend {
    pub fn new() -> Self {
        Self {
            helper_path: resolve_helper_path(),
        }
    }
}

fn resolve_helper_path() -> PathBuf {
    // 1. Check next to the running executable (bundled .app or target/debug)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("yupyup-capture");
            if sibling.exists() {
                return sibling;
            }
        }
    }
    // 2. Development path compiled by build.rs
    let dev_bin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("bin")
        .join("yupyup-capture");
    dev_bin
}

#[async_trait]
impl CaptureBackend for MacOsCaptureBackend {
    fn platform_name(&self) -> &'static str {
        "macOS ScreenCaptureKit + Vision"
    }

    async fn list_targets(&self) -> Result<Vec<TargetWindow>> {
        let output = Command::new(&self.helper_path)
            .arg("--list")
            .output()
            .await
            .with_context(|| {
                format!(
                    "Failed to run macOS capture helper at {}",
                    self.helper_path.display()
                )
            })?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let first_line = stdout.lines().next().unwrap_or("").trim();

        if !output.status.success() {
            if let Ok(HelperMessage::Error { message }) = serde_json::from_str(first_line) {
                return Err(anyhow!(message));
            }
            return Err(anyhow!(
                "yupyup-capture --list exited with status {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            ));
        }

        let windows: Vec<TargetWindow> = serde_json::from_str(first_line)
            .context("Failed to parse window list from yupyup-capture")?;
        Ok(windows)
    }

    async fn start(
        &self,
        window_id: Option<u32>,
        tx: mpsc::Sender<CaptureEvent>,
    ) -> Result<CaptureHandle> {
        let mut cmd = Command::new(&self.helper_path);
        if let Some(wid) = window_id {
            cmd.args(["--window-id", &wid.to_string()]);
        } else {
            cmd.arg("--auto");
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "Failed to spawn macOS capture helper at {}",
                self.helper_path.display()
            )
        })?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Missing stdout pipe from yupyup-capture"))?;
        let stderr = child.stderr.take();

        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();

        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();

            loop {
                tokio::select! {
                    _ = &mut stop_rx => {
                        let _ = child.kill().await;
                        break;
                    }
                    line_res = lines.next_line() => {
                        match line_res {
                            Ok(Some(line)) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() {
                                    continue;
                                }
                                match serde_json::from_str::<HelperMessage>(trimmed) {
                                    Ok(HelperMessage::Audio { ts_ms, sample_rate, rms, pcm16_b64 }) => {
                                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&pcm16_b64) {
                                            let pcm16: Vec<i16> = bytes
                                                .chunks_exact(2)
                                                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                                                .collect();
                                            let _ = tx.send(CaptureEvent::Audio {
                                                ts_ms,
                                                sample_rate,
                                                rms,
                                                pcm16,
                                            }).await;
                                        }
                                    }
                                    Ok(HelperMessage::Speakers { ts_ms, active }) => {
                                        let _ = tx.send(CaptureEvent::Speakers { ts_ms, active }).await;
                                    }
                                    Ok(HelperMessage::Status { state, message, target_title }) => {
                                        let _ = tx.send(CaptureEvent::Status { state, message, target_title }).await;
                                    }
                                    Ok(HelperMessage::Error { message }) => {
                                        let _ = tx.send(CaptureEvent::Error(message)).await;
                                    }
                                    Err(err) => {
                                        tracing::warn!("Failed to parse helper event: {err}");
                                    }
                                }
                            }
                            Ok(None) => {
                                let status = child.wait().await;
                                let mut err_msg = String::new();
                                if let Some(mut se) = stderr {
                                    use tokio::io::AsyncReadExt;
                                    let _ = se.read_to_string(&mut err_msg).await;
                                }
                                let err_trim = err_msg.trim();
                                if !err_trim.is_empty() {
                                    let _ = tx.send(CaptureEvent::Error(format!(
                                        "Capture helper exited ({:?}): {}",
                                        status.ok().map(|s| s.to_string()).unwrap_or_default(),
                                        err_trim
                                    ))).await;
                                }
                                break;
                            }
                            Err(err) => {
                                let _ = tx.send(CaptureEvent::Error(format!("Helper read error: {err}"))).await;
                                break;
                            }
                        }
                    }
                }
            }
        });

        Ok(CaptureHandle::new(stop_tx))
    }
}
