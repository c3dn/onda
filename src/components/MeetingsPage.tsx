import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, Check, Copy, Mic, Square } from "lucide-react";
import { formatClock, formatDay, formatMinutes, formatSize, formatTime } from "../lib/format";
import { PROVIDER_NAMES, summaryProvider } from "../lib/providers";
import { ondaApi } from "../lib/tauri";
import type {
  Meeting,
  MeetingInfo,
  MeetingLevels,
  MeetingLive,
  MeetingSegment,
  MeetingSpeaker,
  MeetingStatus,
  ModelSpec,
  OndaConfig,
} from "../types/onda";
import {
  ConfirmButton,
  Empty,
  Hint,
  Notice,
  PageHeader,
  Segmented,
  Spinner,
  useDraft,
} from "./ui";

const SPEAKER_NAMES: Record<MeetingSpeaker, string> = { me: "Ich", others: "Andere" };

type View = "summary" | "transcript" | "notes";

const VIEWS: { value: View; label: string }[] = [
  { value: "summary", label: "Zusammenfassung" },
  { value: "transcript", label: "Mitschrift" },
  { value: "notes", label: "Notizen" },
];

/** Neighbouring passages of the same side read as one paragraph. */
function turns(segments: MeetingSegment[]): MeetingSegment[] {
  const out: MeetingSegment[] = [];
  for (const s of segments) {
    const last = out[out.length - 1];
    if (last && last.speaker === s.speaker && last.text.length < 700) {
      out[out.length - 1] = { ...last, endMs: s.endMs, text: `${last.text} ${s.text}` };
    } else {
      out.push(s);
    }
  }
  return out;
}

const STATUS_TEXT: Record<MeetingStatus, string | null> = {
  recording: "nimmt gerade auf",
  transcribing: "wird mitgeschrieben",
  summarizing: "wird zusammengefasst",
  interrupted: "nicht fertig geworden",
  ready: null,
};

function Status({ status }: { status: MeetingStatus }) {
  if (!STATUS_TEXT[status]) return null;
  return (
    <span className="inline-flex items-center gap-1.5 text-[13px] muted">
      {status === "recording" && <span className="dot-live" />}
      {(status === "transcribing" || status === "summarizing") && <Spinner size={12} />}
      {STATUS_TEXT[status]}
    </span>
  );
}

