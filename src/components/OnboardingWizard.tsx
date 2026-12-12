import { useEffect, useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Check,
  Cloud,
  Cpu,
  Download,
  Keyboard,
  Loader2,
  Lock,
  Mic,
  RefreshCw,
  Sparkles,
  Zap,
} from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type {
  AudioLevelPayload,
  CleanupProvider,
  DictationEntry,
  DownloadProgress,
  EngineStatus,
  HardwareInfo,
  HotkeyMode,
  ModelSpec,
  OndaConfig,
  SttProvider,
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

type SpeedProfile = "hybrid" | "local" | "ultralight";

const OPENROUTER_MODELS = [
  { id: "google/gemini-2.5-flash-lite", label: "Gemini 2.5 Flash-Lite · Schnell" },
  { id: "openai/gpt-4.1-nano", label: "GPT-4.1 Nano · Präzise" },
  { id: "anthropic/claude-haiku-4.5", label: "Claude Haiku 4.5 · Natürlich" },
];

const HOTKEY_PRESETS = [
  { value: "Alt+Space", label: "Alt + Space", hint: "Standard, schnell erreichbar" },
  { value: "Ctrl+Shift+Space", label: "Ctrl + Shift + Space", hint: "Konfliktfrei in IDEs & Spielen" },
  { value: "Alt+Shift+D", label: "Alt + Shift + D", hint: "Einhand-Kombination" },
  { value: "F9", label: "F9", hint: "Dedizierte Einzeltaste" },
];

const SANDBOX_PROMPT =
  "Hey, wir treffen uns morgen, ne warte, übermorgen um 14 Uhr wegen dem Onda Release.";

function detectInitialProfile(config: OndaConfig): SpeedProfile {
  const stt = config.sttProvider ?? "local";
  const cleanup = config.cleanupProvider ?? (config.enableAiCleanup ? "local" : "instant");
  if (stt === "groq") return "ultralight";
  if (cleanup === "openrouter") return "hybrid";
  return "hybrid";
}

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

  // Step 1: Speed Profile & Credentials
  const [profile, setProfile] = useState<SpeedProfile>(() => detectInitialProfile(config));
  const [localCleanupMode, setLocalCleanupMode] = useState<"local" | "instant">(
    config.cleanupProvider === "instant" ? "instant" : "local",
  );
  const [selectedStt, setSelectedStt] = useState<string>(
    config.selectedSttModel || hardware.recommendedSttModel,
  );
  const [selectedLlm, setSelectedLlm] = useState<string>(
    config.selectedLlmModel || hardware.recommendedLlmModel,
  );
  const [openrouterKey, setOpenrouterKey] = useState<string>(config.openrouterApiKey ?? "");
  const [openrouterModel, setOpenrouterModel] = useState<string>(
    config.openrouterModel || OPENROUTER_MODELS[0].id,
  );
  const [groqKey, setGroqKey] = useState<string>(config.groqApiKey ?? "");

  const [testingOr, setTestingOr] = useState(false);
  const [orTestResult, setOrTestResult] = useState<{ ok: boolean; msg: string } | null>(null);
  const [testingGroq, setTestingGroq] = useState(false);
  const [groqTestResult, setGroqTestResult] = useState<{ ok: boolean; msg: string } | null>(null);

  // Step 2: Setup & Downloads
  const [installing, setInstalling] = useState(false);
  const [installDone, setInstallDone] = useState(false);
  const [installError, setInstallError] = useState<string | null>(null);
  const [downloads, setDownloads] = useState<Record<string, DownloadProgress>>({});

  // Step 3: Mic & Hotkey
  const [mics, setMics] = useState<string[]>([]);
  const [micTesting, setMicTesting] = useState(false);
  const [audioBars, setAudioBars] = useState<number[]>(Array.from({ length: 16 }, () => 0.16));

  // Step 4: Live Sandbox
  const [sandboxText, setSandboxText] = useState("");
  const [sandboxEntry, setSandboxEntry] = useState<DictationEntry | null>(null);
  const [isHoldingRecord, setIsHoldingRecord] = useState(false);
  const [isProcessingSandbox, setIsProcessingSandbox] = useState(false);

  const sttModels = models.filter((m) => m.kind === "stt");
  const llmModels = models.filter((m) => m.kind === "llm");

  const resolvedSttProvider: SttProvider = profile === "ultralight" ? "groq" : "local";
  const resolvedCleanupProvider: CleanupProvider =
    profile === "hybrid" || profile === "ultralight" ? "openrouter" : localCleanupMode;

  const needsLocalStt = resolvedSttProvider === "local";
  const needsLocalLlm = resolvedCleanupProvider === "local";
  const needsNoDownloads = !needsLocalStt && !needsLocalLlm;

  useEffect(() => {
    const alreadyReady =
      needsNoDownloads ||
      ((!needsLocalStt || engineStatus.whisperRunning) &&
        (!needsLocalLlm || engineStatus.llamaRunning));
    setInstallDone(alreadyReady);
  }, [needsNoDownloads, needsLocalStt, needsLocalLlm, engineStatus.whisperRunning, engineStatus.llamaRunning]);

  useEffect(() => {
    let unDl: (() => void) | undefined;
    let unAudio: (() => void) | undefined;
    let unDict: (() => void) | undefined;

    ondaApi
      .onDownloadProgress((p) => {
        setDownloads((prev) => ({ ...prev, [p.id]: p }));
      })
      .then((fn) => {
        unDl = fn;
      });

    ondaApi
      .onAudioLevel((a: AudioLevelPayload) => {
        setAudioBars(a.bars);
      })
      .then((fn) => {
        unAudio = fn;
      });

    ondaApi
      .onDictationComplete((entry) => {
        setIsProcessingSandbox(false);
        setSandboxEntry(entry);
        setSandboxText((prev) => (prev ? `${prev}\n${entry.appliedText}` : entry.appliedText));
      })
      .then((fn) => {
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

  const persistProfileConfig = async () => {
    const nextConfig: OndaConfig = {
      ...config,
      sttProvider: resolvedSttProvider,
      cleanupProvider: resolvedCleanupProvider,
      enableAiCleanup: resolvedCleanupProvider !== "instant" || config.cleanupLevel !== "raw",
      selectedSttModel: selectedStt,
      selectedLlmModel: selectedLlm,
      openrouterApiKey: openrouterKey.trim(),
      openrouterModel,
      groqApiKey: groqKey.trim(),
    };
    await onConfigChange(nextConfig);
  };

  const handleStepNext = async () => {
    if (step === 0) {
      await persistProfileConfig();
    }
    setStep((s) => Math.min(3, s + 1));
  };

  const handleTestOpenRouter = async () => {
    if (!openrouterKey.trim()) {
      setOrTestResult({ ok: false, msg: "Bitte zuerst einen API-Key eingeben." });
      return;
    }
    setTestingOr(true);
    setOrTestResult(null);
    try {
      const res = await ondaApi.testProviderConnection(
        "openrouter",
        openrouterKey.trim(),
        openrouterModel,
      );
      setOrTestResult({ ok: true, msg: res || "Verbindung erfolgreich" });
    } catch (err) {
      setOrTestResult({ ok: false, msg: String(err) });
    } finally {
      setTestingOr(false);
    }
  };

  const handleTestGroq = async () => {
    if (!groqKey.trim()) {
      setGroqTestResult({ ok: false, msg: "Bitte zuerst einen Groq API-Key eingeben." });
      return;
    }
    setTestingGroq(true);
    setGroqTestResult(null);
    try {
      const res = await ondaApi.testProviderConnection("groq", groqKey.trim());
      setGroqTestResult({ ok: true, msg: res || "Verbindung erfolgreich" });
    } catch (err) {
      setGroqTestResult({ ok: false, msg: String(err) });
    } finally {
      setTestingGroq(false);
    }
  };

  const handleInstallAllInOne = async () => {
    if (needsNoDownloads) {
      setInstallDone(true);
      return;
    }
    setInstalling(true);
    setInstallError(null);
    setDownloads({});
    try {
      await persistProfileConfig();
      await ondaApi.runAllInOneSetup(selectedStt, needsLocalLlm ? selectedLlm : null);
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
      setAudioBars(Array.from({ length: 16 }, () => 0.16));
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
    setIsProcessingSandbox(false);
    await ondaApi.startDictation().catch(() => setIsHoldingRecord(false));
  };

  const handleSandboxPointerUp = async () => {
    if (!isHoldingRecord) return;
    setIsHoldingRecord(false);
    setIsProcessingSandbox(true);
    await ondaApi.stopDictation().catch(() => setIsProcessingSandbox(false));
  };

  const totalDownloadMb =
    (needsLocalStt ? (sttModels.find((m) => m.id === selectedStt)?.sizeMb ?? 547) : 0) +
    (needsLocalLlm ? (llmModels.find((m) => m.id === selectedLlm)?.sizeMb ?? 0) : 0);

  const gpuTelemetry = hardware.gpuVramGb
    ? `${hardware.gpuName} · ${hardware.gpuVramGb} GB`
    : hardware.summaryBadge;

  const stepLabels = ["Speed-Profil", "Einrichtung", "Mikrofon & Hotkey", "Live-Sandbox"];

  return (
    <div
      className="min-h-screen w-full flex flex-col justify-between px-8 py-7"
      style={{ background: "var(--bg-canvas)" }}
    >
      {/* Top Bar */}
      <header className="max-w-[700px] w-full mx-auto flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <OndaMark size={26} />
          <span className="text-[14.5px] font-medium tracking-tight">Onda</span>
        </div>

        {/* Calm 4-step progress strip */}
        <div className="flex items-center gap-2" aria-label="Einrichtungsfortschritt">
          {stepLabels.map((label, idx) => {
            const active = idx === step;
            const done = idx < step;
            return (
              <span
                key={label}
                title={label}
                className="h-1 rounded-full transition-all duration-200"
                style={{
                  width: active ? "28px" : "12px",
                  background: active
                    ? "var(--ink-primary)"
                    : done
                      ? "var(--signal-ok)"
                      : "var(--border-subtle)",
                }}
              />
            );
          })}
        </div>
      </header>

      {/* Main Stage */}
      <main className="max-w-[700px] w-full mx-auto my-8 flex-1 flex flex-col justify-center">
        {/* STEP 0: Speed-Profil & Hardware */}
        {step === 0 && (
          <div className="space-y-7">
            <div className="space-y-3">
              <h1 className="font-editorial text-[42px] leading-[1.06] m-0">
                Sprich frei. Sofort getippt.
              </h1>
              <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                <span
                  className="inline-flex items-center gap-2 px-2.5 py-1 rounded-full text-[12px]"
                  style={{
                    background: "var(--bg-surface)",
                    border: "1px solid var(--border-hairline)",
                    color: "var(--ink-secondary)",
                  }}
                >
                  <span
                    className="w-1.5 h-1.5 rounded-full shrink-0"
                    style={{ background: "var(--signal-ok)" }}
                    aria-hidden="true"
                  />
                  <Cpu size={12} strokeWidth={1.75} style={{ color: "var(--ink-tertiary)" }} />
                  <span className="font-mono-num text-[11.5px]">{gpuTelemetry}</span>
                </span>
                <span className="text-[13.5px]" style={{ color: "var(--ink-secondary)" }}>
                  Wähle das Tempo- und Datenschutz-Profil für deine Hardware.
                </span>
              </div>
            </div>

            {/* 3 Flat Hairline-Separated Profiles */}
            <div className="onda-hairline-t">
              {/* Profile 1: Hybrid Instant */}
              <div
                className="onda-hairline-b py-4 px-3 -mx-3 rounded-xl transition-colors"
                style={{
                  background: profile === "hybrid" ? "var(--bg-surface)" : "transparent",
                }}
              >
                <button
                  type="button"
                  onClick={() => setProfile("hybrid")}
                  className="w-full text-left flex items-start justify-between gap-4 bg-transparent border-0 p-0 cursor-pointer"
                >
                  <div className="flex items-start gap-3">
                    <span
                      className="mt-0.5 w-4 h-4 rounded-full flex items-center justify-center shrink-0"
                      style={{
                        border:
                          profile === "hybrid"
                            ? "1.5px solid var(--ink-primary)"
                            : "1.5px solid var(--border-emphasis)",
                        background: profile === "hybrid" ? "var(--ink-primary)" : "transparent",
                      }}
                    >
                      {profile === "hybrid" && (
                        <Check size={10} strokeWidth={2.5} style={{ color: "var(--bg-canvas)" }} />
                      )}
                    </span>
                    <div className="space-y-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          Hybrid Instant
                        </span>
                        <span
                          className="text-[11px] font-medium px-2 py-0.5 rounded-full"
                          style={{ background: "var(--accent-soft)", color: "var(--accent)" }}
                        >
                          Empfohlen
                        </span>
                      </div>
                      <p className="text-[13px] m-0 leading-relaxed max-w-[58ch]" style={{ color: "var(--ink-secondary)" }}>
                        Lokal Whisper Turbo auf deiner GPU kombiniert mit schnellem OpenRouter KI-Cleanup.
                      </p>
                    </div>
                  </div>
                  <div className="text-right shrink-0 font-mono-num text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
                    <div>~250 ms</div>
                    <div>kaum VRAM</div>
                  </div>
                </button>

                {profile === "hybrid" && (
                  <div className="mt-4 pl-7 space-y-3">
                    <div className="grid grid-cols-1 sm:grid-cols-[1fr_210px] gap-2.5">
                      <input
                        type="password"
                        value={openrouterKey}
                        onChange={(e) => {
                          setOpenrouterKey(e.target.value);
                          setOrTestResult(null);
                        }}
                        placeholder="OpenRouter API-Key (sk-or-v1-…)"
                        className="onda-input"
                        autoComplete="off"
                      />
                      <select
                        value={openrouterModel}
                        onChange={(e) => {
                          setOpenrouterModel(e.target.value);
                          setOrTestResult(null);
                        }}
                        className="onda-input"
                        aria-label="OpenRouter Modell"
                      >
                        {OPENROUTER_MODELS.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div className="flex flex-wrap items-center gap-3">
                      <button
                        type="button"
                        onClick={handleTestOpenRouter}
                        disabled={testingOr}
                        className="onda-btn onda-btn-secondary onda-btn-sm"
                      >
                        {testingOr ? (
                          <Loader2 size={13} strokeWidth={1.75} className="animate-spin" />
                        ) : (
                          <Zap size={13} strokeWidth={1.75} />
                        )}
                        <span>Verbindung testen</span>
                      </button>
                      {orTestResult && (
                        <span
                          className="text-[12px] flex items-center gap-1.5"
                          style={{
                            color: orTestResult.ok ? "var(--signal-ok)" : "var(--signal-live)",
                          }}
                        >
                          {orTestResult.ok ? (
                            <Check size={13} strokeWidth={1.75} />
                          ) : (
                            <AlertTriangle size={13} strokeWidth={1.75} />
                          )}
                          <span>{orTestResult.msg}</span>
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </div>

              {/* Profile 2: 100 % Lokal */}
              <div
                className="onda-hairline-b py-4 px-3 -mx-3 rounded-xl transition-colors"
                style={{
                  background: profile === "local" ? "var(--bg-surface)" : "transparent",
                }}
              >
                <button
                  type="button"
                  onClick={() => setProfile("local")}
                  className="w-full text-left flex items-start justify-between gap-4 bg-transparent border-0 p-0 cursor-pointer"
                >
                  <div className="flex items-start gap-3">
                    <span
                      className="mt-0.5 w-4 h-4 rounded-full flex items-center justify-center shrink-0"
                      style={{
                        border:
                          profile === "local"
                            ? "1.5px solid var(--ink-primary)"
                            : "1.5px solid var(--border-emphasis)",
                        background: profile === "local" ? "var(--ink-primary)" : "transparent",
                      }}
                    >
                      {profile === "local" && (
                        <Check size={10} strokeWidth={2.5} style={{ color: "var(--bg-canvas)" }} />
                      )}
                    </span>
                    <div className="space-y-1">
                      <div className="flex items-center gap-2">
                        <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          100 % Lokal
                        </span>
                        <span
                          className="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full"
                          style={{ background: "var(--bg-raised)", color: "var(--ink-secondary)" }}
                        >
                          <Lock size={10} strokeWidth={1.75} />
                          Zero-Cloud
                        </span>
                      </div>
                      <p className="text-[13px] m-0 leading-relaxed max-w-[58ch]" style={{ color: "var(--ink-secondary)" }}>
                        Lokal Whisper Turbo mit Qwen3 KI-Cleanup oder 0-ms Rust-Instant-Bereinigung. Kein einziges Wort verlässt deinen Rechner.
                      </p>
                    </div>
                  </div>
                  <div className="text-right shrink-0 font-mono-num text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
                    <div>{localCleanupMode === "instant" ? "~160 ms" : "~450 ms"}</div>
                    <div>Offline</div>
                  </div>
                </button>

                {profile === "local" && (
                  <div className="mt-3.5 pl-7 flex flex-wrap items-center gap-2">
                    <div
                      className="inline-flex p-0.5 rounded-full"
                      style={{
                        background: "var(--bg-well)",
                        border: "1px solid var(--border-hairline)",
                      }}
                    >
                      <button
                        type="button"
                        onClick={() => setLocalCleanupMode("local")}
                        className="px-3 h-7 rounded-full text-[12px] font-medium border-0 cursor-pointer transition-colors"
                        style={{
                          background: localCleanupMode === "local" ? "var(--bg-raised)" : "transparent",
                          color:
                            localCleanupMode === "local"
                              ? "var(--ink-primary)"
                              : "var(--ink-tertiary)",
                        }}
                      >
                        Qwen3 KI-Cleanup
                      </button>
                      <button
                        type="button"
                        onClick={() => setLocalCleanupMode("instant")}
                        className="px-3 h-7 rounded-full text-[12px] font-medium border-0 cursor-pointer transition-colors"
                        style={{
                          background: localCleanupMode === "instant" ? "var(--bg-raised)" : "transparent",
                          color:
                            localCleanupMode === "instant"
                              ? "var(--ink-primary)"
                              : "var(--ink-tertiary)",
                        }}
                      >
                        Rust Instant (0 ms)
                      </button>
                    </div>
                    {sttModels.length > 0 && (
                      <select
                        value={selectedStt}
                        onChange={(e) => setSelectedStt(e.target.value)}
                        className="onda-input"
                        style={{ width: "auto", padding: "5px 10px", fontSize: "12px" }}
                        aria-label="Whisper Modell"
                      >
                        {sttModels.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.name} ({m.sizeMb} MB)
                          </option>
                        ))}
                      </select>
                    )}
                    {localCleanupMode === "local" && llmModels.length > 0 && (
                      <select
                        value={selectedLlm}
                        onChange={(e) => setSelectedLlm(e.target.value)}
                        className="onda-input"
                        style={{ width: "auto", padding: "5px 10px", fontSize: "12px" }}
                        aria-label="Qwen3 Modell"
                      >
                        {llmModels.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.name} ({(m.sizeMb / 1024).toFixed(1)} GB)
                          </option>
                        ))}
                      </select>
                    )}
                  </div>
                )}
              </div>

              {/* Profile 3: Ultra-Light */}
              <div
                className="onda-hairline-b py-4 px-3 -mx-3 rounded-xl transition-colors"
                style={{
                  background: profile === "ultralight" ? "var(--bg-surface)" : "transparent",
                }}
              >
                <button
                  type="button"
                  onClick={() => setProfile("ultralight")}
                  className="w-full text-left flex items-start justify-between gap-4 bg-transparent border-0 p-0 cursor-pointer"
                >
                  <div className="flex items-start gap-3">
                    <span
                      className="mt-0.5 w-4 h-4 rounded-full flex items-center justify-center shrink-0"
                      style={{
                        border:
                          profile === "ultralight"
                            ? "1.5px solid var(--ink-primary)"
                            : "1.5px solid var(--border-emphasis)",
                        background:
                          profile === "ultralight" ? "var(--ink-primary)" : "transparent",
                      }}
                    >
                      {profile === "ultralight" && (
                        <Check size={10} strokeWidth={2.5} style={{ color: "var(--bg-canvas)" }} />
                      )}
                    </span>
                    <div className="space-y-1">
                      <div className="flex items-center gap-2">
                        <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          Ultra-Light
                        </span>
                        <span
                          className="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full"
                          style={{ background: "var(--bg-raised)", color: "var(--ink-secondary)" }}
                        >
                          <Cloud size={10} strokeWidth={1.75} />
                          Ideal beim Gaming
                        </span>
                      </div>
                      <p className="text-[13px] m-0 leading-relaxed max-w-[58ch]" style={{ color: "var(--ink-secondary)" }}>
                        Groq Whisper Turbo + OpenRouter. Läuft komplett ohne GPU-Last und ohne lokale Modelldateien.
                      </p>
                    </div>
                  </div>
                  <div className="text-right shrink-0 font-mono-num text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
                    <div>0 MB VRAM</div>
                    <div>0 % GPU</div>
                  </div>
                </button>

                {profile === "ultralight" && (
                  <div className="mt-4 pl-7 space-y-3">
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                      <input
                        type="password"
                        value={groqKey}
                        onChange={(e) => {
                          setGroqKey(e.target.value);
                          setGroqTestResult(null);
                        }}
                        placeholder="Groq API-Key (gsk_…)"
                        className="onda-input"
                        autoComplete="off"
                      />
                      <input
                        type="password"
                        value={openrouterKey}
                        onChange={(e) => {
                          setOpenrouterKey(e.target.value);
                          setOrTestResult(null);
                        }}
                        placeholder="OpenRouter API-Key (sk-or-v1-…)"
                        className="onda-input"
                        autoComplete="off"
                      />
                    </div>
                    <div className="flex flex-wrap items-center gap-2.5">
                      <button
                        type="button"
                        onClick={handleTestGroq}
                        disabled={testingGroq}
                        className="onda-btn onda-btn-secondary onda-btn-sm"
                      >
                        {testingGroq ? (
                          <Loader2 size={13} strokeWidth={1.75} className="animate-spin" />
                        ) : (
                          <Zap size={13} strokeWidth={1.75} />
                        )}
                        <span>Groq testen</span>
                      </button>
                      <button
                        type="button"
                        onClick={handleTestOpenRouter}
                        disabled={testingOr}
                        className="onda-btn onda-btn-secondary onda-btn-sm"
                      >
                        {testingOr ? (
                          <Loader2 size={13} strokeWidth={1.75} className="animate-spin" />
                        ) : (
                          <Zap size={13} strokeWidth={1.75} />
                        )}
                        <span>OpenRouter testen</span>
                      </button>
                      {groqTestResult && (
                        <span
                          className="text-[12px]"
                          style={{
                            color: groqTestResult.ok ? "var(--signal-ok)" : "var(--signal-live)",
                          }}
                        >
                          Groq: {groqTestResult.msg}
                        </span>
                      )}
                      {orTestResult && (
                        <span
                          className="text-[12px]"
                          style={{
                            color: orTestResult.ok ? "var(--signal-ok)" : "var(--signal-live)",
                          }}
                        >
                          OpenRouter: {orTestResult.msg}
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        {/* STEP 1: Einrichtung / Downloads */}
        {step === 1 && (
          <div className="space-y-7">
            <div className="space-y-2.5">
              <h1 className="font-editorial text-[40px] leading-[1.08] m-0">
                {needsNoDownloads ? "Sofort startklar." : "Engine bereitstellen."}
              </h1>
              <p className="text-[14px] leading-relaxed max-w-[62ch] m-0" style={{ color: "var(--ink-secondary)" }}>
                {needsNoDownloads
                  ? "Im Ultra-Light-Profil laufen Spracherkennung und Bereinigung direkt über Groq und OpenRouter. Lokale Downloads werden übersprungen."
                  : `Onda lädt die optimierte Engine für ${hardware.gpuName} sowie deine gewählten Gewichte (${(totalDownloadMb / 1024).toFixed(2)} GB).`}
              </p>
            </div>

            <div className="onda-hairline-t onda-hairline-b py-5 space-y-5">
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div className="space-y-1">
                  <div className="text-[14px] font-medium">
                    {needsNoDownloads
                      ? "Cloud-Pipeline (Groq + OpenRouter)"
                      : needsLocalLlm
                        ? "Lokaler Stack (Whisper + Qwen3)"
                        : "Lokaler Whisper-Server"}
                  </div>
                  <div className="text-[12.5px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                    {needsNoDownloads
                      ? "0 MB Download · 0 MB VRAM"
                      : `${hardware.recommendedBackend.toUpperCase()} · ${selectedStt}${needsLocalLlm ? ` + ${selectedLlm}` : ""}`}
                  </div>
                </div>

                {installDone ? (
                  <span
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[12px] font-medium"
                    style={{ background: "var(--signal-ok-soft)", color: "var(--signal-ok)" }}
                  >
                    <Check size={14} strokeWidth={1.75} />
                    <span>Bereit & Aktiv</span>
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
                        <RefreshCw size={14} strokeWidth={1.75} className="animate-spin" />
                        <span>Wird eingerichtet…</span>
                      </>
                    ) : (
                      <>
                        <Download size={14} strokeWidth={1.75} />
                        <span>Jetzt einrichten</span>
                      </>
                    )}
                  </button>
                )}
              </div>

              {Object.values(downloads).length > 0 && (
                <div className="space-y-3.5 pt-4 onda-hairline-t">
                  {Object.values(downloads).map((dl) => (
                    <div key={dl.id} className="space-y-1.5">
                      <div className="flex items-center justify-between text-[12.5px]">
                        <span>{dl.label}</span>
                        <span className="font-mono-num text-[12px]" style={{ color: "var(--ink-secondary)" }}>
                          {dl.status === "done"
                            ? "Fertig"
                            : dl.status === "extracting"
                              ? "Entpackt…"
                              : `${dl.percent.toFixed(0)} % · ${dl.speedMbS.toFixed(1)} MB/s`}
                        </span>
                      </div>
                      <div
                        className="h-1 w-full rounded-full overflow-hidden"
                        style={{ background: "var(--bg-raised)" }}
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
                  className="p-3.5 rounded-xl text-[12.5px] flex items-start gap-2.5"
                  style={{
                    background: "var(--signal-live-soft)",
                    color: "var(--ink-primary)",
                    border: "1px solid rgba(240, 100, 88, 0.35)",
                  }}
                >
                  <AlertTriangle
                    size={15}
                    strokeWidth={1.75}
                    className="shrink-0 mt-0.5"
                    style={{ color: "var(--signal-live)" }}
                  />
                  <div>
                    <div className="font-medium">Einrichtung unterbrochen</div>
                    <div className="mt-0.5" style={{ color: "var(--ink-secondary)" }}>
                      {installError}
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {/* STEP 2: Mikrofon & Hotkey */}
        {step === 2 && (
          <div className="space-y-7">
            <div className="space-y-2">
              <h1 className="font-editorial text-[40px] leading-[1.08] m-0">
                Mikrofon & Hotkey.
              </h1>
              <p className="text-[14px] m-0 max-w-[60ch]" style={{ color: "var(--ink-secondary)" }}>
                Prüfe kurz dein Eingabegerät und wähle die Tastenkombination, mit der du in jeder App diktierst.
              </p>
            </div>

            <div className="onda-hairline-t">
              {/* Microphone Row */}
              <div className="onda-hairline-b py-5 space-y-3.5">
                <div className="flex items-center justify-between gap-4">
                  <div className="flex items-center gap-2 text-[14px] font-medium">
                    <Mic size={15} strokeWidth={1.75} style={{ color: "var(--ink-secondary)" }} />
                    <span>Eingabegerät</span>
                  </div>
                  <button
                    type="button"
                    onClick={toggleMicTest}
                    className={`onda-btn onda-btn-sm ${micTesting ? "onda-btn-primary" : "onda-btn-secondary"}`}
                  >
                    {micTesting ? "Test stoppen" : "Pegel testen"}
                  </button>
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-[1fr_220px] gap-3 items-center">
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

                  <div className="onda-well h-10 flex items-center justify-center px-3">
                    <LiveWaveform
                      bars={audioBars}
                      mode={micTesting ? "listening" : "idle"}
                      height={22}
                      barCount={16}
                    />
                  </div>
                </div>
              </div>

              {/* Hotkey Row */}
              <div className="onda-hairline-b py-5 space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex items-center gap-2 text-[14px] font-medium">
                    <Keyboard size={15} strokeWidth={1.75} style={{ color: "var(--ink-secondary)" }} />
                    <span>Globaler Hotkey</span>
                  </div>

                  <div
                    className="inline-flex p-0.5 rounded-full"
                    style={{
                      background: "var(--bg-well)",
                      border: "1px solid var(--border-hairline)",
                    }}
                  >
                    {(["smart", "pushToTalk", "toggle"] as HotkeyMode[]).map((mode) => {
                      const active = config.hotkeyMode === mode;
                      return (
                        <button
                          key={mode}
                          type="button"
                          onClick={() => updateHotkey(config.hotkey, mode)}
                          className="px-3 h-7 rounded-full text-[12px] font-medium border-0 cursor-pointer transition-colors"
                          style={{
                            background: active ? "var(--bg-raised)" : "transparent",
                            color: active ? "var(--ink-primary)" : "var(--ink-tertiary)",
                          }}
                        >
                          {mode === "smart"
                            ? "Smart (Halten + 2×)"
                            : mode === "pushToTalk"
                              ? "Halten"
                              : "Toggle"}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  {HOTKEY_PRESETS.map((preset) => {
                    const active = config.hotkey === preset.value;
                    return (
                      <button
                        key={preset.value}
                        type="button"
                        onClick={() => updateHotkey(preset.value)}
                        className="flex items-center justify-between px-3.5 py-2.5 rounded-xl text-left cursor-pointer transition-colors"
                        style={{
                          background: active ? "var(--bg-surface)" : "transparent",
                          border: active
                            ? "1px solid var(--border-emphasis)"
                            : "1px solid var(--border-hairline)",
                        }}
                      >
                        <span className="text-[12.5px]" style={{ color: "var(--ink-secondary)" }}>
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
              <p className="text-[12.5px] m-0 leading-relaxed" style={{ color: "var(--ink-secondary)" }}>
                <strong style={{ color: "var(--ink-primary)" }}>macOS Bedienungshilfen:</strong>{" "}
                Erlaube Onda unter <em>Systemeinstellungen / Datenschutz / Bedienungshilfen</em>, damit Text direkt in aktive Apps eingefügt wird.
              </p>
            )}
          </div>
        )}

        {/* STEP 3: Live-Sandbox */}
        {step === 3 && (
          <div className="space-y-6">
            <div className="space-y-2.5">
              <h1 className="font-editorial text-[40px] leading-[1.08] m-0">
                Probier deinen ersten Satz.
              </h1>
              <p className="text-[14px] leading-relaxed max-w-[64ch] m-0" style={{ color: "var(--ink-secondary)" }}>
                Halte <span className="onda-kbd mx-1">{config.hotkey}</span> oder den Button unten und lies zum Beispiel laut vor:
                <span className="block mt-1.5 italic" style={{ color: "var(--ink-primary)" }}>
                  „{SANDBOX_PROMPT}“
                </span>
              </p>
            </div>

            {/* Flat Recessed Obsidian Well — NO nested cards */}
            <div className="onda-well p-5 space-y-4">
              <textarea
                value={sandboxText}
                onChange={(e) => setSandboxText(e.target.value)}
                rows={4}
                placeholder="Dein bereinigtes Diktat erscheint hier…"
                className="w-full bg-transparent border-0 outline-none resize-none selectable text-[14.5px] leading-[1.55]"
                style={{ color: "var(--ink-primary)" }}
              />

              <div className="flex flex-wrap items-center justify-between gap-4 pt-3.5 onda-hairline-t">
                <div className="flex items-center gap-3">
                  <button
                    type="button"
                    onPointerDown={handleSandboxPointerDown}
                    onPointerUp={handleSandboxPointerUp}
                    onPointerLeave={handleSandboxPointerUp}
                    className={`onda-btn ${isHoldingRecord ? "onda-btn-primary" : "onda-btn-secondary"}`}
                  >
                    <Mic size={14} strokeWidth={1.75} />
                    <span>
                      {isHoldingRecord
                        ? "Sprich jetzt… (Loslassen)"
                        : "Gedrückt halten & sprechen"}
                    </span>
                  </button>

                  {/* Live Pill Preview */}
                  <div
                    className="h-[34px] px-3 rounded-full inline-flex items-center gap-2.5"
                    style={{
                      background: "rgba(16, 16, 20, 0.96)",
                      border: isHoldingRecord
                        ? "1px solid rgba(240, 100, 88, 0.72)"
                        : isProcessingSandbox
                          ? "1px solid rgba(232, 164, 88, 0.62)"
                          : sandboxEntry
                            ? "1px solid rgba(90, 200, 144, 0.55)"
                            : "1px solid var(--border-subtle)",
                    }}
                    aria-label="Live-Pill-Vorschau"
                  >
                    {isHoldingRecord ? (
                      <>
                        <span
                          className="w-2 h-2 rounded-full live-dot-pulse"
                          style={{ background: "var(--signal-live)" }}
                        />
                        <LiveWaveform bars={audioBars} mode="listening" height={16} barCount={12} />
                      </>
                    ) : isProcessingSandbox ? (
                      <>
                        <Sparkles size={12} strokeWidth={1.75} style={{ color: "var(--accent)" }} />
                        <span className="text-[11.5px] text-[#F5F4F0]">Verarbeite…</span>
                      </>
                    ) : sandboxEntry ? (
                      <>
                        <Check size={12} strokeWidth={1.75} style={{ color: "var(--signal-ok)" }} />
                        <span className="font-mono-num text-[11px] text-[#AAA8A2]">
                          {sandboxEntry.totalMs} ms
                        </span>
                      </>
                    ) : (
                      <>
                        <span
                          className="w-1.5 h-1.5 rounded-full"
                          style={{ background: "var(--ink-tertiary)" }}
                        />
                        <span className="text-[11.5px] text-[#7D7B76]">Pill bereit</span>
                      </>
                    )}
                  </div>
                </div>

                {sandboxEntry && (
                  <div
                    className="flex items-center gap-2.5 text-[12px] font-mono-num"
                    style={{ color: "var(--ink-secondary)" }}
                  >
                    <span>STT {sandboxEntry.sttMs} ms</span>
                    {sandboxEntry.usedAiCleanup && (
                      <span>· Cleanup {sandboxEntry.llmMs} ms</span>
                    )}
                    <span style={{ color: "var(--signal-ok)" }}>
                      · Gesamt {sandboxEntry.totalMs} ms
                    </span>
                  </div>
                )}
              </div>

              {sandboxEntry &&
                sandboxEntry.usedAiCleanup &&
                sandboxEntry.rawText !== sandboxEntry.cleanedText && (
                  <div className="pt-3.5 onda-hairline-t space-y-1 text-[12.5px]">
                    <div style={{ color: "var(--ink-tertiary)" }}>Rohtranskript</div>
                    <div className="selectable leading-relaxed" style={{ color: "var(--ink-secondary)" }}>
                      {sandboxEntry.rawText}
                    </div>
                  </div>
                )}
            </div>
          </div>
        )}
      </main>

      {/* Footer Navigation */}
      <footer className="max-w-[700px] w-full mx-auto flex items-center justify-between pt-4 onda-hairline-t">
        <div>
          {step > 0 ? (
            <button
              type="button"
              onClick={() => setStep(step - 1)}
              className="onda-btn onda-btn-ghost"
            >
              <ArrowLeft size={14} strokeWidth={1.75} />
              <span>Zurück</span>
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

        <div>
          {step < 3 ? (
            <button
              type="button"
              onClick={handleStepNext}
              disabled={installing}
              className="onda-btn onda-btn-primary"
            >
              <span>Weiter</span>
              <ArrowRight size={14} strokeWidth={1.75} />
            </button>
          ) : (
            <button type="button" onClick={onComplete} className="onda-btn onda-btn-primary">
              <span>Onda starten</span>
              <Check size={14} strokeWidth={1.75} />
            </button>
          )}
        </div>
      </footer>
    </div>
  );
}
