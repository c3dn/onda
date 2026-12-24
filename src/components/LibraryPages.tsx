import { useState } from "react";
import { Trash2 } from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type {
  AppStyleRule,
  AppTone,
  DictionaryTerm,
  OndaConfig,
  SnippetItem,
} from "../types/onda";
import { Empty, Hint, PageHeader, Section, Select, SettingRow, Toggle, useDraft } from "./ui";

const TONES: { value: AppTone; label: string }[] = [
  { value: "default", label: "Wie gesprochen" },
  { value: "casual", label: "Locker" },
  { value: "professional", label: "Professionell" },
  { value: "technical", label: "Technisch" },
];

const DEFAULT_RULES: AppStyleRule[] = [
  {
    id: "default-code",
    label: "Code und Terminal",
    appPattern: "code,cursor,antigravity,windowsterminal,wt,iterm2,warp,idea,zed",
    tone: "technical",
    customInstruction: "",
  },
  {
    id: "default-chat",
    label: "Chat",
    appPattern: "slack,discord,whatsapp,telegram,teams,messages",
    tone: "casual",
    customInstruction: "",
  },
  {
    id: "default-mail",
    label: "E-Mail und Dokumente",
    appPattern: "outlook,mail,thunderbird,superhuman,notion,word",
    tone: "professional",
    customInstruction: "",
  },
];

/** Runs a form's work once at a time and keeps its error. */
function useSubmit(work: () => Promise<void>) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, submit };
}

function DeleteButton({ name, onDelete }: { name: string; onDelete: () => Promise<void> }) {
  return (
    <button
      type="button"
      onClick={() => void onDelete()}
      aria-label={`${name} löschen`}
      title="Löschen"
      className="btn btn-quiet btn-icon"
    >
      <Trash2 size={14} strokeWidth={1.75} />
    </button>
  );
}

export function DictionaryPage({
  terms,
  onRefresh,
}: {
  terms: DictionaryTerm[];
  onRefresh: () => Promise<void>;
}) {
  const [term, setTerm] = useState("");
  const [hint, setHint] = useState("");
  const form = useSubmit(async () => {
    await ondaApi.addDictionaryTerm(term.trim(), hint.trim());
    setTerm("");
    setHint("");
    await onRefresh();
  });

  return (
    <>
      <PageHeader title="Wörterbuch">
        Namen und Fachwörter, die Onda richtig schreiben soll. Wird ein Wort oft falsch verstanden,
        trage die falsche Form mit ein.
      </PageHeader>

      <form onSubmit={form.submit} className="flex items-center gap-2 mb-6">
        <input
          value={term}
          onChange={(e) => setTerm(e.target.value)}
          aria-label="Begriff"
          placeholder="Begriff, z. B. Kubernetes"
          className="field flex-1"
        />
        <input
          value={hint}
          onChange={(e) => setHint(e.target.value)}
          aria-label="Falsch verstandene Formen (optional)"
          placeholder="statt: Kuba Netz (optional)"
          className="field flex-1"
        />
        <button type="submit" disabled={!term.trim() || form.busy} className="btn btn-primary">
          Hinzufügen
        </button>
      </form>
      {form.error && <Hint tone="error">{form.error}</Hint>}

      {terms.length === 0 ? (
        <Empty title="Noch keine Begriffe">
          Gute Kandidaten sind Namen von Kollegen, Kunden und Projekten.
        </Empty>
      ) : (
        <div className="panel">
          {terms.map((t) => (
            <div key={t.id} className="row flex items-center justify-between gap-4">
              <div className="min-w-0">
                <span className="font-medium selectable">{t.term}</span>
                {t.hint && <span className="muted ml-3 text-[13px] selectable">{t.hint}</span>}
              </div>
              <DeleteButton
                name={t.term}
                onDelete={async () => {
                  await ondaApi.deleteDictionaryTerm(t.id);
                  await onRefresh();
                }}
              />
            </div>
          ))}
        </div>
      )}
    </>
  );
}

export function SnippetsPage({
  snippets,
  onRefresh,
}: {
  snippets: SnippetItem[];
  onRefresh: () => Promise<void>;
}) {
  const [trigger, setTrigger] = useState("");
  const [replacement, setReplacement] = useState("");
  const form = useSubmit(async () => {
    await ondaApi.addSnippet(trigger.trim(), replacement.trim());
    setTrigger("");
    setReplacement("");
    await onRefresh();
  });

  return (
    <>
      <PageHeader title="Textbausteine">
        Sprich ein Kürzel wie „mein Kalenderlink“, und Onda setzt den ganzen Text dafür ein.
      </PageHeader>

      <form onSubmit={form.submit} className="flex flex-col gap-2 mb-6">
        <input
          value={trigger}
          onChange={(e) => setTrigger(e.target.value)}
          aria-label="Gesprochenes Kürzel"
          placeholder="Was du sagst"
          className="field"
        />
        <textarea
          value={replacement}
          onChange={(e) => setReplacement(e.target.value)}
          rows={3}
          aria-label="Eingesetzter Text"
          placeholder="Was eingesetzt wird"
          className="field"
        />
        <button
          type="submit"
          disabled={!trigger.trim() || !replacement.trim() || form.busy}
          className="btn btn-primary self-end"
        >
          Hinzufügen
        </button>
      </form>
      {form.error && <Hint tone="error">{form.error}</Hint>}

      {snippets.length === 0 ? (
        <Empty title="Noch keine Textbausteine">
          Praktisch für Links, Adressen, Grußformeln und Antworten, die du oft schreibst.
        </Empty>
      ) : (
        <div className="panel">
          {snippets.map((s) => (
            <div key={s.id} className="row flex items-start justify-between gap-4">
              <div className="min-w-0">
                <div className="font-medium">„{s.trigger}“</div>
                <p className="muted text-[13px] mt-0.5 whitespace-pre-wrap selectable">
                  {s.replacement}
                </p>
              </div>
              <DeleteButton
                name={s.trigger}
                onDelete={async () => {
                  await ondaApi.deleteSnippet(s.id);
                  await onRefresh();
                }}
              />
            </div>
          ))}
        </div>
      )}
    </>
  );
}

