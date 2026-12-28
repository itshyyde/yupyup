pub mod audio;
pub mod capture;
pub mod settings;
pub mod speaker;
pub mod translate;
pub mod types;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio::task::JoinHandle;

use crate::audio::vad::{SpeechSegmenter, VadConfig};
use crate::capture::{default_backend, CaptureBackend, CaptureEvent, CaptureHandle};
use crate::settings::AppSettings;
use crate::speaker::timeline::SpeakerTimeline;
use crate::translate::engine::ConfigurableTranslator;
use crate::translate::TranslationBackend;
use crate::types::{
    ActiveSpeaker, AudioLevelEvent, CaptionEvent, CaptureStatusEvent, SpeakerSpan,
    SpeakersUpdateEvent, TargetWindow, Utterance,
};

struct RuntimeSession {
    capture_handle: Option<CaptureHandle>,
    pipeline_task: Option<JoinHandle<()>>,
    demo_task: Option<JoinHandle<()>>,
    status: CaptureStatusEvent,
}

pub struct AppState {
    backend: Arc<Box<dyn CaptureBackend>>,
    settings: Arc<RwLock<AppSettings>>,
    translator: Arc<Box<dyn TranslationBackend>>,
    session: Arc<Mutex<RuntimeSession>>,
    next_utterance_id: Arc<AtomicU64>,
}

impl AppState {
    fn new() -> Self {
        let backend = default_backend();
        let platform = backend.platform_name().to_string();
        let loaded_settings = Arc::new(RwLock::new(AppSettings::load()));
        let translator: Box<dyn TranslationBackend> =
            Box::new(ConfigurableTranslator::new(Arc::clone(&loaded_settings)));

        Self {
            backend: Arc::new(backend),
            settings: loaded_settings,
            translator: Arc::new(translator),
            session: Arc::new(Mutex::new(RuntimeSession {
                capture_handle: None,
                pipeline_task: None,
                demo_task: None,
                status: CaptureStatusEvent {
                    state: "idle".to_string(),
                    message: "Ready — click Live Discord or Demo".to_string(),
                    target_title: None,
                    backend: platform,
                },
            })),
            next_utterance_id: Arc::new(AtomicU64::new(1)),
        }
    }
}

fn emit_status(app: &AppHandle, status: &CaptureStatusEvent) {
    let _ = app.emit("yupyup://status", status);
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<CaptureStatusEvent, String> {
    let guard = state.session.lock().await;
    Ok(guard.status.clone())
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings.read().await.clone())
}

#[tauri::command]
async fn save_settings(
    state: State<'_, AppState>,
    new_settings: AppSettings,
) -> Result<AppSettings, String> {
    new_settings.save().map_err(|e| e.to_string())?;
    let mut guard = state.settings.write().await;
    *guard = new_settings.clone();
    Ok(new_settings)
}

