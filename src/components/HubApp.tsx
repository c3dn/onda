import { useMemo, useState } from "react";
import {
  Activity,
  AlertTriangle,
  ArrowUpCircle,
  BookA,
  Check,
  Copy,
  Cpu,
  Download,
  ExternalLink,
  Loader2,
  Mic,
  Moon,
  Plus,
  RefreshCw,
  RotateCcw,
  Settings,
  Sparkles,
  Square,
  Sun,
  Trash2,
  Zap,
} from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type {
  CleanupLevel,
  CleanupProvider,
  DictationEntry,
  DictationLanguage,
  DictionaryTerm,
  DownloadProgress,
  EngineStatus,
  GpuBackend,
  HardwareInfo,
  HotkeyMode,
  ModelSpec,
  OndaConfig,
  SnippetItem,
  SttProvider,
  UpdateInfo,
} from "../types/onda";
import { OndaMark } from "./OndaMark";

type NavTab = "activity" | "dictionary" | "snippets" | "models" | "settings";

interface HubAppProps {
  hardware: HardwareInfo;
  config: OndaConfig;
  models: ModelSpec[];
  engineStatus: EngineStatus;
  history: DictationEntry[];
  dictionary: DictionaryTerm[];
  snippets: SnippetItem[];
  downloads: Record<string, DownloadProgress>;
  microphones: string[];
  onConfigChange: (cfg: OndaConfig) => Promise<void>;
  onRefreshAll: () => Promise<void>;
  onOpenOnboarding: () => void;
  updateInfo: UpdateInfo | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  updateError: string | null;
  onCheckForUpdates: () => Promise<void>;
  onInstallUpdate: () => Promise<void>;
}

const CLEANUP_OPTIONS: { value: CleanupLevel; label: string; desc: string }[] = [
  { value: "raw", label: "Aus", desc: "Rohtranskript 1:1" },
  { value: "light", label: "Leicht", desc: "Füllwörter & Interpunktion" },
  { value: "polished", label: "Poliert", desc: "Klarer Schreibstil" },
];

const LANG_OPTIONS: { value: DictationLanguage; label: string }[] = [
  { value: "auto", label: "Auto (DE/EN)" },
  { value: "de", label: "Deutsch" },
  { value: "en", label: "English" },
];

const OPENROUTER_PRESETS = [
  { id: "google/gemini-2.5-flash-lite", label: "google/gemini-2.5-flash-lite" },
  { id: "openai/gpt-4.1-nano", label: "openai/gpt-4.1-nano" },
  { id: "anthropic/claude-haiku-4.5", label: "anthropic/claude-haiku-4.5" },
];

const UNLOAD_OPTIONS = [
  { value: 0, label: "Aus" },
  { value: 2, label: "2 Min." },
  { value: 5, label: "5 Min." },
  { value: 15, label: "15 Min." },
];

function getTimeGreeting(): string {
  const hour = new Date().getHours();
  if (hour < 12) return "Guten Morgen";
  if (hour < 18) return "Guten Tag";
  return "Guten Abend";
}

function formatCleanupLabel(level: CleanupLevel): string {
  if (level === "polished") return "Poliert";
  if (level === "light") return "Leicht";
  return "Aus";
}

