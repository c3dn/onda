import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { formatSize } from "../lib/format";
import {
  cleanupModelName,
  cleanupReady,
  PROVIDER_NAMES,
  sttModelName,
  sttReady,
} from "../lib/providers";
import { ondaApi } from "../lib/tauri";
import type {
  DownloadProgress,
  EngineStatus,
  GpuBackend,
  HardwareInfo,
  HotkeyMode,
  ModelSpec,
  OndaConfig,
  UpdateInfo,
} from "../types/onda";
import { AiSettings } from "./AiSettings";
import { HotkeyRecorder, type HotkeyPreset } from "./HotkeyRecorder";
import {
  ConfirmButton,
  Hint,
  Notice,
  Progress,
  Section,
  Segmented,
  Select,
  SettingRow,
  Spinner,
  Toggle,
} from "./ui";

export type SettingsTab = "general" | "ai" | "models" | "about";

const TABS: { value: SettingsTab; label: string }[] = [
  { value: "general", label: "Allgemein" },
  { value: "ai", label: "Sprache und KI" },
  { value: "models", label: "Lokale Modelle" },
  { value: "about", label: "Über Onda" },
];

export const HOTKEY_MODES: { value: HotkeyMode; label: string }[] = [
  { value: "smart", label: "Beides" },
  { value: "pushToTalk", label: "Halten" },
  { value: "toggle", label: "Antippen" },
];

export const HOTKEY_MODE_TEXT: Record<HotkeyMode, string> = {
  smart: "Halten und sprechen, oder zweimal tippen und freihändig sprechen.",
  pushToTalk: "Halten und sprechen. Beim Loslassen wird eingefügt.",
  toggle: "Einmal drücken zum Starten, noch einmal zum Einfügen.",
};

const COMMAND_PRESETS: HotkeyPreset[] = [
  { value: "Control+Shift+Space", label: "Strg + Shift + Space" },
  { value: "Alt+Shift+E", label: "Alt + Shift + E" },
  { value: "Mouse5", label: "Maus 5" },
];

const PASTE_LAST_PRESETS: HotkeyPreset[] = [
  { value: "Alt+Shift+Z", label: "Alt + Shift + Z" },
  { value: "Control+Alt+V", label: "Strg + Alt + V" },
];

export function dictationPresets(os: string): HotkeyPreset[] {
  return [
    { value: "ControlRight", label: "Rechts-Strg" },
    { value: "Control+Super", label: os === "macos" ? "Strg + ⌘" : "Strg + Win" },
    { value: "Control+Alt", label: "Strg + Alt" },
    { value: "Alt+Space", label: "Alt + Space" },
    { value: "Mouse4", label: "Maus 4" },
  ];
}

const GPU_BACKENDS: { value: GpuBackend; label: string }[] = [
  { value: "cuda", label: "CUDA (NVIDIA)" },
  { value: "vulkan", label: "Vulkan (AMD, Intel)" },
  { value: "metal", label: "Metal (Apple)" },
  { value: "cpu", label: "Nur Prozessor" },
];

const UNLOAD_TIMES = [
  { value: "0", label: "Nie" },
  { value: "2", label: "Nach 2 Minuten" },
  { value: "5", label: "Nach 5 Minuten" },
  { value: "15", label: "Nach 15 Minuten" },
];

export interface UpdateProps {
  info: UpdateInfo | null;
  checking: boolean;
  installing: boolean;
  error: string | null;
  onCheck: () => Promise<void>;
  onInstall: () => Promise<void>;
}

interface SettingsProps {
  tab: SettingsTab;
  onTab: (tab: SettingsTab) => void;
  config: OndaConfig;
  hardware: HardwareInfo;
  models: ModelSpec[];
  engine: EngineStatus;
  microphones: string[];
  downloads: Record<string, DownloadProgress>;
  accessibilityGranted: boolean;
  hasHistory: boolean;
  update: UpdateProps;
  onConfigChange: (cfg: OndaConfig) => Promise<void>;
  onRefresh: () => Promise<void>;
  onOpenOnboarding: () => void;
}

export function SettingsPage(props: SettingsProps) {
  const { tab, onTab, config, models, onConfigChange } = props;
  return (
    <>
      <h1 className="page-title mb-4">Einstellungen</h1>
      <div className="mb-8">
        <Segmented label="Bereich" value={tab} options={TABS} onChange={onTab} />
      </div>
      {tab === "general" && <General {...props} />}
      {tab === "ai" && (
        <>
          <AiSettings
            config={config}
            models={models}
            onConfigChange={onConfigChange}
            onOpenModels={() => onTab("models")}
          />
          <Performance {...props} />
        </>
      )}
      {tab === "models" && <Models {...props} />}
      {tab === "about" && <About {...props} />}
    </>
  );
}

