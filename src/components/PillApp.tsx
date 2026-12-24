import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Check, Square, X } from "lucide-react";
import { isTauri, ondaApi } from "../lib/tauri";
import { useMeetingRuns } from "../lib/useMeetingRuns";
import { formatClock } from "../lib/format";
import { formatHotkeyLabel } from "./HotkeyRecorder";
import type { AudioLevelPayload, PillAction, PillPayload } from "../types/onda";

/** Bars of the waveform. Odd, so the arch has a middle. */
const BAR_COUNT = 15;
const BAR_FLOOR = 0.14;
/** Pointer movement in pixels that turns a click into a drag. */
const DRAG_THRESHOLD = 4;

const ACTION_LABELS: Record<PillAction, string> = {
  copy: "Kopieren",
  retry: "Nochmal",
  undo: "Rückgängig",
};

const RESTING: PillPayload = {
  status: "idle",
  message: "",
  elapsedMs: 0,
  cleanupLevel: "light",
  hotkey: "Alt+Space",
  mode: "dictation",
  handsFree: false,
  action: null,
};

function clamp(v: number, min: number, max: number): number {
  return v < min ? min : v > max ? max : v;
}

/** Height of one bar for the current sound: low voices move the middle, sibilants the edges. */
function barHeight(audio: AudioLevelPayload | null, index: number): number {
  if (!audio) return BAR_FLOOR;
  const level = clamp(audio.level ?? audio.rms ?? 0, 0, 1);
  const peak = clamp(audio.peak ?? level, 0, 1);
  const centre = (BAR_COUNT - 1) / 2;
  const signed = (index - centre) / centre;
  const dist = Math.abs(signed);

  let band = level;
  if (audio.bands && audio.bands.length >= 3) {
    const last = audio.bands.length - 1;
    // Slightly different on both sides, otherwise the waveform looks mirrored.
    const pos = clamp(dist * last + (signed >= 0 ? 0.28 : -0.28), 0, last);
    const lo = Math.floor(pos);
    const hi = Math.min(last, lo + 1);
    band = audio.bands[lo] * (1 - (pos - lo)) + audio.bands[hi] * (pos - lo);
  }
  const arch = 0.45 + 0.62 * Math.cos(dist * Math.PI * 0.46);
  const energy = (band * 0.86 + level * 0.14) * arch + Math.max(0, peak - level) * 0.34;
  return clamp(BAR_FLOOR + energy * (1 - BAR_FLOOR), BAR_FLOOR, 1);
}

interface WaveformProps {
  mode: "voice" | "working";
  audio: React.RefObject<AudioLevelPayload | null>;
}

function Waveform({ mode, audio }: WaveformProps) {
  const bars = useRef<(HTMLSpanElement | null)[]>([]);

  useEffect(() => {
    const calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const heights = new Float32Array(BAR_COUNT).fill(BAR_FLOOR);
    let last = performance.now();
    let frame = 0;

    const paint = (now: number) => {
      const dt = clamp(now - last, 4, 50);
      last = now;
      for (let i = 0; i < BAR_COUNT; i++) {
        const bar = bars.current[i];
        if (!bar) continue;
        if (mode === "working") {
          const wave = calm ? 0.4 : Math.pow(0.5 + 0.5 * Math.sin(now / 170 - i * 0.62), 1.6);
          bar.style.transform = `scaleY(${(0.16 + wave * 0.4).toFixed(3)})`;
          bar.style.opacity = (0.35 + wave * 0.6).toFixed(3);
          continue;
        }
        const target = barHeight(audio.current, i);
        const tau = target > heights[i] ? 22 : 60;
        heights[i] += (target - heights[i]) * (1 - Math.exp(-dt / tau));
        bar.style.transform = `scaleY(${heights[i].toFixed(3)})`;
        bar.style.opacity = heights[i] < 0.18 ? "0.5" : "1";
      }
      frame = requestAnimationFrame(paint);
    };
    frame = requestAnimationFrame(paint);
    return () => cancelAnimationFrame(frame);
  }, [mode, audio]);

  return (
    <span className="onda-pill-wave" aria-hidden="true">
      {Array.from({ length: BAR_COUNT }, (_, i) => (
        <span
          key={i}
          ref={(el) => {
            bars.current[i] = el;
          }}
          className="onda-pill-bar"
        />
      ))}
    </span>
  );
}

