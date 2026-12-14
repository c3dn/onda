import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Check,
  Cloud,
  Cpu,
  Download,
  Keyboard,
  Languages,
  Loader2,
  Lock,
  Mic,
  RefreshCw,
  Volume1,
  Zap,
} from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type {
  AudioLevelPayload,
  CleanupProvider,
  DictationEntry,
  DictationLanguage,
  DownloadProgress,
  EngineStatus,
  HardwareInfo,
  HotkeyMode,
  ModelSpec,
  OndaConfig,
  SttProvider,
} from "../types/onda";
import { HotkeyRecorder } from "./HotkeyRecorder";
import { LiveWaveform, OndaMark } from "./OndaMark";
import { isMacOS, WindowTitlebar } from "./WindowTitlebar";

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

const LANGUAGE_OPTIONS: {
  value: DictationLanguage;
  label: string;
  hint: string;
}[] = [
  {
    value: "de-en",
    label: "Denglisch (DE + EN)",
    hint: "Hält deutsche Grammatik & Umlaute stabil und behält englische Fach- und Tech-Begriffe sauber bei.",
  },
  {
    value: "auto",
    label: "Auto",
    hint: "Erkennt die gesprochene Sprache pro Aufnahme automatisch.",
  },
  {
    value: "de",
    label: "Deutsch",
    hint: "Optimiert für rein deutschsprachige Diktate.",
  },
  {
    value: "en",
    label: "English",
    hint: "Optimiert für rein englischsprachige Diktate.",
  },
];

const OPENROUTER_MODELS = [
  { id: "google/gemini-2.5-flash-lite", label: "Gemini 2.5 Flash-Lite · Schnell" },
  { id: "openai/gpt-4.1-nano", label: "GPT-4.1 Nano · Präzise" },
  { id: "anthropic/claude-haiku-4.5", label: "Claude Haiku 4.5 · Natürlich" },
];

const SANDBOX_PROMPT =
  "Hey, lass uns das UI noch mal in Figma reviewen, ne warte, direkt als Pull Request deployen.";

function getOnboardingHotkeyPresets(platform: string): { value: string; label: string }[] {
  return [
    { value: "ControlRight", label: "Rechts-Strg" },
    {
      value: "Control+Super",
      label: platform === "macos" ? "Strg + ⌘" : "Strg + Win",
    },
    { value: "Control+Space", label: "Strg + Space" },
    { value: "Alt+Space", label: "Alt + Space" },
    { value: "Mouse4", label: "Maus 4" },
  ];
}

function formatHotkeyToken(token: string, platform: string): string {
  const trimmed = token.trim();
  const isMac = platform === "macos";

  switch (trimmed.toLowerCase()) {
    case "controlright":
    case "ctrlright":
    case "rcontrol":
    case "rctrl":
      return "Rechts-Strg";
    case "controlleft":
    case "ctrlleft":
    case "lcontrol":
    case "lctrl":
      return "Links-Strg";
    case "altright":
    case "optionright":
    case "ralt":
    case "altgr":
      return isMac ? "Rechts-⌥" : "AltGr";
    case "altleft":
    case "optionleft":
    case "lalt":
      return isMac ? "Links-⌥" : "Links-Alt";
    case "shiftright":
    case "rshift":
      return "Rechts-Shift";
    case "shiftleft":
    case "lshift":
      return "Links-Shift";
    case "superright":
    case "metaright":
    case "commandright":
    case "rwin":
      return isMac ? "Rechts-⌘" : "Rechts-Win";
    case "superleft":
    case "metaleft":
    case "commandleft":
    case "lwin":
      return isMac ? "Links-⌘" : "Links-Win";
    case "control":
    case "ctrl":
      return "Strg";
    case "alt":
    case "option":
    case "opt":
      return isMac ? "⌥" : "Alt";
    case "shift":
      return "Shift";
    case "super":
    case "meta":
    case "command":
    case "cmd":
    case "win":
      return isMac ? "⌘" : "Win";
    case "mouse4":
    case "xbutton1":
    case "mouseback":
      return "Maus 4";
    case "mouse5":
    case "xbutton2":
    case "mouseforward":
      return "Maus 5";
    case "capslock":
    case "caps":
      return "Feststell";
    case "space":
    case "spacebar":
      return "Space";
    case "tab":
      return "Tab";
    case "enter":
    case "return":
      return "Enter";
    case "backspace":
      return "Backspace";
    case "escape":
    case "esc":
      return "Esc";
    case "delete":
    case "del":
      return "Entf";
    case "insert":
    case "ins":
      return "Einfg";
    case "home":
      return "Pos1";
    case "end":
      return "Ende";
    case "pageup":
    case "pgup":
      return "Bild ↑";
    case "pagedown":
    case "pgdn":
      return "Bild ↓";
    case "arrowup":
    case "up":
      return "↑";
    case "arrowdown":
    case "down":
      return "↓";
    case "arrowleft":
    case "left":
      return "←";
    case "arrowright":
    case "right":
      return "→";
    default:
      if (/^Key[A-Z]$/.test(trimmed)) return trimmed.slice(3);
      if (/^Digit[0-9]$/.test(trimmed)) return trimmed.slice(5);
      return trimmed;
  }
}