function General({
  config,
  hardware,
  microphones,
  accessibilityGranted,
  onConfigChange,
}: SettingsProps) {
  const change = (patch: Partial<OndaConfig>) => void onConfigChange({ ...config, ...patch });
  return (
    <>
      <Section title="Tasten">
        <SettingRow title="Diktieren" description={HOTKEY_MODE_TEXT[config.hotkeyMode]} stacked>
          {({ labelId, controlId }) => (
            <div className="flex flex-col gap-3">
              <Segmented
                label="Auslösen"
                value={config.hotkeyMode}
                options={HOTKEY_MODES}
                onChange={(hotkeyMode) => change({ hotkeyMode })}
              />
              <HotkeyRecorder
                id={controlId}
                ariaLabelledBy={labelId}
                value={config.hotkey}
                onChange={(hotkey) => change({ hotkey })}
                presets={dictationPresets(hardware.os)}
                conflictHotkey={config.commandModeEnabled ? config.commandHotkey : undefined}
                conflictLabel="den Befehlsmodus"
                platform={hardware.os}
              />
            </div>
          )}
        </SettingRow>
        <SettingRow
          title="Befehle"
          description="Text markieren, Taste halten und sagen, was damit passieren soll, etwa „kürzer“ oder „auf Englisch“."
        >
          {(ids) => (
            <Toggle
              ids={ids}
              checked={config.commandModeEnabled}
              onChange={(commandModeEnabled) => change({ commandModeEnabled })}
            />
          )}
        </SettingRow>
        {config.commandModeEnabled && (
          <SettingRow title="Taste für Befehle" stacked>
            {({ labelId, controlId }) => (
              <HotkeyRecorder
                id={controlId}
                ariaLabelledBy={labelId}
                value={config.commandHotkey}
                onChange={(commandHotkey) => change({ commandHotkey })}
                presets={COMMAND_PRESETS}
                conflictHotkey={config.hotkey}
                conflictLabel="das Diktieren"
                platform={hardware.os}
              />
            )}
          </SettingRow>
        )}
        <SettingRow
          title="Letztes Diktat noch einmal einfügen"
          description="Hilft, wenn der Cursor beim ersten Mal an der falschen Stelle stand."
          stacked
        >
          {({ labelId, controlId }) => (
            <HotkeyRecorder
              id={controlId}
              ariaLabelledBy={labelId}
              value={config.pasteLastHotkey}
              onChange={(pasteLastHotkey) => change({ pasteLastHotkey })}
              presets={PASTE_LAST_PRESETS}
              conflictHotkey={config.hotkey}
              conflictLabel="das Diktieren"
              platform={hardware.os}
            />
          )}
        </SettingRow>
      </Section>

      <Section title="Aufnahme und Einfügen">
        <SettingRow title="Mikrofon">
          {(ids) => (
            <Select
              ids={ids}
              width={280}
              value={config.microphoneName ?? ""}
              options={[
                { value: "", label: "Standard des Systems" },
                ...microphones.map((m) => ({ value: m, label: m })),
              ]}
              onChange={(name) => change({ microphoneName: name || null })}
            />
          )}
        </SettingRow>
        <SettingRow title="Flüstermodus" description="Hebt leise Sprache vor dem Erkennen an.">
          {(ids) => (
            <Toggle
              ids={ids}
              checked={config.whisperMode}
              onChange={(whisperMode) => change({ whisperMode })}
            />
          )}
        </SettingRow>
        <SettingRow
          title="Text automatisch einfügen"
          description="Sonst liegt er nur in der Zwischenablage."
        >
          {(ids) => (
            <Toggle
              ids={ids}
              checked={config.autoPaste}
              onChange={(autoPaste) => change({ autoPaste })}
            />
          )}
        </SettingRow>
        <SettingRow
          title="Zwischenablage behalten"
          description="Was du vorher kopiert hattest, ist nach dem Einfügen wieder da."
        >
          {(ids) => (
            <Toggle
              ids={ids}
              checked={config.restoreClipboard}
              onChange={(restoreClipboard) => change({ restoreClipboard })}
            />
          )}
        </SettingRow>
        <SettingRow title="Töne" description="Beim Starten und beim Einfügen.">
          {(ids) => (
            <Toggle
              ids={ids}
              checked={config.soundFeedback}
              onChange={(soundFeedback) => change({ soundFeedback })}
            />
          )}
        </SettingRow>
        {hardware.os === "macos" && (
          <SettingRow
            title="Bedienungshilfen"
            description="macOS verlangt diese Freigabe, damit Onda Text einfügen darf."
          >
            {accessibilityGranted ? (
              <span className="muted">Erteilt</span>
            ) : (
              <button
                type="button"
                className="btn"
                onClick={() => void ondaApi.requestAccessibilityPermission(true)}
              >
                Freigeben
              </button>
            )}
          </SettingRow>
        )}
      </Section>

      <Section title="Leiste">
        <SettingRow
          title="Beim Diktieren anzeigen"
          description="Zeigt über allen Fenstern, ob Onda zuhört. Du kannst sie mit der Maus verschieben."
        >
          {(ids) => (
            <div className="flex items-center gap-3">
              {config.pillPosition && (
                <button
                  type="button"
                  className="btn btn-small"
                  onClick={() => void ondaApi.dragPill("reset")}
                >
                  Position zurücksetzen
                </button>
              )}
              <Toggle
                ids={ids}
                checked={config.showPill}
                onChange={(showPill) => change({ showPill })}
              />
            </div>
          )}
        </SettingRow>
        <SettingRow
          title="Auch dazwischen anzeigen"
          description="Als schmaler Strich, der ein Diktat startet, wenn du ihn anklickst. Im Vollbild verschwindet er."
          disabled={!config.showPill}
        >
          {(ids) => (
            <Toggle
              ids={ids}
              disabled={!config.showPill}
              checked={config.pillAlwaysVisible}
              onChange={(pillAlwaysVisible) => change({ pillAlwaysVisible })}
            />
          )}
        </SettingRow>
      </Section>

      <Section title="Programm">
        <SettingRow title="Darstellung">
          {(ids) => (
            <Segmented
              labelledBy={ids.labelId}
              value={config.theme}
              options={[
                { value: "light", label: "Hell" },
                { value: "dark", label: "Dunkel" },
              ]}
              onChange={(theme) => change({ theme })}
            />
          )}
        </SettingRow>
        <SettingRow title="Mit dem Computer starten">
          {(ids) => (
            <Toggle
              ids={ids}
              checked={config.launchAtLogin}
              onChange={(launchAtLogin) => change({ launchAtLogin })}
            />
          )}
        </SettingRow>
      </Section>
    </>
  );
}

