import { useMemo, useState } from "react";
import {
  Activity,
  BookA,
  Check,
  Copy,
  Cpu,
  Download,
  Mic,
  Moon,
  Plus,
  RefreshCw,
  RotateCcw,
  Settings,
  Sparkles,
  Sun,
  Trash2,
  Zap,
} from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type {
  CleanupLevel,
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

function formatRelativeTime(iso: string): string {
  const date = new Date(iso);
  const diffSec = Math.max(0, Math.floor((Date.now() - date.getTime()) / 1000));
  if (diffSec < 60) return "gerade eben";
  if (diffSec < 3600) return `vor ${Math.floor(diffSec / 60)} Min.`;
  if (diffSec < 86400) return `vor ${Math.floor(diffSec / 3600)} Std.`;
  return date.toLocaleDateString("de-DE", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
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
}: HubAppProps) {
  const [tab, setTab] = useState<NavTab>("activity");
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

  const stats = useMemo(() => {
    const words = history.reduce(
      (acc, h) => acc + h.appliedText.trim().split(/\s+/).filter(Boolean).length,
      0,
    );
    const avgMs =
      history.length > 0
        ? Math.round(history.reduce((acc, h) => acc + h.totalMs, 0) / history.length)
        : 0;
    return { count: history.length, words, avgMs };
  }, [history]);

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
    await ondaApi.addDictionaryTerm(newTerm, newHint);
    setNewTerm("");
    setNewHint("");
    await onRefreshAll();
  };

  const handleAddSnippet = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newTrigger.trim() || !newReplacement.trim()) return;
    await ondaApi.addSnippet(newTrigger, newReplacement);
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
      await onConfigChange({ ...config, selectedSttModel: model.id });
    } else {
      await onConfigChange({
        ...config,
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

  const navItems: { id: NavTab; label: string; icon: React.ReactNode; badge?: string }[] = [
    { id: "activity", label: "Verlauf", icon: <Activity size={16} /> },
    {
      id: "dictionary",
      label: "Wörterbuch",
      icon: <BookA size={16} />,
      badge: dictionary.length > 0 ? String(dictionary.length) : undefined,
    },
    {
      id: "snippets",
      label: "Snippets",
      icon: <Zap size={16} />,
      badge: snippets.length > 0 ? String(snippets.length) : undefined,
    },
    { id: "models", label: "Modelle & Engine", icon: <Cpu size={16} /> },
    { id: "settings", label: "Einstellungen", icon: <Settings size={16} /> },
  ];

  const enginesHealthy =
    engineStatus.whisperRunning && (!config.enableAiCleanup || engineStatus.llamaRunning);

  return (
    <div className="h-screen w-screen flex overflow-hidden" style={{ background: "var(--bg-canvas)" }}>
      {/* Left Rail — same canvas background, quiet hairline boundary */}
      <aside
        className="w-[228px] shrink-0 h-full flex flex-col justify-between p-4"
        style={{ borderRight: "1px solid var(--border-hairline)" }}
      >
        <div className="space-y-6">
          {/* Brand Header */}
          <div className="flex items-center justify-between px-2 pt-1">
            <div className="flex items-center gap-2.5">
              <OndaMark size={26} />
              <div>
                <div className="text-[14.5px] font-semibold tracking-tight leading-none">Onda</div>
                <div className="text-[11px] mt-1 font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                  {config.gpuBackend.toUpperCase()} · Lokal
                </div>
              </div>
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
              className="w-7 h-7 rounded-lg flex items-center justify-center border-0 cursor-pointer transition-colors"
              style={{ background: "transparent", color: "var(--ink-tertiary)" }}
            >
              {config.theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
            </button>
          </div>

          {/* Navigation */}
          <nav className="space-y-1">
            {navItems.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setTab(item.id)}
                  className="w-full flex items-center justify-between px-2.5 h-9 rounded-[9px] text-[13px] font-medium border-0 cursor-pointer transition-colors"
                  style={{
                    background: active ? "var(--bg-surface)" : "transparent",
                    color: active ? "var(--ink-primary)" : "var(--ink-secondary)",
                  }}
                >
                  <span className="flex items-center gap-2.5">
                    <span style={{ color: active ? "var(--accent)" : "var(--ink-tertiary)" }}>
                      {item.icon}
                    </span>
                    <span>{item.label}</span>
                  </span>
                  {item.badge && (
                    <span
                      className="text-[11px] font-mono-num px-1.5 py-0.5 rounded-md"
                      style={{ background: "var(--bg-well)", color: "var(--ink-tertiary)" }}
                    >
                      {item.badge}
                    </span>
                  )}
                </button>
              );
            })}
          </nav>
        </div>

        {/* Bottom Status Capsule */}
        <div className="space-y-3">
          <div
            className="p-3 rounded-xl space-y-2"
            style={{ background: "var(--bg-elevated)", boxShadow: "var(--shadow-card)" }}
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <span
                  className="w-2 h-2 rounded-full"
                  style={{
                    background: enginesHealthy
                      ? "var(--signal-ok)"
                      : engineStatus.whisperInstalled
                        ? "var(--accent)"
                        : "var(--signal-live)",
                  }}
                />
                <span className="text-[12px] font-medium">
                  {enginesHealthy ? "Engine aktiv" : "Standby"}
                </span>
              </div>
              <span className="onda-kbd">{config.hotkey}</span>
            </div>
            <div className="text-[11px] leading-snug" style={{ color: "var(--ink-tertiary)" }}>
              {hardware.gpuName}
            </div>
          </div>

          <button
            type="button"
            onClick={handleToggleQuickDictation}
            className={`w-full onda-btn ${isRecording ? "onda-btn-primary" : "onda-btn-secondary"}`}
          >
            <Mic size={14} />
            <span>{isRecording ? "Aufnahme stoppen" : "Jetzt diktieren"}</span>
          </button>
        </div>
      </aside>

      {/* Main Content Area */}
      <main className="flex-1 h-full overflow-y-auto px-8 py-7">
        <div className="max-w-[780px] mx-auto space-y-6">
          {/* TAB: ACTIVITY / VERLAUF */}
          {tab === "activity" && (
            <>
              <header className="flex flex-wrap items-end justify-between gap-4 pb-5 border-b" style={{ borderColor: "var(--border-hairline)" }}>
                <div>
                  <h1 className="text-[22px] font-semibold tracking-[-0.02em] m-0">Verlauf</h1>
                  <p className="text-[13px] mt-1 m-0" style={{ color: "var(--ink-secondary)" }}>
                    Halte <span className="onda-kbd mx-1">{config.hotkey}</span> in beliebiger App zum
                    Diktieren.
                    {stats.count > 0 && (
                      <span className="ml-2 font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                        · {stats.words} Wörter · Ø {stats.avgMs} ms
                      </span>
                    )}
                  </p>
                </div>

                {/* Quick Controls: Cleanup Level & Language */}
                <div className="flex items-center gap-2">
                  <div
                    className="inline-flex p-0.5 rounded-[9px]"
                    style={{ background: "var(--bg-well)", border: "1px solid var(--border-hairline)" }}
                  >
                    {CLEANUP_OPTIONS.map((opt) => {
                      const active = config.cleanupLevel === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          onClick={() => onConfigChange({ ...config, cleanupLevel: opt.value })}
                          title={opt.desc}
                          className="px-2.5 h-7 rounded-[7px] text-[12px] font-medium border-0 cursor-pointer transition-colors"
                          style={{
                            background: active ? "var(--bg-surface)" : "transparent",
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
                    className="onda-input"
                    style={{ width: "auto", height: "32px", padding: "0 10px", fontSize: "12px" }}
                  >
                    {LANG_OPTIONS.map((l) => (
                      <option key={l.value} value={l.value}>
                        {l.label}
                      </option>
                    ))}
                  </select>
                </div>
              </header>

              {history.length === 0 ? (
                <div className="onda-card p-10 text-center space-y-3">
                  <div
                    className="w-11 h-11 rounded-2xl mx-auto flex items-center justify-center"
                    style={{ background: "var(--accent-soft)", color: "var(--accent)" }}
                  >
                    <Mic size={20} />
                  </div>
                  <div className="text-[15px] font-semibold">Noch keine Diktate</div>
                  <p className="text-[13px] max-w-[380px] mx-auto leading-relaxed m-0" style={{ color: "var(--ink-secondary)" }}>
                    Drücke überall <span className="onda-kbd mx-0.5">{config.hotkey}</span> und sprich los.
                    Onda transkribiert lokal, entfernt Füllwörter und fügt den Text direkt ein.
                  </p>
                </div>
              ) : (
                <div className="space-y-3">
                  {history.map((entry) => (
                    <article key={entry.id} className="onda-card p-4 space-y-2.5">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2 text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
                          <span>{formatRelativeTime(entry.createdAt)}</span>
                          <span>·</span>
                          <span className="font-mono-num">{entry.totalMs} ms</span>
                          {entry.usedAiCleanup && (
                            <span
                              className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10.5px] font-medium"
                              style={{
                                background: entry.revertedToRaw
                                  ? "var(--bg-surface)"
                                  : "var(--accent-soft)",
                                color: entry.revertedToRaw
                                  ? "var(--ink-tertiary)"
                                  : "var(--accent)",
                              }}
                            >
                              <Sparkles size={10} />
                              {entry.revertedToRaw ? "Rohtext" : `KI · ${entry.cleanupLevel}`}
                            </span>
                          )}
                        </div>

                        <div className="flex items-center gap-1">
                          {entry.usedAiCleanup && entry.rawText !== entry.cleanedText && (
                            <button
                              type="button"
                              onClick={() => handleUndoAi(entry.id)}
                              className="onda-btn onda-btn-ghost"
                              style={{ height: "28px", padding: "0 9px", fontSize: "11.5px" }}
                              title="Zwischen KI-Bereinigung und Rohtranskript wechseln"
                            >
                              <RotateCcw size={12} />
                              <span>{entry.revertedToRaw ? "KI wiederherstellen" : "KI rückgängig"}</span>
                            </button>
                          )}
                          <button
                            type="button"
                            onClick={() => handleCopy(entry.id, entry.appliedText)}
                            className="onda-btn onda-btn-ghost"
                            style={{ height: "28px", padding: "0 9px", fontSize: "11.5px" }}
                          >
                            {copiedId === entry.id ? (
                              <>
                                <Check size={12} style={{ color: "var(--signal-ok)" }} /> Kopiert
                              </>
                            ) : (
                              <>
                                <Copy size={12} /> Kopieren
                              </>
                            )}
                          </button>
                          <button
                            type="button"
                            onClick={() => handleDeleteHistory(entry.id)}
                            className="onda-btn onda-btn-ghost"
                            style={{ height: "28px", width: "28px", padding: 0 }}
                            title="Löschen"
                          >
                            <Trash2 size={12} />
                          </button>
                        </div>
                      </div>

                      <p className="text-[14px] leading-relaxed m-0 selectable whitespace-pre-wrap">
                        {entry.appliedText}
                      </p>
                    </article>
                  ))}
                </div>
              )}
            </>
          )}

          {/* TAB: DICTIONARY / WÖRTERBUCH */}
          {tab === "dictionary" && (
            <>
              <header className="pb-4 border-b" style={{ borderColor: "var(--border-hairline)" }}>
                <h1 className="text-[22px] font-semibold tracking-[-0.02em] m-0">Persönliches Wörterbuch</h1>
                <p className="text-[13px] mt-1 m-0" style={{ color: "var(--ink-secondary)" }}>
                  Namen, Marken und Fachbegriffe werden automatisch an Whisper und Qwen3 übergeben.
                </p>
              </header>

              <form onSubmit={handleAddTerm} className="onda-card p-4 flex items-center gap-2.5">
                <input
                  value={newTerm}
                  onChange={(e) => setNewTerm(e.target.value)}
                  placeholder="Begriff (z. B. Nyxta, Kubernetes, CUDA)"
                  className="onda-input flex-1"
                />
                <input
                  value={newHint}
                  onChange={(e) => setNewHint(e.target.value)}
                  placeholder="Kontext optional (z. B. Firmenname)"
                  className="onda-input flex-1"
                />
                <button type="submit" className="onda-btn onda-btn-primary shrink-0">
                  <Plus size={14} /> Hinzufügen
                </button>
              </form>

              <div className="space-y-2">
                {dictionary.map((item) => (
                  <div
                    key={item.id}
                    className="onda-card px-4 py-3 flex items-center justify-between gap-3"
                  >
                    <div>
                      <div className="text-[13.5px] font-semibold">{item.term}</div>
                      {item.hint && (
                        <div className="text-[12px]" style={{ color: "var(--ink-secondary)" }}>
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
                      className="onda-btn onda-btn-ghost"
                      style={{ height: "30px", width: "30px", padding: 0 }}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                ))}
              </div>
            </>
          )}

          {/* TAB: SNIPPETS */}
          {tab === "snippets" && (
            <>
              <header className="pb-4 border-b" style={{ borderColor: "var(--border-hairline)" }}>
                <h1 className="text-[22px] font-semibold tracking-[-0.02em] m-0">Sprach-Snippets</h1>
                <p className="text-[13px] mt-1 m-0" style={{ color: "var(--ink-secondary)" }}>
                  Sag ein kurzes Triggerwort und Onda fügt automatisch den hinterlegten Textbaustein ein.
                </p>
              </header>

              <form onSubmit={handleAddSnippet} className="onda-card p-4 space-y-3">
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
                  placeholder="Text, der stattdessen eingefügt wird…"
                  className="onda-input resize-none"
                />
                <div className="flex justify-end">
                  <button type="submit" className="onda-btn onda-btn-primary">
                    <Plus size={14} /> Snippet speichern
                  </button>
                </div>
              </form>

              <div className="space-y-2.5">
                {snippets.map((s) => (
                  <div key={s.id} className="onda-card p-4 flex items-start justify-between gap-4">
                    <div className="space-y-1 min-w-0">
                      <span
                        className="inline-block px-2 py-0.5 rounded text-[11.5px] font-mono-num"
                        style={{ background: "var(--accent-soft)", color: "var(--accent)" }}
                      >
                        „{s.trigger}“
                      </span>
                      <p className="text-[13px] m-0 whitespace-pre-wrap" style={{ color: "var(--ink-secondary)" }}>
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
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                ))}
              </div>
            </>
          )}

          {/* TAB: MODELS & ENGINE */}
          {tab === "models" && (
            <>
              <header className="flex items-end justify-between gap-4 pb-4 border-b" style={{ borderColor: "var(--border-hairline)" }}>
                <div>
                  <h1 className="text-[22px] font-semibold tracking-[-0.02em] m-0">Modelle & Engine</h1>
                  <p className="text-[13px] mt-1 m-0" style={{ color: "var(--ink-secondary)" }}>
                    Hardware: {hardware.summaryBadge}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={handleRestartEngines}
                  disabled={restarting}
                  className="onda-btn onda-btn-secondary"
                >
                  <RefreshCw size={14} className={restarting ? "animate-spin" : ""} />
                  <span>Engines neu starten</span>
                </button>
              </header>

              {/* Engine Status Summary */}
              <div className="grid grid-cols-2 gap-3">
                <div className="onda-card p-4 space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-semibold">Whisper.cpp (STT)</span>
                    <span
                      className="text-[11px] font-medium px-2 py-0.5 rounded-full"
                      style={{
                        background: engineStatus.whisperRunning
                          ? "var(--signal-ok-soft)"
                          : "var(--bg-surface)",
                        color: engineStatus.whisperRunning
                          ? "var(--signal-ok)"
                          : "var(--ink-tertiary)",
                      }}
                    >
                      {engineStatus.whisperRunning
                        ? `Aktiv · :${engineStatus.whisperPort}`
                        : engineStatus.whisperInstalled
                          ? "Installiert"
                          : "Nicht installiert"}
                    </span>
                  </div>
                  <div className="text-[12px] font-mono-num" style={{ color: "var(--ink-secondary)" }}>
                    {config.selectedSttModel}
                  </div>
                </div>

                <div className="onda-card p-4 space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-semibold">Llama.cpp (KI-Cleanup)</span>
                    <span
                      className="text-[11px] font-medium px-2 py-0.5 rounded-full"
                      style={{
                        background: engineStatus.llamaRunning
                          ? "var(--signal-ok-soft)"
                          : "var(--bg-surface)",
                        color: engineStatus.llamaRunning
                          ? "var(--signal-ok)"
                          : "var(--ink-tertiary)",
                      }}
                    >
                      {engineStatus.llamaRunning
                        ? `Aktiv · :${engineStatus.llamaPort}`
                        : engineStatus.llamaInstalled
                          ? "Installiert"
                          : "Nicht installiert"}
                    </span>
                  </div>
                  <div className="text-[12px] font-mono-num" style={{ color: "var(--ink-secondary)" }}>
                    {config.enableAiCleanup ? config.selectedLlmModel : "Deaktiviert"}
                  </div>
                </div>
              </div>

              {/* Model List */}
              <div className="space-y-3">
                {models.map((m) => {
                  const dl = downloads[m.id];
                  const isDownloading = busyModelId === m.id || (dl && dl.status === "downloading");
                  return (
                    <div key={m.id} className="onda-card p-4 space-y-2.5">
                      <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1">
                          <div className="flex items-center gap-2">
                            <span className="text-[14px] font-semibold">{m.name}</span>
                            <span
                              className="text-[10.5px] uppercase font-mono-num px-1.5 py-0.5 rounded"
                              style={{ background: "var(--bg-surface)", color: "var(--ink-tertiary)" }}
                            >
                              {m.kind === "stt" ? "STT" : "LLM"}
                            </span>
                            {m.isActive && (
                              <span
                                className="text-[10.5px] font-medium px-1.5 py-0.5 rounded"
                                style={{ background: "var(--accent-soft)", color: "var(--accent)" }}
                              >
                                Aktiv
                              </span>
                            )}
                          </div>
                          <p className="text-[12.5px] m-0" style={{ color: "var(--ink-secondary)" }}>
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
                                  className="onda-btn onda-btn-secondary"
                                  style={{ height: "32px", fontSize: "12px" }}
                                >
                                  Aktivieren
                                </button>
                              )}
                              <button
                                type="button"
                                onClick={() => handleRemoveModel(m.id)}
                                className="onda-btn onda-btn-ghost"
                                style={{ height: "32px", width: "32px", padding: 0 }}
                                title="Modell löschen"
                              >
                                <Trash2 size={14} />
                              </button>
                            </>
                          ) : (
                            <button
                              type="button"
                              onClick={() => handleDownloadModel(m.id)}
                              disabled={Boolean(isDownloading)}
                              className="onda-btn onda-btn-primary"
                              style={{ height: "32px", fontSize: "12px" }}
                            >
                              <Download size={13} />
                              <span>{isDownloading ? "Lädt…" : "Laden"}</span>
                            </button>
                          )}
                        </div>
                      </div>

                      {dl && dl.status === "downloading" && (
                        <div className="space-y-1">
                          <div className="flex justify-between text-[11px] font-mono-num" style={{ color: "var(--ink-secondary)" }}>
                            <span>{dl.percent.toFixed(0)}%</span>
                            <span>{dl.speedMbS.toFixed(1)} MB/s</span>
                          </div>
                          <div className="h-1.5 rounded-full overflow-hidden" style={{ background: "var(--bg-well)" }}>
                            <div
                              className="h-full rounded-full"
                              style={{ width: `${dl.percent}%`, background: "var(--accent)" }}
                            />
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </>
          )}

          {/* TAB: SETTINGS / EINSTELLUNGEN */}
          {tab === "settings" && (
            <>
              <header className="pb-4 border-b" style={{ borderColor: "var(--border-hairline)" }}>
                <h1 className="text-[22px] font-semibold tracking-[-0.02em] m-0">Einstellungen</h1>
                <p className="text-[13px] mt-1 m-0" style={{ color: "var(--ink-secondary)" }}>
                  Passe Hotkey, Audio, GPU-Backend und Einfügeverhalten an.
                </p>
              </header>

              <div className="onda-card divide-y" style={{ borderColor: "var(--border-hairline)" }}>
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
                  description="Push-to-Talk (halten) oder Toggle (einmal drücken)."
                >
                  <select
                    value={config.hotkeyMode}
                    onChange={(e) =>
                      onConfigChange({ ...config, hotkeyMode: e.target.value as HotkeyMode })
                    }
                    className="onda-input"
                    style={{ width: "190px" }}
                  >
                    <option value="pushToTalk">Push-to-Talk (Halten)</option>
                    <option value="toggle">Toggle (Ein/Aus)</option>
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
              </div>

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
            </>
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
    <div
      className="px-4 py-3.5 flex items-center justify-between gap-4"
      style={{ borderColor: "var(--border-hairline)" }}
    >
      <div>
        <div className="text-[13.5px] font-medium">{title}</div>
        <div className="text-[12px]" style={{ color: "var(--ink-secondary)" }}>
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
      onClick={() => onChange(!checked)}
      className="w-10 h-5.5 rounded-full p-0.5 transition-colors cursor-pointer border-0"
      style={{ background: checked ? "var(--accent)" : "var(--bg-surface)" }}
      aria-pressed={checked}
    >
      <div
        className="w-4.5 h-4.5 rounded-full bg-white transition-transform"
        style={{
          width: "18px",
          height: "18px",
          transform: checked ? "translateX(18px)" : "translateX(0px)",
        }}
      />
    </button>
  );
}