function formatHotkeyLabel(hotkey: string, platform: string): string {
  const tokens = hotkey
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);
  if (tokens.length === 0) return hotkey;
  return tokens.map((token) => formatHotkeyToken(token, platform)).join(" + ");
}

function formatModelSize(sizeMb: number): string {
  return sizeMb >= 1024 ? `${(sizeMb / 1024).toFixed(1)} GB` : `${sizeMb} MB`;
}

function detectInitialProfile(config: OndaConfig): SpeedProfile {
  const stt = config.sttProvider ?? "local";
  const cleanup = config.cleanupProvider ?? (config.enableAiCleanup ? "local" : "instant");
  if (stt === "groq") return "ultralight";
  if (cleanup === "openrouter") return "hybrid";
  return "local";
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
  const [accessibilityGranted, setAccessibilityGranted] = useState<boolean>(
    hardware.os !== "macos",
  );

  useEffect(() => {
    if (hardware.os !== "macos") return;
    let active = true;
    const refresh = () => {
      ondaApi
        .checkAccessibilityPermission()
        .then((ok) => {
          if (active) setAccessibilityGranted(ok);
        })
        .catch(() => {});
    };
    refresh();
    window.addEventListener("focus", refresh);
    const interval = window.setInterval(refresh, 1500);
    return () => {
      active = false;
      window.removeEventListener("focus", refresh);
      window.clearInterval(interval);
    };
  }, [hardware.os, step]);
  const [micTesting, setMicTesting] = useState(false);
  const [micError, setMicError] = useState<string | null>(null);
  const [audioBars, setAudioBars] = useState<number[]>(Array.from({ length: 16 }, () => 0.16));

  // Step 4: Live Sandbox
  const [sandboxText, setSandboxText] = useState("");
  const [sandboxEntry, setSandboxEntry] = useState<DictationEntry | null>(null);
  const [isHoldingRecord, setIsHoldingRecord] = useState(false);
  const [isProcessingSandbox, setIsProcessingSandbox] = useState(false);
  const holdingRecordRef = useRef(false);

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
  }, [step, micTesting]);

  useEffect(() => {
    ondaApi.setSandboxMode(step === 3).catch(() => {});
    return () => {
      if (step === 3) {
        ondaApi.setSandboxMode(false).catch(() => {});
      }
    };
  }, [step]);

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
      setOrTestResult({
        ok: false,
        msg: "API-Key fehlt – Key oben einfügen und erneut prüfen.",
      });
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
      setOrTestResult({
        ok: false,
        msg: `Verbindung fehlgeschlagen (${String(err)}) – Key und Internetverbindung prüfen.`,
      });
    } finally {
      setTestingOr(false);
    }
  };

  const handleTestGroq = async () => {
    if (!groqKey.trim()) {
      setGroqTestResult({
        ok: false,
        msg: "API-Key fehlt – Key oben einfügen und erneut prüfen.",
      });
      return;
    }
    setTestingGroq(true);
    setGroqTestResult(null);
    try {
      const res = await ondaApi.testProviderConnection("groq", groqKey.trim());
      setGroqTestResult({ ok: true, msg: res || "Verbindung erfolgreich" });
    } catch (err) {
      setGroqTestResult({
        ok: false,
        msg: `Verbindung fehlgeschlagen (${String(err)}) – Key und Internetverbindung prüfen.`,
      });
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
    setMicError(null);
    if (micTesting) {
      try {
        await ondaApi.stopMicTest();
        setMicTesting(false);
        setAudioBars(Array.from({ length: 16 }, () => 0.16));
      } catch (err) {
        setMicError(
          `Mikrofon-Test konnte nicht beendet werden (${String(err)}) – erneut versuchen.`,
        );
      }
    } else {
      try {
        await ondaApi.startMicTest(config.microphoneName);
        setMicTesting(true);
      } catch (err) {
        setMicError(
          `Mikrofon-Test fehlgeschlagen (${String(err)}) – Eingabegerät und Berechtigungen prüfen.`,
        );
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

  const updateLanguage = async (language: DictationLanguage) => {
    await onConfigChange({
      ...config,
      language,
    });
  };

  const startSandboxRecording = async () => {
    if (holdingRecordRef.current) return;
    holdingRecordRef.current = true;
    setIsHoldingRecord(true);
    setIsProcessingSandbox(false);
    await ondaApi.startDictation().catch(() => {
      holdingRecordRef.current = false;
      setIsHoldingRecord(false);
    });
  };

  const stopSandboxRecording = async () => {
    if (!holdingRecordRef.current) return;
    holdingRecordRef.current = false;
    setIsHoldingRecord(false);
    setIsProcessingSandbox(true);
    await ondaApi.stopDictation().catch(() => setIsProcessingSandbox(false));
  };

  const handleSandboxPointerDown = async (e: PointerEvent<HTMLButtonElement>) => {
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // ignore if pointer capture is unavailable
    }
    await startSandboxRecording();
  };

  const handleSandboxPointerUp = async (e: PointerEvent<HTMLButtonElement>) => {
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      try {
        e.currentTarget.releasePointerCapture(e.pointerId);
      } catch {
        // ignore if pointer capture was already released
      }
    }
    await stopSandboxRecording();
  };

  const handleSandboxKeyDown = async (e: KeyboardEvent<HTMLButtonElement>) => {
    if (e.repeat) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      await startSandboxRecording();
    }
  };

  const handleSandboxKeyUp = async (e: KeyboardEvent<HTMLButtonElement>) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      await stopSandboxRecording();
    }
  };

  const totalDownloadMb =
    (needsLocalStt ? (sttModels.find((m) => m.id === selectedStt)?.sizeMb ?? 547) : 0) +
    (needsLocalLlm ? (llmModels.find((m) => m.id === selectedLlm)?.sizeMb ?? 0) : 0);

  const gpuTelemetry = hardware.gpuVramGb
    ? `${hardware.gpuName} · ${hardware.gpuVramGb} GB`
    : hardware.summaryBadge;

  const stepLabels = ["Speed-Profil", "Einrichtung", "Mikrofon & Hotkey", "Live-Sandbox"];
  const hotkeyPresets = getOnboardingHotkeyPresets(hardware.os);
  const formattedHotkey = formatHotkeyLabel(config.hotkey, hardware.os);
  const activeLanguage: DictationLanguage = config.language || "de-en";
  const activeLanguageOption =
    LANGUAGE_OPTIONS.find((opt) => opt.value === activeLanguage) ?? LANGUAGE_OPTIONS[0];

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{
        background: "var(--stage-ambient), var(--bg-canvas)",
        border: isMacOS() ? undefined : "1px solid var(--border-hairline)",
      }}
    >
      {/* Seamlessly Integrated Frameless Setup Titlebar */}
      <WindowTitlebar
        bordered
        left={
          <div data-tauri-drag-region className="flex items-center gap-2.5">
            <OndaMark size={20} />
            <span data-tauri-drag-region className="text-[13.5px] font-semibold tracking-[0.005em]">
              Onda
            </span>
            <span
              data-tauri-drag-region
              className="text-[11px] font-mono-num"
              style={{ color: "var(--ink-tertiary)" }}
            >
              · Setup
            </span>
          </div>
        }
        center={
          <div
            data-tauri-drag-region
            className="flex items-center gap-3"
            role="progressbar"
            aria-label="Einrichtungsfortschritt"
            aria-valuenow={step + 1}
            aria-valuemin={1}
            aria-valuemax={4}
            aria-valuetext={stepLabels[step]}
          >
            <div className="flex items-center gap-1.5">
              {stepLabels.map((label, idx) => {
                const state = idx === step ? "active" : idx < step ? "done" : "pending";
                return (
                  <span
                    key={label}
                    title={label}
                    className="onda-step-bar"
                    data-state={state}
                  />
                );
              })}
            </div>
            <span
              data-tauri-drag-region
              className="font-mono-num text-[11px]"
              style={{ color: "var(--ink-tertiary)" }}
            >
              {step + 1}/4 · {stepLabels[step]}
            </span>
          </div>
        }
      />

      {/* Scrollable Setup Stage */}
      <div className="flex-1 min-h-0 overflow-y-auto onda-scroll-fade-y px-8 py-8 flex flex-col">
      <main className="max-w-[740px] w-full mx-auto my-auto flex flex-col justify-center">
        {/* STEP 0: Speed-Profil & Hardware */}
        {step === 0 && (
          <div className="space-y-7">
            <div className="space-y-3.5">
              <div className="flex flex-wrap items-center gap-2.5">
                <span
                  className="onda-panel inline-flex items-center gap-2 px-2.5 py-1 rounded-[6px] text-[11.5px] font-mono-num"
                  style={{ color: "var(--ink-secondary)" }}
                >
                  <span className="onda-led onda-led-ok" aria-hidden="true" />
                  <Cpu
                    size={12}
                    strokeWidth={1.75}
                    style={{ color: "var(--ink-tertiary)" }}
                    aria-hidden="true"
                  />
                  <span>{gpuTelemetry}</span>
                </span>
              </div>
              <h1 className="font-editorial text-[44px] leading-[1.03] tracking-[-0.024em] m-0">
                Sprich frei. Sofort getippt.
              </h1>
              <p className="text-[14px] m-0 max-w-[60ch]" style={{ color: "var(--ink-secondary)" }}>
                Wähle dein Tempo- und Datenschutz-Profil. Du kannst jederzeit in den Einstellungen wechseln.
              </p>
            </div>

            {/* 3 Studio Profile Surfaces */}
            <div className="space-y-2.5">
              {/* Profile 1: Hybrid Instant */}
              <div
                className="onda-profile-row p-4"
                data-selected={profile === "hybrid" ? "true" : "false"}
              >
                <button
                  type="button"
                  onClick={() => setProfile("hybrid")}
                  aria-pressed={profile === "hybrid"}
                  className="w-full text-left flex items-start justify-between gap-4 bg-transparent border-0 p-0 cursor-pointer transition-transform duration-100 active:scale-[0.99]"
                >
                  <div className="flex items-start gap-3">
                    <span
                      className="mt-0.5 w-4 h-4 rounded-[4px] flex items-center justify-center shrink-0"
                      style={{
                        border:
                          profile === "hybrid"
                            ? "1.5px solid var(--cta-bg)"
                            : "1.5px solid var(--border-emphasis)",
                        background: profile === "hybrid" ? "var(--cta-bg)" : "transparent",
                      }}
                    >
                      {profile === "hybrid" && (
                        <Check size={10} strokeWidth={2.25} style={{ color: "var(--cta-ink)" }} aria-hidden="true" />
                      )}
                    </span>
                    <div className="space-y-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          Hybrid Instant
                        </span>
                        <span className="onda-tag-accent">Empfohlen</span>
                      </div>
                      <p className="text-[13px] m-0 leading-relaxed max-w-[58ch]" style={{ color: "var(--ink-secondary)" }}>
                        Lokale Spracherkennung (Qwen3-ASR / Whisper) auf deiner GPU kombiniert mit schnellem OpenRouter KI-Cleanup.
                      </p>
                    </div>
                  </div>
                  <div className="text-right shrink-0 font-mono-num text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
                    <div>~250 ms</div>
                    <div>kaum VRAM</div>
                  </div>
                </button>

                {profile === "hybrid" && (
                  <div className="onda-well-sm p-3.5 mt-3.5 space-y-3">
                    <div className="grid grid-cols-1 sm:grid-cols-[1fr_268px] gap-2.5">
                      <input
                        type="password"
                        value={openrouterKey}
                        onChange={(e) => {
                          setOpenrouterKey(e.target.value);
                          setOrTestResult(null);
                        }}
                        placeholder="OpenRouter API-Key (sk-or-v1-…)"
                        aria-label="OpenRouter API-Key"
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
                        <span>Key prüfen</span>
                      </button>
                      <span aria-live="polite" className="contents">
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
                      </span>
                    </div>
                  </div>
                )}
              </div>

              {/* Profile 2: 100 % Lokal */}
              <div
                className="onda-profile-row p-4"
                data-selected={profile === "local" ? "true" : "false"}
              >
                <button
                  type="button"
                  onClick={() => setProfile("local")}
                  aria-pressed={profile === "local"}
                  className="w-full text-left flex items-start justify-between gap-4 bg-transparent border-0 p-0 cursor-pointer transition-transform duration-100 active:scale-[0.99]"
                >
                  <div className="flex items-start gap-3">
                    <span
                      className="mt-0.5 w-4 h-4 rounded-[4px] flex items-center justify-center shrink-0"
                      style={{
                        border:
                          profile === "local"
                            ? "1.5px solid var(--cta-bg)"
                            : "1.5px solid var(--border-emphasis)",
                        background: profile === "local" ? "var(--cta-bg)" : "transparent",
                      }}
                    >
                      {profile === "local" && (
                        <Check size={10} strokeWidth={2.25} style={{ color: "var(--cta-ink)" }} aria-hidden="true" />
                      )}
                    </span>
                    <div className="space-y-1">
                      <div className="flex items-center gap-2">
                        <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          100 % Lokal
                        </span>
                        <span className="onda-tag">
                          <Lock size={10} strokeWidth={1.75} aria-hidden="true" />
                          <span>Zero-Cloud</span>
                        </span>
                      </div>
                      <p className="text-[13px] m-0 leading-relaxed max-w-[58ch]" style={{ color: "var(--ink-secondary)" }}>
                        Lokale Spracherkennung (Qwen3-ASR / Whisper) mit lokalem KI-Cleanup (Gemma 4 / Qwen3.5 / Qwen3) oder 0-ms Rust-Instant-Bereinigung. Kein einziges Wort verlässt deinen Rechner.
                      </p>
                    </div>
                  </div>
                  <div className="text-right shrink-0 font-mono-num text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
                    <div>{localCleanupMode === "instant" ? "~160 ms" : "~450 ms"}</div>
                    <div>Offline</div>
                  </div>
                </button>

                {profile === "local" && (
                  <div className="onda-well-sm p-3.5 mt-3.5 flex flex-wrap items-center gap-2.5">
                    <div className="onda-segmented">
                      <button
                        type="button"
                        onClick={() => setLocalCleanupMode("local")}
                        aria-pressed={localCleanupMode === "local"}
                        data-active={localCleanupMode === "local" ? "true" : "false"}
                        className="onda-segmented-btn px-3 h-7"
                      >
                        Lokales KI-Cleanup
                      </button>
                      <button
                        type="button"
                        onClick={() => setLocalCleanupMode("instant")}
                        aria-pressed={localCleanupMode === "instant"}
                        data-active={localCleanupMode === "instant" ? "true" : "false"}
                        className="onda-segmented-btn px-3 h-7"
                      >
                        Rust Instant (0 ms)
                      </button>
                    </div>
                    {sttModels.length > 0 && (
                      <select
                        value={selectedStt}
                        onChange={(e) => setSelectedStt(e.target.value)}
                        className="onda-input"
                        style={{ width: "auto", height: "32px", padding: "0 10px", fontSize: "12px" }}
                        aria-label="Spracherkennungs-Modell"
                      >
                        {sttModels.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.name} ({formatModelSize(m.sizeMb)})
                            {m.id === hardware.recommendedSttModel ? " · Empfohlen" : ""}
                          </option>
                        ))}
                      </select>
                    )}
                    {localCleanupMode === "local" && llmModels.length > 0 && (
                      <select
                        value={selectedLlm}
                        onChange={(e) => setSelectedLlm(e.target.value)}
                        className="onda-input"
                        style={{ width: "auto", height: "32px", padding: "0 10px", fontSize: "12px" }}
                        aria-label="Lokales KI-Modell"
                      >
                        {llmModels.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.name} ({formatModelSize(m.sizeMb)})
                            {m.id === hardware.recommendedLlmModel ? " · Empfohlen" : ""}
                          </option>
                        ))}
                      </select>
                    )}
                  </div>
                )}
              </div>

              {/* Profile 3: Ultra-Light */}
              <div
                className="onda-profile-row p-4"
                data-selected={profile === "ultralight" ? "true" : "false"}
              >
                <button
                  type="button"
                  onClick={() => setProfile("ultralight")}
                  aria-pressed={profile === "ultralight"}
                  className="w-full text-left flex items-start justify-between gap-4 bg-transparent border-0 p-0 cursor-pointer transition-transform duration-100 active:scale-[0.99]"
                >
                  <div className="flex items-start gap-3">
                    <span
                      className="mt-0.5 w-4 h-4 rounded-[4px] flex items-center justify-center shrink-0"
                      style={{
                        border:
                          profile === "ultralight"
                            ? "1.5px solid var(--cta-bg)"
                            : "1.5px solid var(--border-emphasis)",
                        background:
                          profile === "ultralight" ? "var(--cta-bg)" : "transparent",
                      }}
                    >
                      {profile === "ultralight" && (
                        <Check size={10} strokeWidth={2.25} style={{ color: "var(--cta-ink)" }} aria-hidden="true" />
                      )}
                    </span>
                    <div className="space-y-1">
                      <div className="flex items-center gap-2">
                        <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          Ultra-Light
                        </span>
                        <span className="onda-tag">
                          <Cloud size={10} strokeWidth={1.75} aria-hidden="true" />
                          <span>Ideal beim Gaming</span>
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
                  <div className="onda-well-sm p-3.5 mt-3.5 space-y-3">
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                      <input
                        type="password"
                        value={groqKey}
                        onChange={(e) => {
                          setGroqKey(e.target.value);
                          setGroqTestResult(null);
                        }}
                        placeholder="Groq API-Key (gsk_…)"
                        aria-label="Groq API-Key"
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
                        aria-label="OpenRouter API-Key"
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
                        <span>Groq prüfen</span>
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
                        <span>OpenRouter prüfen</span>
                      </button>
                      <span aria-live="polite" className="contents">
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
                      </span>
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
              <h1 className="font-editorial text-[42px] leading-[1.05] tracking-[-0.024em] m-0">
                {needsNoDownloads ? "Sofort startklar." : "Engine bereitstellen."}
              </h1>
              <p className="text-[14px] leading-relaxed max-w-[62ch] m-0" style={{ color: "var(--ink-secondary)" }}>
                {needsNoDownloads
                  ? "Im Ultra-Light-Profil laufen Spracherkennung und Bereinigung direkt über Groq und OpenRouter. Lokale Downloads werden übersprungen."
                  : `Onda lädt die optimierte Engine für ${hardware.gpuName} sowie deine gewählten Gewichte (${(totalDownloadMb / 1024).toFixed(2)} GB).`}
              </p>
            </div>

            <div className="onda-panel p-5 space-y-5">
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div className="space-y-1">
                  <div className="text-[14px] font-medium">
                    {needsNoDownloads
                      ? "Cloud-Pipeline (Groq + OpenRouter)"
                      : needsLocalLlm
                        ? "Lokaler Stack (STT + Lokales LLM)"
                        : "Lokaler STT-Server"}
                  </div>
                  <div className="text-[12.5px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                    {needsNoDownloads
                      ? "0 MB Download · 0 MB VRAM"
                      : `${hardware.recommendedBackend.toUpperCase()} · ${selectedStt}${needsLocalLlm ? ` + ${selectedLlm}` : ""}`}
                  </div>
                </div>

                {installDone ? (
                  <span className="onda-tag-ok onda-tag-sans px-2.5 py-1 text-[12px]">
                    <Check size={13} strokeWidth={2} aria-hidden="true" />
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
                        <span>Installiert…</span>
                      </>
                    ) : (
                      <>
                        <Download size={14} strokeWidth={1.75} />
                        <span>Installieren</span>
                      </>
                    )}
                  </button>
                )}
              </div>

              {Object.values(downloads).length > 0 && (
                <div className="space-y-3.5 pt-4 onda-hairline-t">
                  {Object.values(downloads).map((dl) => {
                    const pct = Math.min(100, Math.max(0, dl.percent));
                    return (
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
                        <div className="onda-progress-track">
                          <div
                            className="onda-progress-fill"
                            data-done={dl.status === "done" ? "true" : "false"}
                            style={{ transform: `scaleX(${pct / 100})` }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}

              {installError && (
                <div
                  role="alert"
                  className="onda-callout onda-callout-live text-[12.5px] flex items-start gap-2.5"
                >
                  <AlertTriangle
                    size={15}
                    strokeWidth={1.75}
                    className="shrink-0 mt-0.5"
                    style={{ color: "var(--signal-live)" }}
                    aria-hidden="true"
                  />
                  <div>
                    <div className="font-medium">Einrichtung unterbrochen</div>
                    <div className="mt-0.5" style={{ color: "var(--ink-secondary)" }}>
                      {installError} – Internetverbindung sowie Speicherplatz prüfen und Installation erneut starten.
                    </div>
                    <button
                      type="button"
                      onClick={handleInstallAllInOne}
                      disabled={installing}
                      className="onda-btn onda-btn-secondary onda-btn-sm mt-2"
                    >
                      Erneut versuchen
                    </button>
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
              <h1 className="font-editorial text-[42px] leading-[1.05] tracking-[-0.024em] m-0">
                Mikrofon & Hotkey.
              </h1>
              <p className="text-[14px] m-0 max-w-[60ch]" style={{ color: "var(--ink-secondary)" }}>
                Prüfe dein Eingabegerät, bestätige die Diktiersprache und wähle deinen globalen Hotkey.
              </p>
            </div>

            <div className="onda-hairline-t">
              {/* Microphone Row */}
              <div className="onda-hairline-b py-5 space-y-3.5">
                <div className="flex items-center justify-between gap-4">
                  <div className="flex items-center gap-2 text-[14px] font-medium">
                    <Mic size={15} strokeWidth={1.75} style={{ color: "var(--ink-secondary)" }} aria-hidden="true" />
                    <span>Eingabegerät</span>
                  </div>
                  <button
                    type="button"
                    onClick={toggleMicTest}
                    className={`onda-btn onda-btn-sm ${micTesting ? "onda-btn-primary" : "onda-btn-secondary"}`}
                  >
                    {micTesting ? "Test beenden" : "Mikrofon testen"}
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
                    aria-label="Eingabegerät (Mikrofon)"
                    className="onda-input"
                  >
                    <option value="">System-Standardmikrofon</option>
                    {mics.map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </select>

                  <div className="onda-meter-well h-10 px-3 w-full">
                    <LiveWaveform
                      bars={audioBars}
                      mode={micTesting ? "listening" : "idle"}
                      height={22}
                      barCount={16}
                    />
                  </div>
                </div>

                {micError && (
                  <div
                    role="alert"
                    className="onda-callout onda-callout-live py-2.5 px-3 flex items-center gap-2 text-[12px]"
                    style={{ color: "var(--signal-live)" }}
                  >
                    <AlertTriangle size={13} strokeWidth={1.75} className="shrink-0" aria-hidden="true" />
                    <span>{micError}</span>
                  </div>
                )}

                {/* Whisper-Mode Note & Quick Toggle */}
                <div className="pt-3 onda-hairline-t flex items-center justify-between gap-4">
                  <div className="flex items-start gap-2 min-w-0">
                    <Volume1
                      size={14}
                      strokeWidth={1.75}
                      className="shrink-0 mt-[3px]"
                      style={{
                        color: config.whisperMode ? "var(--accent)" : "var(--ink-tertiary)",
                      }}
                      aria-hidden="true"
                    />
                    <p
                      id="onboarding-whisper-label"
                      className="text-[12.5px] m-0 leading-relaxed"
                      style={{ color: "var(--ink-secondary)" }}
                    >
                      <span className="font-medium" style={{ color: "var(--ink-primary)" }}>
                        Flüstermodus
                      </span>{" "}
                      – hebt leise Sprache vor der Transkription an (auch jederzeit im Hub umschaltbar).
                    </p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={Boolean(config.whisperMode)}
                    aria-labelledby="onboarding-whisper-label"
                    onClick={() =>
                      onConfigChange({
                        ...config,
                        whisperMode: !config.whisperMode,
                      })
                    }
                    className="onda-switch"
                  >
                    <span className="onda-switch-thumb" />
                  </button>
                </div>
              </div>

              {/* Dictation Language Row */}
              <div className="onda-hairline-b py-5 space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex items-center gap-2 text-[14px] font-medium">
                    <Languages
                      size={15}
                      strokeWidth={1.75}
                      style={{ color: "var(--ink-secondary)" }}
                      aria-hidden="true"
                    />
                    <span id="onboarding-language-label">Diktiersprache</span>
                  </div>

                  <div
                    className="onda-segmented flex-wrap"
                    role="group"
                    aria-labelledby="onboarding-language-label"
                  >
                    {LANGUAGE_OPTIONS.map((opt) => {
                      const active = activeLanguage === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          onClick={() => {
                            void updateLanguage(opt.value);
                          }}
                          aria-pressed={active}
                          data-active={active ? "true" : "false"}
                          className="onda-segmented-btn px-2.5 h-7"
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
                <p className="text-[12px] m-0" style={{ color: "var(--ink-tertiary)" }}>
                  {activeLanguageOption.hint}
                </p>
              </div>

              {/* Hotkey Row */}
              <div className="onda-hairline-b py-5 space-y-4">
                <div className="space-y-2">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex items-center gap-2 text-[14px] font-medium">
                      <Keyboard size={15} strokeWidth={1.75} style={{ color: "var(--ink-secondary)" }} aria-hidden="true" />
                      <span id="onboarding-hotkey-label">Globaler Hotkey</span>
                    </div>

                    <div className="onda-segmented">
                      {(["smart", "pushToTalk", "toggle"] as HotkeyMode[]).map((mode) => {
                        const active = config.hotkeyMode === mode;
                        return (
                          <button
                            key={mode}
                            type="button"
                            onClick={() => updateHotkey(config.hotkey, mode)}
                            aria-pressed={active}
                            data-active={active ? "true" : "false"}
                            className="onda-segmented-btn px-3 h-7"
                          >
                            {mode === "smart"
                              ? "Smart"
                              : mode === "pushToTalk"
                                ? "Halten"
                                : "Ein/Aus"}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                  <p className="text-[12px] m-0" style={{ color: "var(--ink-tertiary)" }}>
                    {config.hotkeyMode === "smart"
                      ? "Halten & loslassen · 2× tippen für Hands-Free (1× tippen stoppt)."
                      : config.hotkeyMode === "pushToTalk"
                        ? "Gedrückt halten zum Sprechen, loslassen zum Einfügen."
                        : "1× tippen startet die Aufnahme, 1× tippen fügt ein."}
                  </p>
                </div>

                <HotkeyRecorder
                  value={config.hotkey}
                  onChange={(hotkey: string) => {
                    void updateHotkey(hotkey);
                  }}
                  presets={hotkeyPresets}
                  conflictHotkey={config.commandModeEnabled ? config.commandHotkey : undefined}
                  conflictLabel="Befehlsmodus-Hotkey"
                  platform={hardware.os}
                  id="onboarding-hotkey-recorder"
                  ariaLabelledBy="onboarding-hotkey-label"
                />
              </div>
            </div>

            {hardware.os === "macos" && (
              <div
                className={`${
                  accessibilityGranted ? "onda-callout onda-callout-ok" : "onda-panel"
                } p-4 flex flex-wrap sm:flex-nowrap items-center justify-between gap-4`}
              >
                <div className="min-w-0 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <Lock
                      size={14}
                      strokeWidth={1.75}
                      style={{
                        color: accessibilityGranted ? "var(--signal-ok)" : "var(--accent)",
                      }}
                      aria-hidden="true"
                    />
                    <span className="text-[13.5px] font-medium">
                      macOS Bedienhilfen (Automatisches Einfügen)
                    </span>
                    <span
                      className={accessibilityGranted ? "onda-tag-ok" : "onda-tag-accent"}
                    >
                      {accessibilityGranted ? "Erteilt" : "Erforderlich"}
                    </span>
                  </div>
                  <p className="text-[12px] m-0 leading-relaxed" style={{ color: "var(--ink-secondary)" }}>
                    {accessibilityGranted
                      ? "Onda darf diktierten Text direkt per ⌘V in deine aktive App einfügen."
                      : "Erlaube Onda unter Systemeinstellungen → Datenschutz & Sicherheit → Bedienhilfen, damit Text direkt in aktive Apps eingefügt wird."}
                  </p>
                </div>
                {!accessibilityGranted && (
                  <button
                    type="button"
                    onClick={() => {
                      ondaApi
                        .requestAccessibilityPermission(true)
                        .then((ok) => setAccessibilityGranted(ok))
                        .catch(() => {});
                    }}
                    className="onda-btn onda-btn-primary onda-btn-sm shrink-0"
                  >
                    Bedienhilfen öffnen
                  </button>
                )}
              </div>
            )}
          </div>
        )}

        {/* STEP 3: Live-Sandbox */}
        {step === 3 && (
          <div className="space-y-6">
            <div className="space-y-2.5">
              <h1 className="font-editorial text-[42px] leading-[1.05] tracking-[-0.024em] m-0">
                Probier deinen ersten Satz.
              </h1>
              <p className="text-[14px] leading-relaxed max-w-[64ch] m-0" style={{ color: "var(--ink-secondary)" }}>
                {config.hotkeyMode === "toggle" ? (
                  <>
                    Drücke{" "}
                    <span className="onda-kbd mx-1" title={config.hotkey}>
                      {formattedHotkey}
                    </span>{" "}
                    oder halte den Button unten und sprich diesen Satz:
                  </>
                ) : (
                  <>
                    Halte{" "}
                    <span className="onda-kbd mx-1" title={config.hotkey}>
                      {formattedHotkey}
                    </span>{" "}
                    oder den Button unten und sprich diesen Satz:
                  </>
                )}
                <span className="block mt-1.5 italic" style={{ color: "var(--ink-primary)" }}>
                  „{SANDBOX_PROMPT}“
                </span>
              </p>
            </div>

            {/* Flat Recessed Acoustic Well — NO nested cards */}
            <div className="onda-well p-5 space-y-4">
              <textarea
                value={sandboxText}
                onChange={(e) => setSandboxText(e.target.value)}
                rows={4}
                placeholder="Dein Diktat erscheint hier…"
                aria-label="Test-Diktat Sandbox"
                className="w-full bg-transparent border-0 resize-none selectable text-[15px] leading-[1.6] tracking-normal"
                style={{ color: "var(--ink-primary)" }}
              />

              <div className="flex flex-wrap items-center justify-between gap-4 pt-3.5 onda-hairline-t">
                <div className="flex flex-wrap items-center gap-2.5">
                  <button
                    type="button"
                    onPointerDown={handleSandboxPointerDown}
                    onPointerUp={handleSandboxPointerUp}
                    onPointerCancel={handleSandboxPointerUp}
                    onBlur={stopSandboxRecording}
                    onKeyDown={handleSandboxKeyDown}
                    onKeyUp={handleSandboxKeyUp}
                    data-recording={isHoldingRecord ? "true" : "false"}
                    className="onda-btn onda-btn-record"
                  >
                    <Mic size={14} strokeWidth={1.75} aria-hidden="true" />
                    <span>
                      {isHoldingRecord
                        ? "Aufnahme – loslassen"
                        : "Halten & sprechen"}
                    </span>
                  </button>

                  {sandboxText.length > 0 && (
                    <button
                      type="button"
                      onClick={() => {
                        setSandboxText("");
                        setSandboxEntry(null);
                      }}
                      className="onda-btn onda-btn-ghost onda-btn-sm"
                    >
                      Leeren
                    </button>
                  )}

                  {/* Inline Live HUD Preview */}
                  <div
                    className="onda-meter-well h-[34px] px-3 gap-2.5"
                    style={{
                      borderColor: isHoldingRecord
                        ? "var(--signal-live-ring)"
                        : isProcessingSandbox
                          ? "var(--accent-ring)"
                          : sandboxEntry
                            ? "var(--signal-ok-ring)"
                            : "var(--border-hairline)",
                    }}
                    role="status"
                    aria-live="polite"
                    aria-label="Live-HUD-Vorschau"
                  >
                    {isHoldingRecord ? (
                      <>
                        <span
                          className="onda-led onda-led-live live-dot-pulse"
                          aria-hidden="true"
                        />
                        <LiveWaveform
                          bars={audioBars}
                          mode="listening"
                          variant="hud"
                          height={16}
                          barCount={12}
                        />
                      </>
                    ) : isProcessingSandbox ? (
                      <>
                        <span
                          className="onda-led onda-led-accent live-dot-pulse"
                          aria-hidden="true"
                        />
                        <LiveWaveform
                          bars={audioBars}
                          mode="processing"
                          variant="hud"
                          height={14}
                          barCount={10}
                        />
                        <span className="text-[11.5px]" style={{ color: "var(--ink-primary)" }}>
                          Verarbeite…
                        </span>
                      </>
                    ) : sandboxEntry ? (
                      <>
                        <Check
                          size={12}
                          strokeWidth={1.75}
                          style={{ color: "var(--signal-ok)" }}
                          aria-hidden="true"
                        />
                        <span
                          className="font-mono-num text-[11px]"
                          style={{ color: "var(--ink-secondary)" }}
                        >
                          {sandboxEntry.totalMs} ms
                        </span>
                      </>
                    ) : (
                      <>
                        <span
                          className="onda-led onda-led-idle"
                          aria-hidden="true"
                        />
                        <span className="text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
                          Bereit
                        </span>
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
                    {sandboxEntry.wpm > 0 && <span>· {sandboxEntry.wpm} WPM</span>}
                  </div>
                )}
              </div>

              {sandboxEntry &&
                sandboxEntry.usedAiCleanup &&
                sandboxEntry.rawText !== sandboxEntry.cleanedText && (
                  <div className="onda-diff-well space-y-1 text-[12.5px]">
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
      </div>

      {/* Pinned Architectural Footer Navigation */}
      <footer
        className="w-full shrink-0 px-8 py-4 onda-hairline-t"
        style={{ background: "var(--bg-canvas)" }}
      >
        <div className="max-w-[740px] w-full mx-auto flex items-center justify-between">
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
              Überspringen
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
              <span>Einrichtung abschließen</span>
              <Check size={14} strokeWidth={1.75} />
            </button>
          )}
        </div>
        </div>
      </footer>
    </div>
  );
}
