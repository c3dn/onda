import { useEffect, useId, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Activity,
  AlertTriangle,
  AppWindow,
  ArrowUpCircle,
  BookA,
  Check,
  Command,
  Copy,
  Cpu,
  Download,
  ExternalLink,
  Loader2,
  Mic,
  Moon,
  Pencil,
  Plus,
  RefreshCw,
  RotateCcw,
  RotateCw,
  Settings,
  Square,
  Sun,
  Terminal,
  Trash2,
  Volume1,
  Zap,
} from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type {
  AppStyleRule,
  AppTone,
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
import { HotkeyRecorder, formatHotkeyLabel, type HotkeyPreset } from "./HotkeyRecorder";
import { OndaMark } from "./OndaMark";
import { isMacOS, WindowTitlebar } from "./WindowTitlebar";

type NavTab = "activity" | "dictionary" | "snippets" | "styles" | "models" | "settings";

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

const GITHUB_RELEASES_URL = "https://github.com/c3dn/onda/releases";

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

const HOTKEY_MODE_OPTIONS: { value: HotkeyMode; label: string; hint: string }[] = [
  {
    value: "smart",
    label: "Smart",
    hint: "Smart: Halten & loslassen · 2× tippen für Hands-Free (1× tippen stoppt).",
  },
  {
    value: "pushToTalk",
    label: "Halten",
    hint: "Halten: Gedrückt halten zum Sprechen, loslassen zum Einfügen.",
  },
  {
    value: "toggle",
    label: "Ein/Aus",
    hint: "Ein/Aus: 1× tippen startet die Aufnahme, 1× tippen fügt ein.",
  },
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

const BASELINE_TYPING_WPM = 42;

const APP_TONE_OPTIONS: { value: AppTone; label: string; hint: string }[] = [
  { value: "default", label: "Standard", hint: "Normale Bereinigung" },
  { value: "casual", label: "Locker", hint: "Kurz, direkt, ohne Steifheit" },
  { value: "professional", label: "Professionell", hint: "Höflich, strukturiert, präzise" },
  {
    value: "technical",
    label: "Technisch",
    hint: "Fachbegriffe, Code-Namen & Kürzel erhalten",
  },
];

const APP_TONE_LABELS: Record<AppTone, string> = {
  default: "Standard",
  casual: "Locker",
  professional: "Professionell",
  technical: "Technisch",
};

const DEFAULT_APP_STYLE_RULES: AppStyleRule[] = [
  {
    id: "default-code",
    label: "Code & IDEs",
    appPattern: "code,cursor,antigravity,windowsterminal,wt,iterm2,warp,idea,zed",
    tone: "technical",
    customInstruction: "",
  },
  {
    id: "default-chat",
    label: "Chat & Messaging",
    appPattern: "slack,discord,whatsapp,telegram,teams,messages",
    tone: "casual",
    customInstruction: "",
  },
  {
    id: "default-mail",
    label: "E-Mail & Dokumente",
    appPattern: "outlook,mail,thunderbird,superhuman,notion,word",
    tone: "professional",
    customInstruction: "",
  },
];

const COMMAND_HOTKEY_PRESETS: HotkeyPreset[] = [
  { value: "Control+Shift+Space", label: "Strg + Shift + Space" },
  { value: "Alt+Shift+E", label: "Alt + Shift + E" },
  { value: "Mouse5", label: "Maus 5" },
];

function getDictationHotkeyPresets(os: string): HotkeyPreset[] {
  return [
    { value: "ControlRight", label: "Rechts-Strg" },
    { value: "Control+Super", label: os === "macos" ? "Strg + ⌘" : "Strg + Win" },
    { value: "Control+Space", label: "Strg + Space" },
    { value: "Alt+Space", label: "Alt + Space" },
    { value: "Mouse4", label: "Maus 4" },
  ];
}

const KNOWN_APP_LABELS: Record<string, string> = {
  code: "VS Code",
  windowsterminal: "Terminal",
  wt: "Terminal",
  iterm2: "iTerm2",
  warp: "Warp",
  antigravity: "Antigravity",
  cursor: "Cursor",
  zed: "Zed",
  idea: "IntelliJ IDEA",
  idea64: "IntelliJ IDEA",
  outlook: "Outlook",
  olk: "Outlook",
  thunderbird: "Thunderbird",
  superhuman: "Superhuman",
  mail: "Mail",
  "ms-teams": "Teams",
  teams: "Teams",
  slack: "Slack",
  discord: "Discord",
  whatsapp: "WhatsApp",
  telegram: "Telegram",
  messages: "Messages",
  notion: "Notion",
  word: "Word",
  winword: "Word",
  chrome: "Chrome",
  msedge: "Edge",
  firefox: "Firefox",
  figma: "Figma",
  linear: "Linear",
  obsidian: "Obsidian",
};

function formatActiveAppName(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const cleaned = raw.trim().replace(/\.exe$/i, "");
  if (!cleaned) return null;
  const known = KNOWN_APP_LABELS[cleaned.toLowerCase()];
  if (known) return known;
  return cleaned.charAt(0).toUpperCase() + cleaned.slice(1);
}

function normalizeAppPattern(raw: string): string {
  return raw
    .split(",")
    .map((token) => token.trim())
    .filter(Boolean)
    .join(",");
}

function formatAppPatternDisplay(raw: string): string {
  return raw
    .split(",")
    .map((token) => token.trim())
    .filter(Boolean)
    .join(" · ");
}

function createRuleId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `rule-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
}

function getTimeGreeting(): string {
  const hour = new Date().getHours();
  if (hour >= 5 && hour < 12) return "Guten Morgen";
  if (hour >= 12 && hour < 18) return "Guten Tag";
  return "Guten Abend";
}

function formatCleanupLabel(level: CleanupLevel): string {
  if (level === "polished") return "Poliert";
  if (level === "light") return "Leicht";
  return "Aus";
}

function formatAvgMs(ms: number): string {
  if (ms >= 1000) {
    return `${(ms / 1000).toFixed(1)} s`;
  }
  return `${ms} ms`;
}

function formatBytesMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(0)} MB`;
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

function openExternalUrl(url: string) {
  openUrl(url).catch(() => {
    window.open(url, "_blank", "noopener,noreferrer");
  });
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
  const [dictationError, setDictationError] = useState<string | null>(null);
  const [undoingId, setUndoingId] = useState<string | null>(null);
  const [undoError, setUndoError] = useState<{ id: string; msg: string } | null>(null);

  // Dictionary form
  const [newTerm, setNewTerm] = useState("");
  const [newHint, setNewHint] = useState("");
  const [submittingTerm, setSubmittingTerm] = useState(false);

  // Snippet form
  const [newTrigger, setNewTrigger] = useState("");
  const [newReplacement, setNewReplacement] = useState("");
  const [submittingSnippet, setSubmittingSnippet] = useState(false);

  // App style rule form
  const [newRuleLabel, setNewRuleLabel] = useState("");
  const [newRulePattern, setNewRulePattern] = useState("");
  const [newRuleTone, setNewRuleTone] = useState<AppTone>("professional");
  const [newRuleInstruction, setNewRuleInstruction] = useState("");

  // Model download / removal / restart state
  const [busyModelId, setBusyModelId] = useState<string | null>(null);
  const [confirmRemoveId, setConfirmRemoveId] = useState<string | null>(null);
  const [modelErrors, setModelErrors] = useState<Record<string, string>>({});
  const [restarting, setRestarting] = useState(false);

  // History clear confirm
  const [confirmClearHistory, setConfirmClearHistory] = useState(false);

  // Provider connection tests
  const [testingOr, setTestingOr] = useState(false);
  const [orTestResult, setOrTestResult] = useState<{ ok: boolean; msg: string } | null>(null);
  const [testingGroq, setTestingGroq] = useState(false);
  const [groqTestResult, setGroqTestResult] = useState<{ ok: boolean; msg: string } | null>(null);

  // macOS Accessibility permission (required for automatic Cmd+V paste)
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
    const interval = window.setInterval(() => {
      if (!accessibilityGranted) refresh();
    }, 2500);
    return () => {
      active = false;
      window.removeEventListener("focus", refresh);
      window.clearInterval(interval);
    };
  }, [hardware.os, accessibilityGranted]);

  // Accessible form field IDs
  const groqKeyId = useId();
  const openrouterKeyId = useId();
  const openrouterModelId = useId();
  const openrouterCustomModelId = useId();

  useEffect(() => {
    if (!confirmRemoveId) return;
    const timer = window.setTimeout(() => setConfirmRemoveId(null), 3000);
    return () => window.clearTimeout(timer);
  }, [confirmRemoveId]);

  const sttProvider: SttProvider = config.sttProvider ?? "local";
  const cleanupProvider: CleanupProvider =
    config.cleanupProvider ?? (config.enableAiCleanup ? "local" : "instant");
  const openrouterModel = config.openrouterModel || OPENROUTER_PRESETS[0].id;
  const openrouterApiKey = config.openrouterApiKey ?? "";
  const groqApiKey = config.groqApiKey ?? "";
  const idleUnloadMinutes = config.idleUnloadMinutes ?? 5;
  const streamingEnabled = config.streamingEnabled ?? true;
  const whisperMode = config.whisperMode ?? false;
  const commandModeEnabled = config.commandModeEnabled ?? true;
  const commandHotkey = config.commandHotkey || "Control+Shift+Space";
  const appAwareStyles = config.appAwareStyles ?? true;
  const appStyleRules = config.appStyleRules ?? DEFAULT_APP_STYLE_RULES;
  const usesLocalEngine = sttProvider === "local" || cleanupProvider === "local";

  const dictationHotkeyPresets = useMemo(
    () => getDictationHotkeyPresets(hardware.os),
    [hardware.os],
  );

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
    const todayWpmEntries = todayEntries.filter((h) => (h.wpm ?? 0) > 0);
    const allWpmEntries = history.filter((h) => (h.wpm ?? 0) > 0);
    const wpmScope =
      todayWords > 0 && todayWpmEntries.length > 0 ? todayWpmEntries : allWpmEntries;
    const avgWpm =
      wpmScope.length > 0
        ? Math.round(wpmScope.reduce((acc, h) => acc + (h.wpm ?? 0), 0) / wpmScope.length)
        : 0;
    const speedMultiplier = avgWpm > 0 ? avgWpm / BASELINE_TYPING_WPM : 0;
    return {
      count: history.length,
      todayCount: todayEntries.length,
      todayWords,
      totalWords,
      avgMs,
      avgWpm,
      speedMultiplier,
    };
  }, [history]);

  const activeEntryId =
    selectedEntryId && history.some((h) => h.id === selectedEntryId)
      ? selectedEntryId
      : (history[0]?.id ?? null);

  const installedModelCount = useMemo(
    () => models.filter((m) => m.isInstalled).length,
    [models],
  );
  const sttModels = useMemo(() => models.filter((m) => m.kind === "stt"), [models]);
  const llmModels = useMemo(() => models.filter((m) => m.kind === "llm"), [models]);

  const handleCopy = async (id: string, text: string) => {
    await ondaApi.copyText(text);
    setCopiedId(id);
    setTimeout(() => setCopiedId((curr) => (curr === id ? null : curr)), 1400);
  };

  const handleUndoAi = async (id: string) => {
    if (undoingId === id) return;
    setUndoingId(id);
    setUndoError((curr) => (curr?.id === id ? null : curr));
    try {
      await ondaApi.toggleUndoAiEdit(id);
      await onRefreshAll();
    } catch (err) {
      setUndoError({
        id,
        msg: `Umschalten fehlgeschlagen (${String(err)}) – bitte erneut versuchen.`,
      });
    } finally {
      setUndoingId(null);
    }
  };

  const handleDeleteHistory = async (id: string) => {
    await ondaApi.deleteHistoryEntry(id);
    await onRefreshAll();
  };

  const handleToggleQuickDictation = async () => {
    setDictationError(null);
    if (isRecording) {
      setIsRecording(false);
      try {
        await ondaApi.stopDictation();
        await onRefreshAll();
      } catch (err) {
        setDictationError(
          `Aufnahme konnte nicht beendet werden (${String(err)}) – Mikrofon und Engine prüfen.`,
        );
      }
    } else {
      setIsRecording(true);
      try {
        await ondaApi.startDictation();
      } catch (err) {
        setIsRecording(false);
        setDictationError(
          `Diktat konnte nicht gestartet werden (${String(err)}) – Mikrofon und Provider prüfen.`,
        );
      }
    }
  };

  const handleAddTerm = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newTerm.trim() || submittingTerm) return;
    setSubmittingTerm(true);
    try {
      await ondaApi.addDictionaryTerm(newTerm.trim(), newHint.trim());
      setNewTerm("");
      setNewHint("");
      await onRefreshAll();
    } finally {
      setSubmittingTerm(false);
    }
  };

  const handleAddSnippet = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newTrigger.trim() || !newReplacement.trim() || submittingSnippet) return;
    setSubmittingSnippet(true);
    try {
      await ondaApi.addSnippet(newTrigger.trim(), newReplacement.trim());
      setNewTrigger("");
      setNewReplacement("");
      await onRefreshAll();
    } finally {
      setSubmittingSnippet(false);
    }
  };

  const handleAddStyleRule = async (e: React.FormEvent) => {
    e.preventDefault();
    const label = newRuleLabel.trim();
    const appPattern = normalizeAppPattern(newRulePattern);
    if (!label || !appPattern) return;
    const nextRule: AppStyleRule = {
      id: createRuleId(),
      label,
      appPattern,
      tone: newRuleTone,
      customInstruction: newRuleInstruction.trim(),
    };
    setNewRuleLabel("");
    setNewRulePattern("");
    setNewRuleInstruction("");
    await onConfigChange({
      ...config,
      appStyleRules: [...appStyleRules, nextRule],
    });
  };

  const handleUpdateStyleRule = async (updated: AppStyleRule) => {
    const nextRules = appStyleRules.map((r) => (r.id === updated.id ? updated : r));
    await onConfigChange({
      ...config,
      appStyleRules: nextRules,
    });
  };

  const handleDeleteStyleRule = async (id: string) => {
    const nextRules = appStyleRules.filter((r) => r.id !== id);
    await onConfigChange({
      ...config,
      appStyleRules: nextRules,
    });
  };

  const handleRestoreDefaultRules = async () => {
    await onConfigChange({
      ...config,
      appStyleRules: DEFAULT_APP_STYLE_RULES,
    });
  };

  const handleDownloadModel = async (id: string) => {
    setBusyModelId(id);
    setModelErrors((prev) => {
      if (!(id in prev)) return prev;
      const next = { ...prev };
      delete next[id];
      return next;
    });
    try {
      await ondaApi.downloadModel(id);
      await onRefreshAll();
    } catch (err) {
      setModelErrors((prev) => ({
        ...prev,
        [id]: `Download fehlgeschlagen (${String(err)}) – Verbindung und Speicherplatz prüfen.`,
      }));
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
    setConfirmRemoveId(null);
    try {
      await ondaApi.removeModel(id);
      await onRefreshAll();
    } catch (err) {
      setModelErrors((prev) => ({
        ...prev,
        [id]: `Entfernen fehlgeschlagen (${String(err)}).`,
      }));
    }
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
      setOrTestResult({
        ok: false,
        msg: "API-Key fehlt – Key oben einfügen und erneut prüfen.",
      });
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
      setOrTestResult({
        ok: false,
        msg: `Verbindung fehlgeschlagen (${String(err)}) – Key und Internetverbindung prüfen.`,
      });
    } finally {
      setTestingOr(false);
    }
  };

  const handleTestGroq = async () => {
    if (!groqApiKey.trim()) {
      setGroqTestResult({
        ok: false,
        msg: "API-Key fehlt – Key oben einfügen und erneut prüfen.",
      });
      return;
    }
    setTestingGroq(true);
    setGroqTestResult(null);
    try {
      const msg = await ondaApi.testProviderConnection("groq", groqApiKey.trim());
      setGroqTestResult({ ok: true, msg: msg || "Verbunden" });
    } catch (err) {
      setGroqTestResult({
        ok: false,
        msg: `Verbindung fehlgeschlagen (${String(err)}) – Key und Internetverbindung prüfen.`,
      });
    } finally {
      setTestingGroq(false);
    }
  };

  const navItems: { id: NavTab; label: string; icon: React.ReactNode }[] = [
    { id: "activity", label: "Verlauf", icon: <Activity size={15} strokeWidth={1.75} /> },
    { id: "dictionary", label: "Wörterbuch", icon: <BookA size={15} strokeWidth={1.75} /> },
    { id: "snippets", label: "Snippets", icon: <Zap size={15} strokeWidth={1.75} /> },
    { id: "styles", label: "Stil & Apps", icon: <AppWindow size={15} strokeWidth={1.75} /> },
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

  const activeHotkeyModeMeta =
    HOTKEY_MODE_OPTIONS.find((opt) => opt.value === config.hotkeyMode) ?? HOTKEY_MODE_OPTIONS[0];

  const renderModelRow = (m: ModelSpec) => {
    const dl = downloads[m.id];
    const isDownloading =
      busyModelId === m.id || (dl && (dl.status === "downloading" || dl.status === "extracting"));
    const isConfirming = confirmRemoveId === m.id;
    const sizeText =
      m.sizeMb >= 1024 ? `${(m.sizeMb / 1024).toFixed(2)} GB` : `${m.sizeMb} MB`;
    const rowError = dl?.status === "error" ? dl.error : modelErrors[m.id];
    const progressRatio = dl ? Math.min(100, Math.max(0, dl.percent)) / 100 : 0;

    return (
      <div key={m.id} className="group py-3 px-0 onda-hairline-b space-y-2.5">
        <div className="flex items-start justify-between gap-4">
          <div className="space-y-1 min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-[14px] font-medium">{m.name}</span>
              {m.isActive && (
                <span className="onda-tag onda-tag-accent rounded-[4px] px-1.5 py-0.5 text-[10.5px] font-mono-num font-medium">
                  Aktiv
                </span>
              )}
              {m.isInstalled && !m.isActive && (
                <span className="onda-tag rounded-[4px] px-1.5 py-0.5 text-[10.5px] font-mono-num font-medium">
                  Installiert
                </span>
              )}
            </div>
            <p className="text-[13px] m-0 max-w-[60ch]" style={{ color: "var(--ink-secondary)" }}>
              {m.description}
            </p>
            <div className="text-[11.5px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
              {m.kind.toUpperCase()} · {sizeText} · ab {m.minVramGb} GB VRAM/RAM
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
                  disabled={m.isActive || Boolean(isDownloading)}
                  onClick={() => {
                    if (isConfirming) {
                      void handleRemoveModel(m.id);
                    } else {
                      setConfirmRemoveId(m.id);
                    }
                  }}
                  onBlur={() => {
                    if (isConfirming) setConfirmRemoveId(null);
                  }}
                  className={
                    isConfirming
                      ? "h-8 px-2.5 rounded-[6px] text-[12px] font-medium border border-[var(--signal-live)] bg-[var(--signal-live-soft)] text-[var(--signal-live)] cursor-pointer transition-[background-color,color,transform] duration-150 active:scale-[0.98]"
                      : "onda-row-delete w-7 h-7 p-0 rounded-[6px] flex items-center justify-center border-0 bg-transparent cursor-pointer text-[var(--ink-tertiary)] hover:text-[var(--signal-live)] hover:bg-[var(--signal-live-soft)] disabled:opacity-30 disabled:cursor-not-allowed transition-[background-color,color,opacity,transform] duration-150 active:scale-[0.98]"
                  }
                  aria-label={
                    isConfirming
                      ? `${m.name} endgültig löschen bestätigen`
                      : `${m.name} löschen`
                  }
                  title={
                    m.isActive
                      ? "Aktives Modell kann nicht gelöscht werden"
                      : isConfirming
                        ? "Erneut klicken zum Löschen"
                        : "Modell löschen"
                  }
                >
                  {isConfirming ? "Löschen?" : <Trash2 size={13.5} strokeWidth={1.75} />}
                </button>
              </>
            ) : (
              <button
                type="button"
                onClick={() => handleDownloadModel(m.id)}
                disabled={Boolean(isDownloading)}
                className="onda-btn onda-btn-secondary onda-btn-sm"
              >
                {isDownloading ? (
                  <Loader2 size={13} strokeWidth={1.75} className="animate-spin" />
                ) : (
                  <Download size={13} strokeWidth={1.75} />
                )}
                <span>{isDownloading ? "Lädt…" : "Herunterladen"}</span>
              </button>
            )}
          </div>
        </div>

        {dl && (dl.status === "downloading" || dl.status === "extracting") && (
          <div className="space-y-1.5 pt-1">
            <div
              className="flex items-center justify-between text-[11.5px] font-mono-num"
              style={{ color: "var(--ink-secondary)" }}
            >
              <span>
                {dl.status === "extracting"
                  ? "Entpackt…"
                  : dl.totalBytes > 0
                    ? `${formatBytesMb(dl.downloadedBytes)} / ${formatBytesMb(dl.totalBytes)} · ${dl.percent.toFixed(0)} %`
                    : `${dl.percent.toFixed(0)} %`}
              </span>
              {dl.status === "downloading" && (
                <span>{dl.speedMbS.toFixed(1)} MB/s</span>
              )}
            </div>
            <div
              className="h-[3px] rounded-[2px] overflow-hidden"
              style={{ background: "var(--bg-raised)" }}
            >
              <div
                className="w-full h-full origin-left transition-transform duration-150"
                style={{
                  transform: `scaleX(${dl.status === "extracting" ? 1 : progressRatio})`,
                  background: "var(--accent)",
                }}
              />
            </div>
          </div>
        )}

        {rowError && (
          <div
            role="alert"
            className="text-[12px] flex items-center gap-1.5 pt-0.5"
            style={{ color: "var(--signal-live)" }}
          >
            <AlertTriangle size={13} strokeWidth={1.75} className="shrink-0" />
            <span>{rowError}</span>
          </div>
        )}
      </div>
    );
  };

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{
        background: "var(--bg-canvas)",
        border: isMacOS() ? undefined : "1px solid var(--border-hairline)",
      }}
    >
      {/* Seamlessly Integrated Frameless Window Titlebar */}
      <WindowTitlebar
        sidebarSeam
        left={
          <>
            <div data-tauri-drag-region className="flex items-center gap-2.5">
              <OndaMark size={21} />
              <span
                data-tauri-drag-region
                className="text-[14px] font-semibold tracking-[0.005em]"
              >
                Onda
              </span>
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
              className="onda-icon-btn w-7 h-7 rounded-[6px] flex items-center justify-center border-0 bg-transparent text-[var(--ink-tertiary)] hover:text-[var(--ink-primary)] hover:bg-[var(--bg-raised)] active:scale-[0.98] cursor-pointer transition-[background-color,color,transform] duration-150"
            >
              {config.theme === "dark" ? (
                <Sun size={13.5} strokeWidth={1.75} />
              ) : (
                <Moon size={13.5} strokeWidth={1.75} />
              )}
            </button>
          </>
        }
      />

      <div className="flex-1 min-h-0 flex overflow-hidden">
      {/* Featherweight 214px Left Rail — flat on canvas, hairline right seam */}
      <aside
        className="w-[214px] shrink-0 h-full flex flex-col justify-between px-3.5 pt-3 pb-5"
        style={{
          background: "var(--bg-canvas)",
          borderRight: "1px solid var(--border-hairline)",
        }}
      >
        <div className="space-y-4">
          {/* Primary Navigation */}
          <nav className="space-y-0.5" aria-label="Hauptnavigation">
            {navItems.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  data-active={active ? "true" : "false"}
                  aria-current={active ? "page" : undefined}
                  onClick={() => setTab(item.id)}
                  className={`onda-nav-item w-full flex items-center gap-2.5 px-2.5 h-9 rounded-[6px] text-[13px] font-medium border cursor-pointer transition-[background-color,border-color,color,transform] duration-150 active:scale-[0.98] ${
                    active
                      ? "bg-[var(--bg-surface)] border-[var(--border-subtle)] text-[var(--ink-primary)]"
                      : "bg-transparent border-transparent text-[var(--ink-secondary)] hover:bg-[var(--bg-raised)] hover:text-[var(--ink-primary)]"
                  }`}
                >
                  <span
                    className={
                      active ? "text-[var(--ink-primary)]" : "text-[var(--ink-tertiary)]"
                    }
                  >
                    {item.icon}
                  </span>
                  <span>{item.label}</span>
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
              className="w-full flex items-center gap-2 px-2.5 py-2 rounded-[6px] text-[11.5px] font-medium border border-[var(--accent-ring)] bg-[var(--accent-soft)] text-[var(--accent)] hover:bg-[var(--bg-raised)] hover:border-[var(--accent)] active:scale-[0.98] cursor-pointer transition-[background-color,border-color,transform] duration-150"
              title="Update-Details in den Einstellungen anzeigen"
            >
              <ArrowUpCircle size={13} strokeWidth={1.75} className="shrink-0" />
              <span className="truncate">
                Update <span className="font-mono-num">v{updateInfo.latestVersion}</span> verfügbar
              </span>
            </button>
          )}

          <div className="pt-4 px-2 onda-hairline-t space-y-1.5">
            <div className="flex items-center gap-2 min-w-0">
              <span
                className={`w-1.5 h-1.5 rounded-[2px] shrink-0 ${isRecording ? "live-dot-pulse" : ""}`}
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
            <div className="text-[11.5px] truncate" style={{ color: "var(--ink-tertiary)" }}>
              {sttProvider === "groq" ? "0 MB VRAM · Cloud" : hardware.gpuName}
            </div>
          </div>
        </div>
      </aside>

      {/* Main Content Canvas */}
      <main className="flex-1 h-full overflow-y-auto px-10 py-8 flex flex-col">
        <div className="max-w-[740px] w-full mx-auto flex-1 flex flex-col">
          {/* TAB: VERLAUF (FLOW STREAM) */}
          {tab === "activity" && (
            <div className="flex-1 flex flex-col space-y-6">
              {hardware.os === "macos" && !accessibilityGranted && (
                <div
                  role="status"
                  className="px-4 py-3 rounded-[6px] border flex flex-wrap sm:flex-nowrap items-center justify-between gap-3"
                  style={{
                    background: "var(--bg-surface)",
                    borderColor: "color-mix(in srgb, var(--accent) 34%, transparent)",
                  }}
                >
                  <div className="flex items-start gap-2.5 min-w-0">
                    <AlertTriangle
                      size={15}
                      strokeWidth={1.75}
                      className="shrink-0 mt-0.5"
                      style={{ color: "var(--accent)" }}
                      aria-hidden="true"
                    />
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium">
                        macOS Bedienhilfen für automatisches Einfügen aktivieren
                      </div>
                      <p className="text-[12px] m-0 mt-0.5" style={{ color: "var(--ink-secondary)" }}>
                        Ohne Freigabe kopiert Onda Text nur in die Zwischenablage (⌘V). Aktiviere Onda unter Systemeinstellungen → Datenschutz & Sicherheit → Bedienhilfen.
                      </p>
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      ondaApi
                        .requestAccessibilityPermission(true)
                        .then((ok) => setAccessibilityGranted(ok))
                        .catch(() => {});
                    }}
                    className="onda-btn-primary h-8 px-3.5 rounded-[6px] text-[12.5px] shrink-0"
                  >
                    Freigeben
                  </button>
                </div>
              )}

              <header className="space-y-3 pb-6 onda-hairline-b">
                <div className="flex flex-wrap items-end justify-between gap-5">
                  <div className="space-y-1.5">
                    <h1 className="font-editorial text-[36px] leading-[1.08] tracking-[-0.02em] m-0">
                      {getTimeGreeting()}
                    </h1>
                    <p className="text-[13px] m-0" style={{ color: "var(--ink-secondary)" }}>
                      {stats.count > 0 ? (
                        <>
                          {stats.todayWords > 0 ? (
                            <>
                              <span
                                className="font-mono-num"
                                style={{ color: "var(--ink-primary)" }}
                              >
                                {stats.todayWords.toLocaleString("de-DE")}
                              </span>{" "}
                              Wörter heute
                            </>
                          ) : (
                            <>
                              <span
                                className="font-mono-num"
                                style={{ color: "var(--ink-primary)" }}
                              >
                                {stats.totalWords.toLocaleString("de-DE")}
                              </span>{" "}
                              Wörter gesamt
                            </>
                          )}
                          {stats.avgWpm > 0 && (
                            <>
                              <span
                                className="mx-1.5"
                                aria-hidden="true"
                                style={{ color: "var(--ink-tertiary)" }}
                              >
                                ·
                              </span>
                              <span
                                className="font-mono-num"
                                style={{ color: "var(--ink-primary)" }}
                              >
                                {stats.avgWpm.toLocaleString("de-DE")}
                              </span>{" "}
                              WPM
                            </>
                          )}
                          {stats.speedMultiplier >= 1.1 && (
                            <span title="Basis: Ø 42 WPM Tastatur-Tippgeschwindigkeit">
                              <span
                                className="mx-1.5"
                                aria-hidden="true"
                                style={{ color: "var(--ink-tertiary)" }}
                              >
                                ·
                              </span>
                              <span
                                className="font-mono-num"
                                style={{ color: "var(--ink-primary)" }}
                              >
                                {stats.speedMultiplier.toLocaleString("de-DE", {
                                  minimumFractionDigits: 1,
                                  maximumFractionDigits: 1,
                                })}
                                ×
                              </span>{" "}
                              schneller
                            </span>
                          )}
                          <span
                            className="mx-1.5"
                            aria-hidden="true"
                            style={{ color: "var(--ink-tertiary)" }}
                          >
                            ·
                          </span>
                          Ø{" "}
                          <span className="font-mono-num" style={{ color: "var(--ink-primary)" }}>
                            {formatAvgMs(stats.avgMs)}
                          </span>
                        </>
                      ) : (
                        <span>Bereit für dein nächstes Diktat.</span>
                      )}
                    </p>
                  </div>

                  {/* Quick Controls: Cleanup Level, Language, Quiet Dictate Trigger */}
                  <div className="flex flex-wrap items-center gap-2">
                    <div
                      className="onda-segmented h-8 inline-flex items-center p-[2px] rounded-[6px] bg-[var(--bg-well)] border border-[var(--border-hairline)]"
                      role="group"
                      aria-label="KI-Bereinigungsstufe"
                    >
                      {CLEANUP_OPTIONS.map((opt) => {
                        const active = config.cleanupLevel === opt.value;
                        return (
                          <button
                            key={opt.value}
                            type="button"
                            aria-pressed={active}
                            data-active={active ? "true" : "false"}
                            onClick={() => onConfigChange({ ...config, cleanupLevel: opt.value })}
                            title={opt.desc}
                            className={`onda-segmented-btn px-2.5 h-[26px] rounded-[4px] text-[12px] font-medium border-0 cursor-pointer transition-[background-color,color,transform] duration-150 active:scale-[0.98] ${
                              active
                                ? "bg-[var(--bg-raised)] text-[var(--ink-primary)]"
                                : "bg-transparent text-[var(--ink-tertiary)] hover:text-[var(--ink-secondary)]"
                            }`}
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
                      aria-label="Diktiersprache"
                      className="onda-input h-8 rounded-[6px] text-[12px]"
                      style={{
                        width: "auto",
                        height: "32px",
                        padding: "0 10px",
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
                      aria-pressed={whisperMode}
                      data-active={whisperMode ? "true" : "false"}
                      onClick={() => onConfigChange({ ...config, whisperMode: !whisperMode })}
                      title="Flüstermodus – hebt leise Sprache und Flüstern vor der Transkription an"
                      className={`h-8 px-2.5 rounded-[6px] inline-flex items-center gap-1.5 text-[12px] font-medium border cursor-pointer whitespace-nowrap transition-[background-color,border-color,color,transform] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] active:scale-[0.98] ${
                        whisperMode
                          ? "bg-[var(--accent-soft)] border-[var(--accent-ring)] text-[var(--accent)]"
                          : "bg-transparent border-[var(--border-subtle)] text-[var(--ink-secondary)] hover:bg-[var(--bg-raised)] hover:border-[var(--border-emphasis)] hover:text-[var(--ink-primary)]"
                      }`}
                    >
                      <Volume1 size={13} strokeWidth={1.75} />
                      <span>Flüstern</span>
                    </button>

                    <button
                      type="button"
                      onClick={handleToggleQuickDictation}
                      className="onda-btn onda-btn-primary onda-btn-sm h-8 rounded-[6px]"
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
                </div>

                {dictationError && (
                  <div
                    role="alert"
                    className="px-3 py-2 rounded-[6px] text-[12px] flex items-center gap-2 border"
                    style={{
                      background: "var(--signal-live-soft)",
                      borderColor: "color-mix(in srgb, var(--signal-live) 32%, transparent)",
                      color: "var(--signal-live)",
                    }}
                  >
                    <AlertTriangle size={13} strokeWidth={1.75} className="shrink-0" />
                    <span>{dictationError}</span>
                  </div>
                )}
              </header>

              {/* Transcript Stream */}
              <span className="sr-only" aria-live="polite">
                {copiedId ? "Text in die Zwischenablage kopiert." : ""}
              </span>
              {history.length === 0 ? (
                <div className="py-16 text-center space-y-3">
                  <div
                    className="w-10 h-10 rounded-[10px] mx-auto flex items-center justify-center"
                    style={{ background: "var(--bg-surface)", border: "1px solid var(--border-hairline)" }}
                  >
                    <Mic size={17} strokeWidth={1.75} style={{ color: "var(--ink-secondary)" }} />
                  </div>
                  <div className="text-[15px] font-medium">Noch keine Diktate</div>
                  <p
                    className="text-[13.5px] max-w-[44ch] mx-auto leading-relaxed m-0"
                    style={{ color: "var(--ink-secondary)" }}
                  >
                    Drücke überall{" "}
                    <span className="onda-kbd mx-1">
                      {formatHotkeyLabel(config.hotkey, hardware.os) || config.hotkey}
                    </span>{" "}
                    und sprich frei. Onda transkribiert und fügt den Text direkt an der Cursor-Position ein.
                  </p>
                </div>
              ) : (
                <div className="onda-hairline-t">
                  {history.map((entry) => {
                    const isSelected = entry.id === activeEntryId;
                    const hasDiff =
                      entry.usedAiCleanup &&
                      entry.rawText.trim() !== entry.cleanedText.trim();
                    const providerTag = entry.cleanupProviderLabel ?? entry.sttProviderLabel;
                    const entryUndoError = undoError?.id === entry.id ? undoError.msg : null;
                    const isCommand = Boolean(entry.isCommandMode);
                    const activeAppLabel = formatActiveAppName(entry.activeApp);
                    const appliedTone: AppTone = entry.appliedTone ?? "default";
                    const appliedToneLabel =
                      appliedTone !== "default" ? APP_TONE_LABELS[appliedTone] : null;
                    const entryWpm = entry.wpm ?? 0;

                    return (
                      <article
                        key={entry.id}
                        className={`group px-3 py-4 onda-hairline-b transition-colors ${
                          isSelected
                            ? "bg-[var(--bg-surface)]"
                            : "bg-transparent hover:bg-[var(--bg-surface)]/50"
                        }`}
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2 mb-2">
                          <button
                            type="button"
                            aria-expanded={isSelected}
                            onClick={() => setSelectedEntryId(entry.id)}
                            className="flex flex-wrap items-center gap-1.5 text-[12px] text-left bg-transparent border-0 p-0 cursor-pointer text-[var(--ink-tertiary)] hover:text-[var(--ink-secondary)] transition-colors"
                          >
                            {isCommand && (
                              <span
                                className="onda-tag onda-tag-accent rounded-[4px] inline-flex items-center gap-1 px-1.5 py-[1px] text-[11px] font-medium"
                                style={{ fontFamily: "var(--font-sans)", letterSpacing: "0.005em" }}
                              >
                                <Command size={10.5} strokeWidth={1.75} />
                                <span>Befehl</span>
                              </span>
                            )}
                            {activeAppLabel && (
                              <span
                                className="onda-tag rounded-[4px] inline-flex items-center gap-1 px-1.5 py-[1px] text-[11px] font-medium"
                                style={{ fontFamily: "var(--font-sans)", letterSpacing: "0.005em" }}
                              >
                                {appliedTone === "technical" ? (
                                  <Terminal size={10.5} strokeWidth={1.75} />
                                ) : (
                                  <AppWindow size={10.5} strokeWidth={1.75} />
                                )}
                                <span>
                                  {appliedToneLabel
                                    ? `${activeAppLabel} · ${appliedToneLabel}`
                                    : activeAppLabel}
                                </span>
                              </span>
                            )}
                            <span className="font-mono-num">
                              {formatRelativeTime(entry.createdAt)}
                            </span>
                            <span aria-hidden="true">·</span>
                            <span className="font-mono-num">{entry.totalMs} ms</span>
                            {entryWpm > 0 && !isCommand && (
                              <>
                                <span aria-hidden="true">·</span>
                                <span className="font-mono-num">{entryWpm} WPM</span>
                              </>
                            )}
                            {entry.usedAiCleanup && (!isCommand || entry.revertedToRaw) && (
                              <>
                                <span aria-hidden="true">·</span>
                                <span
                                  style={{
                                    color: entry.revertedToRaw
                                      ? "var(--ink-secondary)"
                                      : "var(--accent)",
                                  }}
                                >
                                  {entry.revertedToRaw
                                    ? "Rohtext"
                                    : `KI · ${formatCleanupLabel(entry.cleanupLevel)}`}
                                </span>
                              </>
                            )}
                            {providerTag && (
                              <>
                                <span aria-hidden="true">·</span>
                                <span>{providerTag}</span>
                              </>
                            )}
                          </button>

                          <div
                            className={`flex items-center gap-1 shrink-0 transition-opacity duration-150 ${
                              isSelected || copiedId === entry.id
                                ? "opacity-100"
                                : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
                            }`}
                          >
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
                              className="onda-row-delete w-7 h-7 p-0 rounded-[6px] flex items-center justify-center border-0 bg-transparent cursor-pointer text-[var(--ink-tertiary)] hover:text-[var(--signal-live)] hover:bg-[var(--signal-live-soft)] transition-[background-color,color,opacity,transform] duration-150 active:scale-[0.98]"
                              aria-label="Eintrag löschen"
                              title="Löschen"
                            >
                              <Trash2 size={12.5} strokeWidth={1.75} />
                            </button>
                          </div>
                        </div>

                        <p className="prose-dictation text-[15px] leading-[1.6] max-w-[68ch] m-0 selectable whitespace-pre-wrap">
                          {entry.appliedText}
                        </p>

                        {isSelected && hasDiff && (
                          <div className="mt-3.5 pt-3 onda-hairline-t space-y-1.5">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                              <div
                                className="flex flex-wrap items-center gap-2 text-[11.5px]"
                                style={{ color: "var(--ink-tertiary)" }}
                              >
                                <span>
                                  {isCommand
                                    ? entry.revertedToRaw
                                      ? "Transformierter Text"
                                      : "Sprachbefehl"
                                    : entry.revertedToRaw
                                      ? "Bereinigte Version"
                                      : "Rohtranskript"}
                                </span>
                                <span aria-hidden="true">·</span>
                                <span className="font-mono-num">
                                  STT {entry.sttMs} ms · Cleanup {entry.llmMs} ms
                                </span>
                              </div>
                              <button
                                type="button"
                                onClick={() => handleUndoAi(entry.id)}
                                disabled={undoingId === entry.id}
                                className="onda-btn onda-btn-ghost onda-btn-sm"
                                title={
                                  isCommand
                                    ? "Zwischen Transformation und Sprachbefehl wechseln"
                                    : "Zwischen KI-Bereinigung und Rohtranskript wechseln"
                                }
                              >
                                {undoingId === entry.id ? (
                                  <Loader2 size={12} strokeWidth={1.75} className="animate-spin" />
                                ) : entry.revertedToRaw ? (
                                  <RotateCw size={12} strokeWidth={1.75} />
                                ) : (
                                  <RotateCcw size={12} strokeWidth={1.75} />
                                )}
                                <span>
                                  {isCommand
                                    ? entry.revertedToRaw
                                      ? "Transformation zeigen"
                                      : "Befehl zeigen"
                                    : entry.revertedToRaw
                                      ? "KI anwenden"
                                      : "Rohtext nutzen"}
                                </span>
                              </button>
                            </div>
                            <p
                              className="text-[13px] leading-relaxed max-w-[68ch] m-0 selectable whitespace-pre-wrap"
                              style={{ color: "var(--ink-secondary)" }}
                            >
                              {entry.revertedToRaw ? entry.cleanedText : entry.rawText}
                            </p>
                            {entryUndoError && (
                              <div
                                role="alert"
                                className="text-[12px] flex items-center gap-1.5 pt-1"
                                style={{ color: "var(--signal-live)" }}
                              >
                                <AlertTriangle size={12.5} strokeWidth={1.75} className="shrink-0" />
                                <span>{entryUndoError}</span>
                              </div>
                            )}
                          </div>
                        )}
                      </article>
                    );
                  })}
                </div>
              )}

              {/* Anchored Mode-Aware Bottom Hotkey Bar */}
              <footer
                className="mt-auto pt-4 onda-hairline-t text-[12px] flex flex-wrap items-center justify-between gap-2"
                style={{ color: "var(--ink-tertiary)" }}
              >
                <span>
                  {config.hotkeyMode === "smart" ? (
                    <>
                      <span className="onda-kbd mr-1">
                        {formatHotkeyLabel(config.hotkey, hardware.os) || config.hotkey}
                      </span>{" "}
                      Halten & loslassen · 2× tippen für Hands-Free
                    </>
                  ) : config.hotkeyMode === "pushToTalk" ? (
                    <>
                      <span className="onda-kbd mr-1">
                        {formatHotkeyLabel(config.hotkey, hardware.os) || config.hotkey}
                      </span>{" "}
                      Gedrückt halten & zum Einfügen loslassen
                    </>
                  ) : (
                    <>
                      <span className="onda-kbd mr-1">
                        {formatHotkeyLabel(config.hotkey, hardware.os) || config.hotkey}
                      </span>{" "}
                      1× starten · 1× stoppen
                    </>
                  )}
                  {commandModeEnabled && (
                    <>
                      <span className="mx-1.5" aria-hidden="true">
                        ·
                      </span>
                      <span className="onda-kbd mr-1">
                        {formatHotkeyLabel(commandHotkey, hardware.os) || commandHotkey}
                      </span>{" "}
                      Befehl
                    </>
                  )}
                </span>
                <button
                  type="button"
                  onClick={() => setTab("settings")}
                  className="text-[12px] bg-transparent border-0 p-0 cursor-pointer text-[var(--ink-tertiary)] hover:text-[var(--ink-primary)] transition-colors"
                >
                  {config.hotkeyMode === "smart"
                    ? "Smart-Modus"
                    : config.hotkeyMode === "pushToTalk"
                      ? "Gedrückt halten"
                      : "Ein/Aus-Taste"}
                </button>
              </footer>
            </div>
          )}

          {/* TAB: WÖRTERBUCH */}
          {tab === "dictionary" && (
            <div className="space-y-5">
              <header className="pb-5 onda-hairline-b space-y-1.5">
                <div className="flex flex-wrap items-baseline justify-between gap-3">
                  <h1 className="font-editorial text-[36px] leading-[1.08] tracking-[-0.02em] m-0">
                    Wörterbuch
                  </h1>
                  <span className="text-[12px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                    {dictionary.length} {dictionary.length === 1 ? "Begriff" : "Begriffe"}
                  </span>
                </div>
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
                  aria-label="Fachbegriff"
                  placeholder="Begriff (z. B. Nyxta, Kubernetes, CUDA)"
                  className="onda-input flex-[1.3]"
                />
                <input
                  value={newHint}
                  onChange={(e) => setNewHint(e.target.value)}
                  aria-label="Hinweis zum Begriff (optional)"
                  placeholder="Hinweis, optional (z. B. Produktname)"
                  className="onda-input flex-1"
                />
                <button
                  type="submit"
                  disabled={!newTerm.trim() || submittingTerm}
                  className="onda-btn onda-btn-primary shrink-0"
                >
                  <Plus size={14} strokeWidth={1.75} />
                  <span>Hinzufügen</span>
                </button>
              </form>

              {dictionary.length === 0 ? (
                <div className="py-10 onda-hairline-t onda-hairline-b space-y-2">
                  <div className="text-[14px] font-medium">Noch keine eigenen Begriffe hinterlegt</div>
                  <p className="text-[13px] m-0 max-w-[58ch]" style={{ color: "var(--ink-secondary)" }}>
                    Lege seltene Namen, Kürzel oder Fachwörter an, damit Onda sie zuverlässig richtig schreibt — zum Beispiel{" "}
                    <span className="font-mono-num" style={{ color: "var(--ink-primary)" }}>
                      „Nyxta“
                    </span>{" "}
                    oder{" "}
                    <span className="font-mono-num" style={{ color: "var(--ink-primary)" }}>
                      „CUDA“
                    </span>
                    .
                  </p>
                </div>
              ) : (
                <div className="onda-hairline-t">
                  {dictionary.map((item) => (
                    <div
                      key={item.id}
                      className="group py-2.5 px-0 onda-hairline-b flex items-center justify-between gap-4"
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
                        className="onda-row-delete w-7 h-7 p-0 rounded-[6px] shrink-0 flex items-center justify-center border-0 bg-transparent cursor-pointer text-[var(--ink-tertiary)] hover:text-[var(--signal-live)] hover:bg-[var(--signal-live-soft)] transition-[background-color,color,opacity,transform] duration-150 active:scale-[0.98]"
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
            <div className="space-y-5">
              <header className="pb-5 onda-hairline-b space-y-1.5">
                <div className="flex flex-wrap items-baseline justify-between gap-3">
                  <h1 className="font-editorial text-[36px] leading-[1.08] tracking-[-0.02em] m-0">
                    Snippets
                  </h1>
                  <span className="text-[12px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                    {snippets.length} {snippets.length === 1 ? "Snippet" : "Snippets"}
                  </span>
                </div>
                <p className="text-[13.5px] m-0 max-w-[62ch]" style={{ color: "var(--ink-secondary)" }}>
                  Sprich ein kurzes Triggerwort und Onda setzt den vollständigen Textbaustein ein.
                </p>
              </header>

              <form onSubmit={handleAddSnippet} className="onda-well p-3 space-y-2.5">
                <input
                  value={newTrigger}
                  onChange={(e) => setNewTrigger(e.target.value)}
                  aria-label="Gesprochener Trigger"
                  placeholder="Gesprochener Trigger (z. B. mein calendly)"
                  className="onda-input"
                />
                <textarea
                  value={newReplacement}
                  onChange={(e) => setNewReplacement(e.target.value)}
                  rows={2}
                  aria-label="Vollständiger Textbaustein"
                  placeholder="Vollständiger Textbaustein…"
                  className="onda-input resize-none"
                />
                <div className="flex justify-end">
                  <button
                    type="submit"
                    disabled={!newTrigger.trim() || !newReplacement.trim() || submittingSnippet}
                    className="onda-btn onda-btn-primary"
                  >
                    <Plus size={14} strokeWidth={1.75} />
                    <span>Snippet speichern</span>
                  </button>
                </div>
              </form>

              {snippets.length === 0 ? (
                <div className="py-10 onda-hairline-t onda-hairline-b space-y-2">
                  <div className="text-[14px] font-medium">Noch keine Sprach-Snippets angelegt</div>
                  <p className="text-[13px] m-0 max-w-[58ch]" style={{ color: "var(--ink-secondary)" }}>
                    Ersetze wiederkehrende Links, Signaturen oder Vorlagen per Kurzbefehl — zum Beispiel{" "}
                    <span className="onda-tag onda-tag-accent rounded-[4px] mx-0.5">
                      „mein calendly“
                    </span>{" "}
                    für deinen Buchungslink.
                  </p>
                </div>
              ) : (
                <div className="onda-hairline-t">
                  {snippets.map((s) => (
                    <div
                      key={s.id}
                      className="group py-3 px-0 onda-hairline-b flex items-start justify-between gap-4"
                    >
                      <div className="space-y-1.5 min-w-0">
                        <span className="onda-tag onda-tag-accent rounded-[4px] inline-flex items-center px-1.5 py-0.5 text-[11px] font-mono-num font-medium">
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
                        className="onda-row-delete w-7 h-7 p-0 rounded-[6px] shrink-0 flex items-center justify-center border-0 bg-transparent cursor-pointer text-[var(--ink-tertiary)] hover:text-[var(--signal-live)] hover:bg-[var(--signal-live-soft)] transition-[background-color,color,opacity,transform] duration-150 active:scale-[0.98]"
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

          {/* TAB: STIL & APPS */}
          {tab === "styles" && (
            <div className="space-y-6">
              <header className="pb-5 onda-hairline-b space-y-1.5">
                <div className="flex flex-wrap items-baseline justify-between gap-3">
                  <h1 className="font-editorial text-[36px] leading-[1.08] tracking-[-0.02em] m-0">
                    Stil & Apps
                  </h1>
                  <span
                    className="text-[12px] font-mono-num"
                    style={{ color: "var(--ink-tertiary)" }}
                  >
                    {appStyleRules.length} {appStyleRules.length === 1 ? "Regel" : "Regeln"}
                  </span>
                </div>
                <p
                  className="text-[13.5px] m-0 max-w-[62ch]"
                  style={{ color: "var(--ink-secondary)" }}
                >
                  Onda erkennt das aktive Fenster und passt Tonfall und KI-Bereinigung automatisch an die Anwendung an.
                </p>
              </header>

              <div>
                <div className="onda-hairline-t">
                  <SettingRow
                    title="App-spezifischer Tonfall"
                    description="Wechselt automatisch zwischen Locker, Professionell und Technisch je nach Ziel-App."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={appAwareStyles}
                        onChange={(v) => onConfigChange({ ...config, appAwareStyles: v })}
                      />
                    )}
                  </SettingRow>
                </div>
                {!appAwareStyles && (
                  <p className="text-[12px] mt-2 mb-0" style={{ color: "var(--ink-tertiary)" }}>
                    Regeln sind pausiert — es gilt überall die Standard-Bereinigung.
                  </p>
                )}
              </div>

              <section
                className={`space-y-2 transition-opacity duration-150 ${
                  appAwareStyles ? "" : "opacity-55"
                }`}
              >
                <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0 pb-2">
                  Anwendungsregeln
                </h2>

                {appStyleRules.length === 0 ? (
                  <div className="py-8 onda-hairline-t onda-hairline-b flex flex-wrap items-center justify-between gap-4">
                    <p className="text-[13px] m-0 max-w-[52ch]" style={{ color: "var(--ink-secondary)" }}>
                      Keine Anwendungsregeln aktiv. Lege unten eine Regel an oder stelle die Standardregeln wieder her.
                    </p>
                    <button
                      type="button"
                      onClick={handleRestoreDefaultRules}
                      className="onda-btn onda-btn-secondary onda-btn-sm shrink-0"
                    >
                      <RotateCcw size={12.5} strokeWidth={1.75} />
                      <span>Standardregeln wiederherstellen</span>
                    </button>
                  </div>
                ) : (
                  <div className="onda-hairline-t">
                    {appStyleRules.map((rule) => (
                      <StyleRuleRow
                        key={rule.id}
                        rule={rule}
                        onCommit={handleUpdateStyleRule}
                        onDelete={handleDeleteStyleRule}
                      />
                    ))}
                  </div>
                )}
              </section>

              <form onSubmit={handleAddStyleRule} className="onda-well p-3.5 space-y-2.5">
                <div className="grid grid-cols-1 sm:grid-cols-[1fr_1.4fr_auto] gap-2.5 items-center">
                  <input
                    value={newRuleLabel}
                    onChange={(e) => setNewRuleLabel(e.target.value)}
                    aria-label="Regelname"
                    placeholder="Regelname (z. B. Design & Figma)"
                    className="onda-input"
                  />
                  <input
                    value={newRulePattern}
                    onChange={(e) => setNewRulePattern(e.target.value)}
                    aria-label="App-Prozessnamen"
                    placeholder="Prozesse, kommagetrennt (z. B. figma, linear)"
                    className="onda-input font-mono-num text-[12.5px]"
                  />
                  <select
                    value={newRuleTone}
                    onChange={(e) => setNewRuleTone(e.target.value as AppTone)}
                    aria-label="Tonfall"
                    className="onda-input sm:w-[150px]"
                  >
                    {APP_TONE_OPTIONS.map((opt) => (
                      <option key={opt.value} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="flex flex-wrap sm:flex-nowrap items-center gap-2.5">
                  <input
                    value={newRuleInstruction}
                    onChange={(e) => setNewRuleInstruction(e.target.value)}
                    aria-label="Optionale KI-Anweisung"
                    placeholder="Optionale KI-Anweisung (z. B. Stichpunkte statt Fließtext)…"
                    className="onda-input flex-1"
                  />
                  <button
                    type="submit"
                    disabled={!newRuleLabel.trim() || !normalizeAppPattern(newRulePattern)}
                    className="onda-btn onda-btn-primary shrink-0"
                  >
                    <Plus size={14} strokeWidth={1.75} />
                    <span>Regel hinzufügen</span>
                  </button>
                </div>
              </form>
            </div>
          )}

          {/* TAB: MODELLE & ENGINE */}
          {tab === "models" && (
            <div className="space-y-5">
              <header className="flex flex-wrap items-end justify-between gap-4 pb-5 onda-hairline-b">
                <div className="space-y-1.5">
                  <h1 className="font-editorial text-[36px] leading-[1.08] tracking-[-0.02em] m-0">
                    Modelle & Engine
                  </h1>
                  <p className="text-[12.5px] m-0 font-mono-num" style={{ color: "var(--ink-secondary)" }}>
                    {hardware.summaryBadge}
                    <span className="mx-1.5" style={{ color: "var(--ink-tertiary)" }}>
                      ·
                    </span>
                    {installedModelCount}/{models.length} installiert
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
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-6 py-3 onda-hairline-b">
                <div className="space-y-1">
                  <div className="flex items-center gap-2 text-[12.5px]" style={{ color: "var(--ink-secondary)" }}>
                    <span
                      className="w-1.5 h-1.5 rounded-[2px] shrink-0"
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
                      className="w-1.5 h-1.5 rounded-[2px] shrink-0"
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
                      className="w-1.5 h-1.5 rounded-[2px] shrink-0"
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

              {engineStatus.lastError && (
                <div
                  role="alert"
                  className="px-3.5 py-2.5 rounded-[6px] text-[12.5px] flex items-start gap-2 border"
                  style={{
                    background: "var(--signal-live-soft)",
                    borderColor: "color-mix(in srgb, var(--signal-live) 32%, transparent)",
                    color: "var(--signal-live)",
                  }}
                >
                  <AlertTriangle size={14} strokeWidth={1.75} className="shrink-0 mt-0.5" />
                  <span>{engineStatus.lastError}</span>
                </div>
              )}

              {/* Grouped Model Sections */}
              <div className="space-y-6">
                <section className="space-y-1.5">
                  <div className="flex items-baseline justify-between">
                    <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0">
                      Spracherkennung
                    </h2>
                    <span className="text-[11.5px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                      {sttModels.filter((m) => m.isInstalled).length}/{sttModels.length} installiert
                    </span>
                  </div>
                  <div className="onda-hairline-t">{sttModels.map(renderModelRow)}</div>
                </section>

                <section className="space-y-1.5">
                  <div className="flex items-baseline justify-between">
                    <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0">
                      KI-Bereinigung
                    </h2>
                    <span className="text-[11.5px] font-mono-num" style={{ color: "var(--ink-tertiary)" }}>
                      {llmModels.filter((m) => m.isInstalled).length}/{llmModels.length} installiert
                    </span>
                  </div>
                  <div className="onda-hairline-t">{llmModels.map(renderModelRow)}</div>
                </section>
              </div>
            </div>
          )}

          {/* TAB: EINSTELLUNGEN */}
          {tab === "settings" && (
            <div className="space-y-8">
              <header className="pb-5 onda-hairline-b space-y-1.5">
                <h1 className="font-editorial text-[36px] leading-[1.08] tracking-[-0.02em] m-0">
                  Einstellungen
                </h1>
                <p className="text-[13.5px] m-0" style={{ color: "var(--ink-secondary)" }}>
                  Provider, Hotkey, Mikrofon und Systemverhalten.
                </p>
              </header>

              {/* Section: Transkription (STT) */}
              <section className="space-y-2">
                <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0 pb-2">
                  Transkription (STT)
                </h2>
                <div className="onda-hairline-t">
                  <SettingRow
                    title="Spracherkennung (STT)"
                    description="Lokal auf deiner GPU oder über Groq Cloud ohne VRAM-Verbrauch."
                    isLabelForControl
                  >
                    {({ labelId, controlId }) => (
                      <select
                        id={controlId}
                        aria-labelledby={labelId}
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
                    )}
                  </SettingRow>

                  {sttProvider === "groq" && (
                    <div className="py-3 onda-hairline-b">
                      <div className="onda-well p-4 space-y-3">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div>
                            <div className="text-[13.5px] font-medium">Groq Zugangsdaten</div>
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
                            <span>Key prüfen</span>
                          </button>
                        </div>

                        <div className="space-y-1.5">
                          <label
                            htmlFor={groqKeyId}
                            className="block text-[12px] font-medium"
                            style={{ color: "var(--ink-secondary)" }}
                          >
                            Groq API-Key
                          </label>
                          <input
                            id={groqKeyId}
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
                        </div>

                        <div aria-live="polite">
                          {groqTestResult && (
                            <div
                              className="text-[12px] flex items-center gap-1.5"
                              style={{
                                color: groqTestResult.ok
                                  ? "var(--signal-ok)"
                                  : "var(--signal-live)",
                              }}
                            >
                              {groqTestResult.ok ? (
                                <Check size={13} strokeWidth={1.75} className="shrink-0" />
                              ) : (
                                <AlertTriangle size={13} strokeWidth={1.75} className="shrink-0" />
                              )}
                              <span>{groqTestResult.msg}</span>
                            </div>
                          )}
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              </section>

              {/* Section: KI-Bereinigung (Cleanup) */}
              <section className="space-y-2">
                <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0 pb-2">
                  KI-Bereinigung (Cleanup)
                </h2>
                <div className="onda-hairline-t">
                  <SettingRow
                    title="Bereinigungs-Provider"
                    description="OpenRouter für geringste Latenz, lokales Qwen3 oder 0-ms Rust Instant."
                    isLabelForControl
                  >
                    {({ labelId, controlId }) => (
                      <select
                        id={controlId}
                        aria-labelledby={labelId}
                        value={cleanupProvider}
                        onChange={(e) => {
                          const nextProvider = e.target.value as CleanupProvider;
                          onConfigChange({
                            ...config,
                            cleanupProvider: nextProvider,
                            enableAiCleanup:
                              nextProvider !== "instant" || config.cleanupLevel !== "raw",
                          });
                        }}
                        className="onda-input"
                        style={{ width: "220px" }}
                      >
                        <option value="openrouter">OpenRouter (Schnell)</option>
                        <option value="local">Lokal (Qwen3 · Zero-Cloud)</option>
                        <option value="instant">Rust Instant (0 ms)</option>
                      </select>
                    )}
                  </SettingRow>

                  {cleanupProvider === "openrouter" && (
                    <div className="py-3 onda-hairline-b">
                      <div className="onda-well p-4 space-y-3">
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
                            <span>Key prüfen</span>
                          </button>
                        </div>

                        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                          <div className="space-y-1.5">
                            <label
                              htmlFor={openrouterKeyId}
                              className="block text-[12px] font-medium"
                              style={{ color: "var(--ink-secondary)" }}
                            >
                              OpenRouter API-Key
                            </label>
                            <input
                              id={openrouterKeyId}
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
                          </div>

                          <div className="space-y-1.5">
                            <label
                              htmlFor={openrouterModelId}
                              className="block text-[12px] font-medium"
                              style={{ color: "var(--ink-secondary)" }}
                            >
                              Modell
                            </label>
                            <select
                              id={openrouterModelId}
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
                            >
                              {OPENROUTER_PRESETS.map((p) => (
                                <option key={p.id} value={p.id}>
                                  {p.label}
                                </option>
                              ))}
                              <option value="__custom__">Benutzerdefiniertes Modell…</option>
                            </select>
                          </div>
                        </div>

                        {customModelMode && (
                          <div className="space-y-1.5">
                            <label
                              htmlFor={openrouterCustomModelId}
                              className="block text-[12px] font-medium"
                              style={{ color: "var(--ink-secondary)" }}
                            >
                              Benutzerdefinierte Modell-ID
                            </label>
                            <input
                              id={openrouterCustomModelId}
                              value={openrouterModel}
                              onChange={(e) => {
                                setOrTestResult(null);
                                onConfigChange({ ...config, openrouterModel: e.target.value });
                              }}
                              placeholder="z. B. meta-llama/llama-4-scout"
                              className="onda-input font-mono-num"
                            />
                          </div>
                        )}

                        <div aria-live="polite">
                          {orTestResult && (
                            <div
                              className="text-[12px] flex items-center gap-1.5"
                              style={{
                                color: orTestResult.ok ? "var(--signal-ok)" : "var(--signal-live)",
                              }}
                            >
                              {orTestResult.ok ? (
                                <Check size={13} strokeWidth={1.75} className="shrink-0" />
                              ) : (
                                <AlertTriangle size={13} strokeWidth={1.75} className="shrink-0" />
                              )}
                              <span>{orTestResult.msg}</span>
                            </div>
                          )}
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              </section>

              {/* Section: Latenz & Speicher */}
              <section className="space-y-2">
                <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0 pb-2">
                  Latenz & Speicher
                </h2>
                <div className="onda-hairline-t">
                  <SettingRow
                    title="GPU-Beschleunigung"
                    description="CUDA für NVIDIA, Vulkan für AMD/Intel, Metal für Apple Silicon."
                    isLabelForControl
                  >
                    {({ labelId, controlId }) => (
                      <select
                        id={controlId}
                        aria-labelledby={labelId}
                        value={config.gpuBackend}
                        onChange={(e) =>
                          onConfigChange({ ...config, gpuBackend: e.target.value as GpuBackend })
                        }
                        className="onda-input"
                        style={{ width: "210px" }}
                      >
                        <option value="cuda">NVIDIA CUDA</option>
                        <option value="vulkan">Vulkan (AMD / NVIDIA)</option>
                        <option value="metal">Apple Metal (Mac)</option>
                        <option value="cpu">Nur CPU</option>
                      </select>
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Streaming-Verarbeitung"
                    description="Transkribiert lange Diktate schon während des Sprechens."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={streamingEnabled}
                        onChange={(v) => onConfigChange({ ...config, streamingEnabled: v })}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="VRAM Idle Auto-Unload"
                    description={
                      usesLocalEngine
                        ? "Gibt lokalen Grafikspeicher automatisch frei, wenn Onda nicht genutzt wird."
                        : "Nur relevant bei lokaler Spracherkennung oder lokaler KI-Bereinigung."
                    }
                    disabled={!usesLocalEngine}
                    isLabelForControl
                  >
                    {({ labelId, controlId }) => (
                      <select
                        id={controlId}
                        aria-labelledby={labelId}
                        disabled={!usesLocalEngine}
                        value={idleUnloadMinutes}
                        onChange={(e) =>
                          onConfigChange({
                            ...config,
                            idleUnloadMinutes: Number(e.target.value),
                          })
                        }
                        className="onda-input disabled:opacity-50 disabled:cursor-not-allowed"
                        style={{ width: "160px" }}
                      >
                        {UNLOAD_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                    )}
                  </SettingRow>
                </div>
              </section>

              {/* Section: Eingabe & System */}
              <section className="space-y-2">
                <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0 pb-2">
                  Eingabe & System
                </h2>
                <div className="onda-hairline-t">
                  <SettingRow
                    title="Globaler Diktier-Hotkey"
                    description="Systemweite Taste oder Kombination für alle Apps."
                    isLabelForControl
                    alignTop
                  >
                    {({ labelId, controlId }) => (
                      <HotkeyRecorder
                        id={controlId}
                        ariaLabelledBy={labelId}
                        value={config.hotkey}
                        onChange={(hotkey) => onConfigChange({ ...config, hotkey })}
                        presets={dictationHotkeyPresets}
                        conflictHotkey={commandModeEnabled ? commandHotkey : undefined}
                        conflictLabel="Befehlsmodus-Hotkey"
                        platform={hardware.os}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Auslösemodus"
                    description={activeHotkeyModeMeta.hint}
                  >
                    {({ labelId }) => (
                      <div
                        className="onda-segmented h-8 inline-flex items-center p-[2px] rounded-[6px] bg-[var(--bg-well)] border border-[var(--border-hairline)]"
                        role="group"
                        aria-labelledby={labelId}
                      >
                        {HOTKEY_MODE_OPTIONS.map((opt) => {
                          const active = config.hotkeyMode === opt.value;
                          return (
                            <button
                              key={opt.value}
                              type="button"
                              aria-pressed={active}
                              data-active={active ? "true" : "false"}
                              onClick={() =>
                                onConfigChange({ ...config, hotkeyMode: opt.value })
                              }
                              className={`onda-segmented-btn px-3 h-[26px] rounded-[4px] text-[12px] font-medium border-0 cursor-pointer transition-[background-color,color,transform] duration-150 active:scale-[0.98] ${
                                active
                                  ? "bg-[var(--bg-raised)] text-[var(--ink-primary)]"
                                  : "bg-transparent text-[var(--ink-tertiary)] hover:text-[var(--ink-secondary)]"
                              }`}
                            >
                              {opt.label}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Befehlsmodus (Command Mode)"
                    description="Text markieren, Befehl sprechen (z. B. kürzer / Englisch) → ersetzt direkt."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={commandModeEnabled}
                        onChange={(v) => onConfigChange({ ...config, commandModeEnabled: v })}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Befehlsmodus-Hotkey"
                    description="Startet den Sprachbefehl für die aktuelle Textauswahl."
                    disabled={!commandModeEnabled}
                    isLabelForControl
                    alignTop
                  >
                    {({ labelId, controlId }) => (
                      <HotkeyRecorder
                        id={controlId}
                        ariaLabelledBy={labelId}
                        value={commandHotkey}
                        onChange={(next) => onConfigChange({ ...config, commandHotkey: next })}
                        presets={COMMAND_HOTKEY_PRESETS}
                        conflictHotkey={config.hotkey}
                        conflictLabel="Diktier-Hotkey"
                        disabled={!commandModeEnabled}
                        platform={hardware.os}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Mikrofon"
                    description="Bevorzugtes Eingabegerät für Aufnahmen."
                    isLabelForControl
                  >
                    {({ labelId, controlId }) => (
                      <select
                        id={controlId}
                        aria-labelledby={labelId}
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
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Flüstermodus (Auto-Gain)"
                    description="Erhöht die Mikrofonverstärkung automatisch für leises Sprechen und Flüstern."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={whisperMode}
                        onChange={(v) => onConfigChange({ ...config, whisperMode: v })}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Automatisch einfügen"
                    description="Fügt den fertigen Text direkt in das aktive Textfeld ein."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={config.autoPaste}
                        onChange={(v) => onConfigChange({ ...config, autoPaste: v })}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Zwischenablage wiederherstellen"
                    description="Sichert deine vorherige Zwischenablage nach dem Einfügen."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={config.restoreClipboard}
                        onChange={(v) => onConfigChange({ ...config, restoreClipboard: v })}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Sound-Feedback"
                    description="Dezenter Studio-Ton beim Starten, Hands-Free-Einrasten und Einfügen."
                    hint={
                      <div
                        className="text-[11.5px] font-mono-num mt-1"
                        style={{ color: "var(--ink-tertiary)" }}
                      >
                        Start · Hands-Free · Einfügen
                      </div>
                    }
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={config.soundFeedback ?? true}
                        onChange={(v) => onConfigChange({ ...config, soundFeedback: v })}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Floating Pill anzeigen"
                    description="Schwebende Live-Waveform am unteren Bildschirmrand."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={config.showPill}
                        onChange={(v) => onConfigChange({ ...config, showPill: v })}
                      />
                    )}
                  </SettingRow>

                  <SettingRow
                    title="Mit System starten"
                    description="Startet Onda beim Login automatisch im Hintergrund."
                  >
                    {({ labelId }) => (
                      <Toggle
                        ariaLabelledBy={labelId}
                        checked={config.launchAtLogin}
                        onChange={(v) => onConfigChange({ ...config, launchAtLogin: v })}
                      />
                    )}
                  </SettingRow>

                  {hardware.os === "macos" && (
                    <SettingRow
                      title="macOS Bedienhilfen (Einfügen)"
                      description="Erlaubt Onda, diktierten Text per ⌘V automatisch in die aktive App einzufügen."
                    >
                      <div className="flex items-center gap-2">
                        <span
                          className="onda-tag rounded-[4px] px-2 py-0.5 text-[11px] font-mono-num font-medium"
                          style={
                            accessibilityGranted
                              ? {
                                  background: "var(--signal-ok-soft)",
                                  borderColor:
                                    "color-mix(in srgb, var(--signal-ok) 30%, transparent)",
                                  color: "var(--signal-ok)",
                                }
                              : {
                                  background: "var(--accent-soft)",
                                  borderColor:
                                    "color-mix(in srgb, var(--accent) 32%, transparent)",
                                  color: "var(--accent)",
                                }
                          }
                        >
                          {accessibilityGranted ? "Erteilt" : "Fehlt"}
                        </span>
                        {!accessibilityGranted && (
                          <button
                            type="button"
                            onClick={() => {
                              ondaApi
                                .requestAccessibilityPermission(true)
                                .then((ok) => setAccessibilityGranted(ok))
                                .catch(() => {});
                            }}
                            className="onda-btn-primary h-8 px-3 rounded-[6px] text-[12px]"
                          >
                            Bedienhilfen öffnen
                          </button>
                        )}
                      </div>
                    </SettingRow>
                  )}
                </div>
              </section>

              {/* Section: App & Updates */}
              <section className="space-y-2">
                <h2 className="text-[16px] leading-[1.3] font-semibold tracking-[-0.01em] m-0 pb-2">
                  App & Updates
                </h2>
                <div className="onda-hairline-t">
                  {(() => {
                    const appUpdateDl = downloads["app-update"];
                    const isDownloadingUpdate =
                      installingUpdate ||
                      appUpdateDl?.status === "downloading" ||
                      appUpdateDl?.status === "extracting";
                    const isUpdateInstalled = appUpdateDl?.status === "done";
                    const canDirectInstall = Boolean(
                      updateInfo?.downloadUrl && updateInfo?.assetName,
                    );
                    const releaseUrl = updateInfo?.releasePageUrl || GITHUB_RELEASES_URL;
                    const errMessage = updateError ?? appUpdateDl?.error ?? null;
                    const updateRatio = appUpdateDl
                      ? Math.min(100, Math.max(0, appUpdateDl.percent)) / 100
                      : 0;

                    return (
                      <div className="py-4 onda-hairline-b space-y-3.5">
                        <div className="flex flex-wrap sm:flex-nowrap items-center justify-between gap-4">
                          <div className="min-w-0 space-y-0.5">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="text-[13.5px] font-medium">Onda Version</span>
                              <span
                                className="font-mono-num text-[12px]"
                                style={{ color: "var(--ink-tertiary)" }}
                              >
                                {updateInfo?.currentVersion
                                  ? `v${updateInfo.currentVersion}`
                                  : "—"}
                              </span>
                              {updateInfo ? (
                                updateInfo.updateAvailable ? (
                                  <span className="onda-tag onda-tag-accent rounded-[4px] px-1.5 py-0.5 text-[10.5px] font-mono-num font-medium">
                                    v{updateInfo.latestVersion} verfügbar
                                  </span>
                                ) : (
                                  <span
                                    className="onda-tag rounded-[4px] px-1.5 py-0.5 text-[10.5px] font-mono-num font-medium"
                                    style={{
                                      background: "var(--signal-ok-soft)",
                                      borderColor:
                                        "color-mix(in srgb, var(--signal-ok) 30%, transparent)",
                                      color: "var(--signal-ok)",
                                    }}
                                  >
                                    Aktuell
                                  </span>
                                )
                              ) : (
                                <span className="onda-tag rounded-[4px] px-1.5 py-0.5 text-[10.5px] font-mono-num font-medium">
                                  Noch nicht geprüft
                                </span>
                              )}
                            </div>
                            <div
                              className="text-[12.5px]"
                              style={{ color: "var(--ink-secondary)" }}
                            >
                              {isUpdateInstalled
                                ? "Das Update wurde heruntergeladen und der Installer gestartet."
                                : updateInfo?.updateAvailable
                                  ? "Neue Version bereit zum Herunterladen und Installieren."
                                  : "Prüfe auf neue Onda-Releases auf GitHub."}
                            </div>
                          </div>

                          <div className="flex flex-wrap items-center gap-2 shrink-0">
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
                              <span>Updates prüfen</span>
                            </button>

                            {updateInfo?.updateAvailable && isUpdateInstalled && (
                              <span
                                className="onda-tag rounded-[4px] px-2 py-1 text-[11.5px] font-medium inline-flex items-center gap-1.5"
                                style={{
                                  background: "var(--signal-ok-soft)",
                                  borderColor:
                                    "color-mix(in srgb, var(--signal-ok) 30%, transparent)",
                                  color: "var(--signal-ok)",
                                }}
                              >
                                <Check size={12} strokeWidth={2} />
                                <span>Installer gestartet – Schritten folgen</span>
                              </span>
                            )}

                            {updateInfo?.updateAvailable && !isUpdateInstalled && (
                              <>
                                {canDirectInstall ? (
                                  <>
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
                                      ) : (
                                        <>
                                          <Download size={12.5} strokeWidth={1.75} />
                                          <span>Update installieren</span>
                                        </>
                                      )}
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() => openExternalUrl(releaseUrl)}
                                      className="onda-btn onda-btn-ghost onda-btn-sm"
                                    >
                                      <ExternalLink size={12.5} strokeWidth={1.75} />
                                      <span>Auf GitHub laden</span>
                                    </button>
                                  </>
                                ) : (
                                  <button
                                    type="button"
                                    onClick={onInstallUpdate}
                                    className="onda-btn onda-btn-primary onda-btn-sm"
                                  >
                                    <ExternalLink size={12.5} strokeWidth={1.75} />
                                    <span>Auf GitHub laden</span>
                                  </button>
                                )}
                              </>
                            )}
                          </div>
                        </div>

                        {updateInfo?.updateAvailable && updateInfo.releaseNotes.trim() && (
                          <div className="onda-well p-3.5 space-y-2.5">
                            <p
                              className="text-[12.5px] leading-relaxed max-w-[66ch] m-0 whitespace-pre-line selectable"
                              style={{ color: "var(--ink-secondary)" }}
                            >
                              {updateInfo.releaseNotes.trim()}
                            </p>
                            <button
                              type="button"
                              onClick={() => openExternalUrl(releaseUrl)}
                              className="inline-flex items-center gap-1.5 text-[12px] font-medium bg-transparent border-0 p-0 cursor-pointer text-[var(--accent)] hover:underline"
                            >
                              <span>Vollständiges Release auf GitHub ansehen</span>
                              <ExternalLink size={11.5} strokeWidth={1.75} />
                            </button>
                          </div>
                        )}

                        {appUpdateDl &&
                          (appUpdateDl.status === "downloading" ||
                            appUpdateDl.status === "extracting" ||
                            appUpdateDl.status === "done") && (
                            <div className="space-y-1.5 pt-0.5">
                              <div
                                className="flex items-center justify-between text-[11.5px] font-mono-num"
                                style={{ color: "var(--ink-secondary)" }}
                              >
                                <span>
                                  {appUpdateDl.status === "extracting"
                                    ? "Installer wird vorbereitet…"
                                    : appUpdateDl.status === "done"
                                      ? "Installer gestartet – Schritten folgen"
                                      : appUpdateDl.totalBytes > 0
                                        ? `${formatBytesMb(appUpdateDl.downloadedBytes)} / ${formatBytesMb(appUpdateDl.totalBytes)} · ${appUpdateDl.percent.toFixed(0)} %`
                                        : `${appUpdateDl.percent.toFixed(0)} %`}
                                </span>
                                {appUpdateDl.status === "downloading" && (
                                  <span>{appUpdateDl.speedMbS.toFixed(1)} MB/s</span>
                                )}
                              </div>
                              <div
                                className="h-[3px] rounded-[2px] overflow-hidden"
                                style={{ background: "var(--bg-raised)" }}
                              >
                                <div
                                  className="w-full h-full origin-left transition-transform duration-150"
                                  style={{
                                    transform: `scaleX(${
                                      appUpdateDl.status === "done" ||
                                      appUpdateDl.status === "extracting"
                                        ? 1
                                        : updateRatio
                                    })`,
                                    background:
                                      appUpdateDl.status === "done"
                                        ? "var(--signal-ok)"
                                        : "var(--accent)",
                                  }}
                                />
                              </div>
                            </div>
                          )}

                        {errMessage && (
                          <div
                            role="alert"
                            className="p-3 rounded-[6px] space-y-2.5 border"
                            style={{
                              background: "var(--signal-live-soft)",
                              borderColor:
                                "color-mix(in srgb, var(--signal-live) 32%, transparent)",
                            }}
                          >
                            <div
                              className="text-[12px] flex items-start gap-2"
                              style={{ color: "var(--signal-live)" }}
                            >
                              <AlertTriangle size={13.5} strokeWidth={1.75} className="shrink-0 mt-0.5" />
                              <span>
                                {errMessage} – Verbindung prüfen und erneut versuchen oder Release manuell laden.
                              </span>
                            </div>
                            <div className="flex flex-wrap items-center gap-2">
                              <button
                                type="button"
                                onClick={onCheckForUpdates}
                                disabled={checkingUpdate}
                                className="onda-btn onda-btn-secondary onda-btn-sm"
                              >
                                <RefreshCw size={12} strokeWidth={1.75} />
                                <span>Erneut prüfen</span>
                              </button>
                              <button
                                type="button"
                                onClick={() => openExternalUrl(releaseUrl)}
                                className="onda-btn onda-btn-ghost onda-btn-sm"
                              >
                                <ExternalLink size={12} strokeWidth={1.75} />
                                <span>GitHub öffnen</span>
                              </button>
                            </div>
                          </div>
                        )}
                      </div>
                    );
                  })()}
                </div>
              </section>

              <div className="flex flex-wrap items-center justify-between gap-3 pt-2">
                <button
                  type="button"
                  onClick={onOpenOnboarding}
                  className="onda-btn onda-btn-secondary"
                >
                  Setup wiederholen
                </button>
                {history.length > 0 && (
                  <div className="flex items-center gap-2">
                    {confirmClearHistory ? (
                      <>
                        <button
                          type="button"
                          onClick={async () => {
                            await ondaApi.clearHistory();
                            setConfirmClearHistory(false);
                            await onRefreshAll();
                          }}
                          className="h-9 px-3.5 rounded-[6px] text-[13px] font-medium border border-[var(--signal-live)] bg-[var(--signal-live-soft)] text-[var(--signal-live)] cursor-pointer transition-[background-color,color,transform] duration-150 active:scale-[0.98]"
                        >
                          Wirklich löschen?
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmClearHistory(false)}
                          className="onda-btn onda-btn-ghost rounded-[6px]"
                        >
                          Abbrechen
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmClearHistory(true)}
                        className="onda-btn onda-btn-ghost"
                        style={{ color: "var(--signal-live)" }}
                      >
                        Verlauf leeren
                      </button>
                    )}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>
      </main>
      </div>
    </div>
  );
}

interface SettingRowIds {
  labelId: string;
  controlId: string;
}

function SettingRow({
  title,
  description,
  hint,
  disabled,
  isLabelForControl,
  alignTop,
  children,
}: {
  title: string;
  description: string;
  hint?: React.ReactNode;
  disabled?: boolean;
  isLabelForControl?: boolean;
  alignTop?: boolean;
  children: React.ReactNode | ((ids: SettingRowIds) => React.ReactNode);
}) {
  const labelId = useId();
  const controlId = useId();

  return (
    <div
      className={`py-3.5 onda-hairline-b flex flex-wrap sm:flex-nowrap justify-between gap-4 ${
        alignTop ? "items-start" : "items-center"
      } ${disabled ? "opacity-50" : ""}`}
    >
      <div className="min-w-0">
        {isLabelForControl ? (
          <label
            id={labelId}
            htmlFor={controlId}
            className="text-[13.5px] font-medium block cursor-pointer"
          >
            {title}
          </label>
        ) : (
          <div id={labelId} className="text-[13.5px] font-medium">
            {title}
          </div>
        )}
        <div className="text-[12.5px] mt-0.5" style={{ color: "var(--ink-secondary)" }}>
          {description}
        </div>
        {hint}
      </div>
      <div className={alignTop ? "min-w-0 sm:max-w-[420px]" : "shrink-0"}>
        {typeof children === "function" ? children({ labelId, controlId }) : children}
      </div>
    </div>
  );
}

function StyleRuleRow({
  rule,
  onCommit,
  onDelete,
}: {
  rule: AppStyleRule;
  onCommit: (updated: AppStyleRule) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
}) {
  const [editingIdentity, setEditingIdentity] = useState(false);
  const [labelDraft, setLabelDraft] = useState(rule.label);
  const [patternDraft, setPatternDraft] = useState(rule.appPattern);
  const [instructionDraft, setInstructionDraft] = useState(rule.customInstruction);

  useEffect(() => {
    setLabelDraft(rule.label);
    setPatternDraft(rule.appPattern);
    setInstructionDraft(rule.customInstruction);
  }, [rule.label, rule.appPattern, rule.customInstruction]);

  const commitIdentity = () => {
    const nextLabel = labelDraft.trim() || rule.label;
    const nextPattern = normalizeAppPattern(patternDraft) || rule.appPattern;
    setLabelDraft(nextLabel);
    setPatternDraft(nextPattern);
    setEditingIdentity(false);
    if (nextLabel !== rule.label || nextPattern !== rule.appPattern) {
      void onCommit({ ...rule, label: nextLabel, appPattern: nextPattern });
    }
  };

  const cancelIdentity = () => {
    setLabelDraft(rule.label);
    setPatternDraft(rule.appPattern);
    setEditingIdentity(false);
  };

  const commitInstruction = () => {
    const nextInstruction = instructionDraft.trim();
    if (nextInstruction !== rule.customInstruction) {
      void onCommit({ ...rule, customInstruction: nextInstruction });
    }
  };

  return (
    <div className="group py-4 onda-hairline-b space-y-2.5">
      <div className="flex flex-wrap sm:flex-nowrap items-start justify-between gap-3">
        <div className="min-w-0 flex-1 space-y-1">
          {editingIdentity ? (
            <div className="space-y-1.5 max-w-[360px]">
              <input
                value={labelDraft}
                onChange={(e) => setLabelDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    commitIdentity();
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    cancelIdentity();
                  }
                }}
                aria-label="Regelname bearbeiten"
                className="onda-input text-[12.5px]"
                style={{ height: "32px" }}
                autoFocus
              />
              <input
                value={patternDraft}
                onChange={(e) => setPatternDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    commitIdentity();
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    cancelIdentity();
                  }
                }}
                aria-label="Prozessnamen bearbeiten"
                placeholder="code, cursor, zed"
                className="onda-input font-mono-num text-[12px]"
                style={{ height: "32px" }}
              />
              <div className="flex items-center gap-1.5 pt-0.5">
                <button
                  type="button"
                  onClick={commitIdentity}
                  className="onda-btn onda-btn-secondary onda-btn-sm"
                  style={{ height: "26px", padding: "0 10px" }}
                >
                  Speichern
                </button>
                <button
                  type="button"
                  onClick={cancelIdentity}
                  className="onda-btn onda-btn-ghost onda-btn-sm"
                  style={{ height: "26px", padding: "0 10px" }}
                >
                  Abbrechen
                </button>
              </div>
            </div>
          ) : (
            <>
              <div className="flex items-center gap-1.5">
                <span className="text-[14px] font-medium truncate">{rule.label}</span>
                <button
                  type="button"
                  onClick={() => setEditingIdentity(true)}
                  aria-label={`${rule.label} bearbeiten`}
                  title="Name und Prozesse bearbeiten"
                  className="onda-icon-btn w-6 h-6 rounded-[6px] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 shrink-0"
                >
                  <Pencil size={12.5} strokeWidth={1.75} />
                </button>
              </div>
              <div
                className="font-mono-num text-[11.5px] leading-[1.45] break-words"
                style={{ color: "var(--ink-tertiary)" }}
              >
                {formatAppPatternDisplay(rule.appPattern)}
              </div>
            </>
          )}
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <div
            className="onda-segmented h-8 inline-flex items-center p-[2px] rounded-[6px] bg-[var(--bg-well)] border border-[var(--border-hairline)]"
            role="group"
            aria-label={`Tonfall für ${rule.label}`}
          >
            {APP_TONE_OPTIONS.map((opt) => {
              const active = rule.tone === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  aria-pressed={active}
                  data-active={active ? "true" : "false"}
                  title={opt.hint}
                  onClick={() => {
                    if (rule.tone !== opt.value) {
                      void onCommit({ ...rule, tone: opt.value });
                    }
                  }}
                  className={`onda-segmented-btn px-2.5 h-[26px] rounded-[4px] text-[12px] font-medium border-0 cursor-pointer transition-[background-color,color,transform] duration-150 active:scale-[0.98] ${
                    active
                      ? "bg-[var(--bg-raised)] text-[var(--ink-primary)]"
                      : "bg-transparent text-[var(--ink-tertiary)] hover:text-[var(--ink-secondary)]"
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => void onDelete(rule.id)}
            className="onda-row-delete w-7 h-7 p-0 rounded-[6px] shrink-0 flex items-center justify-center border-0 bg-transparent cursor-pointer text-[var(--ink-tertiary)] hover:text-[var(--signal-live)] hover:bg-[var(--signal-live-soft)] transition-[background-color,color,opacity,transform] duration-150 active:scale-[0.98]"
            aria-label={`${rule.label} löschen`}
            title="Regel löschen"
          >
            <Trash2 size={13} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      <input
        value={instructionDraft}
        onChange={(e) => setInstructionDraft(e.target.value)}
        onBlur={commitInstruction}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            e.currentTarget.blur();
          }
        }}
        aria-label={`Eigene Stil-Anweisung für ${rule.label}`}
        placeholder="Optionale KI-Anweisung (z. B. Immer duzen, kurze Sätze, Fachbegriffe behalten)…"
        className="onda-input text-[12.5px]"
        style={{ height: "32px" }}
      />
    </div>
  );
}

function Toggle({
  checked,
  onChange,
  ariaLabelledBy,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  ariaLabelledBy?: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-labelledby={ariaLabelledBy}
      data-checked={checked ? "true" : "false"}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className="onda-switch w-9 h-5 rounded-[4px] p-[2px] border cursor-pointer inline-flex items-center transition-[background-color,border-color,transform] duration-150 active:scale-[0.98] disabled:opacity-45 disabled:cursor-not-allowed"
      style={{
        background: checked ? "var(--accent)" : "var(--bg-well)",
        borderColor: checked ? "var(--accent)" : "var(--border-subtle)",
      }}
    >
      <span
        className="onda-switch-thumb block w-[14px] h-[14px] rounded-[2px] transition-transform duration-150"
        style={{
          background: checked ? "var(--accent-ink)" : "var(--ink-secondary)",
          transform: checked ? "translateX(16px)" : "translateX(0px)",
        }}
      />
    </button>
  );
}
