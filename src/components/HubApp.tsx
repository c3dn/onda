import { useEffect, useState } from "react";
import {
  AppWindow,
  BookA,
  Headphones,
  MessageSquareText,
  Mic,
  Settings,
  TextQuote,
} from "lucide-react";
import { cleanupReady, sttReady } from "../lib/providers";
import { ondaApi } from "../lib/tauri";
import { useMeetingRuns } from "../lib/useMeetingRuns";
import type {
  DictationEntry,
  DictionaryTerm,
  DownloadProgress,
  EngineStatus,
  HardwareInfo,
  ModelSpec,
  OndaConfig,
  PillPayload,
  SnippetItem,
} from "../types/onda";
import { DictationsPage } from "./DictationsPage";
import { DictionaryPage, SnippetsPage, StylesPage } from "./LibraryPages";
import { MeetingsPage } from "./MeetingsPage";
import { OndaMark } from "./OndaMark";
import { SettingsPage, type SettingsTab, type UpdateProps } from "./SettingsPage";
import { Notice } from "./ui";
import { isMacOS, WindowTitlebar } from "./WindowTitlebar";

type Page = "dictations" | "meetings" | "dictionary" | "snippets" | "styles" | "settings";

const PAGES: { id: Page; label: string; icon: typeof Mic }[] = [
  { id: "dictations", label: "Diktate", icon: MessageSquareText },
  { id: "meetings", label: "Meetings", icon: Headphones },
  { id: "dictionary", label: "Wörterbuch", icon: BookA },
  { id: "snippets", label: "Textbausteine", icon: TextQuote },
  { id: "styles", label: "Schreibstil", icon: AppWindow },
  { id: "settings", label: "Einstellungen", icon: Settings },
];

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
  update: UpdateProps;
  onConfigChange: (cfg: OndaConfig) => Promise<void>;
  onRefreshAll: () => Promise<void>;
  onOpenOnboarding: () => void;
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
  update,
  onConfigChange,
  onRefreshAll,
  onOpenOnboarding,
}: HubAppProps) {
  const [page, setPage] = useState<Page>("dictations");
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [isRecording, setIsRecording] = useState(false);
  const meetingRuns = useMeetingRuns();
  const accessibilityGranted = useAccessibility(hardware.os);

  // The hotkey, the bar and this window all start and stop the same recording.
  useEffect(() => {
    const follow = (p: PillPayload | null) => setIsRecording(p?.status === "listening");
    ondaApi.getPillState().then(follow).catch(() => {});
    const unlisten = ondaApi.onPillState(follow);
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  const openSettings = (tab: SettingsTab) => {
    setSettingsTab(tab);
    setPage("settings");
  };

  const problem = findProblem(config, engineStatus, models);

  const navButton = (id: Page) => {
    const { label, icon: Icon } = PAGES.find((p) => p.id === id)!;
    return (
      <button
        key={id}
        type="button"
        aria-current={page === id ? "page" : undefined}
        onClick={() => setPage(id)}
        className="nav-item"
      >
        <Icon size={16} strokeWidth={1.75} />
        {label}
        {id === "meetings" && meetingRuns && (
          <span role="img" aria-label="Aufnahme läuft" className="dot-live ml-auto" />
        )}
      </button>
    );
  };

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{ border: isMacOS() ? undefined : "1px solid var(--border-hairline)" }}
    >
      <div className="hub-titlebar">
        <WindowTitlebar
          sidebarSeam
          left={
            <div data-tauri-drag-region className="flex items-center gap-2">
              <OndaMark size={18} />
              <span data-tauri-drag-region className="font-semibold">
                Onda
              </span>
            </div>
          }
        />
      </div>

      <div className="flex-1 min-h-0 flex">
        <nav
          aria-label="Hauptnavigation"
          className="w-[214px] shrink-0 flex flex-col gap-0.5 px-2.5 pt-2 pb-3"
          style={{
            background: "var(--bg-rail)",
            borderRight: "1px solid var(--border-hairline)",
          }}
        >
          {(["dictations", "meetings", "dictionary", "snippets", "styles"] as Page[]).map(navButton)}
          <div className="mt-auto flex flex-col gap-0.5">
            {update.info?.updateAvailable && (
              <button type="button" onClick={() => openSettings("about")} className="nav-item">
                Update auf {update.info.latestVersion}
              </button>
            )}
            {navButton("settings")}
          </div>
        </nav>

        <main className="relative flex-1 min-w-0 overflow-y-auto [scrollbar-gutter:stable]">
          <div className="max-w-[760px] mx-auto px-10 pt-6 pb-14">
            {page !== "settings" && problem && (
              <div className="mb-6">
                <Notice
                  tone="warn"
                  action={
                    <button
                      type="button"
                      className="btn btn-small"
                      onClick={() => openSettings(problem.tab)}
                    >
                      Einstellungen
                    </button>
                  }
                >
                  {problem.text}
                </Notice>
              </div>
            )}
            {page !== "settings" && !accessibilityGranted && (
              <div className="mb-6">
                <Notice
                  tone="warn"
                  action={
                    <button
                      type="button"
                      className="btn btn-small"
                      onClick={() => void ondaApi.requestAccessibilityPermission(true)}
                    >
                      Freigeben
                    </button>
                  }
                >
                  Damit Onda Text einfügen kann, braucht es unter macOS die Freigabe für
                  Bedienungshilfen. Bis dahin liegt der Text in der Zwischenablage.
                </Notice>
              </div>
            )}

            {page === "dictations" && (
              <DictationsPage
                history={history}
                config={config}
                platform={hardware.os}
                isRecording={isRecording}
                onConfigChange={onConfigChange}
                onRefresh={onRefreshAll}
              />
            )}
            {page === "meetings" && <MeetingsPage config={config} models={models} />}
            {page === "dictionary" && <DictionaryPage terms={dictionary} onRefresh={onRefreshAll} />}
            {page === "snippets" && <SnippetsPage snippets={snippets} onRefresh={onRefreshAll} />}
            {page === "styles" && <StylesPage config={config} onConfigChange={onConfigChange} />}
            {page === "settings" && (
              <SettingsPage
                tab={settingsTab}
                onTab={setSettingsTab}
                config={config}
                hardware={hardware}
                models={models}
                engine={engineStatus}
                microphones={microphones}
                downloads={downloads}
                accessibilityGranted={accessibilityGranted}
                hasHistory={history.length > 0}
                update={update}
                onConfigChange={onConfigChange}
                onRefresh={onRefreshAll}
                onOpenOnboarding={onOpenOnboarding}
              />
            )}
          </div>
        </main>
      </div>
    </div>
  );
}

