import { useId, useState } from "react";
import {
  CLAUDE_MODELS,
  GROQ_STT_MODELS,
  languageMissing,
  LANGUAGES,
  OPENROUTER_STT_MODELS,
  OPENROUTER_SUMMARY_MODELS,
  OPENROUTER_TEXT_MODELS,
  PROVIDER_NAMES,
  sttModelName,
  summaryProvider,
} from "../lib/providers";
import { ondaApi } from "../lib/tauri";
import type { CleanupProvider, ModelSpec, OndaConfig, SttProvider } from "../types/onda";
import {
  Hint,
  Section,
  Select,
  SettingRow,
  Spinner,
  Toggle,
  useDraft,
  type ControlIds,
} from "./ui";

const STT_PROVIDERS: { value: SttProvider; label: string }[] = [
  { value: "openrouter", label: "Voxtral über OpenRouter" },
  { value: "local", label: "Lokal auf der Grafikkarte" },
  { value: "groq", label: "Whisper über Groq" },
];

const CLEANUP_PROVIDERS: { value: CleanupProvider; label: string }[] = [
  { value: "openrouter", label: "Über OpenRouter" },
  { value: "local", label: "Lokal auf der Grafikkarte" },
  { value: "claude", label: "Mit meinem Claude-Abo" },
  { value: "codex", label: "Mit meinem ChatGPT-Abo" },
  { value: "instant", label: "Nur mit Regeln, ohne KI" },
];

const SUMMARY_PROVIDERS: { value: CleanupProvider; label: string }[] = [
  { value: "instant", label: "Automatisch" },
  ...CLEANUP_PROVIDERS.filter((p) => p.value !== "instant"),
];

const NO_KEY = <Hint tone="warn">Dafür fehlt noch der OpenRouter-Key.</Hint>;

const SUBSCRIPTION_TEXT: Record<"claude" | "codex", string> = {
  claude:
    "Onda startet dafür das Programm Claude Code auf diesem Computer und nutzt die Anmeldung, die du dort selbst gemacht hast. Das dauert ein bis vier Sekunden länger als OpenRouter und zählt auf die Limits deines Abos. Ob dein Abo diese Nutzung erlaubt, steht in den Bedingungen von Anthropic.",
  codex:
    "Onda startet dafür das Programm Codex auf diesem Computer und nutzt die Anmeldung, die du dort selbst gemacht hast. Falls der Test scheitert, melde dich im Terminal mit „codex login“ neu an. Die Nutzung zählt auf die Limits deines ChatGPT-Abos.",
};

type Change = (patch: Partial<OndaConfig>) => void;

