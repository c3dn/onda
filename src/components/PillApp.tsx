import { useEffect, useState } from "react";
import { AlertCircle, Check, X } from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type { AudioLevelPayload, PillPayload } from "../types/onda";
import { LiveWaveform } from "./OndaMark";

const INITIAL_BARS = Array.from({ length: 16 }, () => 0.14);

function formatElapsed(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

function formatPillError(msg: string): string {
  const lower = msg.toLowerCase();
  if (lower.includes("api-key") || lower.includes("api key") || lower.includes("401")) {
    return "API-Key prüfen (Einstellungen)";
  }
  if (lower.includes("mikrofon") || lower.includes("microphone") || lower.includes("audio")) {
    return "Mikrofon prüfen";
  }
  if (lower.includes("whisper") || lower.includes("llama")) {
    return "Engine in Onda neu starten";
  }
  return msg;
}

export function PillApp() {
  const [pill, setPill] = useState<PillPayload>({
    status: "idle",
    message: "Bereit",
    elapsedMs: 0,
    cleanupLevel: "light",
    hotkey: "Alt+Space",
    mode: "dictation",
  });
  const [audio, setAudio] = useState<AudioLevelPayload>({
    rms: 0,
    bars: INITIAL_BARS,
    elapsedMs: 0,
  });

  useEffect(() => {
    let unlistenPill: (() => void) | undefined;
    let unlistenAudio: (() => void) | undefined;

    ondaApi
      .onPillState((payload) => {
        setPill({
          ...payload,
          mode: payload.mode ?? "dictation",
        });
        if (payload.status !== "listening") {
          setAudio((prev) => ({ ...prev, bars: INITIAL_BARS }));
        }
      })
      .then((fn) => {
        unlistenPill = fn;
      });

    ondaApi
      .onAudioLevel((payload) => {
        setAudio(payload);
      })
      .then((fn) => {
        unlistenAudio = fn;
      });

    return () => {
      unlistenPill?.();
      unlistenAudio?.();
    };
  }, []);

  if (pill.status === "hidden") {
    return null;
  }

  const isCommand = pill.mode === "command";
  const isListening = pill.status === "listening";
  const isHandsFree = isListening && pill.message.toLowerCase().includes("hands-free");
  const isTranscribing = pill.status === "transcribing";
  const isCleaning = pill.status === "cleaning";
  const isProcessing = isTranscribing || isCleaning;
  const isDone = pill.status === "done";
  const isError = pill.status === "error";
  const isCommandActive = isCommand && (isListening || isProcessing);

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
            ? `${isCommand ? "Befehl angewendet" : "Eingefügt"} (${doneTelemetry})`
            : isCommand
              ? "Befehl angewendet"
              : "Eingefügt"
          : isError
            ? formattedError
            : pill.message || "Bereit";

  const commandBadge = (
    <span
      className="onda-tag-accent onda-tag-sans shrink-0"
      title="Befehlsmodus – bearbeitet markierten Text"
    >
      Befehl
    </span>
  );

  return (
    <div className="w-screen h-screen flex items-center justify-center bg-transparent">
      <div className="onda-hud" data-state={hudState}>
        {/* Status-only A11y live region (excludes per-second timer ticks) */}
        <span
          className="sr-only"
          role={isError ? "alert" : "status"}
          aria-live={isError ? "assertive" : "polite"}
          aria-atomic="true"
        >
          {liveAnnouncement}
        </span>

        {/* Left Architectural Tally LED / Status Icon */}
        <div className="flex items-center justify-center w-3.5 shrink-0" aria-hidden="true">
          {isListening && (
            <span
              className={`onda-led live-dot-pulse ${
                isCommand ? "onda-led-accent" : "onda-led-live"
              }`}
            />
          )}
          {isProcessing && <span className="onda-led onda-led-accent live-dot-pulse" />}
          {isDone && (
            <Check size={13} strokeWidth={2} className="text-[var(--signal-ok)]" />
          )}
          {isError && (
            <AlertCircle size={13} strokeWidth={2} className="text-[var(--signal-live)]" />
          )}
          {!isListening && !isProcessing && !isDone && !isError && (
            <span className="onda-led onda-led-idle" />
          )}
        </div>

        {/* Center Recessed Acoustic Meter or State Copy */}
        <div className="flex-1 flex items-center min-w-0">
          {isListening ? (
            <div className="flex items-center gap-1.5 min-w-0 w-full">
              {isCommand ? (
                commandBadge
              ) : isHandsFree ? (
                <span
                  className="onda-tag-accent onda-tag-sans shrink-0"
                  title={`Hands-Free aktiv · 1× ${pill.hotkey} stoppt`}
                >
                  Hands-Free
                </span>
              ) : (
                <span className="text-[11.5px] font-medium text-[var(--ink-secondary)] shrink-0">
                  Hört zu
                </span>
              )}

              <div className="onda-hud-meter flex-1 min-w-0">
                <LiveWaveform
                  bars={audio.bars}
                  mode="listening"
                  variant="hud"
                  accent={isCommand ? "command" : "live"}
                  height={14}
                  barCount={isCommand && isHandsFree ? 9 : isCommand || isHandsFree ? 12 : 14}
                />
              </div>

              {isCommand && isHandsFree && (
                <span
                  className="onda-tag-accent onda-tag-sans shrink-0"
                  title={`Hands-Free aktiv · 1× ${pill.hotkey} stoppt`}
                >
                  HF
                </span>
              )}
            </div>
          ) : isProcessing ? (
            <div className="flex items-center gap-2 min-w-0">
              {isCommand && commandBadge}
              <div className="onda-hud-meter shrink-0">
                <LiveWaveform
                  bars={INITIAL_BARS}
                  mode="processing"
                  variant="hud"
                  accent="command"
                  height={12}
                  barCount={isCommand ? 6 : 8}
                />
              </div>
              <span className="text-[12px] font-medium truncate text-[var(--ink-primary)]">
                {processingLabel}
              </span>
            </div>
          ) : isDone ? (
            <span className="text-[12px] font-medium truncate text-[var(--ink-primary)]">
              {doneLabel}
            </span>
          ) : isError ? (
            <span
              className="text-[12px] font-medium truncate text-[var(--signal-live)]"
              title={pill.message}
            >
              {formattedError}
            </span>
          ) : (
            <span className="text-[12px] truncate text-[var(--ink-secondary)]">
              {pill.message || "Bereit"}
            </span>
          )}
        </div>

        {/* Right Telemetry & Cancel Zone */}
        {showRightZone && (
          <div className="flex items-center gap-1.5 shrink-0">
            <span
              className="w-px h-3.5 shrink-0 bg-[var(--border-hairline)]"
              aria-hidden="true"
            />
            {isListening ? (
              <>
                <span className="font-mono-num text-[11.5px] leading-none min-w-[30px] text-right text-[var(--ink-secondary)]">
                  {formatElapsed(audio.elapsedMs)}
                </span>
                <button
                  type="button"
                  onClick={() => ondaApi.cancelDictation()}
                  aria-label={isCommand ? "Befehl verwerfen" : "Diktat verwerfen"}
                  title={isCommand ? "Befehl verwerfen" : "Aufnahme verwerfen"}
                  className="w-5 h-5 rounded-[6px] flex items-center justify-center text-[var(--ink-tertiary)] hover:text-[var(--ink-primary)] hover:bg-[var(--bg-raised)] active:scale-[0.97] transition-[background-color,color,transform] duration-100 cursor-pointer border-0 bg-transparent shrink-0"
                >
                  <X size={12} strokeWidth={1.75} />
                </button>
              </>
            ) : (
              <span className="font-mono-num text-[11.5px] leading-none text-[var(--ink-tertiary)]">
                {doneTelemetry}
              </span>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