function formatRelativeTime(iso: string): string {
  const date = new Date(iso);
  const diffSec = Math.max(0, Math.floor((Date.now() - date.getTime()) / 1000));
  if (diffSec < 60) return "gerade eben";
  if (diffSec < 3600) return `vor ${Math.floor(diffSec / 60)} Min.`;
  if (diffSec < 86400) return `vor ${Math.floor(diffSec / 3600)} Std.`;
  return date.toLocaleDateString("de-DE", {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function isSameDay(iso: string): boolean {
  const d = new Date(iso);
  const now = new Date();
  return (
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate()
  );
}

export function HubApp({
  hardware,
  config,
  models,
  engineStatus,
  history,
  dictionary,
  snippets,
  downloads,
  microphones,
  onConfigChange,
  onRefreshAll,
  onOpenOnboarding,
  updateInfo,
  checkingUpdate,
  installingUpdate,
  updateError,
  onCheckForUpdates,
  onInstallUpdate,
}: HubAppProps) {
  const [tab, setTab] = useState<NavTab>("activity");
  const [selectedEntryId, setSelectedEntryId] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [isRecording, setIsRecording] = useState(false);

  // Dictionary form
  const [newTerm, setNewTerm] = useState("");
  const [newHint, setNewHint] = useState("");

  // Snippet form
  const [newTrigger, setNewTrigger] = useState("");
  const [newReplacement, setNewReplacement] = useState("");

  // Model download / restart busy state
  const [busyModelId, setBusyModelId] = useState<string | null>(null);
  const [restarting, setRestarting] = useState(false);

  // Provider connection tests
  const [testingOr, setTestingOr] = useState(false);
  const [orTestResult, setOrTestResult] = useState<{ ok: boolean; msg: string } | null>(null);
  const [testingGroq, setTestingGroq] = useState(false);
  const [groqTestResult, setGroqTestResult] = useState<{ ok: boolean; msg: string } | null>(null);

  const sttProvider: SttProvider = config.sttProvider ?? "local";
  const cleanupProvider: CleanupProvider =
    config.cleanupProvider ?? (config.enableAiCleanup ? "local" : "instant");
  const openrouterModel = config.openrouterModel || OPENROUTER_PRESETS[0].id;
  const openrouterApiKey = config.openrouterApiKey ?? "";
  const groqApiKey = config.groqApiKey ?? "";
  const idleUnloadMinutes = config.idleUnloadMinutes ?? 5;
  const streamingEnabled = config.streamingEnabled ?? true;

  const isCustomOpenRouterModel = !OPENROUTER_PRESETS.some((p) => p.id === openrouterModel);
  const [customModelMode, setCustomModelMode] = useState<boolean>(isCustomOpenRouterModel);

  const stats = useMemo(() => {
    const countWords = (text: string) => text.trim().split(/\s+/).filter(Boolean).length;
    const todayEntries = history.filter((h) => isSameDay(h.createdAt));
    const todayWords = todayEntries.reduce((acc, h) => acc + countWords(h.appliedText), 0);
    const totalWords = history.reduce((acc, h) => acc + countWords(h.appliedText), 0);
    const avgMs =
      history.length > 0
        ? Math.round(history.reduce((acc, h) => acc + h.totalMs, 0) / history.length)
        : 0;
    return {
      count: history.length,
      todayWords,
      totalWords,
      avgMs,
    };
  }, [history]);

  const activeEntryId =
    selectedEntryId && history.some((h) => h.id === selectedEntryId)
      ? selectedEntryId
      : (history[0]?.id ?? null);

  const handleCopy = async (id: string, text: string) => {
    await ondaApi.copyText(text);
    setCopiedId(id);
    setTimeout(() => setCopiedId((curr) => (curr === id ? null : curr)), 1400);
  };

  const handleUndoAi = async (id: string) => {
    await ondaApi.toggleUndoAiEdit(id);
    await onRefreshAll();
  };

  const handleDeleteHistory = async (id: string) => {
    await ondaApi.deleteHistoryEntry(id);
    await onRefreshAll();
  };

  const handleToggleQuickDictation = async () => {
    if (isRecording) {
      setIsRecording(false);
      await ondaApi.stopDictation().catch(() => {});
      await onRefreshAll();
    } else {
      setIsRecording(true);
      await ondaApi.startDictation().catch(() => setIsRecording(false));
    }
  };

  const handleAddTerm = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newTerm.trim()) return;
    await ondaApi.addDictionaryTerm(newTerm.trim(), newHint.trim());
    setNewTerm("");
    setNewHint("");
    await onRefreshAll();
  };

  const handleAddSnippet = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newTrigger.trim() || !newReplacement.trim()) return;
    await ondaApi.addSnippet(newTrigger.trim(), newReplacement.trim());
    setNewTrigger("");
    setNewReplacement("");
    await onRefreshAll();
  };

  const handleDownloadModel = async (id: string) => {
    setBusyModelId(id);
    try {
      await ondaApi.downloadModel(id);
      await onRefreshAll();
    } finally {
      setBusyModelId(null);
    }
  };

  const handleActivateModel = async (model: ModelSpec) => {
    if (model.kind === "stt") {
      await onConfigChange({ ...config, sttProvider: "local", selectedSttModel: model.id });
    } else {
      await onConfigChange({
        ...config,
        cleanupProvider: "local",
        selectedLlmModel: model.id,
        enableAiCleanup: true,
      });
    }
  };

  const handleRemoveModel = async (id: string) => {
    await ondaApi.removeModel(id);
    await onRefreshAll();
  };

  const handleRestartEngines = async () => {
    setRestarting(true);
    try {
      await ondaApi.restartEngines();
      await onRefreshAll();
    } finally {
      setRestarting(false);
    }
  };

  const handleTestOpenRouter = async () => {
    if (!openrouterApiKey.trim()) {
      setOrTestResult({ ok: false, msg: "API-Key fehlt" });
      return;
    }
    setTestingOr(true);
    setOrTestResult(null);
    try {
      const msg = await ondaApi.testProviderConnection(
        "openrouter",
        openrouterApiKey.trim(),
        openrouterModel,
      );
      setOrTestResult({ ok: true, msg: msg || "Verbunden" });
    } catch (err) {
      setOrTestResult({ ok: false, msg: String(err) });
    } finally {
      setTestingOr(false);
    }
  };

  const handleTestGroq = async () => {
    if (!groqApiKey.trim()) {
      setGroqTestResult({ ok: false, msg: "API-Key fehlt" });
      return;
    }
    setTestingGroq(true);
    setGroqTestResult(null);
    try {
      const msg = await ondaApi.testProviderConnection("groq", groqApiKey.trim());
      setGroqTestResult({ ok: true, msg: msg || "Verbunden" });
    } catch (err) {
      setGroqTestResult({ ok: false, msg: String(err) });
    } finally {
      setTestingGroq(false);
    }
  };

  const navItems: { id: NavTab; label: string; icon: React.ReactNode; count?: number }[] = [
    { id: "activity", label: "Verlauf", icon: <Activity size={15} strokeWidth={1.75} /> },
    {
      id: "dictionary",
      label: "Wörterbuch",
      icon: <BookA size={15} strokeWidth={1.75} />,
      count: dictionary.length,
    },
    {
      id: "snippets",
      label: "Snippets",
      icon: <Zap size={15} strokeWidth={1.75} />,
      count: snippets.length,
    },
    { id: "models", label: "Modelle & Engine", icon: <Cpu size={15} strokeWidth={1.75} /> },
    { id: "settings", label: "Einstellungen", icon: <Settings size={15} strokeWidth={1.75} /> },
  ];

  const sttReady = sttProvider === "groq" ? Boolean(groqApiKey.trim()) : engineStatus.whisperRunning;
  const cleanupReady =
    cleanupProvider === "instant"
      ? true
      : cleanupProvider === "openrouter"
        ? Boolean(openrouterApiKey.trim())
        : engineStatus.llamaRunning;
  const enginesHealthy = sttReady && cleanupReady;

  const providerShortLabel =
    sttProvider === "groq"
      ? "Groq · OpenRouter"
      : cleanupProvider === "openrouter"
        ? `Hybrid · ${config.gpuBackend.toUpperCase()}`
        : cleanupProvider === "instant"
          ? `Instant · ${config.gpuBackend.toUpperCase()}`
          : `Lokal · ${config.gpuBackend.toUpperCase()}`;

  return (
    <div className="h-screen w-screen flex overflow-hidden" style={{ background: "var(--bg-canvas)" }}>
      {/* Featherweight 214px Left Rail — flat on canvas, hairline right seam */}
      <aside
        className="w-[214px] shrink-0 h-full flex flex-col justify-between px-3.5 py-5"
        style={{
          background: "var(--bg-canvas)",
          borderRight: "1px solid var(--border-hairline)",
        }}
      >
        <div className="space-y-7">
          {/* Brand Row */}
          <div className="flex items-center justify-between px-2">
            <div className="flex items-center gap-2.5">
              <OndaMark size={24} />
              <span className="text-[14.5px] font-medium tracking-tight">Onda</span>
            </div>
            <button
              type="button"
              onClick={() =>
                onConfigChange({
                  ...config,
                  theme: config.theme === "dark" ? "light" : "dark",
                })
              }
              title="Farbschema wechseln"
              aria-label="Farbschema wechseln"
              className="w-7 h-7 rounded-full flex items-center justify-center border-0 cursor-pointer transition-colors hover:bg-[var(--bg-raised)]"
              style={{ background: "transparent", color: "var(--ink-tertiary)" }}
            >
              {config.theme === "dark" ? (
                <Sun size={14} strokeWidth={1.75} />
              ) : (
                <Moon size={14} strokeWidth={1.75} />
              )}
            </button>
          </div>

          {/* Primary Navigation */}
          <nav className="space-y-0.5" aria-label="Hauptnavigation">
            {navItems.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setTab(item.id)}
                  className="w-full flex items-center justify-between px-2.5 h-9 rounded-lg text-[13px] font-medium border-0 cursor-pointer transition-colors"
                  style={{
                    background: active ? "var(--bg-surface)" : "transparent",
                    color: active ? "var(--ink-primary)" : "var(--ink-secondary)",
                  }}
                >
                  <span className="flex items-center gap-2.5">
                    <span style={{ color: active ? "var(--ink-primary)" : "var(--ink-tertiary)" }}>
                      {item.icon}
                    </span>
                    <span>{item.label}</span>
                  </span>
                  {typeof item.count === "number" && item.count > 0 && (
                    <span className="text-[11px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                      {item.count}
                    </span>
                  )}
                </button>
              );
            })}
          </nav>
        </div>

        {/* Quiet Unboxed Bottom Hardware/Provider Status */}
        <div className="space-y-3">
          {updateInfo?.updateAvailable && (
            <button
              type="button"
              onClick={() => setTab("settings")}
              className="w-full flex items-center gap-2 px-2.5 py-1.5 rounded-full text-[11.5px] font-medium border-0 cursor-pointer transition-colors"
              style={{
                background: "var(--accent-soft)",
                color: "var(--accent)",
              }}
              title="Update-Details in den Einstellungen anzeigen"
            >
              <ArrowUpCircle size={13} strokeWidth={1.75} className="shrink-0" />
              <span className="truncate">
                Update <span className="font-mono-num">v{updateInfo.latestVersion}</span> verfügbar
              </span>
            </button>
          )}

          <div className="pt-4 px-2 onda-hairline-t space-y-2">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                <span
                  className={`w-1.5 h-1.5 rounded-full shrink-0 ${isRecording ? "live-dot-pulse" : ""}`}
                  style={{
                    background: isRecording
                      ? "var(--signal-live)"
                      : enginesHealthy
                        ? "var(--signal-ok)"
                        : "var(--accent)",
                  }}
                />
                <span className="text-[12px] truncate" style={{ color: "var(--ink-secondary)" }}>
                  {isRecording ? "Hört zu…" : providerShortLabel}
                </span>
              </div>
              <span className="onda-kbd">{config.hotkey}</span>
            </div>
            <div className="text-[11.5px] truncate" style={{ color: "var(--ink-tertiary)" }}>
              {sttProvider === "groq" ? "0 MB VRAM · Cloud" : hardware.gpuName}
            </div>
          </div>
        </div>
      </aside>

      {/* Main Content Canvas */}
      <main className="flex-1 h-full overflow-y-auto px-10 py-8">
        <div className="max-w-[740px] mx-auto">
          {/* TAB: VERLAUF (FLOW STREAM) */}
          {tab === "activity" && (
            <div className="space-y-7">
              <header className="flex flex-wrap items-end justify-between gap-5 pb-6 onda-hairline-b">
                <div className="space-y-1.5">
                  <h1 className="font-editorial text-[38px] leading-[1.06] m-0">
                    {getTimeGreeting()}
                  </h1>
                  <p className="text-[13px] m-0" style={{ color: "var(--ink-secondary)" }}>
                    {stats.count > 0 ? (
                      <>
                        <span className="font-mono-num" style={{ color: "var(--ink-primary)" }}>
                          {(stats.todayWords > 0 ? stats.todayWords : stats.totalWords).toLocaleString("de-DE")}
                        </span>{" "}
                        {stats.todayWords > 0 ? "Wörter heute" : "Wörter gesamt"}
                        <span className="mx-2" style={{ color: "var(--ink-tertiary)" }}>
                          ·
                        </span>
                        <span className="font-mono-num">Ø {stats.avgMs} ms</span>
                      </>
                    ) : (
                      <span>Bereit für dein nächstes Diktat.</span>
                    )}
                  </p>
                </div>

                {/* Quick Controls: Cleanup Level, Language, Quiet Dictate Trigger */}
                <div className="flex flex-wrap items-center gap-2">
                  <div
                    className="inline-flex p-0.5 rounded-full"
                    style={{
                      background: "var(--bg-well)",
                      border: "1px solid var(--border-hairline)",
                    }}
                    role="group"
                    aria-label="KI-Bereinigungsstufe"
                  >
                    {CLEANUP_OPTIONS.map((opt) => {
                      const active = config.cleanupLevel === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          onClick={() => onConfigChange({ ...config, cleanupLevel: opt.value })}
                          title={opt.desc}
                          className="px-3 h-7 rounded-full text-[12px] font-medium border-0 cursor-pointer transition-colors"
                          style={{
                            background: active ? "var(--bg-raised)" : "transparent",
                            color: active ? "var(--ink-primary)" : "var(--ink-tertiary)",
                          }}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>

                  <select
                    value={config.language}
                    onChange={(e) =>
                      onConfigChange({
                        ...config,
                        language: e.target.value as DictationLanguage,
                      })
                    }
                    aria-label="Diktatsprache"
                    className="onda-input"
                    style={{
                      width: "auto",
                      height: "32px",
                      padding: "0 10px",
                      fontSize: "12px",
                      borderRadius: "9999px",
                    }}
                  >
                    {LANG_OPTIONS.map((l) => (
                      <option key={l.value} value={l.value}>
                        {l.label}
                      </option>
                    ))}
                  </select>

                  <button
                    type="button"
                    onClick={handleToggleQuickDictation}
                    className={`onda-btn onda-btn-sm ${isRecording ? "onda-btn-primary" : "onda-btn-secondary"}`}
                  >
                    {isRecording ? (
                      <>
                        <Square size={11} strokeWidth={2} />
                        <span>Stoppen</span>
                      </>
                    ) : (
                      <>
                        <Mic size={13} strokeWidth={1.75} />
                        <span>Diktieren</span>
                      </>
                    )}
                  </button>
                </div>
              </header>

              {/* Transcript Stream */}
              {history.length === 0 ? (
                <div className="py-16 text-center space-y-3">
                  <div
                    className="w-10 h-10 rounded-full mx-auto flex items-center justify-center"
                    style={{ background: "var(--bg-surface)", border: "1px solid var(--border-hairline)" }}
                  >
                    <Mic size={17} strokeWidth={1.75} style={{ color: "var(--ink-secondary)" }} />
                  </div>
                  <div className="text-[15px] font-medium">Noch keine Diktate</div>
                  <p
                    className="text-[13.5px] max-w-[44ch] mx-auto leading-relaxed m-0"
                    style={{ color: "var(--ink-secondary)" }}
                  >
                    Drücke überall <span className="onda-kbd mx-1">{config.hotkey}</span> und sprich frei. Onda transkribiert und fügt den Text direkt an der Cursor-Position ein.
                  </p>
                </div>
              ) : (
                <div>
                  {history.map((entry) => {
                    const isLifted = entry.id === activeEntryId;
                    const hasDiff =
                      entry.usedAiCleanup &&
                      entry.rawText.trim() !== entry.cleanedText.trim();
                    const providerTag = entry.cleanupProviderLabel ?? entry.sttProviderLabel;

                    return (
                      <article
                        key={entry.id}
                        onClick={() => setSelectedEntryId(entry.id)}
                        className={`transition-colors cursor-pointer ${
                          isLifted
                            ? "onda-row-lifted px-5 py-4 my-2"
                            : "px-2 py-4 onda-hairline-b hover:bg-[var(--bg-surface)]/50"
                        }`}
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2 mb-2.5">
                          <div
                            className="flex flex-wrap items-center gap-2 text-[12px]"
                            style={{ color: "var(--ink-tertiary)" }}
                          >
                            <span>{formatRelativeTime(entry.createdAt)}</span>
                            <span>·</span>
                            <span className="font-mono-num">{entry.totalMs} ms</span>
                            {entry.usedAiCleanup && (
                              <span
                                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-medium"
                                style={{
                                  background: entry.revertedToRaw
                                    ? "var(--bg-raised)"
                                    : "var(--accent-soft)",
                                  color: entry.revertedToRaw
                                    ? "var(--ink-secondary)"
                                    : "var(--accent)",
                                }}
                              >
                                <Sparkles size={10} strokeWidth={1.75} />
                                {entry.revertedToRaw
                                  ? "Rohtext"
                                  : `KI · ${formatCleanupLabel(entry.cleanupLevel)}`}
                              </span>
                            )}
                            {providerTag && (
                              <span className="text-[11px]" style={{ color: "var(--ink-tertiary)" }}>
                                {providerTag}
                              </span>
                            )}
                          </div>

                          <div
                            className="flex items-center gap-1"
                            onClick={(e) => e.stopPropagation()}
                          >
                            {hasDiff && (
                              <button
                                type="button"
                                onClick={() => handleUndoAi(entry.id)}
                                className="onda-btn onda-btn-ghost onda-btn-sm"
                                title="Zwischen KI-Bereinigung und Rohtranskript wechseln"
                              >
                                <RotateCcw size={12} strokeWidth={1.75} />
                                <span>
                                  {entry.revertedToRaw ? "KI anwenden" : "KI rückgängig"}
                                </span>
                              </button>
                            )}
                            <button
                              type="button"
                              onClick={() => handleCopy(entry.id, entry.appliedText)}
                              className="onda-btn onda-btn-ghost onda-btn-sm"
                            >
                              {copiedId === entry.id ? (
                                <>
                                  <Check
                                    size={12}
                                    strokeWidth={1.75}
                                    style={{ color: "var(--signal-ok)" }}
                                  />
                                  <span>Kopiert</span>
                                </>
                              ) : (
                                <>
                                  <Copy size={12} strokeWidth={1.75} />
                                  <span>Kopieren</span>
                                </>
                              )}
                            </button>
                            <button
                              type="button"
                              onClick={() => handleDeleteHistory(entry.id)}
                              className="onda-btn onda-btn-ghost"
                              style={{ height: "30px", width: "30px", padding: 0 }}
                              aria-label="Eintrag löschen"
                              title="Löschen"
                            >
                              <Trash2 size={12.5} strokeWidth={1.75} />
                            </button>
                          </div>
                        </div>

                        <p className="text-[14.5px] leading-[1.55] max-w-[70ch] m-0 selectable whitespace-pre-wrap">
                          {entry.appliedText}
                        </p>

                        {isLifted && hasDiff && (
                          <div className="mt-3.5 pt-3 onda-hairline-t space-y-1">
                            <div
                              className="flex items-center justify-between text-[11.5px]"
                              style={{ color: "var(--ink-tertiary)" }}
                            >
                              <span>
                                {entry.revertedToRaw ? "Bereinigte Version" : "Rohtranskript"}
                              </span>
                              <span className="font-mono-num">
                                STT {entry.sttMs} ms · Cleanup {entry.llmMs} ms
                              </span>
                            </div>
                            <p
                              className="text-[12.5px] leading-relaxed max-w-[70ch] m-0 selectable"
                              style={{ color: "var(--ink-tertiary)" }}
                            >
                              {entry.revertedToRaw ? entry.cleanedText : entry.rawText}
                            </p>
                          </div>
                        )}
                      </article>
                    );
                  })}
                </div>
              )}

              {/* Quiet Whisper Hotkey Footer */}
              <footer
                className="pt-4 text-[12px] flex items-center justify-between"
                style={{ color: "var(--ink-tertiary)" }}
              >
                <span>
                  Halte <span className="onda-kbd mx-1">{config.hotkey}</span> zum Sprechen oder tippe 2× für Hands-Free.
                </span>
                <span className="font-mono-num">
                  {config.hotkeyMode === "smart"
                    ? "Smart · Halten + 2×"
                    : config.hotkeyMode === "pushToTalk"
                      ? "Push-to-Talk"
                      : "Toggle"}
                </span>
              </footer>
            </div>
          )}

          {/* TAB: WÖRTERBUCH */}
          {tab === "dictionary" && (
            <div className="space-y-7">
              <header className="pb-5 onda-hairline-b space-y-1.5">
                <h1 className="font-editorial text-[36px] leading-[1.08] m-0">Wörterbuch</h1>
                <p className="text-[13.5px] m-0 max-w-[62ch]" style={{ color: "var(--ink-secondary)" }}>
                  Namen, Marken und Fachbegriffe werden automatisch an Spracherkennung und Bereinigung übergeben.
                </p>
              </header>

              <form
                onSubmit={handleAddTerm}
                className="onda-well p-3 flex flex-wrap sm:flex-nowrap items-center gap-2.5"
              >
                <input
                  value={newTerm}
                  onChange={(e) => setNewTerm(e.target.value)}
                  placeholder="Begriff (z. B. Nyxta, Kubernetes, CUDA)"
                  className="onda-input flex-1"
                />
                <input
                  value={newHint}
                  onChange={(e) => setNewHint(e.target.value)}
                  placeholder="Kontext optional (z. B. Produktname)"
                  className="onda-input flex-1"
                />
                <button type="submit" className="onda-btn onda-btn-primary shrink-0">
                  <Plus size={14} strokeWidth={1.75} />
                  <span>Hinzufügen</span>
                </button>
              </form>

              {dictionary.length === 0 ? (
                <p className="text-[13.5px] py-8 text-center m-0" style={{ color: "var(--ink-tertiary)" }}>
                  Noch keine eigenen Begriffe hinterlegt.
                </p>
              ) : (
                <div className="onda-hairline-t">
                  {dictionary.map((item) => (
                    <div
                      key={item.id}
                      className="py-3.5 px-1 onda-hairline-b flex items-center justify-between gap-4"
                    >
                      <div className="min-w-0">
                        <div className="text-[14px] font-medium">{item.term}</div>
                        {item.hint && (
                          <div className="text-[12.5px] mt-0.5" style={{ color: "var(--ink-secondary)" }}>
                            {item.hint}
                          </div>
                        )}
                      </div>
                      <button
                        type="button"
                        onClick={async () => {
                          await ondaApi.deleteDictionaryTerm(item.id);
                          await onRefreshAll();
                        }}
                        className="onda-btn onda-btn-ghost shrink-0"
                        style={{ height: "30px", width: "30px", padding: 0 }}
                        aria-label={`${item.term} entfernen`}
                        title="Entfernen"
                      >
                        <Trash2 size={13} strokeWidth={1.75} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* TAB: SNIPPETS */}
          {tab === "snippets" && (
            <div className="space-y-7">
              <header className="pb-5 onda-hairline-b space-y-1.5">
                <h1 className="font-editorial text-[36px] leading-[1.08] m-0">Snippets</h1>
                <p className="text-[13.5px] m-0 max-w-[62ch]" style={{ color: "var(--ink-secondary)" }}>
                  Sprich ein kurzes Triggerwort und Onda setzt den vollständigen Textbaustein ein.
                </p>
              </header>

              <form onSubmit={handleAddSnippet} className="onda-well p-4 space-y-3">
                <input
                  value={newTrigger}
                  onChange={(e) => setNewTrigger(e.target.value)}
                  placeholder="Gesprochener Trigger (z. B. mein calendly)"
                  className="onda-input"
                />
                <textarea
                  value={newReplacement}
                  onChange={(e) => setNewReplacement(e.target.value)}
                  rows={3}
                  placeholder="Textbaustein, der stattdessen eingefügt wird…"
                  className="onda-input resize-none"
                />
                <div className="flex justify-end">
                  <button type="submit" className="onda-btn onda-btn-primary">
                    <Plus size={14} strokeWidth={1.75} />
                    <span>Snippet speichern</span>
                  </button>
                </div>
              </form>

              {snippets.length === 0 ? (
                <p className="text-[13.5px] py-8 text-center m-0" style={{ color: "var(--ink-tertiary)" }}>
                  Noch keine Sprach-Snippets angelegt.
                </p>
              ) : (
                <div className="onda-hairline-t">
                  {snippets.map((s) => (
                    <div
                      key={s.id}
                      className="py-4 px-1 onda-hairline-b flex items-start justify-between gap-4"
                    >
                      <div className="space-y-1.5 min-w-0">
                        <span
                          className="inline-block px-2 py-0.5 rounded-full text-[11.5px] font-medium"
                          style={{ background: "var(--accent-soft)", color: "var(--accent)" }}
                        >
                          „{s.trigger}“
                        </span>
                        <p
                          className="text-[13.5px] leading-relaxed max-w-[68ch] m-0 whitespace-pre-wrap selectable"
                          style={{ color: "var(--ink-secondary)" }}
                        >
                          {s.replacement}
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={async () => {
                          await ondaApi.deleteSnippet(s.id);
                          await onRefreshAll();
                        }}
                        className="onda-btn onda-btn-ghost shrink-0"
                        style={{ height: "30px", width: "30px", padding: 0 }}
                        aria-label={`Snippet ${s.trigger} löschen`}
                        title="Löschen"
                      >
                        <Trash2 size={13} strokeWidth={1.75} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* TAB: MODELLE & ENGINE */}
          {tab === "models" && (
            <div className="space-y-7">
              <header className="flex flex-wrap items-end justify-between gap-4 pb-5 onda-hairline-b">
                <div className="space-y-1.5">
                  <h1 className="font-editorial text-[36px] leading-[1.08] m-0">
                    Modelle & Engine
                  </h1>
                  <p className="text-[13px] m-0 font-mono-num" style={{ color: "var(--ink-secondary)" }}>
                    {hardware.summaryBadge}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={handleRestartEngines}
                  disabled={restarting}
                  className="onda-btn onda-btn-secondary onda-btn-sm"
                >
                  <RefreshCw
                    size={13}
                    strokeWidth={1.75}
                    className={restarting ? "animate-spin" : ""}
                  />
                  <span>Engines neu starten</span>
                </button>
              </header>

              {/* Quiet Single Inline Engine Telemetry Strip */}
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-6 py-4 onda-hairline-b">
                <div className="space-y-1">
                  <div className="flex items-center gap-2 text-[12.5px]" style={{ color: "var(--ink-secondary)" }}>
                    <span
                      className="w-1.5 h-1.5 rounded-full"
                      style={{
                        background:
                          sttProvider === "groq"
                            ? groqApiKey.trim()
                              ? "var(--signal-ok)"
                              : "var(--accent)"
                            : engineStatus.whisperRunning
                              ? "var(--signal-ok)"
                              : "var(--ink-tertiary)",
                      }}
                    />
                    <span>Whisper-Server</span>
                  </div>
                  <div className="text-[13px] font-medium">
                    {sttProvider === "groq"
                      ? "Groq Cloud"
                      : engineStatus.whisperRunning
                        ? `Aktiv · :${engineStatus.whisperPort}`
                        : engineStatus.whisperInstalled
                          ? "Bereit (Standby)"
                          : "Nicht installiert"}
                  </div>
                  <div className="text-[11.5px] font-mono-num truncate" style={{ color: "var(--ink-tertiary)" }}>
                    {sttProvider === "groq" ? "whisper-large-v3-turbo" : config.selectedSttModel}
                  </div>
                </div>

                <div className="space-y-1">
                  <div className="flex items-center gap-2 text-[12.5px]" style={{ color: "var(--ink-secondary)" }}>
                    <span
                      className="w-1.5 h-1.5 rounded-full"
                      style={{
                        background: cleanupReady ? "var(--signal-ok)" : "var(--ink-tertiary)",
                      }}
                    />
                    <span>Cleanup-Engine</span>
                  </div>
                  <div className="text-[13px] font-medium">
                    {cleanupProvider === "openrouter"
                      ? "OpenRouter API"
                      : cleanupProvider === "instant"
                        ? "Rust Instant · 0 ms"
                        : engineStatus.llamaRunning
                          ? `Lokal · :${engineStatus.llamaPort}`
                          : engineStatus.llamaInstalled
                            ? "Lokal (Standby)"
                            : "Nicht installiert"}
                  </div>
                  <div className="text-[11.5px] font-mono-num truncate" style={{ color: "var(--ink-tertiary)" }}>
                    {cleanupProvider === "openrouter"
                      ? openrouterModel
                      : cleanupProvider === "instant"
                        ? "Regelbasiert, 0 MB VRAM"
                        : config.selectedLlmModel}
                  </div>
                </div>

                <div className="space-y-1">
                  <div className="flex items-center gap-2 text-[12.5px]" style={{ color: "var(--ink-secondary)" }}>
                    <span
                      className="w-1.5 h-1.5 rounded-full"
                      style={{
                        background: streamingEnabled ? "var(--accent)" : "var(--ink-tertiary)",
                      }}
                    />
                    <span>Streaming / VRAM</span>
                  </div>
                  <div className="text-[13px] font-medium">
                    {streamingEnabled ? "Streaming aktiv" : "Standard-Modus"}
                  </div>
                  <div className="text-[11.5px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                    Idle-Unload:{" "}
                    {idleUnloadMinutes > 0 ? `${idleUnloadMinutes} Min.` : "Aus"}
                  </div>
                </div>
              </div>

              {/* Hairline Model Rows */}
              <div>
                {models.map((m) => {
                  const dl = downloads[m.id];
                  const isDownloading =
                    busyModelId === m.id || (dl && dl.status === "downloading");
                  return (
                    <div key={m.id} className="py-4 onda-hairline-b space-y-2.5">
                      <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1 min-w-0">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="text-[14px] font-medium">{m.name}</span>
                            <span
                              className="text-[11px] font-mono-num px-1.5 py-0.5 rounded"
                              style={{
                                background: "var(--bg-surface)",
                                color: "var(--ink-tertiary)",
                              }}
                            >
                              {m.kind === "stt" ? "STT" : "LLM"}
                            </span>
                            {m.isActive && (
                              <span
                                className="text-[11px] font-medium px-2 py-0.5 rounded-full"
                                style={{
                                  background: "var(--accent-soft)",
                                  color: "var(--accent)",
                                }}
                              >
                                Aktiv
                              </span>
                            )}
                          </div>
                          <p className="text-[13px] m-0 max-w-[60ch]" style={{ color: "var(--ink-secondary)" }}>
                            {m.description}
                          </p>
                          <div className="text-[11.5px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                            {m.sizeMb >= 1024
                              ? `${(m.sizeMb / 1024).toFixed(2)} GB`
                              : `${m.sizeMb} MB`}{" "}
                            · ab {m.minVramGb} GB VRAM/RAM
                          </div>
                        </div>

                        <div className="flex items-center gap-2 shrink-0">
                          {m.isInstalled ? (
                            <>
                              {!m.isActive && (
                                <button
                                  type="button"
                                  onClick={() => handleActivateModel(m)}
                                  className="onda-btn onda-btn-secondary onda-btn-sm"
                                >
                                  Aktivieren
                                </button>
                              )}
                              <button
                                type="button"
                                onClick={() => handleRemoveModel(m.id)}
                                className="onda-btn onda-btn-ghost"
                                style={{ height: "30px", width: "30px", padding: 0 }}
                                aria-label={`${m.name} löschen`}
                                title="Modell löschen"
                              >
                                <Trash2 size={13.5} strokeWidth={1.75} />
                              </button>
                            </>
                          ) : (
                            <button
                              type="button"
                              onClick={() => handleDownloadModel(m.id)}
                              disabled={Boolean(isDownloading)}
                              className="onda-btn onda-btn-primary onda-btn-sm"
                            >
                              <Download size={13} strokeWidth={1.75} />
                              <span>{isDownloading ? "Lädt…" : "Laden"}</span>
                            </button>
                          )}
                        </div>
                      </div>

                      {dl && dl.status === "downloading" && (
                        <div className="space-y-1.5 pt-1">
                          <div
                            className="flex justify-between text-[11.5px] font-mono-num"
                            style={{ color: "var(--ink-secondary)" }}
                          >
                            <span>{dl.percent.toFixed(0)} %</span>
                            <span>{dl.speedMbS.toFixed(1)} MB/s</span>
                          </div>
                          <div
                            className="h-1 rounded-full overflow-hidden"
                            style={{ background: "var(--bg-raised)" }}
                          >
                            <div
                              className="h-full rounded-full transition-all duration-150"
                              style={{ width: `${dl.percent}%`, background: "var(--accent)" }}
                            />
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* TAB: EINSTELLUNGEN */}
          {tab === "settings" && (
            <div className="space-y-8">
              <header className="pb-5 onda-hairline-b space-y-1.5">
                <h1 className="font-editorial text-[36px] leading-[1.08] m-0">Einstellungen</h1>
                <p className="text-[13.5px] m-0" style={{ color: "var(--ink-secondary)" }}>
                  Steuere Speed-Provider, Hotkey, Mikrofon und Systemverhalten.
                </p>
              </header>

              {/* Section: Speed & Provider */}
              <section className="space-y-2">
                <h2 className="text-[14px] font-medium m-0 pb-2">Speed & Provider</h2>
                <div className="onda-hairline-t">
                  <SettingRow
                    title="Spracherkennung (STT)"
                    description="Lokal auf deiner GPU oder über Groq Cloud ohne VRAM-Verbrauch."
                  >
                    <select
                      value={sttProvider}
                      onChange={(e) =>
                        onConfigChange({
                          ...config,
                          sttProvider: e.target.value as SttProvider,
                        })
                      }
                      className="onda-input"
                      style={{ width: "220px" }}
                    >
                      <option value="local">Lokal (Whisper.cpp)</option>
                      <option value="groq">Groq Cloud (0 MB VRAM)</option>
                    </select>
                  </SettingRow>

                  {sttProvider === "groq" && (
                    <div className="py-4 onda-hairline-b space-y-2.5">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <div className="text-[13.5px] font-medium">Groq API-Key</div>
                          <div className="text-[12px]" style={{ color: "var(--ink-secondary)" }}>
                            Für whisper-large-v3-turbo über die Groq Audio API.
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={handleTestGroq}
                          disabled={testingGroq}
                          className="onda-btn onda-btn-secondary onda-btn-sm"
                        >
                          {testingGroq ? (
                            <Loader2 size={12.5} strokeWidth={1.75} className="animate-spin" />
                          ) : (
                            <Zap size={12.5} strokeWidth={1.75} />
                          )}
                          <span>Verbindung testen</span>
                        </button>
                      </div>
                      <input
                        type="password"
                        value={groqApiKey}
                        onChange={(e) => {
                          setGroqTestResult(null);
                          onConfigChange({ ...config, groqApiKey: e.target.value });
                        }}
                        placeholder="gsk_…"
                        className="onda-input"
                        autoComplete="off"
                      />
                      {groqTestResult && (
                        <div
                          className="text-[12px] flex items-center gap-1.5"
                          style={{
                            color: groqTestResult.ok ? "var(--signal-ok)" : "var(--signal-live)",
                          }}
                        >
                          {groqTestResult.ok ? (
                            <Check size={13} strokeWidth={1.75} />
                          ) : (
                            <AlertTriangle size={13} strokeWidth={1.75} />
                          )}
                          <span>{groqTestResult.msg}</span>
                        </div>
                      )}
                    </div>
                  )}

                  <SettingRow
                    title="KI-Bereinigung (Cleanup)"
                    description="OpenRouter für geringste Latenz, lokales Qwen3 oder 0-ms Rust Instant."
                  >
                    <select
                      value={cleanupProvider}
                      onChange={(e) => {
                        const nextProvider = e.target.value as CleanupProvider;
                        onConfigChange({
                          ...config,
                          cleanupProvider: nextProvider,
                          enableAiCleanup: nextProvider !== "instant" || config.cleanupLevel !== "raw",
                        });
                      }}
                      className="onda-input"
                      style={{ width: "220px" }}
                    >
                      <option value="openrouter">OpenRouter (Schnell)</option>
                      <option value="local">Lokal (Qwen3 · Zero-Cloud)</option>
                      <option value="instant">Rust Instant (0 ms)</option>
                    </select>
                  </SettingRow>

                  {cleanupProvider === "openrouter" && (
                    <div className="py-4 onda-hairline-b space-y-3">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <div className="text-[13.5px] font-medium">OpenRouter API & Modell</div>
                          <div className="text-[12px]" style={{ color: "var(--ink-secondary)" }}>
                            Bereinigt Füllwörter, Selbstkorrekturen und Zeichensetzung in ~150 ms.
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={handleTestOpenRouter}
                          disabled={testingOr}
                          className="onda-btn onda-btn-secondary onda-btn-sm"
                        >
                          {testingOr ? (
                            <Loader2 size={12.5} strokeWidth={1.75} className="animate-spin" />
                          ) : (
                            <Zap size={12.5} strokeWidth={1.75} />
                          )}
                          <span>Verbindung testen</span>
                        </button>
                      </div>

                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                        <input
                          type="password"
                          value={openrouterApiKey}
                          onChange={(e) => {
                            setOrTestResult(null);
                            onConfigChange({ ...config, openrouterApiKey: e.target.value });
                          }}
                          placeholder="sk-or-v1-…"
                          className="onda-input"
                          autoComplete="off"
                        />
                        <select
                          value={customModelMode ? "__custom__" : openrouterModel}
                          onChange={(e) => {
                            setOrTestResult(null);
                            if (e.target.value === "__custom__") {
                              setCustomModelMode(true);
                            } else {
                              setCustomModelMode(false);
                              onConfigChange({ ...config, openrouterModel: e.target.value });
                            }
                          }}
                          className="onda-input"
                          aria-label="OpenRouter Modell"
                        >
                          {OPENROUTER_PRESETS.map((p) => (
                            <option key={p.id} value={p.id}>
                              {p.label}
                            </option>
                          ))}
                          <option value="__custom__">Benutzerdefiniertes Modell…</option>
                        </select>
                      </div>

                      {customModelMode && (
                        <input
                          value={openrouterModel}
                          onChange={(e) => {
                            setOrTestResult(null);
                            onConfigChange({ ...config, openrouterModel: e.target.value });
                          }}
                          placeholder="z. B. meta-llama/llama-4-scout"
                          className="onda-input font-mono-num"
                        />
                      )}

                      {orTestResult && (
                        <div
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
                        </div>
                      )}
                    </div>
                  )}

                  <SettingRow
                    title="Streaming-Verarbeitung"
                    description="Startet die Verarbeitung noch während langer Diktate für niedrigere gefühlte Latenz."
                  >
                    <Toggle
                      checked={streamingEnabled}
                      onChange={(v) => onConfigChange({ ...config, streamingEnabled: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="VRAM Idle Auto-Unload"
                    description="Gibt lokalen Grafikspeicher automatisch frei, wenn Onda nicht genutzt wird."
                  >
                    <select
                      value={idleUnloadMinutes}
                      onChange={(e) =>
                        onConfigChange({
                          ...config,
                          idleUnloadMinutes: Number(e.target.value),
                        })
                      }
                      className="onda-input"
                      style={{ width: "160px" }}
                    >
                      {UNLOAD_OPTIONS.map((opt) => (
                        <option key={opt.value} value={opt.value}>
                          {opt.label}
                        </option>
                      ))}
                    </select>
                  </SettingRow>
                </div>
              </section>

              {/* Section: Eingabe & System */}
              <section className="space-y-2">
                <h2 className="text-[14px] font-medium m-0 pb-2">Eingabe & System</h2>
                <div className="onda-hairline-t">
                  <SettingRow
                    title="Globaler Diktier-Hotkey"
                    description="Systemweite Tastenkombination für alle Apps."
                  >
                    <select
                      value={config.hotkey}
                      onChange={(e) => onConfigChange({ ...config, hotkey: e.target.value })}
                      className="onda-input"
                      style={{ width: "190px" }}
                    >
                      <option value="Alt+Space">Alt + Space</option>
                      <option value="Ctrl+Shift+Space">Ctrl + Shift + Space</option>
                      <option value="Alt+Shift+D">Alt + Shift + D</option>
                      <option value="F9">F9</option>
                      <option value="F8">F8</option>
                    </select>
                  </SettingRow>

                  <SettingRow
                    title="Auslösemodus"
                    description="Smart: Gedrückt halten & loslassen, oder 2× tippen für Hands-Free (1× zum Stoppen)."
                  >
                    <select
                      value={config.hotkeyMode}
                      onChange={(e) =>
                        onConfigChange({ ...config, hotkeyMode: e.target.value as HotkeyMode })
                      }
                      className="onda-input"
                      style={{ width: "220px" }}
                    >
                      <option value="smart">Smart (Halten + 2× Hands-Free)</option>
                      <option value="pushToTalk">Nur Push-to-Talk (Halten)</option>
                      <option value="toggle">Nur Toggle (Ein/Aus)</option>
                    </select>
                  </SettingRow>

                  <SettingRow title="Mikrofon" description="Bevorzugtes Eingabegerät für Aufnahmen.">
                    <select
                      value={config.microphoneName ?? ""}
                      onChange={(e) =>
                        onConfigChange({
                          ...config,
                          microphoneName: e.target.value || null,
                        })
                      }
                      className="onda-input"
                      style={{ width: "220px" }}
                    >
                      <option value="">System-Standard</option>
                      {microphones.map((m) => (
                        <option key={m} value={m}>
                          {m}
                        </option>
                      ))}
                    </select>
                  </SettingRow>

                  <SettingRow
                    title="GPU-Beschleunigung"
                    description="CUDA für NVIDIA, Vulkan für AMD/Intel, Metal für Apple Silicon."
                  >
                    <select
                      value={config.gpuBackend}
                      onChange={(e) =>
                        onConfigChange({ ...config, gpuBackend: e.target.value as GpuBackend })
                      }
                      className="onda-input"
                      style={{ width: "190px" }}
                    >
                      <option value="cuda">NVIDIA CUDA</option>
                      <option value="vulkan">Vulkan (AMD / NVIDIA)</option>
                      <option value="metal">Apple Metal (Mac)</option>
                      <option value="cpu">Nur CPU</option>
                    </select>
                  </SettingRow>

                  <SettingRow
                    title="Automatisch einfügen"
                    description="Fügt den fertigen Text direkt in das aktive Textfeld ein."
                  >
                    <Toggle
                      checked={config.autoPaste}
                      onChange={(v) => onConfigChange({ ...config, autoPaste: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Zwischenablage wiederherstellen"
                    description="Sichert deine vorherige Zwischenablage nach dem Einfügen."
                  >
                    <Toggle
                      checked={config.restoreClipboard}
                      onChange={(v) => onConfigChange({ ...config, restoreClipboard: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Sound-Feedback"
                    description="Dezenter Studio-Ton beim Starten, Hands-Free-Einrasten und Einfügen."
                  >
                    <Toggle
                      checked={config.soundFeedback ?? true}
                      onChange={(v) => onConfigChange({ ...config, soundFeedback: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Floating Pill anzeigen"
                    description="Schwebende Live-Waveform am unteren Bildschirmrand."
                  >
                    <Toggle
                      checked={config.showPill}
                      onChange={(v) => onConfigChange({ ...config, showPill: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Mit System starten"
                    description="Startet Onda beim Login automatisch im Hintergrund."
                  >
                    <Toggle
                      checked={config.launchAtLogin}
                      onChange={(v) => onConfigChange({ ...config, launchAtLogin: v })}
                    />
                  </SettingRow>

                  {/* App-Updates Hairline Row */}
                  {(() => {
                    const appUpdateDl = downloads["app-update"];
                    const isDownloadingUpdate =
                      installingUpdate ||
                      appUpdateDl?.status === "downloading" ||
                      appUpdateDl?.status === "extracting";
                    const canDirectInstall = Boolean(
                      updateInfo?.downloadUrl && updateInfo?.assetName,
                    );
                    const currentVer = updateInfo?.currentVersion ?? "0.1.0";

                    return (
                      <div className="py-4 onda-hairline-b space-y-3">
                        <div className="flex flex-wrap sm:flex-nowrap items-center justify-between gap-4">
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="text-[13.5px] font-medium">App-Updates</span>
                              <span
                                className="font-mono-num text-[11.5px]"
                                style={{ color: "var(--ink-tertiary)" }}
                              >
                                v{currentVer}
                              </span>
                              {updateInfo && (
                                <span
                                  className="text-[11px] font-medium px-2 py-0.5 rounded-full"
                                  style={{
                                    background: updateInfo.updateAvailable
                                      ? "var(--accent-soft)"
                                      : "var(--signal-ok-soft)",
                                    color: updateInfo.updateAvailable
                                      ? "var(--accent)"
                                      : "var(--signal-ok)",
                                  }}
                                >
                                  {updateInfo.updateAvailable
                                    ? `v${updateInfo.latestVersion} verfügbar`
                                    : "Aktuell"}
                                </span>
                              )}
                            </div>
                            <div
                              className="text-[12.5px] mt-0.5"
                              style={{ color: "var(--ink-secondary)" }}
                            >
                              {updateInfo?.updateAvailable
                                ? "Neue Version bereit zum Herunterladen und Installieren."
                                : "Prüfe manuell auf neue Onda-Releases."}
                            </div>
                          </div>

                          <div className="flex items-center gap-2 shrink-0">
                            <button
                              type="button"
                              onClick={onCheckForUpdates}
                              disabled={checkingUpdate || isDownloadingUpdate}
                              className="onda-btn onda-btn-secondary onda-btn-sm"
                            >
                              {checkingUpdate ? (
                                <Loader2 size={12.5} strokeWidth={1.75} className="animate-spin" />
                              ) : (
                                <RefreshCw size={12.5} strokeWidth={1.75} />
                              )}
                              <span>Nach Updates suchen</span>
                            </button>

                            {updateInfo?.updateAvailable && (
                              <button
                                type="button"
                                onClick={onInstallUpdate}
                                disabled={isDownloadingUpdate}
                                className="onda-btn onda-btn-primary onda-btn-sm"
                              >
                                {isDownloadingUpdate ? (
                                  <>
                                    <Loader2
                                      size={12.5}
                                      strokeWidth={1.75}
                                      className="animate-spin"
                                    />
                                    <span>Lädt…</span>
                                  </>
                                ) : canDirectInstall ? (
                                  <>
                                    <Download size={12.5} strokeWidth={1.75} />
                                    <span>Jetzt aktualisieren</span>
                                  </>
                                ) : (
                                  <>
                                    <ExternalLink size={12.5} strokeWidth={1.75} />
                                    <span>Release öffnen</span>
                                  </>
                                )}
                              </button>
                            )}
                          </div>
                        </div>

                        {updateInfo?.updateAvailable && updateInfo.releaseNotes.trim() && (
                          <p
                            className="text-[12px] leading-relaxed max-w-[66ch] m-0 line-clamp-3 whitespace-pre-line"
                            style={{ color: "var(--ink-tertiary)" }}
                          >
                            {updateInfo.releaseNotes.trim()}
                          </p>
                        )}

                        {appUpdateDl &&
                          (appUpdateDl.status === "downloading" ||
                            appUpdateDl.status === "extracting" ||
                            appUpdateDl.status === "done") && (
                            <div className="space-y-1.5 pt-1">
                              <div
                                className="flex items-center justify-between text-[11.5px] font-mono-num"
                                style={{ color: "var(--ink-secondary)" }}
                              >
                                <span>
                                  {appUpdateDl.status === "extracting"
                                    ? "Installiert…"
                                    : appUpdateDl.status === "done"
                                      ? "Update bereit"
                                      : `${appUpdateDl.percent.toFixed(0)} %`}
                                </span>
                                {appUpdateDl.status === "downloading" && (
                                  <span>{appUpdateDl.speedMbS.toFixed(1)} MB/s</span>
                                )}
                              </div>
                              <div
                                className="h-1 rounded-full overflow-hidden"
                                style={{ background: "var(--bg-raised)" }}
                              >
                                <div
                                  className="h-full rounded-full transition-all duration-150"
                                  style={{
                                    width: `${Math.min(100, appUpdateDl.percent)}%`,
                                    background:
                                      appUpdateDl.status === "done"
                                        ? "var(--signal-ok)"
                                        : "var(--accent)",
                                  }}
                                />
                              </div>
                            </div>
                          )}

                        {(updateError || appUpdateDl?.error) && (
                          <div
                            className="text-[12px] flex items-center gap-1.5"
                            style={{ color: "var(--signal-live)" }}
                          >
                            <AlertTriangle size={13} strokeWidth={1.75} className="shrink-0" />
                            <span>{updateError ?? appUpdateDl?.error}</span>
                          </div>
                        )}
                      </div>
                    );
                  })()}
                </div>
              </section>

              <div className="flex items-center justify-between pt-2">
                <button
                  type="button"
                  onClick={onOpenOnboarding}
                  className="onda-btn onda-btn-secondary"
                >
                  Setup-Wizard erneut öffnen
                </button>
                {history.length > 0 && (
                  <button
                    type="button"
                    onClick={async () => {
                      await ondaApi.clearHistory();
                      await onRefreshAll();
                    }}
                    className="onda-btn onda-btn-ghost"
                    style={{ color: "var(--signal-live)" }}
                  >
                    Verlauf leeren
                  </button>
                )}
              </div>
            </div>
          )}
        </div>
      </main>
    </div>
  );
}

function SettingRow({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: React.ReactNode;
}) {
  return (
    <div className="py-3.5 onda-hairline-b flex flex-wrap sm:flex-nowrap items-center justify-between gap-4">
      <div className="min-w-0">
        <div className="text-[13.5px] font-medium">{title}</div>
        <div className="text-[12.5px] mt-0.5" style={{ color: "var(--ink-secondary)" }}>
          {description}
        </div>
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

function Toggle({ checked, onChange }: { checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className="w-10 h-[22px] rounded-full p-0.5 transition-colors cursor-pointer border-0 flex items-center"
      style={{ background: checked ? "var(--accent)" : "var(--bg-raised)" }}
    >
      <span
        className="rounded-full transition-transform block"
        style={{
          width: "18px",
          height: "18px",
          background: checked ? "var(--accent-ink)" : "var(--ink-secondary)",
          transform: checked ? "translateX(18px)" : "translateX(0px)",
        }}
      />
    </button>
  );
}
