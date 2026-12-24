import { useCallback, useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { HubApp } from "./components/HubApp";
import { OnboardingWizard } from "./components/OnboardingWizard";
import { OndaMark } from "./components/OndaMark";
import { UpdatePopup } from "./components/UpdatePopup";
import { WindowTitlebar } from "./components/WindowTitlebar";
import { ondaApi } from "./lib/tauri";
import type {
  DictationEntry,
  DictionaryTerm,
  DownloadProgress,
  EngineStatus,
  HardwareInfo,
  ModelSpec,
  OndaConfig,
  SnippetItem,
  UpdateInfo,
} from "./types/onda";

export function App() {
  const [loading, setLoading] = useState(true);
  const [bootError, setBootError] = useState<string | null>(null);
  const [hardware, setHardware] = useState<HardwareInfo | null>(null);
  const [config, setConfig] = useState<OndaConfig | null>(null);
  const [models, setModels] = useState<ModelSpec[]>([]);
  const [engineStatus, setEngineStatus] = useState<EngineStatus | null>(null);
  const [history, setHistory] = useState<DictationEntry[]>([]);
  const [dictionary, setDictionary] = useState<DictionaryTerm[]>([]);
  const [snippets, setSnippets] = useState<SnippetItem[]>([]);
  const [microphones, setMicrophones] = useState<string[]>([]);
  const [downloads, setDownloads] = useState<Record<string, DownloadProgress>>({});
  const [forceOnboarding, setForceOnboarding] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [dismissedUpdateVersion, setDismissedUpdateVersion] = useState<string | null>(null);
  const lastUpdateCheckRef = useRef<number>(0);
  const configChange = useRef(0);
  const savingConfig = useRef(0);

  const refreshAll = useCallback(async () => {
    const [hw, cfg, mod, eng, hist, dict, snip, mics] = await Promise.all([
      ondaApi.getHardwareInfo(),
      ondaApi.getConfig(),
      ondaApi.listModels(),
      ondaApi.getEngineStatus(),
      ondaApi.getHistory(),
      ondaApi.getDictionary(),
      ondaApi.getSnippets(),
      ondaApi.listMicrophones(),
    ]);
    setHardware(hw);
    setConfig(cfg);
    setModels(mod);
    setEngineStatus(eng);
    setHistory(hist);
    setDictionary(dict);
    setSnippets(snip);
    setMicrophones(mics);
    document.documentElement.setAttribute("data-theme", cfg.theme || "dark");
  }, []);

  const bootWithRetry = useCallback(async () => {
    setBootError(null);
    setLoading(true);
    let lastErr: unknown = null;
    for (let attempt = 0; attempt < 6; attempt++) {
      try {
        await refreshAll();
        setLoading(false);
        return;
      } catch (err) {
        lastErr = err;
        await new Promise((r) => window.setTimeout(r, 200 * (attempt + 1)));
      }
    }
    console.error("Onda startup failed:", lastErr);
    setBootError(String(lastErr));
    setLoading(false);
  }, [refreshAll]);

  useEffect(() => {
    void bootWithRetry();

    // Silent periodic auto-update check (startup + every 30 min + on focus if > 15 min stale)
    const runSilentUpdateCheck = () => {
      lastUpdateCheckRef.current = Date.now();
      ondaApi
        .checkForUpdates()
        .then((info) => {
          setUpdateInfo(info);
        })
        .catch(() => {});
    };

    runSilentUpdateCheck();
    const updateTimer = window.setInterval(runSilentUpdateCheck, 30 * 60 * 1000);
    const onVisibilityOrFocus = () => {
      if (document.visibilityState === "visible" && Date.now() - lastUpdateCheckRef.current > 15 * 60 * 1000) {
        runSilentUpdateCheck();
      }
    };
    window.addEventListener("focus", onVisibilityOrFocus);
    document.addEventListener("visibilitychange", onVisibilityOrFocus);

    let unDl: (() => void) | undefined;
    let unEng: (() => void) | undefined;
    let unDict: (() => void) | undefined;
    let unConfig: (() => void) | undefined;

    ondaApi.onDownloadProgress((p) => {
      setDownloads((prev) => ({ ...prev, [p.id]: p }));
    }).then((fn) => {
      unDl = fn;
    });

    ondaApi.onEngineStatus((s) => {
      setEngineStatus(s);
    }).then((fn) => {
      unEng = fn;
    });

    ondaApi.onDictationComplete(() => {
      ondaApi.getHistory().then(setHistory).catch(() => {});
    }).then((fn) => {
      unDict = fn;
    });

    // Settings also change outside this window, for example when the bar is dragged.
    ondaApi.onConfigChanged((cfg) => savingConfig.current === 0 && setConfig(cfg)).then((fn) => {
      unConfig = fn;
    });

    return () => {
      window.clearInterval(updateTimer);
      window.removeEventListener("focus", onVisibilityOrFocus);
      document.removeEventListener("visibilitychange", onVisibilityOrFocus);
      unDl?.();
      unEng?.();
      unDict?.();
      unConfig?.();
    };
  }, [bootWithRetry]);

  const handleConfigChange = async (next: OndaConfig) => {
    setConfig(next);
    document.documentElement.setAttribute("data-theme", next.theme || "dark");
    // Answers to earlier changes must not overwrite a newer one.
    const change = ++configChange.current;
    savingConfig.current += 1;
    try {
      const saved = await ondaApi.updateConfig(next);
      if (change === configChange.current) setConfig(saved);
    } finally {
      savingConfig.current -= 1;
    }
    const [mod, eng] = await Promise.all([ondaApi.listModels(), ondaApi.getEngineStatus()]);
    setModels(mod);
    setEngineStatus(eng);
  };

  const handleCompleteOnboarding = async () => {
    if (!config) return;
    await handleConfigChange({ ...config, onboardingCompleted: true });
    setForceOnboarding(false);
    await refreshAll();
  };

  const handleCheckForUpdates = useCallback(async () => {
    setCheckingUpdate(true);
    setUpdateError(null);
    lastUpdateCheckRef.current = Date.now();
    try {
      const info = await ondaApi.checkForUpdates();
      setUpdateInfo(info);
      if (info.updateAvailable) {
        setDismissedUpdateVersion(null);
      }
    } catch (err) {
      setUpdateError(String(err));
    } finally {
      setCheckingUpdate(false);
    }
  }, []);

  const handleInstallUpdate = useCallback(async () => {
    if (!updateInfo) return;
    if (updateInfo.downloadUrl && updateInfo.assetName) {
      setInstallingUpdate(true);
      setUpdateError(null);
      try {
        await ondaApi.installOnlineUpdate(updateInfo.downloadUrl, updateInfo.assetName);
      } catch (err) {
        setUpdateError(String(err));
      } finally {
        setInstallingUpdate(false);
      }
      return;
    }

    if (updateInfo.releasePageUrl) {
      await openUrl(updateInfo.releasePageUrl).catch(() => {
        window.open(updateInfo.releasePageUrl, "_blank", "noopener,noreferrer");
      });
    }
  }, [updateInfo]);

  if (loading || !hardware || !config || !engineStatus) {
    return (
      <div
        className="h-screen w-screen flex flex-col overflow-hidden"
        style={{
          background: "var(--bg-canvas)",
          border: "1px solid var(--border-hairline)",
        }}
      >
        <WindowTitlebar
          left={
            <div data-tauri-drag-region className="flex items-center gap-2">
              <OndaMark size={18} />
              <span data-tauri-drag-region className="text-[13px] font-semibold">
                Onda
              </span>
            </div>
          }
        />
        <div className="flex-1 flex flex-col items-center justify-center gap-3 px-6 text-center">
          {bootError ? (
            <>
              <div className="font-medium">Onda konnte nicht starten</div>
              <p className="muted max-w-[52ch] selectable">{bootError}</p>
              <button type="button" onClick={() => void bootWithRetry()} className="btn mt-1">
                Noch einmal versuchen
              </button>
            </>
          ) : (
            <OndaMark size={32} />
          )}
        </div>
      </div>
    );
  }

  if (!config.onboardingCompleted || forceOnboarding) {
    return (
      <OnboardingWizard
        hardware={hardware}
        config={config}
        models={models}
        engineStatus={engineStatus}
        onConfigChange={handleConfigChange}
        onRefreshState={refreshAll}
        onComplete={handleCompleteOnboarding}
      />
    );
  }

  const showUpdatePopup =
    Boolean(updateInfo?.updateAvailable) &&
    dismissedUpdateVersion !== updateInfo?.latestVersion;

  return (
    <>
      <HubApp
        hardware={hardware}
        config={config}
        models={models}
        engineStatus={engineStatus}
        history={history}
        dictionary={dictionary}
        snippets={snippets}
        downloads={downloads}
        microphones={microphones}
        onConfigChange={handleConfigChange}
        onRefreshAll={refreshAll}
        onOpenOnboarding={() => setForceOnboarding(true)}
        update={{
          info: updateInfo,
          checking: checkingUpdate,
          installing: installingUpdate,
          error: updateError,
          onCheck: handleCheckForUpdates,
          onInstall: handleInstallUpdate,
        }}
      />
      {showUpdatePopup && updateInfo && (
        <UpdatePopup
          updateInfo={updateInfo}
          installing={installingUpdate}
          downloadProgress={downloads["app-update"]}
          error={updateError}
          onInstall={handleInstallUpdate}
          onDismiss={() => setDismissedUpdateVersion(updateInfo.latestVersion)}
        />
      )}
    </>
  );
}