function Performance({ config, onConfigChange }: SettingsProps) {
  const change = (patch: Partial<OndaConfig>) => void onConfigChange({ ...config, ...patch });
  const usesGpu = config.sttProvider === "local" || config.cleanupProvider === "local";
  return (
    <Section title="Geschwindigkeit">
      <SettingRow
        title="Schon beim Sprechen erkennen"
        description="Bei langen Diktaten ist der Text dann fast sofort da."
      >
        {(ids) => (
          <Toggle
            ids={ids}
            checked={config.streamingEnabled}
            onChange={(streamingEnabled) => change({ streamingEnabled })}
          />
        )}
      </SettingRow>
      {usesGpu && (
        <>
          <SettingRow title="Grafikkarte ansprechen über">
            {(ids) => (
              <Select
                ids={ids}
                value={config.gpuBackend}
                options={GPU_BACKENDS}
                onChange={(gpuBackend) => change({ gpuBackend })}
              />
            )}
          </SettingRow>
          <SettingRow
            title="Grafikspeicher freigeben"
            description="Danach dauert das nächste Diktat einmalig länger, weil das Modell neu lädt."
          >
            {(ids) => (
              <Select
                ids={ids}
                value={String(config.idleUnloadMinutes)}
                options={UNLOAD_TIMES}
                onChange={(minutes) => change({ idleUnloadMinutes: Number(minutes) })}
              />
            )}
          </SettingRow>
        </>
      )}
    </Section>
  );
}