export function StylesPage({
  config,
  onConfigChange,
}: {
  config: OndaConfig;
  onConfigChange: (cfg: OndaConfig) => Promise<void>;
}) {
  const rules = config.appStyleRules;
  const setRules = (appStyleRules: AppStyleRule[]) => onConfigChange({ ...config, appStyleRules });

  return (
    <>
      <PageHeader title="Schreibstil">
        Onda sieht, in welchem Programm du diktierst, und passt den Ton an. In einem Chat klingt
        derselbe Satz dann lockerer als in einer E-Mail.
      </PageHeader>

      <div className="panel mb-8">
        <SettingRow title="Stil an das Programm anpassen">
          {(ids) => (
            <Toggle
              ids={ids}
              checked={config.appAwareStyles}
              onChange={(appAwareStyles) => void onConfigChange({ ...config, appAwareStyles })}
            />
          )}
        </SettingRow>
      </div>

      <div className={config.appAwareStyles ? "" : "opacity-50"}>
        <Section
          title="Regeln"
          aside={
            <button
              type="button"
              className="btn btn-small"
              onClick={() =>
                void setRules([
                  ...rules,
                  {
                    id: crypto.randomUUID(),
                    label: "Neue Regel",
                    appPattern: "",
                    tone: "professional",
                    customInstruction: "",
                  },
                ])
              }
            >
              Regel hinzufügen
            </button>
          }
        >
          {rules.length === 0 ? (
            <div className="row flex items-center justify-between gap-4">
              <span className="muted">Ohne Regeln klingt dein Text überall gleich.</span>
              <button
                type="button"
                className="btn btn-small"
                onClick={() => void setRules(DEFAULT_RULES)}
              >
                Standardregeln laden
              </button>
            </div>
          ) : (
            rules.map((rule) => (
              <Rule
                key={rule.id}
                rule={rule}
                onChange={(next) => setRules(rules.map((r) => (r.id === next.id ? next : r)))}
                onDelete={() => setRules(rules.filter((r) => r.id !== rule.id))}
              />
            ))
          )}
        </Section>
      </div>
    </>
  );
}

function Rule({
  rule,
  onChange,
  onDelete,
}: {
  rule: AppStyleRule;
  onChange: (rule: AppStyleRule) => Promise<void>;
  onDelete: () => Promise<void>;
}) {
  const label = useDraft(rule.label, (v) => v.trim() && onChange({ ...rule, label: v.trim() }));
  const apps = useDraft(rule.appPattern.replace(/\s*,\s*/g, ", "), (v) => {
    const appPattern = v
      .split(",")
      .map((name) => name.trim())
      .filter(Boolean)
      .join(",");
    void onChange({ ...rule, appPattern });
  });
  const instruction = useDraft(rule.customInstruction, (v) =>
    void onChange({ ...rule, customInstruction: v.trim() }),
  );

  return (
    <div className="row flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <input
          value={label.draft}
          onChange={(e) => label.change(e.target.value)}
          onBlur={label.flush}
          aria-label="Name der Regel"
          className="inline-edit flex-1 font-medium"
        />
        <DeleteButton name={rule.label} onDelete={onDelete} />
      </div>
      <RuleField label="In Programmen">
        <input
          value={apps.draft}
          onChange={(e) => apps.change(e.target.value)}
          onBlur={apps.flush}
          placeholder="figma, linear"
          spellCheck={false}
          className="field"
        />
      </RuleField>
      <RuleField label="Ton">
        <Select
          value={rule.tone}
          options={TONES}
          onChange={(tone) => void onChange({ ...rule, tone })}
        />
      </RuleField>
      <RuleField label="Anweisung">
        <input
          value={instruction.draft}
          onChange={(e) => instruction.change(e.target.value)}
          onBlur={instruction.flush}
          placeholder="Optional, zum Beispiel: immer duzen"
          className="field"
        />
      </RuleField>
    </div>
  );
}

function RuleField({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="grid grid-cols-[120px_1fr] items-center">
      <span className="muted text-[13px]">{label}</span>
      {children}
    </label>
  );
}
