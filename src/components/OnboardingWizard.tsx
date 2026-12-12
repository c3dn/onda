import { useEffect, useState } from "react";
import {
  ArrowRight,
  ArrowLeft,
  Check,
  Cpu,
  Download,
  Keyboard,
  Mic,
  ShieldCheck,
  Sparkles,
  RefreshCw,
  AlertTriangle,
} from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type {
  AudioLevelPayload,
  DictationEntry,
  DownloadProgress,
  EngineStatus,
  HardwareInfo,
  HotkeyMode,
  ModelSpec,
  OndaConfig,
} from "../types/onda";
import { LiveWaveform, OndaMark } from "./OndaMark";

interface OnboardingWizardProps {
  hardware: HardwareInfo;
  config: OndaConfig;
  models: ModelSpec[];
  engineStatus: EngineStatus;
  onConfigChange: (cfg: OndaConfig) => Promise<void>;
  onRefreshState: () => Promise<void>;
  onComplete: () => Promise<void>;
}

const HOTKEY_PRESETS = [
  { value: "Alt+Space", label: "Alt + Space", hint: "Standard · Schnell erreichbar" },
  { value: "Ctrl+Shift+Space", label: "Ctrl + Shift + Space", hint: "Konfliktfrei in IDEs & Games" },
  { value: "Alt+Shift+D", label: "Alt + Shift + D", hint: "Einhand-Kombination" },
  { value: "F9", label: "F9", hint: "Dedizierte Einzeltaste" },
];

const SANDBOX_PROMPTS = [
  "Hey, wir treffen uns morgen, ne warte, übermorgen um 14 Uhr wegen dem Onda Release.",
  "Ähm, kannst du bitte den Pull Request auf GitHub prüfen und mir kurz auf Slack Bescheid geben?",
];

