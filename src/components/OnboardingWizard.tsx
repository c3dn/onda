import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Check, Mic } from "lucide-react";
import { formatSeconds, formatSize } from "../lib/format";
import { LANGUAGES, languageMissing, OPENROUTER_TEXT_MODELS } from "../lib/providers";
import { ondaApi } from "../lib/tauri";
import type {
  AudioLevelPayload,
  CleanupProvider,
  DictationEntry,
  DownloadProgress,
  EngineStatus,
  HardwareInfo,
  ModelSpec,
  OndaConfig,
  SttProvider,
} from "../types/onda";
import { formatHotkeyLabel, HotkeyRecorder } from "./HotkeyRecorder";
import { LiveWaveform, OndaMark } from "./OndaMark";
import { dictationPresets, HOTKEY_MODES, HOTKEY_MODE_TEXT } from "./SettingsPage";
import {
  Hint,
  Keys,
  Notice,
  Progress,
  Segmented,
  Select,
  SettingRow,
  Spinner,
  Toggle,
} from "./ui";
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

/** Where speech is recognised and where it is cleaned up. */
type Profile = "hybrid" | "local" | "cloud";

const STEPS = ["Verarbeitung", "Installation", "Mikrofon und Taste", "Ausprobieren"];

const EXAMPLE_SENTENCE =
  "Ähm, können wir uns am Dienstag treffen, nee warte, am Mittwoch um zehn?";

