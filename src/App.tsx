import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  ActiveSpeaker,
  AudioLevelEvent,
  CaptionEvent,
  CaptureStatusEvent,
  SpeakersUpdateEvent,
  TargetWindow,
} from "./types";

const MAX_CAPTIONS = 30;

export default function App() {
  const [status, setStatus] = useState<CaptureStatusEvent>({
    state: "idle",
    message: "Ready — click Live Discord or Demo",
    target_title: null,
    backend: "macOS ScreenCaptureKit + Vision",
  });
  const [activeSpeakers, setActiveSpeakers] = useState<ActiveSpeaker[]>([]);
  const [audioLevel, setAudioLevel] = useState<AudioLevelEvent>({
    rms: 0,
    is_speech: false,
    ts_ms: 0,
  });
  const [captions, setCaptions] = useState<CaptionEvent[]>([]);
  const [showOriginal, setShowOriginal] = useState(true);
  const [windows, setWindows] = useState<TargetWindow[]>([]);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const feedRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    invoke<CaptureStatusEvent>("get_status")
      .then(setStatus)
      .catch(() => {});

    const unsubs: Array<() => void> = [];

    Promise.all([
      listen<CaptureStatusEvent>("yupyup://status", (e) => {
        setStatus(e.payload);
        if (e.payload.state === "error") {
          setErrorBanner(e.payload.message);
        } else {
          setErrorBanner(null);
        }
      }),
      listen<SpeakersUpdateEvent>("yupyup://speakers", (e) => {
        setActiveSpeakers(e.payload.active);
      }),
      listen<AudioLevelEvent>("yupyup://audio-level", (e) => {
        setAudioLevel(e.payload);
      }),
      listen<CaptionEvent>("yupyup://caption", (e) => {
        setCaptions((prev) => [...prev.slice(-(MAX_CAPTIONS - 1)), e.payload]);
      }),
    ]).then((fns) => {
      unsubs.push(...fns);
    });

    return () => {
      unsubs.forEach((fn) => fn());
    };
  }, []);

  useEffect(() => {
    if (feedRef.current) {
      feedRef.current.scrollTop = feedRef.current.scrollHeight;
    }
  }, [captions]);

  async function handleToggleLive(windowId?: number) {
    setErrorBanner(null);
    setPickerOpen(false);
    try {
      if (status.state === "capturing" && windowId === undefined) {
        await invoke("stop_capture");
      } else {
        await invoke("start_capture", { windowId: windowId ?? null });
      }
    } catch (err) {
      setErrorBanner(String(err));
    }
  }

  async function handleToggleDemo() {
    setErrorBanner(null);
    setPickerOpen(false);
    try {
      if (status.state === "demo") {
        await invoke("stop_capture");
      } else {
        await invoke("start_demo");
      }
    } catch (err) {
      setErrorBanner(String(err));
    }
  }

  async function handleOpenPicker() {
    if (pickerOpen) {
      setPickerOpen(false);
      return;
    }
    setErrorBanner(null);
    try {
      const list = await invoke<TargetWindow[]>("list_windows");
      setWindows(list);
      setPickerOpen(true);
    } catch (err) {
      setErrorBanner(String(err));
    }
  }

  async function handleClose() {
    try {
      await invoke("stop_capture");
    } catch {
      // ignore
    }
    await getCurrentWindow().close();
  }

  const meterPct = Math.min(100, Math.round(Math.sqrt(audioLevel.rms) * 260));
  const isLive = status.state === "capturing";
  const isDemo = status.state === "demo";

  return (
    <div className="overlay-shell">
      <header className="topbar" data-tauri-drag-region>
        <div className="brand-group" data-tauri-drag-region>
          <span className={`status-dot state-${status.state}`} />
          <span className="brand-name" data-tauri-drag-region>
            yupyup
          </span>
          <div className="meter-track" title="Discord audio level">
            <div
              className={`meter-fill ${audioLevel.is_speech ? "speech" : ""}`}
              style={{ width: `${meterPct}%` }}
            />
          </div>
        </div>

        <div className="speaker-strip" data-tauri-drag-region>
          {activeSpeakers.length > 0 ? (
            activeSpeakers.map((s) => (
              <span key={s.name} className="speaker-pill">
                <span className="green-ring-dot" />
                {s.name}
              </span>
            ))
          ) : (
            <span className="status-hint" data-tauri-drag-region>
              {status.target_title ?? status.message}
            </span>
          )}
        </div>

        <div className="controls">
          <button
            className={`btn ${isLive ? "btn-active" : "btn-primary"}`}
            onClick={() => handleToggleLive()}
            title="Capture Discord audio & green speaking rings"
          >
            {isLive ? "Stop" : "Live Discord"}
          </button>
          <button
            className="btn btn-ghost"
            onClick={handleOpenPicker}
            title="Choose a specific window"
          >
            Window
          </button>
          <button
            className={`btn ${isDemo ? "btn-demo-active" : "btn-ghost"}`}
            onClick={handleToggleDemo}
            title="Preview live overlay & overlap tracking"
          >
            {isDemo ? "Stop Demo" : "Demo"}
          </button>
          <button
            className={`btn btn-ghost ${showOriginal ? "btn-toggled" : ""}`}
            onClick={() => setShowOriginal((v) => !v)}
            title="Toggle original PT-BR subtitle line"
          >
            PT
          </button>
          <button
            className="btn btn-close"
            onClick={handleClose}
            title="Close yupyup"
          >
            ×
          </button>
        </div>
      </header>

      {pickerOpen && (
        <div className="window-picker">
          <div className="picker-header">
            <span>Select Discord or Browser Window</span>
            <button
              className="btn btn-ghost"
              onClick={() => setPickerOpen(false)}
            >
              Close
            </button>
          </div>
          <div className="picker-list">
            {windows.length === 0 ? (
              <div className="picker-empty">No windows found.</div>
            ) : (
              windows.slice(0, 12).map((w) => (
                <button
                  key={w.id}
                  className={`picker-item ${w.is_discord ? "discord" : ""}`}
                  onClick={() => handleToggleLive(w.id)}
                >
                  <span className="picker-app">{w.app_name}</span>
                  <span className="picker-title">{w.title}</span>
                  {w.is_discord && <span className="discord-tag">Discord</span>}
                </button>
              ))
            )}
          </div>
        </div>
      )}

      {errorBanner && <div className="error-banner">{errorBanner}</div>}

      <main className="caption-feed" ref={feedRef}>
        {captions.length === 0 ? (
          <div className="empty-state">
            <p className="empty-title">
              Bot-free live captions ready ({status.backend})
            </p>
            <p className="empty-sub">
              Click <strong>Live Discord</strong> to hook into your active
              Discord call, or <strong>Demo</strong> to preview speaker badges
              and overlap tracking.
            </p>
          </div>
        ) : (
          captions.map((c) => (
            <article
              key={c.id}
              className={`caption-row ${c.is_overlap ? "overlap" : ""}`}
            >
              <div className="caption-meta">
                <span className="caption-speaker">{c.speaker_label}</span>
                {c.is_overlap && (
                  <span className="overlap-badge">OVERLAP</span>
                )}
                {c.spans.length >= 2 && (
                  <span className="span-chips">
                    {c.spans
                      .map(
                        (s) =>
                          `${s.name} ${(s.rel_start_ms / 1000).toFixed(1)}–${(s.rel_end_ms / 1000).toFixed(1)}s`,
                      )
                      .join(" · ")}
                  </span>
                )}
              </div>
              <p className="caption-en">{c.translated_text}</p>
              {showOriginal && c.original_text && (
                <p className="caption-pt">{c.original_text}</p>
              )}
            </article>
          ))
        )}
      </main>
    </div>
  );
}