export function OnboardingWizard({
  hardware,
  config,
  models,
  engineStatus,
  onConfigChange,
  onRefreshState,
  onComplete,
}: OnboardingWizardProps) {
  const [step, setStep] = useState<number>(0);
  const [selectedStt, setSelectedStt] = useState<string>(config.selectedSttModel);
  const [enableCleanup, setEnableCleanup] = useState<boolean>(config.enableAiCleanup);
  const [selectedLlm, setSelectedLlm] = useState<string>(config.selectedLlmModel);

  const [installing, setInstalling] = useState(false);
  const [installDone, setInstallDone] = useState(
    engineStatus.whisperRunning && (!config.enableAiCleanup || engineStatus.llamaRunning),
  );
  const [installError, setInstallError] = useState<string | null>(null);
  const [downloads, setDownloads] = useState<Record<string, DownloadProgress>>({});

  const [mics, setMics] = useState<string[]>([]);
  const [micTesting, setMicTesting] = useState(false);
  const [audioBars, setAudioBars] = useState<number[]>(Array.from({ length: 18 }, () => 0.12));

  const [sandboxText, setSandboxText] = useState("");
  const [sandboxEntry, setSandboxEntry] = useState<DictationEntry | null>(null);
  const [isHoldingRecord, setIsHoldingRecord] = useState(false);

  const sttModels = models.filter((m) => m.kind === "stt");
  const llmModels = models.filter((m) => m.kind === "llm");

  useEffect(() => {
    let unDl: (() => void) | undefined;
    let unAudio: (() => void) | undefined;
    let unDict: (() => void) | undefined;

    ondaApi.onDownloadProgress((p) => {
      setDownloads((prev) => ({ ...prev, [p.id]: p }));
    }).then((fn) => {
      unDl = fn;
    });

    ondaApi.onAudioLevel((a: AudioLevelPayload) => {
      setAudioBars(a.bars);
    }).then((fn) => {
      unAudio = fn;
    });

    ondaApi.onDictationComplete((entry) => {
      setSandboxEntry(entry);
      setSandboxText((prev) => (prev ? `${prev}\n${entry.appliedText}` : entry.appliedText));
    }).then((fn) => {
      unDict = fn;
    });

    return () => {
      unDl?.();
      unAudio?.();
      unDict?.();
    };
  }, []);

  useEffect(() => {
    if (step === 2) {
      ondaApi.listMicrophones().then(setMics).catch(() => {});
    } else if (micTesting) {
      ondaApi.stopMicTest().catch(() => {});
      setMicTesting(false);
    }

    ondaApi.setSandboxMode(step === 3).catch(() => {});
    return () => {
      if (step === 3) {
        ondaApi.setSandboxMode(false).catch(() => {});
      }
    };
  }, [step, micTesting]);

  const handleInstallAllInOne = async () => {
    setInstalling(true);
    setInstallError(null);
    setDownloads({});
    try {
      await ondaApi.runAllInOneSetup(selectedStt, enableCleanup ? selectedLlm : null);
      await onRefreshState();
      setInstallDone(true);
    } catch (err) {
      setInstallError(String(err));
    } finally {
      setInstalling(false);
    }
  };

  const toggleMicTest = async () => {
    if (micTesting) {
      await ondaApi.stopMicTest();
      setMicTesting(false);
      setAudioBars(Array.from({ length: 18 }, () => 0.12));
    } else {
      try {
        await ondaApi.startMicTest(config.microphoneName);
        setMicTesting(true);
      } catch (err) {
        console.error(err);
      }
    }
  };

  const updateHotkey = async (hotkey: string, mode?: HotkeyMode) => {
    await onConfigChange({
      ...config,
      hotkey,
      hotkeyMode: mode ?? config.hotkeyMode,
    });
  };

  const handleSandboxPointerDown = async () => {
    setIsHoldingRecord(true);
    await ondaApi.startDictation().catch(() => {});
  };

  const handleSandboxPointerUp = async () => {
    if (!isHoldingRecord) return;
    setIsHoldingRecord(false);
    await ondaApi.stopDictation().catch(() => {});
  };

  const totalDownloadMb =
    (sttModels.find((m) => m.id === selectedStt)?.sizeMb ?? 547) +
    (enableCleanup ? (llmModels.find((m) => m.id === selectedLlm)?.sizeMb ?? 0) : 0);

  const steps = ["Hardware & Modelle", "All-in-One Setup", "Mikrofon & Hotkey", "Live-Sandbox"];

  return (
    <div
      className="min-h-screen w-full flex flex-col justify-between px-8 py-7"
      style={{ background: "var(--bg-canvas)" }}
    >
      {/* Top Bar */}
      <header className="max-w-[780px] w-full mx-auto flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <OndaMark size={28} />
          <span className="text-[15px] font-semibold tracking-tight">Onda</span>
          <span
            className="text-[11px] font-medium px-2 py-0.5 rounded-full"
            style={{ background: "var(--bg-surface)", color: "var(--ink-secondary)" }}
          >
            100% Lokal
          </span>
        </div>

        {/* Calm 4-step cadence indicator */}
        <div className="flex items-center gap-2">
          {steps.map((label, idx) => {
            const active = idx === step;
            const done = idx < step;
            return (
              <div key={label} className="flex items-center gap-1.5">
                <span
                  className="h-1.5 rounded-full transition-all"
                  style={{
                    width: active ? "28px" : "10px",
                    background: active
                      ? "var(--accent)"
                      : done
                        ? "var(--signal-ok)"
                        : "var(--border-subtle)",
                  }}
                />
              </div>
            );
          })}
          <span className="ml-2 text-[12px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
            {step + 1}/4
          </span>
        </div>
      </header>

      {/* Main Stage */}
      <main className="max-w-[780px] w-full mx-auto my-6 flex-1 flex flex-col justify-center">
        {/* STEP 0: Hardware & Model Selection */}
        {step === 0 && (
          <div className="space-y-6">
            <div className="space-y-2">
              <div
                className="inline-flex items-center gap-2 px-3 py-1 rounded-full text-[12px] font-medium"
                style={{
                  background: "var(--accent-soft)",
                  color: "var(--accent)",
                  border: "1px solid var(--accent-ring)",
                }}
              >
                <Cpu size={13} />
                <span>Erkannt: {hardware.summaryBadge}</span>
              </div>
              <h1 className="text-[28px] font-semibold tracking-[-0.025em] leading-tight">
                Dein lokales Diktier-Studio einrichten.
              </h1>
              <p className="text-[14px] leading-relaxed max-w-[600px]" style={{ color: "var(--ink-secondary)" }}>
                Onda läuft komplett auf deiner Hardware – ohne Cloud, ohne Abo und ohne dass ein einziges
                Wort deinen Rechner verlässt. Wähle dein Modell-Profil für Deutsch & Englisch.
              </p>
            </div>

            {/* STT Model Picker */}
            <div className="space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-semibold uppercase tracking-wider" style={{ color: "var(--ink-tertiary)" }}>
                  1. Spracherkennung (Whisper.cpp)
                </span>
                <span className="text-[12px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                  Backend: {hardware.recommendedBackend.toUpperCase()}
                </span>
              </div>
              <div className="grid grid-cols-3 gap-3">
                {sttModels.map((m) => {
                  const selected = selectedStt === m.id;
                  const isRecommended = hardware.recommendedSttModel === m.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      onClick={() => setSelectedStt(m.id)}
                      className="text-left p-4 rounded-xl transition-all cursor-pointer"
                      style={{
                        background: selected ? "var(--bg-surface)" : "var(--bg-elevated)",
                        border: selected
                          ? "1px solid var(--accent)"
                          : "1px solid var(--border-hairline)",
                        boxShadow: selected ? "0 0 0 3px var(--accent-soft)" : "none",
                      }}
                    >
                      <div className="flex items-center justify-between gap-2 mb-1.5">
                        <span className="text-[11px] font-medium" style={{ color: isRecommended ? "var(--accent)" : "var(--ink-tertiary)" }}>
                          {isRecommended ? "★ Empfohlen" : m.tagline}
                        </span>
                        <span className="text-[11px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                          {m.sizeMb} MB
                        </span>
                      </div>
                      <div className="text-[13.5px] font-semibold mb-1">{m.name}</div>
                      <p className="text-[12px] leading-snug m-0" style={{ color: "var(--ink-secondary)" }}>
                        {m.description}
                      </p>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Optional AI Cleanup Picker */}
            <div className="onda-card p-4 space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2.5">
                  <Sparkles size={16} style={{ color: "var(--accent)" }} />
                  <div>
                    <div className="text-[13.5px] font-semibold">
                      KI-Cleanup wie bei Wispr Flow (Qwen3 lokal)
                    </div>
                    <div className="text-[12px]" style={{ color: "var(--ink-secondary)" }}>
                      Entfernt „ähm/äh“, löst Selbstkorrekturen auf und setzt saubere Interpunktion.
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => setEnableCleanup(!enableCleanup)}
                  className="w-11 h-6 rounded-full p-0.5 transition-colors cursor-pointer border-0"
                  style={{
                    background: enableCleanup ? "var(--accent)" : "var(--bg-surface)",
                  }}
                  aria-label="KI-Cleanup aktivieren"
                >
                  <div
                    className="w-5 h-5 rounded-full bg-white transition-transform"
                    style={{
                      transform: enableCleanup ? "translateX(20px)" : "translateX(0px)",
                    }}
                  />
                </button>
              </div>

              {enableCleanup && (
                <div className="grid grid-cols-2 gap-3 pt-1">
                  {llmModels.map((m) => {
                    const selected = selectedLlm === m.id;
                    return (
                      <button
                        key={m.id}
                        type="button"
                        onClick={() => setSelectedLlm(m.id)}
                        className="text-left p-3 rounded-lg transition-all cursor-pointer"
                        style={{
                          background: selected ? "var(--bg-surface)" : "var(--bg-well)",
                          border: selected
                            ? "1px solid var(--accent)"
                            : "1px solid var(--border-hairline)",
                        }}
                      >
                        <div className="flex items-center justify-between mb-0.5">
                          <span className="text-[13px] font-semibold">{m.name}</span>
                          <span className="text-[11px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                            {(m.sizeMb / 1024).toFixed(1)} GB
                          </span>
                        </div>
                        <div className="text-[11.5px]" style={{ color: "var(--ink-secondary)" }}>
                          {m.tagline} · ab {m.minVramGb} GB VRAM/RAM
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        )}

        {/* STEP 1: All-in-One Download & Engine Boot */}
        {step === 1 && (
          <div className="space-y-6">
            <div className="space-y-2">
              <h1 className="text-[26px] font-semibold tracking-[-0.025em]">
                All-in-One Engine & Modelle laden
              </h1>
              <p className="text-[14px]" style={{ color: "var(--ink-secondary)" }}>
                Onda richtet automatisch die optimierte Engine für{" "}
                <strong style={{ color: "var(--ink-primary)" }}>{hardware.gpuName}</strong> und deine
                Modelle (~{(totalDownloadMb / 1024).toFixed(2)} GB) ein. Kein Python, kein Ollama, kein Terminal.
              </p>
            </div>

            <div className="onda-card p-5 space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <div className="text-[14px] font-semibold">Lokaler Stack</div>
                  <div className="text-[12px]" style={{ color: "var(--ink-secondary)" }}>
                    whisper-server ({hardware.recommendedBackend.toUpperCase()})
                    {enableCleanup ? " + llama-server (Qwen3)" : ""}
                  </div>
                </div>
                {installDone ? (
                  <span
                    className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[12px] font-medium"
                    style={{ background: "var(--signal-ok-soft)", color: "var(--signal-ok)" }}
                  >
                    <Check size={14} /> Bereit & Aktiv
                  </span>
                ) : (
                  <button
                    type="button"
                    onClick={handleInstallAllInOne}
                    disabled={installing}
                    className="onda-btn onda-btn-primary"
                  >
                    {installing ? (
                      <>
                        <RefreshCw size={14} className="animate-spin" /> Installiert…
                      </>
                    ) : (
                      <>
                        <Download size={14} /> Jetzt automatisch einrichten
                      </>
                    )}
                  </button>
                )}
              </div>

              {/* Active Download Bars */}
              {Object.values(downloads).length > 0 && (
                <div className="space-y-3 pt-2 border-t" style={{ borderColor: "var(--border-hairline)" }}>
                  {Object.values(downloads).map((dl) => (
                    <div key={dl.id} className="space-y-1.5">
                      <div className="flex items-center justify-between text-[12px]">
                        <span className="font-medium">{dl.label}</span>
                        <span className="font-mono-num" style={{ color: "var(--ink-secondary)" }}>
                          {dl.status === "done"
                            ? "Fertig"
                            : dl.status === "extracting"
                              ? "Entpackt…"
                              : `${dl.percent.toFixed(0)}% · ${dl.speedMbS.toFixed(1)} MB/s`}
                        </span>
                      </div>
                      <div
                        className="h-1.5 w-full rounded-full overflow-hidden"
                        style={{ background: "var(--bg-well)" }}
                      >
                        <div
                          className="h-full rounded-full transition-all duration-150"
                          style={{
                            width: `${Math.min(100, dl.percent)}%`,
                            background: dl.status === "done" ? "var(--signal-ok)" : "var(--accent)",
                          }}
                        />
                      </div>
                    </div>
                  ))}
                </div>
              )}

              {installError && (
                <div
                  className="p-3 rounded-lg text-[12.5px] flex items-start gap-2.5"
                  style={{
                    background: "var(--signal-live-soft)",
                    color: "#FCA5A5",
                    border: "1px solid rgba(240,93,78,0.3)",
                  }}
                >
                  <AlertTriangle size={15} className="shrink-0 mt-0.5" />
                  <div>
                    <div className="font-medium">Hinweis bei der Einrichtung</div>
                    <div className="opacity-90 mt-0.5">{installError}</div>
                  </div>
                </div>
              )}

              <div className="flex items-center gap-2 text-[12px] pt-1" style={{ color: "var(--ink-tertiary)" }}>
                <ShieldCheck size={14} style={{ color: "var(--signal-ok)" }} />
                <span>Offizielle GGUF-Gewichte direkt von Hugging Face · 100 % offline nutzbar nach dem Download.</span>
              </div>
            </div>
          </div>
        )}

        {/* STEP 2: Microphone & Hotkey */}
        {step === 2 && (
          <div className="space-y-6">
            <div className="space-y-2">
              <h1 className="text-[26px] font-semibold tracking-[-0.025em]">
                Mikrofon & Diktier-Hotkey
              </h1>
              <p className="text-[14px]" style={{ color: "var(--ink-secondary)" }}>
                Prüfe kurz dein Mikrofon und wähle, mit welcher Taste du überall auf deinem System diktierst.
              </p>
            </div>

            <div className="grid grid-cols-2 gap-4">
              {/* Microphone Card */}
              <div className="onda-card p-5 space-y-4">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-2 text-[14px] font-semibold">
                    <Mic size={16} style={{ color: "var(--accent)" }} />
                    <span>Eingabegerät</span>
                  </div>
                  <button
                    type="button"
                    onClick={toggleMicTest}
                    className={`onda-btn ${micTesting ? "onda-btn-primary" : "onda-btn-secondary"}`}
                    style={{ height: "30px", fontSize: "12px", padding: "0 11px" }}
                  >
                    {micTesting ? "Test stoppen" : "Pegel testen"}
                  </button>
                </div>

                <select
                  value={config.microphoneName ?? ""}
                  onChange={(e) =>
                    onConfigChange({
                      ...config,
                      microphoneName: e.target.value || null,
                    })
                  }
                  className="onda-input"
                >
                  <option value="">System-Standardmikrofon</option>
                  {mics.map((name) => (
                    <option key={name} value={name}>
                      {name}
                    </option>
                  ))}
                </select>

                <div
                  className="h-14 rounded-xl flex items-center justify-center px-4"
                  style={{ background: "var(--bg-well)", border: "1px solid var(--border-hairline)" }}
                >
                  <LiveWaveform
                    bars={audioBars}
                    mode={micTesting ? "listening" : "idle"}
                    height={30}
                  />
                </div>
              </div>

              {/* Hotkey Card */}
              <div className="onda-card p-5 space-y-4">
                <div className="flex items-center gap-2 text-[14px] font-semibold">
                  <Keyboard size={16} style={{ color: "var(--accent)" }} />
                  <span>Globaler Hotkey</span>
                </div>

                <div className="grid grid-cols-2 gap-2">
                  {(["pushToTalk", "toggle"] as HotkeyMode[]).map((mode) => (
                    <button
                      key={mode}
                      type="button"
                      onClick={() => updateHotkey(config.hotkey, mode)}
                      className="p-2.5 rounded-lg text-left cursor-pointer transition-all"
                      style={{
                        background:
                          config.hotkeyMode === mode ? "var(--bg-surface)" : "var(--bg-well)",
                        border:
                          config.hotkeyMode === mode
                            ? "1px solid var(--accent)"
                            : "1px solid var(--border-hairline)",
                      }}
                    >
                      <div className="text-[12.5px] font-semibold">
                        {mode === "pushToTalk" ? "Push-to-Talk" : "Ein/Aus-Toggle"}
                      </div>
                      <div className="text-[11px]" style={{ color: "var(--ink-tertiary)" }}>
                        {mode === "pushToTalk" ? "Halten zum Sprechen" : "1× drücken = Start"}
                      </div>
                    </button>
                  ))}
                </div>

                <div className="space-y-1.5">
                  {HOTKEY_PRESETS.map((preset) => {
                    const active = config.hotkey === preset.value;
                    return (
                      <button
                        key={preset.value}
                        type="button"
                        onClick={() => updateHotkey(preset.value)}
                        className="w-full flex items-center justify-between px-3 py-2 rounded-lg text-left cursor-pointer transition-colors"
                        style={{
                          background: active ? "var(--accent-soft)" : "transparent",
                          border: active
                            ? "1px solid var(--accent-ring)"
                            : "1px solid transparent",
                        }}
                      >
                        <span className="text-[12px]" style={{ color: "var(--ink-secondary)" }}>
                          {preset.hint}
                        </span>
                        <span className="onda-kbd">{preset.label}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>

            {hardware.os === "macos" && (
              <div
                className="p-3.5 rounded-xl text-[12.5px] flex items-center justify-between"
                style={{
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border-hairline)",
                  color: "var(--ink-secondary)",
                }}
              >
                <span>
                  <strong style={{ color: "var(--ink-primary)" }}>macOS Bedienungshilfen:</strong>{" "}
                  Erlaube Onda unter <em>Systemeinstellungen → Datenschutz → Bedienungshilfen</em>, damit Text
                  automatisch in aktive Apps eingefügt wird.
                </span>
              </div>
            )}
          </div>
        )}

        {/* STEP 3: Interactive Wispr-Flow Sandbox */}
        {step === 3 && (
          <div className="space-y-5">
            <div className="space-y-1.5">
              <h1 className="text-[26px] font-semibold tracking-[-0.025em]">
                Probier es direkt aus.
              </h1>
              <p className="text-[14px]" style={{ color: "var(--ink-secondary)" }}>
                Halte <span className="onda-kbd mx-1">{config.hotkey}</span> (oder den Button unten) und
                sprich einen Beispielsatz – inkl. „ähm“ oder Selbstkorrektur.
              </p>
            </div>

            <div className="grid grid-cols-2 gap-3">
              {SANDBOX_PROMPTS.map((sample, i) => (
                <div
                  key={i}
                  className="p-3.5 rounded-xl text-[12.5px] leading-relaxed"
                  style={{
                    background: "var(--bg-elevated)",
                    border: "1px solid var(--border-hairline)",
                    color: "var(--ink-secondary)",
                  }}
                >
                  <div className="text-[10.5px] font-semibold uppercase tracking-wider mb-1" style={{ color: "var(--accent)" }}>
                    Beispiel {i + 1}
                  </div>
                  „{sample}“
                </div>
              ))}
            </div>

            <div className="onda-card p-5 space-y-4">
              <textarea
                value={sandboxText}
                onChange={(e) => setSandboxText(e.target.value)}
                rows={4}
                placeholder="Dein bereinigtes Diktat erscheint hier…"
                className="onda-input selectable resize-none text-[14px] leading-relaxed"
              />

              <div className="flex items-center justify-between gap-4">
                <button
                  type="button"
                  onPointerDown={handleSandboxPointerDown}
                  onPointerUp={handleSandboxPointerUp}
                  onPointerLeave={handleSandboxPointerUp}
                  className={`onda-btn ${isHoldingRecord ? "onda-btn-primary" : "onda-btn-secondary"}`}
                >
                  <Mic size={15} />
                  <span>{isHoldingRecord ? "Sprich jetzt… (Loslassen zum Beenden)" : "Gedrückt halten & testen"}</span>
                </button>

                {sandboxEntry && (
                  <div className="flex items-center gap-3 text-[12px] font-mono-num" style={{ color: "var(--ink-secondary)" }}>
                    <span>STT {sandboxEntry.sttMs} ms</span>
                    {sandboxEntry.usedAiCleanup && <span>· Cleanup {sandboxEntry.llmMs} ms</span>}
                    <span style={{ color: "var(--signal-ok)" }}>
                      · Gesamt {sandboxEntry.totalMs} ms
                    </span>
                  </div>
                )}
              </div>

              {sandboxEntry && sandboxEntry.usedAiCleanup && sandboxEntry.rawText !== sandboxEntry.cleanedText && (
                <div
                  className="p-3 rounded-lg text-[12px] space-y-1"
                  style={{ background: "var(--bg-well)", border: "1px solid var(--border-hairline)" }}
                >
                  <div style={{ color: "var(--ink-tertiary)" }}>Rohtranskript (vor KI-Cleanup):</div>
                  <div className="selectable" style={{ color: "var(--ink-secondary)" }}>
                    {sandboxEntry.rawText}
                  </div>
                </div>
              )}
            </div>
          </div>
        )}
      </main>

      {/* Footer Navigation */}
      <footer className="max-w-[780px] w-full mx-auto flex items-center justify-between pt-4 border-t" style={{ borderColor: "var(--border-hairline)" }}>
        <div>
          {step > 0 ? (
            <button
              type="button"
              onClick={() => setStep(step - 1)}
              className="onda-btn onda-btn-ghost"
            >
              <ArrowLeft size={14} /> Zurück
            </button>
          ) : (
            <button
              type="button"
              onClick={onComplete}
              className="onda-btn onda-btn-ghost text-[12.5px]"
            >
              Setup überspringen
            </button>
          )}
        </div>

        <div className="flex items-center gap-2.5">
          {step < 3 ? (
            <button
              type="button"
              onClick={() => setStep(step + 1)}
              disabled={installing}
              className="onda-btn onda-btn-primary"
            >
              <span>Weiter</span>
              <ArrowRight size={14} />
            </button>
          ) : (
            <button type="button" onClick={onComplete} className="onda-btn onda-btn-primary">
              <span>Onda starten</span>
              <Check size={14} />
            </button>
          )}
        </div>
      </footer>
    </div>
  );
}