export function MeetingsPage({ config, models }: { config: OndaConfig; models: ModelSpec[] }) {
  const [list, setList] = useState<MeetingInfo[] | null>(null);
  const [open, setOpen] = useState<Meeting | null>(null);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(
    () => ondaApi.listMeetings().then(setList).catch((e) => setError(String(e))),
    [],
  );

  const show = useCallback((id: string) => {
    setError(null);
    ondaApi.getMeeting(id).then(setOpen).catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    void refresh();
    ondaApi
      .activeMeeting()
      .then((id) => id && show(id))
      .catch(() => {});
    const unlisten = ondaApi.onMeeting((m) => {
      setOpen((current) => {
        if (current?.id === m.id) return m;
        // Started from the tray or the hotkey bar while this page shows the list.
        return !current && m.status === "recording" ? m : current;
      });
      const info: MeetingInfo = {
        id: m.id,
        title: m.title,
        createdAt: m.createdAt,
        durationMs: m.durationMs,
        status: m.status,
        tldr: m.summary?.tldr ?? "",
      };
      setList((current) => {
        if (!current) return current;
        return current.some((i) => i.id === m.id)
          ? current.map((i) => (i.id === m.id ? info : i))
          : [info, ...current];
      });
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [refresh, show]);

  const start = async () => {
    setStarting(true);
    setError(null);
    try {
      setOpen(await ondaApi.startMeeting());
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setStarting(false);
    }
  };

  if (open) {
    return (
      <MeetingView
        key={open.id}
        meeting={open}
        onChange={setOpen}
        onBack={() => {
          setOpen(null);
          setError(null);
          void refresh();
        }}
        onDeleted={() => {
          setOpen(null);
          void refresh();
        }}
        config={config}
        models={models}
      />
    );
  }

  const recording = list?.some((m) => m.status === "recording") ?? false;
  const writer = summaryProvider(config, models);

  return (
    <>
      <PageHeader
        title="Meetings"
        action={
          <button
            type="button"
            onClick={start}
            disabled={starting || recording}
            className="btn btn-primary"
          >
            {starting ? <Spinner /> : <Mic size={15} strokeWidth={1.75} />}
            Meeting aufnehmen
          </button>
        }
      >
        Onda schreibt mit, was du sagst und was aus dem Computer kommt, und fasst das Gespräch am
        Ende zusammen. Sag den anderen vorher, dass du aufnimmst.
      </PageHeader>

      {error && (
        <div className="mb-6">
          <Notice tone="error">{error}</Notice>
        </div>
      )}
      {list && writer === null && (
        <div className="mb-6">
          <Notice tone="warn">
            Für die Zusammenfassung fehlt noch ein Textmodell. Trage in den Einstellungen einen
            OpenRouter-Key ein oder lade ein lokales Modell. Mitschreiben geht auch ohne.
          </Notice>
        </div>
      )}

      {list?.length === 0 && (
        <Empty title="Noch keine Meetings">
          Starte die Aufnahme, wenn das Gespräch beginnt, egal ob in Teams, Zoom, Meet oder am
          Tisch. Die Aufnahmen bleiben auf diesem Computer.
        </Empty>
      )}

      {list?.map((m) => (
        <button
          key={m.id}
          type="button"
          onClick={() => show(m.id)}
          className="entry block w-[calc(100%+24px)] text-left cursor-pointer"
        >
          <span className="flex items-baseline justify-between gap-4">
            <span className="font-medium">{m.title}</span>
            <Status status={m.status} />
          </span>
          <span className="quiet numbers block text-[13px]">
            {formatDay(m.createdAt)}, {formatTime(m.createdAt)}
            {m.durationMs > 0 && `, ${formatMinutes(m.durationMs)}`}
          </span>
          {m.tldr && <span className="muted mt-1 max-w-[72ch] line-clamp-2">{m.tldr}</span>}
        </button>
      ))}
    </>
  );
}

function MeetingView({
  meeting,
  onChange,
  onBack,
  onDeleted,
  config,
  models,
}: {
  meeting: Meeting;
  onChange: (m: Meeting) => void;
  onBack: () => void;
  onDeleted: () => void;
  config: OndaConfig;
  models: ModelSpec[];
}) {
  const { id, status } = meeting;
  const [view, setView] = useState<View>("summary");
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const busy = status === "transcribing" || status === "summarizing";

  const run = async (work: () => Promise<Meeting | void>) => {
    setError(null);
    try {
      const next = await work();
      if (next) onChange(next);
    } catch (e) {
      setError(String(e));
    }
  };

  const title = useDraft(meeting.title, (next) => {
    if (next.trim() && next.trim() !== meeting.title) {
      void run(() => ondaApi.renameMeeting(id, next));
    }
  });
  const notes = useDraft(meeting.notes, (next) => {
    void run(() => ondaApi.setMeetingNotes(id, next));
  });

  const copy = () =>
    run(async () => {
      await ondaApi.copyMeeting(id, view === "transcript");
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    });

  const writer = summaryProvider(config, models);
  const titleRef = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    const el = titleRef.current;
    if (!el) return;
    el.style.height = "0";
    el.style.height = `${el.scrollHeight}px`;
  }, [title.draft]);

  const notesField = (
    <textarea
      value={notes.draft}
      onChange={(e) => notes.change(e.target.value)}
      onBlur={notes.flush}
      aria-label="Eigene Notizen"
      placeholder="Eigene Notizen. Sie fließen in die Zusammenfassung ein."
      className="field reading"
      style={{ maxWidth: "none", padding: "10px 14px" }}
      rows={status === "recording" ? 5 : 14}
    />
  );

  const waiting =
    status === "transcribing"
      ? "Der Rest der Aufnahme wird noch mitgeschrieben."
      : status === "summarizing"
        ? "Die Zusammenfassung wird gerade geschrieben."
        : "Es gibt noch keine Zusammenfassung.";

  return (
    <>
      <button type="button" onClick={onBack} className="btn btn-small btn-quiet -ml-2.5 mb-2">
        <ArrowLeft size={14} strokeWidth={1.75} />
        Alle Meetings
      </button>
      <textarea
        ref={titleRef}
        value={title.draft}
        rows={1}
        onChange={(e) => title.change(e.target.value.replace(/\n/g, " "))}
        onBlur={() => {
          if (!title.draft.trim()) title.change(meeting.title);
          title.flush();
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            e.currentTarget.blur();
          }
        }}
        aria-label="Titel"
        className="inline-edit page-title"
      />
      <div className="flex items-center gap-3 mt-1 mb-6">
        <span className="quiet numbers text-[13px]">
          {formatDay(meeting.createdAt)}, {formatTime(meeting.createdAt)}
          {status !== "recording" &&
            meeting.durationMs > 0 &&
            `, ${formatMinutes(meeting.durationMs)}`}
        </span>
        {status !== "recording" && status !== "interrupted" && <Status status={status} />}
      </div>

      <div className="flex flex-col gap-3 mb-6 empty:hidden">
        {error && <Notice tone="error">{error}</Notice>}
        {status === "interrupted" && (
          <Notice
            tone="warn"
            action={
              <button
                type="button"
                onClick={() => run(() => ondaApi.transcribeMeetingAgain(id))}
                className="btn btn-small btn-primary"
              >
                Fertigstellen
              </button>
            }
          >
            Onda wurde beendet, bevor dieses Meeting fertig war. Die Aufnahme ist noch da.
          </Notice>
        )}
        {meeting.problem && status !== "interrupted" && (
          <Notice tone="warn">{meeting.problem}</Notice>
        )}
      </div>

      {status === "recording" ? (
        <div className="flex flex-col gap-6">
          <RecordingBar
            meeting={meeting}
            onStop={() => {
              notes.flush();
              void run(ondaApi.stopMeeting);
            }}
          />
          {notesField}
          <Block title="Mitschrift">
            <LiveTranscript meeting={meeting} />
          </Block>
        </div>
      ) : (
        <>
          <div className="flex items-center justify-between gap-3 mb-6">
            <Segmented label="Ansicht" value={view} options={VIEWS} onChange={setView} />
            <button
              type="button"
              onClick={copy}
              disabled={view === "transcript" ? meeting.segments.length === 0 : !meeting.summary}
              className="btn"
              title="Als Markdown, zum Beispiel für Notion, Teams oder eine E-Mail"
            >
              {copied ? (
                <Check size={14} strokeWidth={2} style={{ color: "var(--signal-ok)" }} />
              ) : (
                <Copy size={14} strokeWidth={1.75} />
              )}
              {copied
                ? "Kopiert"
                : view === "transcript"
                  ? "Alles kopieren"
                  : "Zusammenfassung kopieren"}
            </button>
          </div>

          {view === "summary" && (
            <div className="flex flex-col gap-7">
              {meeting.summary ? (
                <Summary
                  meeting={meeting}
                  onStep={(index, done) =>
                    void run(() => ondaApi.setMeetingStepDone(id, index, done))
                  }
                />
              ) : (
                <p className="muted">{waiting}</p>
              )}
              {status === "ready" && meeting.segments.length > 0 && (
                <Questions meeting={meeting} onChange={onChange} />
              )}
            </div>
          )}
          {view === "transcript" && (
            <Transcript segments={meeting.segments} empty="Die Mitschrift ist leer." />
          )}
          {view === "notes" && notesField}

          <footer
            className="mt-9 pt-3 -mx-2.5 flex flex-wrap items-center gap-0.5"
            style={{ borderTop: "1px solid var(--border-hairline)" }}
          >
            <button
              type="button"
              disabled={busy || meeting.segments.length === 0}
              onClick={() => {
                notes.flush();
                void run(() => ondaApi.summarizeMeeting(id));
              }}
              title={writer ? `Mit ${PROVIDER_NAMES[writer]}` : undefined}
              className="btn btn-small btn-quiet"
            >
              Neu zusammenfassen
            </button>
            {meeting.audioBytes > 0 && (
              <>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => run(() => ondaApi.transcribeMeetingAgain(id))}
                  title="Schreibt die ganze Aufnahme noch einmal mit der aktuellen Spracherkennung mit"
                  className="btn btn-small btn-quiet"
                >
                  Neu mitschreiben
                </button>
                <ConfirmButton
                  label={`Ton löschen (${formatSize(meeting.audioBytes / 1_048_576)})`}
                  confirmLabel="Ton löschen, Text behalten"
                  disabled={busy}
                  onConfirm={() => void run(() => ondaApi.deleteMeetingAudio(id))}
                />
              </>
            )}
            <span className="ml-auto">
              <ConfirmButton
                label="Meeting löschen"
                confirmLabel="Endgültig löschen"
                disabled={busy}
                onConfirm={() =>
                  void run(async () => {
                    await ondaApi.deleteMeeting(id);
                    onDeleted();
                  })
                }
              />
            </span>
          </footer>
        </>
      )}
    </>
  );
}