#[tauri::command]
async fn list_windows(state: State<'_, AppState>) -> Result<Vec<TargetWindow>, String> {
    state
        .backend
        .list_targets()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn stop_capture(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    stop_active_session(&app, &state).await;
    Ok(())
}

async fn stop_active_session(app: &AppHandle, state: &AppState) {
    let mut session = state.session.lock().await;
    if let Some(mut handle) = session.capture_handle.take() {
        handle.stop();
    }
    if let Some(task) = session.pipeline_task.take() {
        task.abort();
    }
    if let Some(task) = session.demo_task.take() {
        task.abort();
    }
    session.status = CaptureStatusEvent {
        state: "idle".to_string(),
        message: "Stopped — click Live Discord or Demo".to_string(),
        target_title: None,
        backend: state.backend.platform_name().to_string(),
    };
    emit_status(app, &session.status);
    let _ = app.emit(
        "yupyup://speakers",
        SpeakersUpdateEvent {
            active: vec![],
            ts_ms: now_ms(),
        },
    );
    let _ = app.emit(
        "yupyup://audio-level",
        AudioLevelEvent {
            rms: 0.0,
            is_speech: false,
            ts_ms: now_ms(),
        },
    );
}

#[tauri::command]
async fn start_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    window_id: Option<u32>,
) -> Result<(), String> {
    stop_active_session(&app, &state).await;

    let (tx, mut rx) = mpsc::channel::<CaptureEvent>(256);
    let handle = state
        .backend
        .start(window_id, tx)
        .await
        .map_err(|e| e.to_string())?;

    let app_clone = app.clone();
    let translator = Arc::clone(&state.translator);
    let settings_arc = Arc::clone(&state.settings);
    let session_arc = Arc::clone(&state.session);
    let next_id = Arc::clone(&state.next_utterance_id);
    let backend_name = state.backend.platform_name().to_string();

    let pipeline_task = tokio::spawn(async move {
        let initial_thresh = settings_arc.read().await.vad_threshold;
        let mut vad = SpeechSegmenter::new(VadConfig {
            speech_threshold: initial_thresh,
            ..Default::default()
        });
        let mut timeline = SpeakerTimeline::new(30_000);

        while let Some(evt) = rx.recv().await {
            match evt {
                CaptureEvent::Status {
                    state,
                    message,
                    target_title,
                } => {
                    let status = CaptureStatusEvent {
                        state,
                        message,
                        target_title,
                        backend: backend_name.clone(),
                    };
                    {
                        let mut guard = session_arc.lock().await;
                        guard.status = status.clone();
                    }
                    emit_status(&app_clone, &status);
                }
                CaptureEvent::Error(msg) => {
                    let status = CaptureStatusEvent {
                        state: "error".to_string(),
                        message: msg,
                        target_title: None,
                        backend: backend_name.clone(),
                    };
                    {
                        let mut guard = session_arc.lock().await;
                        guard.status = status.clone();
                    }
                    emit_status(&app_clone, &status);
                }
                CaptureEvent::Speakers { ts_ms, active } => {
                    timeline.record(ts_ms, &active);
                    let _ = app_clone.emit(
                        "yupyup://speakers",
                        SpeakersUpdateEvent { active, ts_ms },
                    );
                }
                CaptureEvent::Audio {
                    ts_ms,
                    sample_rate,
                    rms,
                    pcm16,
                } => {
                    let completed = vad.push_chunk(ts_ms, sample_rate, rms, &pcm16);
                    let _ = app_clone.emit(
                        "yupyup://audio-level",
                        AudioLevelEvent {
                            rms,
                            is_speech: vad.is_in_speech(),
                            ts_ms,
                        },
                    );

                    if let Some(seg) = completed {
                        let attribution = timeline.attribute(seg.start_ts_ms, seg.end_ts_ms);
                        let id = next_id.fetch_add(1, Ordering::Relaxed);
                        let utterance = Utterance {
                            id,
                            start_ts_ms: seg.start_ts_ms,
                            end_ts_ms: seg.end_ts_ms,
                            sample_rate: seg.sample_rate,
                            pcm16: seg.pcm16,
                            peak_rms: seg.peak_rms,
                            attribution,
                        };

                        // Run translation asynchronously so incoming audio & green rings never stall
                        let tr = Arc::clone(&translator);
                        let app_emit = app_clone.clone();
                        tokio::spawn(async move {
                            match tr.translate(&utterance).await {
                                Ok(caption) => {
                                    if !caption.translated_text.trim().is_empty() {
                                        let _ = app_emit.emit("yupyup://caption", caption);
                                    }
                                }
                                Err(err) => {
                                    tracing::error!("Translation backend error: {err}");
                                    let _ = app_emit.emit(
                                        "yupyup://caption",
                                        CaptionEvent {
                                            id: utterance.id,
                                            ts_ms: utterance.end_ts_ms,
                                            duration_ms: utterance
                                                .end_ts_ms
                                                .saturating_sub(utterance.start_ts_ms)
                                                as u64,
                                            speaker_label: utterance.attribution.display_label,
                                            is_overlap: utterance.attribution.is_overlap,
                                            spans: utterance.attribution.spans,
                                            translated_text: format!("Translation error: {err}"),
                                            original_text: None,
                                            overlap_hint: None,
                                            backend: "error".to_string(),
                                            is_demo: false,
                                        },
                                    );
                                }
                            }
                        });
                    }
                }
            }
        }
    });

    let mut session = state.session.lock().await;
    session.capture_handle = Some(handle);
    session.pipeline_task = Some(pipeline_task);
    session.status = CaptureStatusEvent {
        state: "capturing".to_string(),
        message: "Connecting to Discord via ScreenCaptureKit...".to_string(),
        target_title: None,
        backend: state.backend.platform_name().to_string(),
    };
    emit_status(&app, &session.status);

    Ok(())
}

