import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  ActiveSpeaker,
  AppSettings,
  AudioLevelEvent,
  CaptionEvent,
  CaptureStatusEvent,
  SpeakersUpdateEvent,
  TargetWindow,
} from "./types";

const MAX_CAPTIONS = 30;

const SOURCE_LANGS = [
  { code: "pt-BR", label: "PT-BR" },
  { code: "en", label: "EN" },
  { code: "es", label: "ES" },
  { code: "fr", label: "FR" },
  { code: "de", label: "DE" },
  { code: "ja", label: "JA" },
  { code: "ko", label: "KO" },
  { code: "zh", label: "ZH" },
  { code: "auto", label: "AUTO" },
];

const TARGET_LANGS = [
  { code: "en", label: "EN" },
  { code: "pt-BR", label: "PT-BR" },
  { code: "es", label: "ES" },
  { code: "fr", label: "FR" },
  { code: "ja", label: "JA" },
];

const DEFAULT_SETTINGS: AppSettings = {
  source_lang: "pt-BR",
  target_lang: "en",
  provider: "claude",
  anthropic_api_key: "",
  claude_model: "claude-haiku-4-5-20251001",
  gemini_api_key: "",
  gemini_model: "gemini-2.5-flash",
  openai_api_key: "",
  vad_threshold: 0.012,
};

export default function App() {
  const [status, setStatus] = useState<CaptureStatusEvent>({
    state: "idle",
    message: "Ready — click Live Discord or Demo",
    target_title: null,
    backend: "macOS ScreenCaptureKit + Vision",
  });
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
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
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [savedToast, setSavedToast] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const feedRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    invoke<CaptureStatusEvent>("get_status")
      .then(setStatus)
      .catch(() => {});
    invoke<AppSettings>("get_settings")
      .then(setSettings)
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

  async function persistSettings(next: AppSettings) {
    setSettings(next);
    try {
      await invoke("save_settings", { newSettings: next });
      setSavedToast(true);
      setTimeout(() => setSavedToast(false), 1400);
    } catch (err) {
      setErrorBanner(String(err));
    }
  }

  async function handleToggleLive(windowId?: number) {
    setErrorBanner(null);
    setPickerOpen(false);
    setSettingsOpen(false);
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
    setSettingsOpen(false);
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
    setSettingsOpen(false);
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
  const needsKey =
    (settings.provider === "claude" && !settings.anthropic_api_key.trim()) ||
    (settings.provider === "gemini" && !settings.gemini_api_key.trim()) ||
    (settings.provider === "openai" && !settings.openai_api_key.trim());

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
          <div className="lang-pair" title="Source → Target language">
            <select
              className="lang-select"
              value={settings.source_lang}
              onChange={(e) =>
                persistSettings({ ...settings, source_lang: e.target.value })
              }
            >
              {SOURCE_LANGS.map((l) => (
                <option key={l.code} value={l.code}>
                  {l.label}
                </option>
              ))}
            </select>
            <span className="lang-arrow">→</span>
            <select
              className="lang-select"
              value={settings.target_lang}
              onChange={(e) =>
                persistSettings({ ...settings, target_lang: e.target.value })
              }
            >
              {TARGET_LANGS.map((l) => (
                <option key={l.code} value={l.code}>
                  {l.label}
                </option>
              ))}
            </select>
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
            title="Capture Discord / Firebird audio & green speaking rings"
          >
            {isLive ? "Stop" : "Live"}
          </button>
          <button
            className="btn btn-ghost"
            onClick={handleOpenPicker}
            title="Choose a specific Discord / Firebird window"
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
            title="Toggle original transcript line"
          >
            Orig
          </button>
          <button
            className={`btn btn-ghost ${settingsOpen ? "btn-toggled" : ""} ${needsKey ? "btn-warn" : ""}`}
            onClick={() => {
              setPickerOpen(false);
              setSettingsOpen((v) => !v);
            }}
            title="Translation engine & API key settings"
          >
            ⚙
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

      {settingsOpen && (
        <div className="settings-drawer">
          <div className="settings-row">
            <label className="settings-label">Engine</label>
            <select
              className="settings-input"
              value={settings.provider}
              onChange={(e) =>
                persistSettings({ ...settings, provider: e.target.value })
              }
            >
              <option value="claude">Claude Haiku + Local MLX Whisper (Best PT-BR slang)</option>
              <option value="openai">OpenAI (Whisper + GPT-4o-mini)</option>
              <option value="gemini">Gemini 2.5 Flash (Single-hop Audio)</option>
              <option value="local_whisper">Local MLX Whisper Only (Free, offline)</option>
              <option value="monitor">Capture Monitor Only (No API)</option>
            </select>
            {savedToast && <span className="saved-pill">Saved</span>}
          </div>

          {settings.provider === "claude" && (
            <div className="settings-row">
              <label className="settings-label">Claude Key</label>
              <input
                type="password"
                className="settings-input"
                placeholder="Paste ANTHROPIC_API_KEY (sk-ant-...)"
                value={settings.anthropic_api_key}
                onChange={(e) =>
                  persistSettings({ ...settings, anthropic_api_key: e.target.value })
                }
              />
            </div>
          )}

          {settings.provider === "gemini" && (
            <div className="settings-row">
              <label className="settings-label">Gemini Key</label>
              <input
                type="password"
                className="settings-input"
                placeholder="Paste GEMINI_API_KEY (from aistudio.google.com)"
                value={settings.gemini_api_key}
                onChange={(e) =>
                  persistSettings({ ...settings, gemini_api_key: e.target.value })
                }
              />
            </div>
          )}

          {settings.provider === "openai" && (
            <div className="settings-row">
              <label className="settings-label">OpenAI Key</label>
              <input
                type="password"
                className="settings-input"
                placeholder="Paste OPENAI_API_KEY (sk-...)"
                value={settings.openai_api_key}
                onChange={(e) =>
                  persistSettings({ ...settings, openai_api_key: e.target.value })
                }
              />
            </div>
          )}

          {settings.provider === "local_whisper" && (
            <div className="settings-note">
              Runs locally via <code>mlx_whisper</code> (free on Apple Silicon). Install once with{" "}
              <code>pip3 install mlx-whisper</code>.
            </div>
          )}
        </div>
      )}

      {pickerOpen && (
        <div className="window-picker">
          <div className="picker-header">
            <span>Select Discord / Firebird Window</span>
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
              windows.slice(0, 14).map((w) => (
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
              Ready ({settings.source_lang} → {settings.target_lang} · {settings.provider})
            </p>
            <p className="empty-sub">
              {needsKey
                ? "Click ⚙ to paste your API key (or switch to Local Whisper / Monitor), then click Live."
                : "Click Live (or Window to pick Discord/Firebird) — captions will appear automatically as people speak."}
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