function detectInitialProfile(config: OndaConfig): Profile {
  const stt = config.sttProvider ?? "local";
  const cleanup = config.cleanupProvider ?? (config.enableAiCleanup ? "local" : "instant");
  if (stt !== "local") return "cloud";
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

  const [profile, setProfile] = useState<Profile>(() => detectInitialProfile(config));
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
    config.openrouterModel || OPENROUTER_TEXT_MODELS[0].value,
  );
  const [testingOr, setTestingOr] = useState(false);
  const [orTestResult, setOrTestResult] = useState<{ ok: boolean; msg: string } | null>(null);
  const [installing, setInstalling] = useState(false);
  const [installDone, setInstallDone] = useState(false);
  const [installError, setInstallError] = useState<string | null>(null);
  const [downloads, setDownloads] = useState<Record<string, DownloadProgress>>({});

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

  const [sandboxText, setSandboxText] = useState("");
  const [sandboxEntry, setSandboxEntry] = useState<DictationEntry | null>(null);
  const [isHoldingRecord, setIsHoldingRecord] = useState(false);
  const [isProcessingSandbox, setIsProcessingSandbox] = useState(false);
  const holdingRecordRef = useRef(false);

  const sttModels = models.filter((m) => m.kind === "stt");
  const llmModels = models.filter((m) => m.kind === "llm");

  const resolvedSttProvider: SttProvider = profile === "cloud" ? "openrouter" : "local";
  const resolvedCleanupProvider: CleanupProvider =
    profile === "local" ? localCleanupMode : "openrouter";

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
        msg: "Trage zuerst einen Key ein.",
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
      setOrTestResult({ ok: true, msg: res || "Der Key funktioniert." });
    } catch (err) {
      setOrTestResult({
        ok: false,
        msg: String(err),
      });
    } finally {
      setTestingOr(false);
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
        setMicError(String(err));
      }
    } else {
      try {
        await ondaApi.startMicTest(config.microphoneName);
        setMicTesting(true);
      } catch (err) {
        setMicError(String(err));
      }
    }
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
    const entry = await ondaApi.stopDictation().catch(() => null);
    if (!entry) setIsProcessingSandbox(false);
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

  const nameOf = (id: string) => models.find((m) => m.id === id)?.name ?? id;
  const change = (patch: Partial<OndaConfig>) => void onConfigChange({ ...config, ...patch });

  const openRouterFields = (
    <div className="flex flex-col gap-2.5">
      <div className="flex gap-2">
        <input
          type="password"
          value={openrouterKey}
          onChange={(e) => {
            setOpenrouterKey(e.target.value);
            setOrTestResult(null);
          }}
          placeholder="OpenRouter-Key (sk-or-v1-…)"
          aria-label="OpenRouter-Key"
          className="field"
          autoComplete="off"
        />
        <Select
          label="Modell für die Überarbeitung"
          value={openrouterModel}
          onChange={(value) => {
            setOpenrouterModel(value);
            setOrTestResult(null);
          }}
          options={OPENROUTER_TEXT_MODELS}
          width={230}
        />
        <button type="button" onClick={handleTestOpenRouter} disabled={testingOr} className="btn">
          {testingOr && <Spinner />}
          Testen
        </button>
      </div>
      {orTestResult ? (
        <Hint tone={orTestResult.ok ? "ok" : "error"}>{orTestResult.msg}</Hint>
      ) : (
        <p className="quiet text-[13px]">
          Einen Key bekommst du auf openrouter.ai. Du kannst ihn auch später eintragen.
        </p>
      )}
    </div>
  );

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{
        background: "var(--bg-canvas)",
        border: isMacOS() ? undefined : "1px solid var(--border-hairline)",
      }}
    >
      <WindowTitlebar
        left={
          <div data-tauri-drag-region className="flex items-center gap-2 font-medium">
            <OndaMark size={17} />
            Onda einrichten
          </div>
        }
      />

      <div className="relative flex-1 min-h-0 overflow-y-auto [scrollbar-gutter:stable] px-8 pt-8 pb-10">
        <main className="max-w-[680px] mx-auto">
          <div className="quiet text-[13px] mb-1.5">
            Schritt {step + 1} von {STEPS.length}
          </div>

          {step === 0 && (
            <>
              <StepTitle title="Wo soll Onda deine Sprache verarbeiten?">
                Das lässt sich später in den Einstellungen ändern. Gefunden:{" "}
                {hardware.gpuVramGb
                  ? `${hardware.gpuName} mit ${Math.round(hardware.gpuVramGb)} GB`
                  : hardware.summaryBadge}
                .
              </StepTitle>
              <div className="panel" role="radiogroup" aria-label="Verarbeitung">
                <ProfileOption
                  title="Gemischt (empfohlen)"
                  description="Die Aufnahme bleibt auf diesem Computer. Nur der erkannte Text geht zum Überarbeiten an ein Mistral-Modell bei OpenRouter. Braucht 1 bis 3 GB Grafikspeicher."
                  selected={profile === "hybrid"}
                  onSelect={() => setProfile("hybrid")}
                >
                  {openRouterFields}
                </ProfileOption>
                <ProfileOption
                  title="Nur auf diesem Computer"
                  description="Funktioniert ohne Internet. Erkennung und Überarbeitung brauchen zusammen mindestens 3 GB Grafikspeicher."
                  selected={profile === "local"}
                  onSelect={() => setProfile("local")}
                >
                  <div className="flex flex-col gap-3">
                    <Segmented
                      label="Überarbeitung"
                      value={localCleanupMode}
                      onChange={setLocalCleanupMode}
                      options={[
                        { value: "local", label: "Mit KI überarbeiten" },
                        { value: "instant", label: "Nur Füllwörter entfernen" },
                      ]}
                    />
                    <div className="flex flex-wrap gap-2">
                      <LocalModelSelect
                        label="Modell für die Spracherkennung"
                        models={sttModels}
                        value={selectedStt}
                        recommended={hardware.recommendedSttModel}
                        onChange={setSelectedStt}
                      />
                      {localCleanupMode === "local" && (
                        <LocalModelSelect
                          label="Modell für die Überarbeitung"
                          models={llmModels}
                          value={selectedLlm}
                          recommended={hardware.recommendedLlmModel}
                          onChange={setSelectedLlm}
                        />
                      )}
                    </div>
                  </div>
                </ProfileOption>
                <ProfileOption
                  title="Alles über OpenRouter"
                  description="Aufnahme und Text gehen an Modelle von Mistral. Kennt 54 Sprachen und braucht keinen Grafikspeicher, dafür Internet."
                  selected={profile === "cloud"}
                  onSelect={() => setProfile("cloud")}
                >
                  {openRouterFields}
                </ProfileOption>
              </div>
            </>
          )}

          {step === 1 && (
            <>
              <StepTitle
                title={needsNoDownloads ? "Nichts zu installieren" : "Modelle herunterladen"}
              >
                {needsNoDownloads
                  ? "Erkennung und Überarbeitung laufen über OpenRouter. Du kannst direkt weitermachen."
                  : `Onda lädt die Modelle und das passende Programm für ${hardware.gpuName}, zusammen etwa ${formatSize(totalDownloadMb)}.`}
              </StepTitle>
              {!needsNoDownloads && (
                <div className="panel">
                  <div className="row flex items-center justify-between gap-6">
                    <div className="min-w-0">
                      <div className="font-medium">{nameOf(selectedStt)}</div>
                      {needsLocalLlm && <div className="font-medium">{nameOf(selectedLlm)}</div>}
                    </div>
                    {installDone ? (
                      <span className="inline-flex items-center gap-1.5 muted">
                        <Check size={15} strokeWidth={2} style={{ color: "var(--signal-ok)" }} />
                        Installiert
                      </span>
                    ) : (
                      <button
                        type="button"
                        onClick={handleInstallAllInOne}
                        disabled={installing}
                        className="btn btn-primary"
                      >
                        {installing && <Spinner />}
                        {installing ? "Wird installiert" : "Herunterladen"}
                      </button>
                    )}
                  </div>
                  {Object.values(downloads).map((dl) => (
                    <div key={dl.id} className="row">
                      <div className="flex justify-between gap-4 mb-2 text-[13px]">
                        <span>{dl.label}</span>
                        <span className="quiet numbers">
                          {dl.status === "done"
                            ? "Fertig"
                            : dl.status === "extracting"
                              ? "Wird entpackt"
                              : `${dl.percent.toFixed(0)} %, ${dl.speedMbS.toFixed(1)} MB/s`}
                        </span>
                      </div>
                      <Progress value={dl.percent / 100} />
                    </div>
                  ))}
                </div>
              )}
              {installError && (
                <div className="mt-4">
                  <Notice tone="error">{installError}</Notice>
                </div>
              )}
            </>
          )}

          {step === 2 && (
            <>
              <StepTitle title="Mikrofon und Taste">
                Mit dieser Taste diktierst du in jedem Programm.
              </StepTitle>
              <div className="panel">
                <SettingRow
                  title="Mikrofon"
                  stacked
                  hint={micError && <Hint tone="error">{micError}</Hint>}
                >
                  {(ids) => (
                    <div className="flex items-center gap-3">
                      <Select
                        ids={ids}
                        value={config.microphoneName ?? ""}
                        onChange={(name) => change({ microphoneName: name || null })}
                        options={[
                          { value: "", label: "Standardmikrofon des Systems" },
                          ...mics.map((name) => ({ value: name, label: name })),
                        ]}
                        width={330}
                      />
                      <button type="button" onClick={toggleMicTest} className="btn">
                        {micTesting ? "Test beenden" : "Testen"}
                      </button>
                      {micTesting && (
                        <LiveWaveform bars={audioBars} barCount={20} />
                      )}
                    </div>
                  )}
                </SettingRow>
                <SettingRow
                  title="Flüstermodus"
                  description="Hebt leise Sprache vor dem Erkennen an."
                >
                  {(ids) => (
                    <Toggle
                      ids={ids}
                      checked={Boolean(config.whisperMode)}
                      onChange={(whisperMode) => change({ whisperMode })}
                    />
                  )}
                </SettingRow>
                <SettingRow
                  title="Sprache"
                  hint={
                    languageMissing(config) && (
                      <Hint tone="warn">
                        Das gewählte lokale Modell kennt diese Sprache nicht. Nimm im ersten Schritt
                        „Alles über OpenRouter“ oder ein Whisper-Modell.
                      </Hint>
                    )
                  }
                >
                  {(ids) => (
                    <Select
                      ids={ids}
                      value={config.language}
                      onChange={(language) => change({ language })}
                      options={LANGUAGES}
                    />
                  )}
                </SettingRow>
                <SettingRow title="Diktiertaste" stacked>
                  {(ids) => (
                    <HotkeyRecorder
                      value={config.hotkey}
                      onChange={(hotkey) => change({ hotkey })}
                      presets={dictationPresets(hardware.os)}
                      conflictHotkey={config.commandModeEnabled ? config.commandHotkey : undefined}
                      conflictLabel="den Befehlsmodus"
                      platform={hardware.os}
                      id={ids.controlId}
                      ariaLabelledBy={ids.labelId}
                    />
                  )}
                </SettingRow>
                <SettingRow
                  title="Bedienung"
                  description={HOTKEY_MODE_TEXT[config.hotkeyMode]}
                >
                  {(ids) => (
                    <Segmented
                      labelledBy={ids.labelId}
                      value={config.hotkeyMode}
                      onChange={(hotkeyMode) => change({ hotkeyMode })}
                      options={HOTKEY_MODES}
                    />
                  )}
                </SettingRow>
                {hardware.os === "macos" && (
                  <SettingRow
                    title="Bedienungshilfen"
                    description="Ohne diese Freigabe darf Onda keinen Text in andere Programme einfügen."
                  >
                    {accessibilityGranted ? (
                      <span className="inline-flex items-center gap-1.5 muted">
                        <Check size={15} strokeWidth={2} style={{ color: "var(--signal-ok)" }} />
                        Erlaubt
                      </span>
                    ) : (
                      <button
                        type="button"
                        onClick={() => {
                          ondaApi
                            .requestAccessibilityPermission(true)
                            .then((ok) => setAccessibilityGranted(ok))
                            .catch(() => {});
                        }}
                        className="btn"
                      >
                        Einstellungen öffnen
                      </button>
                    )}
                  </SettingRow>
                )}
              </div>
            </>
          )}

          {step === 3 && (
            <>
              <StepTitle title="Probier es aus">
                {config.hotkeyMode === "toggle" ? "Drücke " : "Halte "}
                <Keys label={formatHotkeyLabel(config.hotkey, hardware.os)} />{" "}
                {config.hotkeyMode === "toggle" ? "" : "oder den Knopf unten "}und sprich zum
                Beispiel: „{EXAMPLE_SENTENCE}“
              </StepTitle>
              <textarea
                value={sandboxText}
                onChange={(e) => setSandboxText(e.target.value)}
                rows={5}
                placeholder="Dein Text erscheint hier."
                aria-label="Testfeld"
                className="field reading"
                style={{ maxWidth: "none", padding: "12px 14px" }}
              />
              <div className="flex items-center gap-3 mt-3 min-h-9">
                <button
                  type="button"
                  onPointerDown={handleSandboxPointerDown}
                  onPointerUp={handleSandboxPointerUp}
                  onPointerCancel={handleSandboxPointerUp}
                  onBlur={stopSandboxRecording}
                  onKeyDown={handleSandboxKeyDown}
                  onKeyUp={handleSandboxKeyUp}
                  className={`btn ${isHoldingRecord ? "btn-live" : ""}`}
                >
                  <Mic size={15} strokeWidth={1.75} />
                  {isHoldingRecord ? "Loslassen zum Einfügen" : "Halten und sprechen"}
                </button>
                {isHoldingRecord && (
                  <LiveWaveform bars={audioBars} barCount={20} />
                )}
                {isProcessingSandbox && <Spinner />}
                {sandboxEntry && !isHoldingRecord && !isProcessingSandbox && (
                  <span className="quiet numbers text-[13px]">
                    Fertig nach {formatSeconds(sandboxEntry.totalMs)}
                  </span>
                )}
              </div>
              {sandboxEntry?.usedAiCleanup &&
                sandboxEntry.rawText !== sandboxEntry.cleanedText && (
                  <div className="mt-5">
                    <div className="quiet text-[13px]">Gesprochen</div>
                    <p className="reading muted selectable">{sandboxEntry.rawText}</p>
                  </div>
                )}
            </>
          )}
        </main>
      </div>

      <footer
        className="shrink-0 px-8 py-3.5 overflow-hidden [scrollbar-gutter:stable]"
        style={{ borderTop: "1px solid var(--border-hairline)" }}
      >
        <div className="max-w-[680px] mx-auto flex items-center justify-between">
          {step > 0 ? (
            <button
              type="button"
              onClick={() => setStep(step - 1)}
              className="btn btn-quiet -ml-3.5"
            >
              Zurück
            </button>
          ) : (
            <button type="button" onClick={onComplete} className="btn btn-quiet -ml-3.5">
              Überspringen
            </button>
          )}
          <button
            type="button"
            onClick={step < 3 ? handleStepNext : onComplete}
            disabled={installing}
            className="btn btn-primary"
          >
            {step < 3 ? "Weiter" : "Fertig"}
          </button>
        </div>
      </footer>
    </div>
  );
}