/** Screen-reader text; the timer is left out so it is not read aloud every second. */
function announcement(pill: PillPayload): string {
  const command = pill.mode === "command";
  switch (pill.status) {
    case "listening":
      return command ? "Befehl wird aufgenommen" : "Aufnahme läuft";
    case "transcribing":
      return "Wird transkribiert";
    case "cleaning":
      return command ? "Befehl wird ausgeführt" : "Text wird überarbeitet";
    case "done":
      return command ? "Angewendet" : "Eingefügt";
    case "notice":
    case "error":
      return pill.message;
    default:
      return "";
  }
}

export function PillApp() {
  const [demo] = useState(readDemo);
  const [pill, setPill] = useState<PillPayload>(demo?.pill ?? RESTING);
  const [hovered, setHovered] = useState(demo?.hovered ?? false);
  const [elapsed, setElapsed] = useState(demo ? 42_000 : 0);
  const meetingRuns = useMeetingRuns();
  const meeting = demo?.meeting ?? meetingRuns;
  const audio = useRef<AudioLevelPayload | null>(null);
  const listening = useRef(false);
  const barRef = useRef<HTMLDivElement | null>(null);
  const drag = useRef<{ x: number; y: number; active: boolean } | null>(null);
  const suppressClick = useRef(false);

  useEffect(() => {
    if (demo) return runDemo(demo, audio);
    if (!isTauri()) return;

    const applyTheme = (theme: string | undefined) =>
      document.documentElement.setAttribute("data-theme", theme || "dark");
    ondaApi
      .getConfig()
      .then((cfg) => applyTheme(cfg.theme))
      .catch(() => {});

    const apply = (next: PillPayload) => {
      const isListening = next.status === "listening";
      if (isListening !== listening.current) {
        audio.current = null;
        setElapsed(0);
      }
      listening.current = isListening;
      setPill(next);
    };
    const subscriptions = [
      ondaApi.onPillState(apply),
      ondaApi.onPillHover(setHovered),
      ondaApi.onConfigChanged((cfg) => applyTheme(cfg.theme)),
      ondaApi.onAudioLevel((level) => {
        if (!listening.current) return;
        audio.current = level;
        const seconds = Math.floor(level.elapsedMs / 1000) * 1000;
        setElapsed((prev) => (prev === seconds ? prev : seconds));
      }),
    ];
    // The first state may have been sent before this page was ready.
    ondaApi
      .getPillState()
      .then((state) => state && apply(state))
      .catch(() => {});
    return () => {
      for (const s of subscriptions) s.then((stop) => stop()).catch(() => {});
    };
  }, [demo]);

  // Clicks go through the window except on this rectangle.
  useLayoutEffect(() => {
    const el = barRef.current;
    if (!el || !isTauri()) return;
    const report = () => {
      const r = el.getBoundingClientRect();
      const pad = pill.status === "idle" ? 7 : 2;
      void ondaApi.setPillHotRect({
        x: r.x - pad,
        y: r.y - pad,
        width: r.width + pad * 2,
        height: r.height + pad * 2,
      });
    };
    report();
    const observer = new ResizeObserver(report);
    observer.observe(el);
    return () => observer.disconnect();
  }, [pill.status]);

  if (pill.status === "hidden") return null;

  const { status, mode, action } = pill;
  const resting = status === "idle";
  const recording = status === "listening";
  const working = status === "transcribing" || status === "cleaning";
  const message = status === "notice" || status === "error";
  const open = resting && hovered;

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    suppressClick.current = false;
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { x: e.screenX, y: e.screenY, active: false };
  };
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || !isTauri()) return;
    if (!d.active) {
      if (Math.hypot(e.screenX - d.x, e.screenY - d.y) < DRAG_THRESHOLD) return;
      d.active = true;
      void ondaApi.dragPill("start");
    }
    void ondaApi.dragPill("move");
  };
  const onPointerUp = () => {
    if (drag.current?.active) {
      suppressClick.current = true;
      void ondaApi.dragPill("end");
    }
    drag.current = null;
  };
  const onClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (suppressClick.current || (e.target as HTMLElement).closest("button")) return;
    if (resting) void ondaApi.toggleDictation();
  };

  let hint = "";
  if (open) {
    hint = `Klicken oder ${formatHotkeyLabel(pill.hotkey)} drücken`;
  } else if (recording && pill.message) {
    hint = pill.message;
  } else if (recording && pill.handsFree && hovered) {
    hint = `${formatClock(elapsed)}, ${formatHotkeyLabel(pill.hotkey)} beendet`;
  }

  return (
    <div className="onda-pill-stage">
      <span
        className="sr-only"
        role={status === "error" ? "alert" : "status"}
        aria-live={status === "error" ? "assertive" : "polite"}
      >
        {announcement(pill)}
      </span>

      <div className="onda-pill-hint" data-visible={hint ? "true" : "false"} aria-hidden="true">
        {hint}
      </div>

      <div
        ref={barRef}
        className="onda-pill"
        data-state={status}
        data-open={open ? "true" : "false"}
        data-meeting={meeting ? "true" : "false"}
        data-hands-free={recording && pill.handsFree ? "true" : "false"}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onClick={onClick}
        onDoubleClick={(e) => e.preventDefault()}
      >
        {open && (
          <span className="onda-pill-dots" aria-hidden="true">
            {Array.from({ length: 9 }, (_, i) => (
              <span key={i} />
            ))}
          </span>
        )}

        {recording && pill.handsFree && (
          <button
            type="button"
            className="onda-pill-btn"
            aria-label="Aufnahme verwerfen"
            onClick={() => void ondaApi.cancelDictation()}
          >
            <X size={13} strokeWidth={1.75} />
          </button>
        )}
        {(recording || working) && mode === "command" && (
          <span className="onda-pill-tag">Befehl</span>
        )}
        {(recording || working) && (
          <Waveform mode={recording ? "voice" : "working"} audio={audio} />
        )}
        {recording && pill.handsFree && (
          <button
            type="button"
            className="onda-pill-btn onda-pill-btn-stop"
            aria-label="Aufnahme beenden und einfügen"
            onClick={() => void ondaApi.toggleDictation()}
          >
            <Square size={9} strokeWidth={1.75} fill="currentColor" />
          </button>
        )}

        {status === "done" && (
          <Check size={14} strokeWidth={2.25} className="text-[var(--signal-ok)]" />
        )}

        {message && (
          <>
            <span className="onda-pill-message">{pill.message}</span>
            {action && (
              <button
                type="button"
                className="onda-pill-action"
                onClick={() => void ondaApi.runPillAction(action)}
              >
                {ACTION_LABELS[action]}
              </button>
            )}
            <button
              type="button"
              className="onda-pill-btn"
              aria-label="Meldung schließen"
              onClick={() => void ondaApi.dismissPill()}
            >
              <X size={13} strokeWidth={1.75} />
            </button>
          </>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Preview in a normal browser: pill.html?demo=listening&theme=light&backdrop=light
// ---------------------------------------------------------------------------

interface Demo {
  pill: PillPayload;
  hovered: boolean;
  meeting: boolean;
}

function readDemo(): Demo | null {
  if (isTauri()) return null;
  const params = new URLSearchParams(window.location.search);
  const name = params.get("demo");
  if (!name) return null;

  const root = document.documentElement;
  const theme = params.get("theme");
  if (theme) root.setAttribute("data-theme", theme);
  const backdrop = params.get("backdrop");
  if (backdrop) root.setAttribute("data-preview-backdrop", backdrop);

  const states: Record<string, Partial<PillPayload>> = {
    idle: { status: "idle" },
    hover: { status: "idle" },
    listening: { status: "listening" },
    handsfree: { status: "listening", handsFree: true },
    limit: { status: "listening", handsFree: true, message: "Noch 1 Minute" },
    command: { status: "listening", mode: "command" },
    transcribing: { status: "transcribing" },
    cleaning: { status: "cleaning" },
    done: { status: "done" },
    undo: { status: "notice", message: "Verworfen", action: "undo" },
    notice: { status: "notice", message: "Nichts verstanden" },
    error: {
      status: "error",
      message: "OpenRouter: Der API-Key ist ungültig.",
      action: "retry",
    },
  };
  return {
    pill: { ...RESTING, ...(states[name] ?? states.idle) },
    hovered: name === "hover" || params.get("hover") === "1",
    meeting: name === "meeting",
  };
}

function runDemo(demo: Demo, audio: React.RefObject<AudioLevelPayload | null>) {
  if (demo.pill.status !== "listening") return undefined;
  const formants = [0.68, 1, 0.74, 0.96, 0.64, 0.9, 0.56, 0.76, 0.4];
  const timer = window.setInterval(() => {
    const t = performance.now() / 1000;
    const level = 0.42 + 0.2 * Math.sin(t * 5.2) + 0.1 * Math.sin(t * 11.7);
    audio.current = {
      rms: level,
      level,
      peak: Math.min(1, level * 1.15),
      bands: formants.map((w, i) => level * w * (0.75 + 0.25 * Math.sin(t * (6 + i) + i))),
      bars: [],
      elapsedMs: 42_000,
    };
  }, 30);
  return () => window.clearInterval(timer);
}
