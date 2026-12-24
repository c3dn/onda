import { useMemo, useState } from "react";
import { Check, ChevronDown, Copy, Mic, Search, Square, Trash2 } from "lucide-react";
import { formatAppName, formatDay, formatSeconds, formatTime } from "../lib/format";
import { LANGUAGES } from "../lib/providers";
import { ondaApi } from "../lib/tauri";
import type { CleanupLevel, DictationEntry, OndaConfig } from "../types/onda";
import { formatHotkeyLabel } from "./HotkeyRecorder";
import { Empty, Hint, Keys, Notice, PageHeader, Segmented, Select } from "./ui";

export const CLEANUP_LEVELS: { value: CleanupLevel; label: string; hint: string }[] = [
  { value: "raw", label: "Wörtlich", hint: "Genau das, was erkannt wurde" },
  { value: "light", label: "Leicht", hint: "Ohne Füllwörter und Versprecher, mit Satzzeichen" },
  { value: "polished", label: "Geglättet", hint: "Zusätzlich klarer formuliert" },
];

export function DictationsPage({
  history,
  config,
  platform,
  isRecording,
  onConfigChange,
  onRefresh,
}: {
  history: DictationEntry[];
  config: OndaConfig;
  platform: string;
  isRecording: boolean;
  onConfigChange: (cfg: OndaConfig) => Promise<void>;
  onRefresh: () => Promise<void>;
}) {
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [openId, setOpenId] = useState<string | null>(null);

  const days = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const groups: { day: string; words: number; entries: DictationEntry[] }[] = [];
    for (const entry of history) {
      if (needle && !entry.appliedText.toLowerCase().includes(needle)) continue;
      const day = formatDay(entry.createdAt);
      if (groups[groups.length - 1]?.day !== day) groups.push({ day, words: 0, entries: [] });
      const group = groups[groups.length - 1];
      group.entries.push(entry);
      group.words += entry.appliedText.split(/\s+/).filter(Boolean).length;
    }
    return groups;
  }, [history, query]);

  const toggle = async () => {
    setError(null);
    try {
      if (isRecording) {
        await ondaApi.stopDictation();
        await onRefresh();
      } else {
        await ondaApi.startDictation();
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const keys = <Keys label={formatHotkeyLabel(config.hotkey, platform) || config.hotkey} />;

  return (
    <>
      <PageHeader
        title="Diktate"
        action={
          <button
            type="button"
            onClick={toggle}
            className={`btn ${isRecording ? "btn-live" : "btn-primary"}`}
          >
            {isRecording ? (
              <Square size={11} strokeWidth={2} fill="currentColor" />
            ) : (
              <Mic size={15} strokeWidth={1.75} />
            )}
            {isRecording ? "Beenden" : "Diktieren"}
          </button>
        }
      >
        {config.hotkeyMode === "toggle" ? (
          <>Drücke {keys} zum Starten und noch einmal zum Einfügen.</>
        ) : config.hotkeyMode === "smart" ? (
          <>Halte {keys} und sprich. Zweimal tippen nimmt freihändig auf.</>
        ) : (
          <>Halte {keys} und sprich. Beim Loslassen steht der Text an deinem Cursor.</>
        )}
      </PageHeader>

      {error && (
        <div className="mb-5">
          <Notice tone="error">{error}</Notice>
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2.5 mb-7">
        <Segmented
          label="Überarbeitung"
          value={config.cleanupLevel}
          options={CLEANUP_LEVELS}
          onChange={(cleanupLevel) => void onConfigChange({ ...config, cleanupLevel })}
        />
        <Select
          label="Sprache"
          width={218}
          value={config.language}
          options={LANGUAGES}
          onChange={(language) => void onConfigChange({ ...config, language })}
        />
        {history.length > 0 && (
          <div className="relative flex-1 min-w-[150px]">
            <Search
              size={14}
              strokeWidth={1.75}
              className="quiet absolute left-[11px] top-[10px] pointer-events-none"
            />
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              aria-label="Diktate durchsuchen"
              placeholder="Suchen"
              className="field"
              style={{ paddingLeft: 32 }}
            />
          </div>
        )}
      </div>

      {history.length === 0 && (
        <Empty title="Noch keine Diktate">
          Klicke in ein beliebiges Textfeld, zum Beispiel in einer E-Mail, und sprich deinen ersten
          Satz.
        </Empty>
      )}
      {history.length > 0 && days.length === 0 && (
        <Empty title="Nichts gefunden">In deinen Diktaten kommt „{query.trim()}“ nicht vor.</Empty>
      )}

      {days.map((group) => (
        <section key={group.day} className="mb-7">
          <div className="flex items-baseline justify-between mb-1.5">
            <h2 className="section-title">{group.day}</h2>
            <span className="quiet numbers text-[13px]">
              {group.words.toLocaleString("de-DE")} {group.words === 1 ? "Wort" : "Wörter"}
            </span>
          </div>
          {group.entries.map((entry) => (
            <Entry
              key={entry.id}
              entry={entry}
              open={openId === entry.id}
              onToggle={() => setOpenId(openId === entry.id ? null : entry.id)}
              onRefresh={onRefresh}
            />
          ))}
        </section>
      ))}
    </>
  );
}

function Entry({
  entry,
  open,
  onToggle,
  onRefresh,
}: {
  entry: DictationEntry;
  open: boolean;
  onToggle: () => void;
  onRefresh: () => Promise<void>;
}) {
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const changed = entry.usedAiCleanup && entry.rawText.trim() !== entry.cleanedText.trim();
  const app = formatAppName(entry.activeApp);
  const details = [
    app && `in ${app}`,
    `erkannt in ${formatSeconds(entry.sttMs)}${entry.sttProviderLabel ? ` (${entry.sttProviderLabel})` : ""}`,
    entry.usedAiCleanup &&
      `überarbeitet in ${formatSeconds(entry.llmMs)}${entry.cleanupProviderLabel ? ` (${entry.cleanupProviderLabel})` : ""}`,
  ].filter(Boolean);

  const run = async (work: () => Promise<unknown>) => {
    setError(null);
    try {
      await work();
      await onRefresh();
    } catch (e) {
      setError(String(e));
    }
  };

  const copy = async () => {
    await ondaApi.copyText(entry.appliedText);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1400);
  };

  return (
    <article className="entry grid grid-cols-[46px_1fr_auto] gap-x-3" data-open={open}>
      <time className="quiet numbers text-[13px] pt-[2px]">{formatTime(entry.createdAt)}</time>

      <div className="min-w-0">
        <p className={`reading selectable whitespace-pre-wrap ${open ? "" : "line-clamp-4"}`}>
          {entry.appliedText}
        </p>
        {entry.note && <Hint tone="warn">{entry.note}</Hint>}
        {open && (
          <div className="mt-3 pb-1.5">
            {changed && (
              <div className="mb-3">
                <div className="quiet text-[13px]">
                  {entry.revertedToRaw
                    ? "Überarbeitet"
                    : entry.isCommandMode
                      ? "Dein Befehl"
                      : "Gesprochen"}
                </div>
                <p className="reading muted selectable whitespace-pre-wrap">
                  {entry.revertedToRaw ? entry.cleanedText : entry.rawText}
                </p>
              </div>
            )}
            <p className="quiet text-[13px]">
              {details.join(", ").replace(/^./, (c) => c.toUpperCase())}
            </p>
            <div className="flex items-center gap-1.5 mt-3">
              {changed && (
                <button
                  type="button"
                  className="btn btn-small"
                  onClick={() => run(() => ondaApi.toggleUndoAiEdit(entry.id))}
                >
                  {entry.revertedToRaw ? "Überarbeiteten Text nehmen" : "Gesprochenen Text nehmen"}
                </button>
              )}
              <button
                type="button"
                className="btn btn-small btn-quiet"
                onClick={() => run(() => ondaApi.deleteHistoryEntry(entry.id))}
              >
                <Trash2 size={13} strokeWidth={1.75} />
                Löschen
              </button>
            </div>
          </div>
        )}
        {error && <Hint tone="error">{error}</Hint>}
      </div>

      <div className="entry-actions flex items-start gap-0.5 -my-0.5">
        <button
          type="button"
          onClick={copy}
          aria-label={copied ? "Kopiert" : "Kopieren"}
          title="Kopieren"
          className="btn btn-quiet btn-icon"
        >
          {copied ? (
            <Check size={15} strokeWidth={2} style={{ color: "var(--signal-ok)" }} />
          ) : (
            <Copy size={14} strokeWidth={1.75} />
          )}
        </button>
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={open}
          aria-label="Einzelheiten"
          title="Einzelheiten"
          className="btn btn-quiet btn-icon"
        >
          <ChevronDown size={15} strokeWidth={1.75} className={open ? "rotate-180" : ""} />
        </button>
      </div>
    </article>
  );
}
