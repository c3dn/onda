import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { AlertCircle, Check, X } from "lucide-react";
import { isTauri, ondaApi } from "../lib/tauri";
import type { AudioLevelPayload, PillPayload } from "../types/onda";

const SILENT_BANDS = [0, 0, 0, 0, 0, 0, 0, 0, 0];
const SILENT_AUDIO: AudioLevelPayload = {
  rms: 0,
  level: 0,
  peak: 0,
  bands: SILENT_BANDS,
  bars: Array.from({ length: 18 }, () => 0),
  elapsedMs: 0,
};

const BAR_FLOOR = 0.12;
const BAR_ACTIVE_THRESHOLD = 0.165;
const SPEECH_COLOR_MIN_LEVEL = 0.04;

function clamp(v: number, min: number, max: number): number {
  return v < min ? min : v > max ? max : v;
}

function formatElapsed(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

function formatPillError(msg: string): string {
  const lower = msg.toLowerCase();
  if (lower.includes("api-key") || lower.includes("api key") || lower.includes("401")) {
    return "API-Key prüfen";
  }
  if (lower.includes("mikrofon") || lower.includes("microphone") || lower.includes("audio")) {
    return "Mikrofon prüfen";
  }
  if (lower.includes("whisper") || lower.includes("llama")) {
    return "Engine neu starten";
  }
  return msg;
}

/**
 * Computes a realistic 9-band voice formant snapshot around `baseLevel` (0..1)
 * for non-Tauri browser preview (`?demo=...`). Completely unused in Tauri runtime.
 */
function buildDemoAudio(baseLevel: number, elapsedMs: number, phaseSec: number): AudioLevelPayload {
  const clamped = clamp(baseLevel, 0, 1);
  if (clamped <= 0.02) {
    return {
      rms: 0,
      level: 0,
      peak: 0,
      bands: SILENT_BANDS,
      bars: Array.from({ length: 18 }, () => 0),
      elapsedMs,
    };
  }

  // Speech formant profile across 9 constant-Q bands (130 Hz -> 3800 Hz)
  // Sculpted vocal formant peaks (F0/F1/F2/F3) for authentic harmonic silhouette
  const formantShape = [0.68, 1.0, 0.74, 0.96, 0.64, 0.9, 0.56, 0.76, 0.4];
  const cadence =
    phaseSec === 0
      ? 1
      : 0.76 +
        0.24 * Math.sin(phaseSec * 5.2) +
        0.14 * Math.sin(phaseSec * 11.7 + 0.9);
  const level = clamp(clamped * cadence, 0.04, 0.98);
  const peak = clamp(level * 1.15, 0, 0.99);

  const bands = formantShape.map((weight, idx) => {
    const wave =
      phaseSec === 0
        ? 1
        : 0.72 + 0.28 * Math.sin(phaseSec * (6.1 + idx * 1.35) + idx * 1.1);
    return clamp(level * weight * wave * 1.12, 0, 0.99);
  });

  const bars = Array.from({ length: 18 }, (_, i) => {
    const dist = Math.abs(i - 8.5) / 8.5;
    const bIdx = Math.min(8, Math.round(dist * 8));
    return bands[bIdx];
  });

  return {
    rms: level,
    level,
    peak,
    bands,
    bars,
    elapsedMs,
  };
}

interface DemoConfig {
  pill: PillPayload;
  level: number;
  elapsedMs: number;
  animate: boolean;
  theme?: "dark" | "light";
  backdrop?: "dark" | "light" | "transparent";
}

function parseDemoConfig(): DemoConfig | null {
  if (typeof window === "undefined" || isTauri()) {
    return null;
  }
  const params = new URLSearchParams(window.location.search);
  const demo = params.get("demo")?.trim().toLowerCase();
  if (!demo) {
    return null;
  }

  const themeParam = params.get("theme")?.toLowerCase();
  const theme = themeParam === "light" || themeParam === "dark" ? themeParam : undefined;
  const backdropParam = params.get("backdrop")?.toLowerCase();
  const backdrop =
    backdropParam === "dark" || backdropParam === "light" || backdropParam === "transparent"
      ? backdropParam
      : undefined;

  const animateParam = params.get("animate");
  const animate = animateParam !== "0" && animateParam !== "false";

  const levelParam = params.get("level");
  const parsedLevel = levelParam !== null ? Number.parseFloat(levelParam) : Number.NaN;
  const defaultLevel = demo === "silence" ? 0 : 0.45;
  const level = Number.isFinite(parsedLevel) ? clamp(parsedLevel, 0, 1) : defaultLevel;

  const elapsedParam = params.get("elapsed");
  const parsedElapsed = elapsedParam !== null ? Number.parseInt(elapsedParam, 10) : Number.NaN;
  const elapsedMs = Number.isFinite(parsedElapsed) ? Math.max(0, parsedElapsed) : 4000;
  const customMsg = params.get("message") ?? "";

  const base: PillPayload = {
    status: "listening",
    message: "Hört zu…",
    elapsedMs,
    cleanupLevel: "light",
    hotkey: "Alt+Space",
    mode: "dictation",
  };

  switch (demo) {
    case "silence":
    case "listening":
    case "recording":
      return { pill: base, level, elapsedMs, animate, theme, backdrop };
    case "handsfree":
      return {
        pill: { ...base, message: "Hands-Free" },
        level,
        elapsedMs,
        animate,
        theme,
        backdrop,
      };
    case "command":
      return {
        pill: { ...base, mode: "command", message: "Befehl…" },
        level,
        elapsedMs,
        animate,
        theme,
        backdrop,
      };
    case "command-handsfree":
      return {
        pill: { ...base, mode: "command", message: "Befehl · Hands-Free" },
        level,
        elapsedMs,
        animate,
        theme,
        backdrop,
      };
    case "transcribing":
    case "processing":
      return {
        pill: { ...base, status: "transcribing", message: customMsg || "Transkribiert…" },
        level: 0,
        elapsedMs: 0,
        animate,
        theme,
        backdrop,
      };
    case "cleaning":
      return {
        pill: { ...base, status: "cleaning", message: customMsg || "Bereinigt…" },
        level: 0,
        elapsedMs: 0,
        animate,
        theme,
        backdrop,
      };
    case "command-processing":
      return {
        pill: {
          ...base,
          status: "cleaning",
          mode: "command",
          message: customMsg || "Bearbeitet…",
        },
        level: 0,
        elapsedMs: 0,
        animate,
        theme,
        backdrop,
      };
    case "done":
    case "success":
      return {
        pill: { ...base, status: "done", message: customMsg || "310 ms" },
        level: 0,
        elapsedMs: 0,
        animate,
        theme,
        backdrop,
      };
    case "command-done":
      return {
        pill: { ...base, status: "done", mode: "command", message: customMsg || "420 ms" },
        level: 0,
        elapsedMs: 0,
        animate,
        theme,
        backdrop,
      };
    case "error":
      return {
        pill: { ...base, status: "error", message: customMsg || "Mikrofon prüfen" },
        level: 0,
        elapsedMs: 0,
        animate,
        theme,
        backdrop,
      };
    case "idle":
      return {
        pill: { ...base, status: "idle", message: customMsg || "Bereit" },
        level: 0,
        elapsedMs: 0,
        animate,
        theme,
        backdrop,
      };
    default:
      return { pill: base, level, elapsedMs, animate, theme, backdrop };
  }
}

/**
 * Samples `@audio-meter`'s 9 untapered constant-Q voice bands (130 -> 3800 Hz)
 * into a center-weighted organic arch across `barCount` bars.
 * Maps linearly — Rust already applies perceptual dBFS, AGC & soft-knee curve.
 */
function computeListeningTargets(
  audio: AudioLevelPayload,
  barCount: number,
  out: Float32Array,
  nowSec: number,
  allowAmbientBreath: boolean,
): { level: number; peak: number } {
  const level = clamp(audio.level ?? audio.rms ?? 0, 0, 1);
  const peak = clamp(audio.peak ?? level, 0, 1);
  const bands = audio.bands && audio.bands.length >= 3 ? audio.bands : null;
  const legacyBars = audio.bars && audio.bars.length > 0 ? audio.bars : null;
  const center = (barCount - 1) / 2;
  const halfSpan = center || 1;
  const transient = Math.max(0, peak - level);

  for (let i = 0; i < barCount; i++) {
    const signed = (i - center) / halfSpan; // -1 .. +1
    const dist = Math.abs(signed); // 0 (center) .. 1 (edge)

    let bandVal = level;
    if (bands) {
      // Subtle signed offset creates authentic vocal asymmetry across a balanced arch
      const maxIdx = bands.length - 1;
      const asymOffset = (signed >= 0 ? 0.28 : -0.28) * (1 - dist * 0.55);
      const pos = clamp(dist * maxIdx + asymOffset, 0, maxIdx);
      const lo = Math.floor(pos);
      const hi = Math.min(maxIdx, lo + 1);
      const frac = pos - lo;
      bandVal = bands[lo] * (1 - frac) + bands[hi] * frac;
    } else if (legacyBars) {
      const idx = clamp(Math.round((i / Math.max(1, barCount - 1)) * (legacyBars.length - 1)), 0, legacyBars.length - 1);
      bandVal = legacyBars[idx] ?? level;
    }

    // Center-weighted acoustic arch that keeps outer bars visibly responsive
    // while giving center vocal formants crisp vertical projection
    const arch = 0.42 + 0.64 * Math.pow(Math.cos(dist * Math.PI * 0.47), 0.85);

    // Linear mapping of perceptual speech energy + high formant contrast + transient pop
    const speechEnergy = clamp(
      (bandVal * 0.86 + level * 0.14) * arch + transient * 0.34 * (1 - dist * 0.4),
      0,
      1,
    );

    // Calm resting micro-breath when quiet/silent (strictly below BAR_ACTIVE_THRESHOLD; zero jitter)
    const silenceWeight = clamp(1 - level / 0.09, 0, 1);
    const ambient =
      allowAmbientBreath && silenceWeight > 0.01
        ? silenceWeight *
          0.022 *
          (0.5 + 0.5 * Math.sin(nowSec * 2.1 - dist * 2.5 + signed * 0.6))
        : 0;

    out[i] = clamp(BAR_FLOOR + speechEnergy * (1 - BAR_FLOOR) + ambient, BAR_FLOOR, 1);
  }

  return { level, peak };
}

export function PillApp() {
  const demoRef = useRef<DemoConfig | null>(parseDemoConfig());
  const demo = demoRef.current;

  const [pill, setPill] = useState<PillPayload>(() =>
    demo
      ? demo.pill
      : {
          status: "idle",
          message: "Bereit",
          elapsedMs: 0,
          cleanupLevel: "light",
          hotkey: "Alt+Space",
          mode: "dictation",
        },
  );
  const [elapsedSec, setElapsedSec] = useState<number>(() =>
    demo ? Math.floor(demo.elapsedMs / 1000) : 0,
  );
  const [isSpeaking, setIsSpeaking] = useState<boolean>(() =>
    Boolean(demo && demo.level >= 0.12),
  );

  // Real-time audio refs (mutated at 50 Hz without React re-renders)
  const audioTargetRef = useRef<AudioLevelPayload>(
    demo ? buildDemoAudio(demo.level, demo.elapsedMs, 0) : SILENT_AUDIO,
  );
  const barElsRef = useRef<(HTMLSpanElement | null)[]>([]);
  const ledElRef = useRef<HTMLSpanElement | null>(null);
  const speakingRef = useRef<boolean>(Boolean(demo && demo.level >= 0.12));
  const isListeningRef = useRef<boolean>(Boolean(demo && demo.pill.status === "listening"));

  // Apply preview theme/backdrop synchronously before first paint (zero dark->light flash)
  useLayoutEffect(() => {
    if (!demo) {
      return;
    }
    if (demo.theme) {
      document.documentElement.setAttribute("data-theme", demo.theme);
    }
    if (demo.backdrop === "dark" || demo.backdrop === "light") {
      document.documentElement.setAttribute("data-preview-backdrop", demo.backdrop);
    } else {
      document.documentElement.removeAttribute("data-preview-backdrop");
    }
  }, [demo]);

  // Sync theme and subscribe to Tauri IPC events in production runtime
  useEffect(() => {
    if (demo || !isTauri()) {
      return;
    }

    const syncTheme = () => {
      ondaApi
        .getConfig()
        .then((cfg) => {
          document.documentElement.setAttribute("data-theme", cfg.theme || "dark");
        })
        .catch(() => {});
    };

    syncTheme();

    let unlistenPill: (() => void) | undefined;
    let unlistenAudio: (() => void) | undefined;

    ondaApi
      .onPillState((payload) => {
        const nextListening = payload.status === "listening";
        const wasListening = isListeningRef.current;
        isListeningRef.current = nextListening;

        setPill({
          ...payload,
          mode: payload.mode ?? "dictation",
        });
        if (payload.status !== "hidden") {
          syncTheme();
        }
        // Reset meter & clock when leaving listening OR freshly entering listening (blocks stale mic-test state)
        if (!nextListening || !wasListening) {
          audioTargetRef.current = SILENT_AUDIO;
          if (speakingRef.current) {
            speakingRef.current = false;
            setIsSpeaking(false);
          }
          setElapsedSec(0);
        }
      })
      .then((fn) => {
        unlistenPill = fn;
      })
      .catch(() => {});

    ondaApi
      .onAudioLevel((payload) => {
        // Ignore background mic-test audio events while the Pill is not actively listening
        if (!isListeningRef.current) {
          return;
        }
        audioTargetRef.current = payload;
        const nextSec = Math.max(0, Math.floor(payload.elapsedMs / 1000));
        setElapsedSec((prev) => (prev === nextSec ? prev : nextSec));

        const lvl = payload.level ?? payload.rms ?? 0;
        if (!speakingRef.current && lvl >= 0.12) {
          speakingRef.current = true;
          setIsSpeaking(true);
        } else if (speakingRef.current && lvl < 0.06) {
          speakingRef.current = false;
          setIsSpeaking(false);
        }
      })
      .then((fn) => {
        unlistenAudio = fn;
      })
      .catch(() => {});

    return () => {
      unlistenPill?.();
      unlistenAudio?.();
    };
  }, [demo]);

  const isCommand = pill.mode === "command";
  const isListening = pill.status === "listening";
  const isHandsFree = isListening && pill.message.toLowerCase().includes("hands-free");
  const isTranscribing = pill.status === "transcribing";
  const isCleaning = pill.status === "cleaning";
  const isProcessing = isTranscribing || isCleaning;
  const isDone = pill.status === "done";
  const isError = pill.status === "error";
  const isCommandActive = isCommand && (isListening || isProcessing);

  const barCount = isProcessing
    ? 7
    : isCommand && isHandsFree
      ? 11
      : isHandsFree
        ? 13
        : isCommand
          ? 15
          : 21;

  // 60fps/120fps rAF visualizer & audio-reactive tally LED loop
  useEffect(() => {
    if (!isListening && !isProcessing) {
      return;
    }

    const prefersReducedMotion =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const staticPreview = Boolean(demo && !demo.animate);
    const allowMotion = !prefersReducedMotion && !staticPreview;

    const current = new Float32Array(barCount);
    const targets = new Float32Array(barCount);
    current.fill(BAR_FLOOR);

    let smoothLedLevel = demo ? demo.level : 0;
    let smoothLedPeak = demo ? demo.level : 0;
    let lastTs = performance.now();
    let startTs = lastTs;
    let rafId = 0;

    const activeBarColor = isCommand ? "var(--accent)" : "var(--signal-live)";
    const hotBarColor = isCommand ? "var(--pill-bar-command-hot)" : "var(--pill-bar-live-hot)";

    const paintFrame = (now: number, snapInstant: boolean) => {
      const dt = clamp(now - lastTs, 4, 50);
      lastTs = now;
      const elapsedPreviewSec = (now - startTs) / 1000;

      if (demo && isListening) {
        const nextElapsedMs =
          demo.elapsedMs + (allowMotion ? Math.floor(now - startTs) : 0);
        audioTargetRef.current = buildDemoAudio(
          demo.level,
          nextElapsedMs,
          allowMotion ? elapsedPreviewSec : 0,
        );
        if (allowMotion) {
          const nextSec = Math.floor(nextElapsedMs / 1000);
          setElapsedSec((prev) => (prev === nextSec ? prev : nextSec));
        }
      }

      if (isListening) {
        const { level, peak } = computeListeningTargets(
          audioTargetRef.current,
          barCount,
          targets,
          now / 1000,
          allowMotion,
        );

        for (let i = 0; i < barCount; i++) {
          const target = targets[i];
          if (snapInstant) {
            current[i] = target;
          } else {
            // Light bridge from 50 Hz Rust IPC to 60/120fps (22ms attack, 40ms release)
            const tau = target > current[i] ? 22 : 40;
            const alpha = 1 - Math.exp(-dt / tau);
            current[i] += (target - current[i]) * alpha;
          }

          const el = barElsRef.current[i];
          if (!el) continue;

          const h = current[i];
          el.style.transform = `scaleY(${h.toFixed(3)})`;

          if (level < SPEECH_COLOR_MIN_LEVEL || h < BAR_ACTIVE_THRESHOLD) {
            el.style.backgroundColor = "var(--pill-bar-idle)";
            el.style.opacity = (0.38 + (h / BAR_ACTIVE_THRESHOLD) * 0.16).toFixed(3);
          } else if (h >= 0.78) {
            el.style.backgroundColor = hotBarColor;
            el.style.opacity = "0.98";
          } else {
            const energyRatio = clamp((h - BAR_ACTIVE_THRESHOLD) / (1 - BAR_ACTIVE_THRESHOLD), 0, 1);
            el.style.backgroundColor = activeBarColor;
            el.style.opacity = (0.58 + energyRatio * 0.4).toFixed(3);
          }
        }

        // Audio-reactive architectural tally LED
        const led = ledElRef.current;
        if (led) {
          if (snapInstant) {
            smoothLedLevel = level;
            smoothLedPeak = peak;
          } else {
            const lvlAlpha = 1 - Math.exp(-dt / (level > smoothLedLevel ? 28 : 70));
            const peakAlpha = 1 - Math.exp(-dt / (peak > smoothLedPeak ? 20 : 85));
            smoothLedLevel += (level - smoothLedLevel) * lvlAlpha;
            smoothLedPeak += (peak - smoothLedPeak) * peakAlpha;
          }

          if (smoothLedLevel >= 0.06) {
            const scale = 0.94 + smoothLedPeak * 0.18;
            const opacity = 0.78 + smoothLedLevel * 0.22;
            led.style.transform = `scale(${scale.toFixed(3)})`;
            led.style.opacity = opacity.toFixed(3);
          } else if (allowMotion) {
            const breath = 0.5 + 0.5 * Math.sin((now / 1000) * 2.9);
            led.style.transform = `scale(${(0.9 + breath * 0.1).toFixed(3)})`;
            led.style.opacity = (0.52 + breath * 0.48).toFixed(3);
          } else {
            led.style.transform = "scale(1)";
            led.style.opacity = "0.9";
          }
        }
      } else if (isProcessing) {
        const phase = allowMotion ? (now / 1000) * 4.6 : 1.4;
        for (let i = 0; i < barCount; i++) {
          const wave = Math.pow(0.5 + 0.5 * Math.sin(phase - i * 0.64), 1.35);
          const h = 0.2 + wave * 0.72;
          const el = barElsRef.current[i];
          if (!el) continue;
          el.style.transform = `scaleY(${h.toFixed(3)})`;
          el.style.backgroundColor = wave > 0.72 ? "var(--pill-bar-command-hot)" : "var(--accent)";
          el.style.opacity = (0.4 + wave * 0.58).toFixed(3);
        }

        const led = ledElRef.current;
        if (led) {
          if (allowMotion) {
            const breath = 0.5 + 0.5 * Math.sin((now / 1000) * 3.4);
            led.style.transform = `scale(${(0.9 + breath * 0.1).toFixed(3)})`;
            led.style.opacity = (0.5 + breath * 0.5).toFixed(3);
          } else {
            led.style.transform = "scale(1)";
            led.style.opacity = "0.92";
          }
        }
      }
    };

    // Paint initial frame immediately so first paint has zero cold-start dip
    paintFrame(performance.now(), staticPreview);

    if (staticPreview) {
      return;
    }

    const tick = (now: number) => {
      paintFrame(now, false);
      rafId = window.requestAnimationFrame(tick);
    };
    rafId = window.requestAnimationFrame(tick);

    return () => {
      window.cancelAnimationFrame(rafId);
    };
  }, [barCount, demo, isCommand, isListening, isProcessing]);

  if (pill.status === "hidden") {
    return null;
  }

  const hudState:
    | "idle"
    | "listening"
    | "handsfree"
    | "command"
    | "processing"
    | "done"
    | "error" = isError
    ? "error"
    : isCommandActive
      ? "command"
      : isHandsFree
        ? "handsfree"
        : isListening
          ? "listening"
          : isProcessing
            ? "processing"
            : isDone
              ? "done"
              : "idle";

  const formattedError = isError ? formatPillError(pill.message) : "";
  const doneTelemetry = isDone ? pill.message.trim() : "";
  const showRightZone = isListening || (isDone && doneTelemetry.length > 0);

  const processingLabel =
    pill.message.trim() ||
    (isTranscribing
      ? "Transkribiert…"
      : isCommand
        ? "Bearbeitet…"
        : "Bereinigt…");

  const doneLabel = isCommand ? "Angewendet" : "Eingefügt";

  const liveAnnouncement = isHandsFree
    ? isCommand
      ? "Befehlsmodus Hands-Free aktiv"
      : "Hands-Free Aufnahme aktiv"
    : isListening
      ? isCommand
        ? "Befehlsmodus Aufnahme aktiv"
        : "Aufnahme aktiv"
      : isProcessing
        ? isCommand
          ? `Befehlsmodus: ${processingLabel}`
          : processingLabel
        : isDone
          ? doneTelemetry
            ? `${doneLabel} (${doneTelemetry})`
            : doneLabel
          : isError
            ? formattedError
            : pill.message || "Bereit";

  const socketTone = isDone ? "ok" : isError ? "error" : "neutral";
  const ledTone = isListening
    ? isCommand
      ? "accent"
      : "live"
    : isProcessing
      ? "accent"
      : "idle";

  const handleCancel = () => {
    if (isTauri()) {
      void ondaApi.cancelDictation();
    }
  };

  return (
    <div className="onda-hud-viewport">
      <div
        className="onda-hud"
        data-state={hudState}
        data-phase={isProcessing ? "processing" : isListening ? "listening" : "static"}
        data-compact={isDone && doneTelemetry.length === 0 ? "true" : undefined}
      >
        {/* Status-only A11y live region (never announces per-second timer ticks) */}
        <span
          className="sr-only"
          role={isError ? "alert" : "status"}
          aria-live={isError ? "assertive" : "polite"}
          aria-atomic="true"
        >
          {liveAnnouncement}
        </span>

        {/* Left Machined Recessed Status Socket */}
        <div className="onda-hud-socket" data-tone={socketTone} aria-hidden="true">
          {isDone ? (
            <Check size={12} strokeWidth={2.25} className="text-[var(--signal-ok)]" />
          ) : isError ? (
            <AlertCircle size={12} strokeWidth={2} className="text-[var(--signal-live)]" />
          ) : (
            <span ref={ledElRef} className="onda-hud-led" data-tone={ledTone} />
          )}
        </div>

        {/* Center Acoustic Spectrum Stage or State Copy */}
        <div className="flex-1 flex items-center min-w-0">
          {isListening ? (
            <div className="flex items-center gap-1.5 min-w-0 w-full">
              {isCommand && (
                <span
                  className="onda-hud-tag"
                  title="Befehlsmodus – bearbeitet markierten Text"
                >
                  Befehl
                </span>
              )}
              {isHandsFree && (
                <span
                  className="onda-hud-tag"
                  title={`Hands-Free aktiv · 1× ${pill.hotkey} stoppt`}
                >
                  {isCommand ? "HF" : "Hands-Free"}
                </span>
              )}

              <div className="onda-hud-meter flex-1 min-w-0" aria-hidden="true">
                <span className="onda-hud-axis" />
                <div className="onda-hud-bars">
                  {Array.from({ length: barCount }, (_, idx) => (
                    <span
                      key={idx}
                      ref={(node) => {
                        barElsRef.current[idx] = node;
                      }}
                      className="onda-hud-bar"
                    />
                  ))}
                </div>
              </div>
            </div>
          ) : isProcessing ? (
            <div className="flex items-center gap-2 min-w-0 w-full">
              {isCommand && (
                <span
                  className="onda-hud-tag"
                  title="Befehlsmodus – bearbeitet markierten Text"
                >
                  Befehl
                </span>
              )}
              <div className="onda-hud-meter onda-hud-meter-compact" aria-hidden="true">
                <span className="onda-hud-axis" />
                <div className="onda-hud-bars">
                  {Array.from({ length: barCount }, (_, idx) => (
                    <span
                      key={idx}
                      ref={(node) => {
                        barElsRef.current[idx] = node;
                      }}
                      className="onda-hud-bar"
                    />
                  ))}
                </div>
              </div>
              <span className="onda-hud-label text-[var(--ink-primary)]">
                {processingLabel}
              </span>
            </div>
          ) : isDone ? (
            <span className="onda-hud-label text-[var(--ink-primary)]">{doneLabel}</span>
          ) : isError ? (
            <span
              className="onda-hud-label text-[var(--signal-live)]"
              title={pill.message}
            >
              {formattedError}
            </span>
          ) : (
            <span className="onda-hud-label text-[var(--ink-secondary)]">
              {pill.message || "Bereit"}
            </span>
          )}
        </div>

        {/* Right Telemetry & Cancel Zone */}
        {showRightZone && (
          <div className="flex items-center gap-1.5 shrink-0">
            <span className="onda-hud-divider" aria-hidden="true" />
            {isListening ? (
              <>
                <span
                  className="onda-hud-timer"
                  data-speaking={isSpeaking ? "true" : "false"}
                >
                  {formatElapsed(elapsedSec * 1000)}
                </span>
                <button
                  type="button"
                  onClick={handleCancel}
                  aria-label={isCommand ? "Befehl verwerfen" : "Diktat verwerfen"}
                  title={isCommand ? "Befehl verwerfen" : "Aufnahme verwerfen"}
                  className="onda-hud-cancel"
                >
                  <X size={12} strokeWidth={1.85} />
                </button>
              </>
            ) : (
              <span className="onda-hud-telemetry">{doneTelemetry}</span>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