/** What keeps dictation from working. A model that is only unloaded is not a problem. */
function findProblem(
  config: OndaConfig,
  engine: EngineStatus,
  models: ModelSpec[],
): { text: string; tab: SettingsTab } | null {
  const installed = (id: string) => models.some((m) => m.id === id && m.isInstalled);
  if (config.sttProvider !== "local" && !sttReady(config, engine)) {
    return { text: "Für die Spracherkennung fehlt noch der Key.", tab: "ai" };
  }
  if (config.sttProvider === "local" && !installed(config.selectedSttModel)) {
    return { text: "Das Modell für die Spracherkennung ist nicht installiert.", tab: "models" };
  }
  if (config.cleanupProvider === "openrouter" && !cleanupReady(config, engine)) {
    return { text: "Für die Überarbeitung fehlt noch der OpenRouter-Key.", tab: "ai" };
  }
  if (
    config.cleanupProvider === "local" &&
    config.cleanupLevel !== "raw" &&
    !installed(config.selectedLlmModel)
  ) {
    return { text: "Das Modell für die Überarbeitung ist nicht installiert.", tab: "models" };
  }
  if (engine.lastError && (config.sttProvider === "local" || config.cleanupProvider === "local")) {
    return { text: engine.lastError, tab: "models" };
  }
  return null;
}

/** macOS only inserts text for apps the user has allowed to. */
export function useAccessibility(os: string): boolean {
  const [granted, setGranted] = useState(true);
  useEffect(() => {
    if (os !== "macos") return;
    const check = () => {
      ondaApi.checkAccessibilityPermission().then(setGranted).catch(() => {});
    };
    check();
    window.addEventListener("focus", check);
    const timer = window.setInterval(check, 2_500);
    return () => {
      window.removeEventListener("focus", check);
      window.clearInterval(timer);
    };
  }, [os]);
  return granted;
}