function Models({
  config,
  hardware,
  models,
  engine,
  downloads,
  onConfigChange,
  onRefresh,
}: SettingsProps) {
  const [restarting, setRestarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const state = (installed: boolean, running: boolean) =>
    running ? "geladen" : installed ? "lädt beim nächsten Diktat" : "noch nicht installiert";
  const engineDownloads = Object.values(downloads).filter(
    (d) => d.id.startsWith("engine-") && (d.status === "downloading" || d.status === "extracting"),
  );

  const restart = async () => {
    setRestarting(true);
    setError(null);
    try {
      await ondaApi.restartEngines();
      await onRefresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setRestarting(false);
    }
  };

  const activate = (m: ModelSpec) =>
    onConfigChange(
      m.kind === "stt"
        ? { ...config, sttProvider: "local", selectedSttModel: m.id }
        : { ...config, cleanupProvider: "local", selectedLlmModel: m.id, enableAiCleanup: true },
    );

  const list = (kind: ModelSpec["kind"]) =>
    models
      .filter((m) => m.kind === kind)
      .map((m) => (
        <ModelRow
          key={m.id}
          model={m}
          inUse={
            kind === "stt"
              ? config.sttProvider === "local" && config.selectedSttModel === m.id
              : config.cleanupProvider === "local" && config.selectedLlmModel === m.id
          }
          recommended={
            m.id === hardware.recommendedSttModel || m.id === hardware.recommendedLlmModel
          }
          vramGb={hardware.gpuVramGb}
          download={downloads[m.id]}
          onActivate={() => activate(m)}
          onRefresh={onRefresh}
        />
      ));

  return (
    <>
      <Section
        title="Zurzeit"
        aside={
          <button type="button" onClick={restart} disabled={restarting} className="btn btn-small">
            {restarting && <Spinner size={12} />}
            Neu starten
          </button>
        }
      >
        <StatusRow
          title="Spracherkennung"
          ready={sttReady(config, engine)}
          model={sttModelName(config, models)}
          state={
            config.sttProvider === "local"
              ? state(engine.whisperInstalled, engine.whisperRunning)
              : `über ${PROVIDER_NAMES[config.sttProvider]}`
          }
        />
        <StatusRow
          title="Überarbeitung"
          ready={cleanupReady(config, engine)}
          model={cleanupModelName(config, models)}
          state={
            config.cleanupProvider === "local"
              ? state(engine.llamaInstalled, engine.llamaRunning)
              : config.cleanupProvider === "instant"
                ? "nur mit Regeln"
                : `über ${PROVIDER_NAMES[config.cleanupProvider]}`
          }
        />
        <div className="row flex justify-between gap-6">
          <span className="muted">Grafikkarte</span>
          <span>
            {hardware.gpuName}
            {hardware.gpuVramGb && (
              <span className="muted">
                {" "}
                mit {Math.round(hardware.gpuVramGb)} GB
              </span>
            )}
          </span>
        </div>
        {engineDownloads.map((d) => (
          <div key={d.id} className="row">
            <DownloadLine download={d} />
          </div>
        ))}
      </Section>

      {(error ?? engine.lastError) && (
        <div className="mb-8">
          <Notice tone="error">{error ?? engine.lastError}</Notice>
        </div>
      )}

      <Section title="Spracherkennung">{list("stt")}</Section>
      <Section title="Überarbeitung">{list("llm")}</Section>
    </>
  );
}

function StatusRow({
  title,
  model,
  state,
  ready,
}: {
  title: string;
  model: string;
  state: string;
  ready: boolean;
}) {
  return (
    <div className="row flex justify-between gap-6">
      <span className="muted">{title}</span>
      <span className="text-right">
        {model}
        <span style={{ color: ready ? "var(--ink-secondary)" : "var(--signal-warn)" }}>
          , {state}
        </span>
      </span>
    </div>
  );
}

function DownloadLine({ download: d }: { download: DownloadProgress }) {
  const mb = (bytes: number) => formatSize(bytes / 1_048_576);
  return (
    <>
      <div className="muted numbers flex justify-between text-[13px] mb-1.5">
        <span>
          {d.status === "extracting"
            ? "Wird entpackt"
            : d.totalBytes > 0
              ? `${mb(d.downloadedBytes)} von ${mb(d.totalBytes)}`
              : d.label}
        </span>
        {d.status === "downloading" && <span>{d.speedMbS.toFixed(0)} MB/s</span>}
      </div>
      <Progress value={d.status === "extracting" ? 1 : d.percent / 100} />
    </>
  );
}

function ModelRow({
  model: m,
  inUse,
  recommended,
  vramGb,
  download,
  onActivate,
  onRefresh,
}: {
  model: ModelSpec;
  inUse: boolean;
  recommended: boolean;
  vramGb: number | null;
  download?: DownloadProgress;
  onActivate: () => Promise<void>;
  onRefresh: () => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const loading = download?.status === "downloading" || download?.status === "extracting";
  const tooBig = vramGb !== null && m.minVramGb > vramGb + 0.5;

  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
      await onRefresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="row">
      <div className="flex items-start justify-between gap-6">
        <div className="min-w-0">
          <div>
            <span className="font-medium">{m.name}</span>
            {recommended && <span className="muted">, empfohlen für deine Grafikkarte</span>}
          </div>
          <p className="muted text-[13px] mt-0.5 max-w-[60ch]">{m.description}</p>
          <p className="quiet numbers text-[13px] mt-0.5">
            {formatSize(m.sizeMb)} Download, braucht etwa{" "}
            {m.minVramGb.toLocaleString("de-DE")} GB Grafikspeicher
            {tooBig && <span style={{ color: "var(--signal-warn)" }}>, mehr als du hast</span>}
          </p>
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          {inUse ? (
            <span className="text-[13px] font-medium">In Benutzung</span>
          ) : m.isInstalled ? (
            <>
              <button
                type="button"
                disabled={busy}
                onClick={() => run(onActivate)}
                className="btn btn-small"
              >
                Verwenden
              </button>
              <ConfirmButton
                label="Löschen"
                confirmLabel="Wirklich löschen"
                disabled={busy || m.isActive}
                onConfirm={() => void run(() => ondaApi.removeModel(m.id))}
              />
            </>
          ) : (
            <button
              type="button"
              disabled={busy || loading}
              onClick={() => run(() => ondaApi.downloadModel(m.id))}
              className="btn btn-small"
            >
              {loading ? "Lädt" : "Herunterladen"}
            </button>
          )}
        </div>
      </div>
      {download && loading && (
        <div className="mt-3">
          <DownloadLine download={download} />
        </div>
      )}
      {(error ?? download?.error) && <Hint tone="error">{error ?? download?.error}</Hint>}
    </div>
  );
}

function About({ downloads, hasHistory, update, onRefresh, onOpenOnboarding }: SettingsProps) {
  const { info, checking, installing, error, onCheck, onInstall } = update;
  const download = downloads["app-update"];
  const loading =
    installing || download?.status === "downloading" || download?.status === "extracting";
  const started = download?.status === "done";
  const problem = error ?? download?.error;

  return (
    <>
      <Section title="Version">
        <SettingRow
          title={info ? `Onda ${info.currentVersion}` : "Onda"}
          description={
            started
              ? "Das Installationsprogramm läuft. Folge den Schritten dort."
              : info?.updateAvailable
                ? `Version ${info.latestVersion} ist verfügbar.`
                : info
                  ? "Das ist die neueste Version."
                  : undefined
          }
          hint={problem && <Hint tone="error">{problem}</Hint>}
        >
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onCheck}
              disabled={checking || loading}
              className="btn"
            >
              {checking && <Spinner />}
              Nach Updates suchen
            </button>
            {info?.updateAvailable && !started && (
              <button
                type="button"
                onClick={onInstall}
                disabled={loading}
                className="btn btn-primary"
              >
                {loading && <Spinner />}
                Installieren
              </button>
            )}
          </div>
        </SettingRow>
        {download && loading && (
          <div className="row">
            <DownloadLine download={download} />
          </div>
        )}
        {info?.updateAvailable && info.releaseNotes.trim() && (
          <div className="row">
            <p className="muted text-[13px] max-w-[66ch] whitespace-pre-line selectable">
              {info.releaseNotes.trim()}
            </p>
            <button
              type="button"
              onClick={() => void openUrl(info.releasePageUrl)}
              className="btn btn-small mt-3"
            >
              Auf GitHub ansehen
            </button>
          </div>
        )}
      </Section>

      <Section title="Daten">
        <SettingRow
          title="Einrichtung wiederholen"
          description="Anbieter, Mikrofon und Tasten noch einmal Schritt für Schritt."
        >
          <button type="button" onClick={onOpenOnboarding} className="btn">
            Öffnen
          </button>
        </SettingRow>
        <SettingRow
          title="Verlauf"
          description="Alle Diktate liegen nur auf diesem Computer. Meetings sind nicht betroffen."
        >
          <ConfirmButton
            label="Verlauf löschen"
            confirmLabel="Alle Diktate löschen"
            disabled={!hasHistory}
            onConfirm={() => void ondaApi.clearHistory().then(onRefresh)}
          />
        </SettingRow>
      </Section>
    </>
  );
}