/** Everything about where speech and text are processed. */
export function AiSettings({
  config,
  models,
  onConfigChange,
  onOpenModels,
}: {
  config: OndaConfig;
  models: ModelSpec[];
  onConfigChange: (cfg: OndaConfig) => Promise<void>;
  onOpenModels: () => void;
}) {
  const change: Change = (patch) => void onConfigChange({ ...config, ...patch });
  const keyMissing = !config.openrouterApiKey.trim();
  const summaryBy = summaryProvider(config, models);

  return (
    <>
      <Section title="OpenRouter">
        <OpenRouterAccess config={config} change={change} />
      </Section>

      <Section title="Spracherkennung">
        <SettingRow
          title="Sprache"
          description="„Deutsch mit englischen Wörtern“ schreibt deutsch und lässt Begriffe wie Meeting oder Deployment stehen."
          hint={
            languageMissing(config) && (
              <Hint tone="warn">
                {sttModelName(config, models)} kennt diese Sprache nicht. Nimm Voxtral über
                OpenRouter oder ein Whisper-Modell.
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

        <SettingRow
          title="Anbieter"
          description="Voxtral ist etwas genauer und kann mehr Sprachen. Lokal bleibt dein Ton auf diesem Computer."
          hint={config.sttProvider === "openrouter" && keyMissing && NO_KEY}
        >
          {(ids) => (
            <Select
              ids={ids}
              value={config.sttProvider}
              onChange={(sttProvider) => change({ sttProvider })}
              options={STT_PROVIDERS}
            />
          )}
        </SettingRow>

        {config.sttProvider === "openrouter" && (
          <SettingRow title="Modell" description="Beide erkennen 54 Sprachen.">
            {(ids) => (
              <ModelSelect
                ids={ids}
                value={config.openrouterSttModel}
                presets={OPENROUTER_STT_MODELS}
                onChange={(openrouterSttModel) => change({ openrouterSttModel })}
              />
            )}
          </SettingRow>
        )}
        {config.sttProvider === "local" && (
          <LocalModel name={sttModelName(config, models)} onOpenModels={onOpenModels} />
        )}
        {config.sttProvider === "groq" && <GroqAccess config={config} change={change} />}
      </Section>

      <Section title="Überarbeitung">
        <SettingRow
          title="Anbieter"
          description="Entfernt Füllwörter und Versprecher und setzt Satzzeichen. Wie stark, stellst du auf der Seite Diktate ein."
          hint={config.cleanupProvider === "openrouter" && keyMissing && NO_KEY}
        >
          {(ids) => (
            <Select
              ids={ids}
              value={config.cleanupProvider}
              onChange={(cleanupProvider) =>
                change({
                  cleanupProvider,
                  enableAiCleanup: cleanupProvider !== "instant" || config.cleanupLevel !== "raw",
                })
              }
              options={CLEANUP_PROVIDERS}
            />
          )}
        </SettingRow>

        {config.cleanupProvider === "openrouter" && (
          <SettingRow
            title="Modell"
            description="Mistral 5 Nano antwortet schnell und kostet am wenigsten."
          >
            {(ids) => (
              <ModelSelect
                ids={ids}
                value={config.openrouterModel}
                presets={OPENROUTER_TEXT_MODELS}
                onChange={(openrouterModel) => change({ openrouterModel })}
              />
            )}
          </SettingRow>
        )}
        {config.cleanupProvider === "local" && (
          <LocalModel
            name={
              models.find((m) => m.id === config.selectedLlmModel)?.name ?? config.selectedLlmModel
            }
            onOpenModels={onOpenModels}
          />
        )}
        {(config.cleanupProvider === "claude" || config.cleanupProvider === "codex") && (
          <Subscription provider={config.cleanupProvider} config={config} change={change} />
        )}
      </Section>

      <Section title="Zusammenfassung von Meetings">
        <SettingRow
          title="Anbieter"
          description={
            summaryBy === null
              ? "Es ist noch kein Textmodell eingerichtet."
              : summaryBy === "local"
                ? "Die Zusammenfassung entsteht auf diesem Computer."
                : `Die Mitschrift geht zum Zusammenfassen an ${PROVIDER_NAMES[summaryBy]}.`
          }
          hint={config.summaryProvider === "openrouter" && keyMissing && NO_KEY}
        >
          {(ids) => (
            <Select
              ids={ids}
              value={config.summaryProvider}
              onChange={(summaryProvider) => change({ summaryProvider })}
              options={SUMMARY_PROVIDERS}
            />
          )}
        </SettingRow>
        {summaryBy === "openrouter" && (
          <SettingRow
            title="Modell"
            description="Hier darf es gründlicher sein, weil niemand auf den Text wartet."
          >
            {(ids) => (
              <ModelSelect
                ids={ids}
                value={config.summaryOpenrouterModel}
                presets={OPENROUTER_SUMMARY_MODELS}
                onChange={(summaryOpenrouterModel) => change({ summaryOpenrouterModel })}
              />
            )}
          </SettingRow>
        )}
        {summaryBy === "claude" && (
          <SettingRow title="Modell">
            {(ids) => (
              <Select
                ids={ids}
                value={config.summaryClaudeModel}
                onChange={(summaryClaudeModel) => change({ summaryClaudeModel })}
                options={CLAUDE_MODELS}
              />
            )}
          </SettingRow>
        )}
      </Section>
    </>
  );
}

/** The recommended models, or any other one by its id. */
function ModelSelect({
  ids,
  value,
  presets,
  onChange,
}: {
  ids: ControlIds;
  value: string;
  presets: { value: string; label: string }[];
  onChange: (value: string) => void;
}) {
  const [custom, setCustom] = useState(!presets.some((p) => p.value === value));
  const own = useDraft(value, (next) => next.trim() && onChange(next.trim()));
  return (
    <div className="flex flex-col gap-2">
      <Select
        ids={ids}
        value={custom ? "" : value}
        onChange={(next) => {
          setCustom(next === "");
          if (next) onChange(next);
        }}
        options={[...presets, { value: "", label: "Anderes Modell…" }]}
      />
      {custom && (
        <input
          value={own.draft}
          onChange={(e) => own.change(e.target.value)}
          onBlur={own.flush}
          aria-label="Modell-ID bei OpenRouter"
          placeholder="anbieter/modell"
          spellCheck={false}
          className="field"
          style={{ width: 240 }}
        />
      )}
    </div>
  );
}

function LocalModel({ name, onOpenModels }: { name: string; onOpenModels: () => void }) {
  return (
    <SettingRow title="Modell" description={name}>
      <button type="button" onClick={onOpenModels} className="btn btn-small">
        Modelle verwalten
      </button>
    </SettingRow>
  );
}

function useConnectionTest() {
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  const run = async (test: () => Promise<string>) => {
    setTesting(true);
    setResult(null);
    try {
      setResult({ ok: true, text: await test() });
    } catch (e) {
      setResult({ ok: false, text: String(e) });
    } finally {
      setTesting(false);
    }
  };
  return { testing, result, run, clear: () => setResult(null) };
}

type ConnectionTest = ReturnType<typeof useConnectionTest>;

function TestButton({ test, onClick }: { test: ConnectionTest; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} disabled={test.testing} className="btn shrink-0">
      {test.testing && <Spinner />}
      Testen
    </button>
  );
}

function TestResult({ test }: { test: ConnectionTest }) {
  return (
    <div aria-live="polite">
      {test.result && <Hint tone={test.result.ok ? "ok" : "error"}>{test.result.text}</Hint>}
    </div>
  );
}

function KeyField({
  label,
  description,
  placeholder,
  value,
  onSave,
  onTest,
}: {
  label: string;
  description: string;
  placeholder: string;
  value: string;
  onSave: (key: string) => void;
  onTest: (key: string) => Promise<string>;
}) {
  const id = useId();
  const key = useDraft(value, (next) => onSave(next.trim()));
  const test = useConnectionTest();
  return (
    <div className="row">
      <label htmlFor={id} className="block font-medium">
        {label}
      </label>
      <div className="muted text-[13px] mt-0.5 mb-2.5 max-w-[64ch]">{description}</div>
      <div className="flex items-center gap-2">
        <input
          id={id}
          type="password"
          value={key.draft}
          onChange={(e) => {
            test.clear();
            key.change(e.target.value);
          }}
          onBlur={key.flush}
          placeholder={placeholder}
          autoComplete="off"
          className="field flex-1"
        />
        <TestButton
          test={test}
          onClick={() => {
            key.flush();
            void test.run(() => onTest(key.draft.trim()));
          }}
        />
      </div>
      <TestResult test={test} />
    </div>
  );
}

function OpenRouterAccess({ config, change }: { config: OndaConfig; change: Change }) {
  return (
    <>
      <KeyField
        label="API-Key"
        description="Ein Key für Spracherkennung, Überarbeitung und Meetings. Du bekommst ihn auf openrouter.ai und zahlst dort nur, was du nutzt."
        placeholder="sk-or-v1-…"
        value={config.openrouterApiKey}
        onSave={(openrouterApiKey) => change({ openrouterApiKey })}
        onTest={(key) => ondaApi.testProviderConnection("openrouter", key, config.openrouterModel)}
      />
      <SettingRow
        title="Nur Anbieter, die nichts speichern"
        description="OpenRouter leitet deine Texte dann nur an Anbieter weiter, die sie weder aufheben noch zum Training verwenden. Manche Modelle gibt es damit nicht."
      >
        {(ids) => (
          <Toggle
            ids={ids}
            checked={config.openrouterPrivate}
            onChange={(openrouterPrivate) => change({ openrouterPrivate })}
          />
        )}
      </SettingRow>
    </>
  );
}

function GroqAccess({ config, change }: { config: OndaConfig; change: Change }) {
  return (
    <>
      <KeyField
        label="Groq-Key"
        description="Du bekommst ihn auf console.groq.com."
        placeholder="gsk_…"
        value={config.groqApiKey}
        onSave={(groqApiKey) => change({ groqApiKey })}
        onTest={(key) => ondaApi.testProviderConnection("groq", key)}
      />
      <SettingRow title="Modell" description="Beide erkennen 99 Sprachen.">
        {(ids) => (
          <Select
            ids={ids}
            value={config.groqSttModel || GROQ_STT_MODELS[0].value}
            onChange={(groqSttModel) => change({ groqSttModel })}
            options={GROQ_STT_MODELS}
          />
        )}
      </SettingRow>
    </>
  );
}

function Subscription({
  provider,
  config,
  change,
}: {
  provider: "claude" | "codex";
  config: OndaConfig;
  change: Change;
}) {
  const test = useConnectionTest();
  return (
    <div className="row">
      <p className="muted text-[13px] max-w-[68ch]">{SUBSCRIPTION_TEXT[provider]}</p>
      <div className="flex items-center gap-2 mt-3">
        {provider === "claude" && (
          <Select
            label="Claude-Modell"
            value={config.claudeModel}
            onChange={(claudeModel) => {
              test.clear();
              change({ claudeModel });
            }}
            options={CLAUDE_MODELS}
          />
        )}
        <TestButton
          test={test}
          onClick={() => void test.run(() => ondaApi.testProviderConnection(provider, null))}
        />
      </div>
      <TestResult test={test} />
    </div>
  );
}