function StepTitle({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <header className="mb-6">
      <h1 className="page-title">{title}</h1>
      <div className="muted mt-1.5 max-w-[64ch]">{children}</div>
    </header>
  );
}

function ProfileOption({
  title,
  description,
  selected,
  onSelect,
  children,
}: {
  title: string;
  description: string;
  selected: boolean;
  onSelect: () => void;
  children: React.ReactNode;
}) {
  return (
    <div className="row">
      <label className="flex items-start gap-3 cursor-pointer">
        <input
          type="radio"
          name="profile"
          checked={selected}
          onChange={onSelect}
          className="check mt-[3px]"
        />
        <span>
          <span className="block font-medium">{title}</span>
          <span className="muted block text-[13px] mt-0.5 max-w-[66ch]">{description}</span>
        </span>
      </label>
      {selected && <div className="mt-3.5 pl-7">{children}</div>}
    </div>
  );
}

function LocalModelSelect({
  label,
  models,
  value,
  recommended,
  onChange,
}: {
  label: string;
  models: ModelSpec[];
  value: string;
  recommended: string;
  onChange: (id: string) => void;
}) {
  if (models.length === 0) return null;
  return (
    <Select
      label={label}
      value={value}
      onChange={onChange}
      options={models.map((m) => ({
        value: m.id,
        label: `${m.name}, ${formatSize(m.sizeMb)}${m.id === recommended ? " (empfohlen)" : ""}`,
      }))}
      width={300}
    />
  );
}