function RecordingBar({ meeting, onStop }: { meeting: Meeting; onStop: () => void }) {
  const [levels, setLevels] = useState<MeetingLevels | null>(null);
  const [stopping, setStopping] = useState(false);
  useEffect(() => {
    const unlisten = ondaApi.onMeetingLevel((l) => {
      if (l.id === meeting.id) setLevels(l);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [meeting.id]);

  return (
    <div className="panel row flex items-center gap-6">
      <span className="flex items-center gap-2.5">
        <span className="dot-live" />
        <span className="numbers text-[16px] font-semibold">
          {formatClock(levels?.elapsedMs ?? Date.now() - new Date(meeting.createdAt).getTime())}
        </span>
      </span>
      <Level label="Ich" value={levels?.me ?? 0} />
      {meeting.hasSystemAudio ? (
        <Level label="Andere" value={levels?.others ?? 0} />
      ) : (
        <span className="muted text-[13px]">nur Mikrofon</span>
      )}
      <button
        type="button"
        disabled={stopping}
        onClick={() => {
          setStopping(true);
          onStop();
        }}
        className="btn btn-live ml-auto"
      >
        {stopping ? <Spinner /> : <Square size={11} strokeWidth={2} fill="currentColor" />}
        Beenden
      </button>
    </div>
  );
}

function Level({ label, value }: { label: string; value: number }) {
  return (
    <span className="flex items-center gap-2.5">
      <span className="muted text-[13px]">{label}</span>
      <span className="progress w-[84px]" aria-hidden="true">
        <span style={{ transform: `scaleX(${Math.min(1, value).toFixed(3)})` }} />
      </span>
    </span>
  );
}

/** The transcript of a running meeting, with the sentences that are still being spoken. */
function LiveTranscript({ meeting }: { meeting: Meeting }) {
  const [drafts, setDrafts] = useState<MeetingLive[]>([]);
  const { id, segments } = meeting;

  useEffect(() => {
    setDrafts([]);
    const unlisten = ondaApi.onMeetingLive((l) => {
      if (l.id !== id) return;
      setDrafts((current) => {
        const others = current.filter((d) => d.speaker !== l.speaker);
        return l.text ? [...others, l].sort((a, b) => a.startMs - b.startMs) : others;
      });
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [id]);

  // The finished passage arrives a moment before its draft is taken back.
  const open = useMemo(
    () =>
      drafts.filter(
        (d) => !segments.some((s) => s.speaker === d.speaker && s.startMs >= d.startMs),
      ),
    [drafts, segments],
  );
  return (
    <Transcript
      segments={segments}
      drafts={open}
      live
      empty="Sobald jemand spricht, erscheint der Text hier."
    />
  );
}

const NO_DRAFTS: MeetingLive[] = [];

function Transcript({
  segments,
  drafts = NO_DRAFTS,
  live = false,
  empty,
}: {
  segments: MeetingSegment[];
  drafts?: MeetingLive[];
  live?: boolean;
  empty: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const lines = useMemo(() => turns(segments), [segments]);

  useEffect(() => {
    const el = box.current;
    if (live && el && follow.current) el.scrollTop = el.scrollHeight;
  }, [lines, drafts, live]);

  if (lines.length === 0 && drafts.length === 0) {
    return <p className="muted">{empty}</p>;
  }
  return (
    <div
      ref={box}
      onScroll={(e) => {
        const el = e.currentTarget;
        follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}
      className={`flex flex-col gap-3.5 selectable ${live ? "relative max-h-[46vh] overflow-y-auto" : ""}`}
    >
      {lines.map((s) => (
        <div key={`${s.speaker}-${s.startMs}`} className="grid grid-cols-[72px_1fr] gap-3">
          <div className="text-[13px] pt-[2px]">
            <div className={s.speaker === "me" ? "font-medium" : "muted"}>
              {SPEAKER_NAMES[s.speaker]}
            </div>
            <div className="quiet numbers">{formatClock(s.startMs)}</div>
          </div>
          <p className="reading">{s.text}</p>
        </div>
      ))}
      {drafts.map((d) => (
        <div key={`draft-${d.speaker}`} className="grid grid-cols-[72px_1fr] gap-3">
          <div className="text-[13px] pt-[2px]">
            <div className={d.speaker === "me" ? "font-medium" : "muted"}>
              {SPEAKER_NAMES[d.speaker]}
            </div>
            <div className="quiet numbers">{formatClock(d.startMs)}</div>
          </div>
          <p className="reading muted">{d.text}</p>
        </div>
      ))}
    </div>
  );
}

function Summary({
  meeting,
  onStep,
}: {
  meeting: Meeting;
  onStep: (index: number, done: boolean) => void;
}) {
  const s = meeting.summary;
  if (!s) return null;
  return (
    <div className="flex flex-col gap-7 selectable">
      <p className="reading">{s.tldr}</p>

      {s.nextSteps.length > 0 && (
        <Block title="Nächste Schritte">
          <ul className="flex flex-col gap-2">
            {s.nextSteps.map((step, i) => (
              <li key={i}>
                <label className="flex items-start gap-2.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={step.done}
                    onChange={(e) => onStep(i, e.target.checked)}
                    className="check mt-[4px]"
                  />
                  <span className="reading">
                    <span
                      className={step.done ? "quiet line-through" : undefined}
                    >
                      {step.task}
                    </span>
                    {(step.owner || step.due) && (
                      <span className="quiet ml-2 text-[13px]">
                        {[step.owner, step.due].filter(Boolean).join(", ")}
                      </span>
                    )}
                  </span>
                </label>
              </li>
            ))}
          </ul>
        </Block>
      )}
      {s.decisions.length > 0 && (
        <Block title="Entscheidungen">
          <Points items={s.decisions} />
        </Block>
      )}
      {s.topics.map((topic, i) => (
        <Block key={i} title={topic.title}>
          <Points items={topic.points} />
        </Block>
      ))}
      {s.openQuestions.length > 0 && (
        <Block title="Offene Fragen">
          <Points items={s.openQuestions} />
        </Block>
      )}
      {s.model && (
        <p className="quiet text-[13px]">
          Von einer KI geschrieben ({s.model.replace(/^.*\//, "")}). Prüfe Zahlen, Namen und
          Termine, bevor du sie weitergibst.
        </p>
      )}
    </div>
  );
}

function Block({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section>
      <h2 className="section-title mb-1.5">{title}</h2>
      {children}
    </section>
  );
}

function Points({ items }: { items: string[] }) {
  return (
    <ul className="bullets">
      {items.map((item, i) => (
        <li key={i}>{item}</li>
      ))}
    </ul>
  );
}

function Questions({
  meeting,
  onChange,
}: {
  meeting: Meeting;
  onChange: (m: Meeting) => void;
}) {
  const [question, setQuestion] = useState("");
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const ask = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!question.trim() || asking) return;
    setAsking(true);
    setError(null);
    try {
      onChange(await ondaApi.askMeeting(meeting.id, question));
      setQuestion("");
    } catch (err) {
      setError(String(err));
    } finally {
      setAsking(false);
    }
  };

  return (
    <Block title="Fragen zum Meeting">
      {meeting.answers.map((a, i) => (
        <div key={i} className="mb-4 selectable">
          <p className="font-medium">{a.question}</p>
          <p className="reading muted whitespace-pre-wrap">{a.answer}</p>
        </div>
      ))}
      <form onSubmit={ask} className="flex items-center gap-2">
        <input
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
          disabled={asking}
          aria-label="Frage zum Meeting"
          placeholder="Was wurde zum Budget gesagt?"
          className="field flex-1"
        />
        <button type="submit" disabled={!question.trim() || asking} className="btn">
          {asking && <Spinner />}
          Fragen
        </button>
      </form>
      {error && <Hint tone="error">{error}</Hint>}
    </Block>
  );
}