#[tauri::command]
async fn start_demo(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    stop_active_session(&app, &state).await;

    let app_clone = app.clone();
    let next_id = Arc::clone(&state.next_utterance_id);
    let backend_name = state.backend.platform_name().to_string();

    let status = CaptureStatusEvent {
        state: "demo".to_string(),
        message: "Demo mode — simulating PT-BR → EN call with overlapping speakers".to_string(),
        target_title: Some("Discord #jogatina (Demo)".to_string()),
        backend: backend_name,
    };
    {
        let mut guard = state.session.lock().await;
        guard.status = status.clone();
    }
    emit_status(&app, &status);

    let demo_task = tokio::spawn(async move {
        let script = vec![
            (
                vec!["Lucas"],
                "No way, he actually pulled that off?",
                "Não é possível, ele conseguiu fazer isso mesmo?",
                false,
                vec![("Lucas", 0u64, 2100u64)],
                None,
            ),
            (
                vec!["Pedro"],
                "Bro, I swear I was literally one HP!",
                "Mano, eu juro que eu tava literalmente com um de vida!",
                false,
                vec![("Pedro", 0u64, 2400u64)],
                None,
            ),
            (
                vec!["Lucas", "Pedro"],
                "Lucas: Drop the clip right now! / Pedro: Wait, my replay wasn't even on!",
                "Lucas: Manda o clipe agora! / Pedro: Pera, meu replay nem tava ligado!",
                true,
                vec![("Lucas", 0u64, 1900u64), ("Pedro", 900u64, 2800u64)],
                Some("Multiple speakers overlap here: Lucas (0.0–1.9s), Pedro (0.9–2.8s). Separate and translate each."),
            ),
            (
                vec!["Gabi"],
                "Hahaha classic Pedro, every single time.",
                "Hahaha clássico do Pedro, toda vez isso.",
                false,
                vec![("Gabi", 0u64, 1800u64)],
                None,
            ),
        ];

        let mut idx = 0usize;
        loop {
            let (names, en, pt, is_overlap, spans, hint) = &script[idx % script.len()];
            idx += 1;

            let active: Vec<ActiveSpeaker> = names
                .iter()
                .enumerate()
                .map(|(i, n)| ActiveSpeaker {
                    name: (*n).to_string(),
                    confidence: 0.98,
                    x: 0.08,
                    y: 0.25 + (i as f32) * 0.08,
                    layout: "sidebar".to_string(),
                })
                .collect();

            let _ = app_clone.emit(
                "yupyup://speakers",
                SpeakersUpdateEvent {
                    active: active.clone(),
                    ts_ms: now_ms(),
                },
            );

            for step in 0..10 {
                let rms = 0.04 + ((step % 4) as f32) * 0.025;
                let _ = app_clone.emit(
                    "yupyup://audio-level",
                    AudioLevelEvent {
                        rms,
                        is_speech: true,
                        ts_ms: now_ms(),
                    },
                );
                tokio::time::sleep(std::time::Duration::from_millis(140)).await;
            }

            let id = next_id.fetch_add(1, Ordering::Relaxed);
            let speaker_label = if names.len() == 1 {
                names[0].to_string()
            } else {
                names.join(" & ")
            };

            let caption = CaptionEvent {
                id,
                ts_ms: now_ms(),
                duration_ms: 2200,
                speaker_label,
                is_overlap: *is_overlap,
                spans: spans
                    .iter()
                    .map(|(n, s, e)| SpeakerSpan {
                        name: (*n).to_string(),
                        rel_start_ms: *s,
                        rel_end_ms: *e,
                    })
                    .collect(),
                translated_text: (*en).to_string(),
                original_text: Some((*pt).to_string()),
                overlap_hint: hint.map(|h| h.to_string()),
                backend: "demo-simulator".to_string(),
                is_demo: true,
            };
            let _ = app_clone.emit("yupyup://caption", caption);

            let _ = app_clone.emit(
                "yupyup://speakers",
                SpeakersUpdateEvent {
                    active: vec![],
                    ts_ms: now_ms(),
                },
            );
            let _ = app_clone.emit(
                "yupyup://audio-level",
                AudioLevelEvent {
                    rms: 0.002,
                    is_speech: false,
                    ts_ms: now_ms(),
                },
            );

            tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
        }
    });

    let mut session = state.session.lock().await;
    session.demo_task = Some(demo_task);

    Ok(())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "yupyup_lib=info".into()),
        )
        .init();

    tauri::Builder::default()
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_settings,
            save_settings,
            list_windows,
            start_capture,
            stop_capture,
            start_demo
        ])
        .run(tauri::generate_context!())
        .expect("error while running yupyup");
}
