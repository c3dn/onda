import { useCallback, useEffect, useState } from "react";
import { HubApp } from "./components/HubApp";
import { OnboardingWizard } from "./components/OnboardingWizard";
import { OndaMark } from "./components/OndaMark";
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
} from "./types/onda";

export function App() {
  const [loading, setLoading] = useState(true);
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

  useEffect(() => {
    refreshAll()
      .catch(console.error)
      .finally(() => setLoading(false));

    let unDl: (() => void) | undefined;
    let unEng: (() => void) | undefined;
    let unDict: (() => void) | undefined;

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

    return () => {
      unDl?.();
      unEng?.();
      unDict?.();
    };
  }, [refreshAll]);

  const handleConfigChange = async (next: OndaConfig) => {
    setConfig(next);
    document.documentElement.setAttribute("data-theme", next.theme || "dark");
    const saved = await ondaApi.updateConfig(next);
    setConfig(saved);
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

  if (loading || !hardware || !config || !engineStatus) {
    return (
      <div
        className="h-screen w-screen flex flex-col items-center justify-center gap-3"
        style={{ background: "var(--bg-canvas)" }}
      >
        <OndaMark size={38} />
        <span className="text-[13px]" style={{ color: "var(--ink-tertiary)" }}>
          Onda wird gestartet…
        </span>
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

  return (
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
    />
  );
}
