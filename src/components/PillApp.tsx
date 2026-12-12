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
  const isProcessing = pill.status === "transcribing" || pill.status === "cleaning";
  const isDone = pill.status === "done";
  const isError = pill.status === "error";
  const isCommandActive = isCommand && (isListening || isProcessing);

  const formattedError = isError ? formatPillError(pill.message) : "";
  const doneTelemetry = isDone ? pill.message.trim() : "";
  const showRightZone = isListening || (isDone && doneTelemetry.length > 0);

  const borderColor = isError
    ? "color-mix(in srgb, var(--signal-live) 34%, transparent)"
    : isCommandActive
      ? "color-mix(in srgb, var(--accent) 44%, transparent)"
      : isHandsFree
        ? "color-mix(in srgb, var(--accent) 34%, transparent)"
        : isListening
          ? "color-mix(in srgb, var(--signal-live) 34%, transparent)"
          : isProcessing
            ? "color-mix(in srgb, var(--accent) 34%, transparent)"
            : isDone
              ? "color-mix(in srgb, var(--signal-ok) 30%, transparent)"
              : isCommand
                ? "color-mix(in srgb, var(--accent) 26%, transparent)"
                : "var(--border-subtle)";

  const shellBackground = isCommandActive
    ? "color-mix(in srgb, var(--accent) 6%, var(--bg-surface))"
    : "var(--bg-surface)";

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
          ? `Befehlsmodus: ${pill.message}`
          : pill.message
        : isDone
          ? doneTelemetry
            ? `${isCommand ? "Befehl angewendet" : "Eingefügt"} (${doneTelemetry})`
            : isCommand
              ? "Befehl angewendet"
              : "Eingefügt"
          : isError
            ? formattedError
            : pill.message;

  const commandBadge = (
    <span
      className="onda-tag-accent uppercase shrink-0"
      style={{
        fontFamily: "var(--font-sans)",
        height: "18px",
        padding: "0 6px",
        lineHeight: 1,
        letterSpacing: "0.04em",
      }}
      title="Befehlsmodus – bearbeitet markierten Text"
    >
      Befehl
    </span>
  );

  return (
    <div className="w-screen h-screen flex items-center justify-center bg-transparent">
      <div
        className="w-[268px] h-[38px] flex items-center gap-2 px-2.5 rounded-[10px]"
        style={{
          background: shellBackground,
          border: `1px solid ${borderColor}`,
          boxShadow: "var(--shadow-pill)",
          transition:
            "border-color 180ms cubic-bezier(0.22, 1, 0.36, 1), background-color 180ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
      >
        {/* Status-only A11y live region (excludes per-second timer ticks) */}
        <span
          className="sr-only"
          role={isError ? "alert" : "status"}
          aria-live={isError ? "assertive" : "polite"}
          aria-atomic="true"
        >
          {liveAnnouncement}
        </span>

        {/* Left Status Cue */}
        <div className="flex items-center justify-center w-3.5 shrink-0" aria-hidden="true">
          {isListening && (
            <span
              className="w-1.5 h-1.5 rounded-[2px] shrink-0 live-dot-pulse"
              style={{
                background: isCommand ? "var(--accent)" : "var(--signal-live)",
                boxShadow: isCommand
                  ? "0 0 0 2px var(--accent-soft)"
                  : "0 0 0 2px var(--signal-live-soft)",
              }}
            />
          )}
          {isProcessing && (
            <span
              className="w-1.5 h-1.5 rounded-[2px] shrink-0 live-dot-pulse"
              style={{
                background: "var(--accent)",
                boxShadow: "0 0 0 2px var(--accent-soft)",
              }}
            />
          )}
          {isDone && (
            <Check size={13} strokeWidth={2} style={{ color: "var(--signal-ok)" }} />
          )}
          {isError && (
            <AlertCircle size={13} strokeWidth={2} style={{ color: "var(--signal-live)" }} />
          )}
          {!isListening && !isProcessing && !isDone && !isError && (
            <span
              className="w-1.5 h-1.5 rounded-[2px] shrink-0"
              style={{ background: "var(--ink-tertiary)" }}
            />
          )}
        </div>

        {/* Center Waveform or Status Copy */}
        <div
          className={`flex-1 flex items-center min-w-0 ${isListening ? "justify-center" : "justify-start"}`}
        >
          {isListening ? (
            <div
              className={`flex items-center min-w-0 ${isCommand && isHandsFree ? "gap-1.5" : "gap-2"}`}
            >
              {isCommand && commandBadge}
              <LiveWaveform
                bars={audio.bars}
                mode="listening"
                variant="hud"
                barCount={isCommand && isHandsFree ? 8 : isCommand || isHandsFree ? 12 : 16}
              />
              {isHandsFree && (
                <span
                  className="inline-flex items-center h-[18px] px-1.5 rounded-[4px] border text-[10.5px] font-medium uppercase tracking-[0.04em] leading-none shrink-0"
                  style={{
                    background: "var(--accent-soft)",
                    borderColor: "var(--accent-ring)",
                    color: "var(--accent)",
                  }}
                  title={`Hands-Free aktiv · 1× ${pill.hotkey} stoppt`}
                >
                  {isCommand ? "HF" : "Hands-Free"}
                </span>
              )}
            </div>
          ) : isProcessing ? (
            <div className={`flex items-center min-w-0 ${isCommand ? "gap-1.5" : "gap-2"}`}>
              {isCommand && commandBadge}
              <LiveWaveform
                bars={INITIAL_BARS}
                mode="processing"
                variant="hud"
                height={14}
                barCount={isCommand ? 7 : 10}
              />
              <span
                className="text-[12px] font-medium truncate"
                style={{ color: "var(--ink-primary)" }}
              >
                {pill.message}
              </span>
            </div>
          ) : isDone ? (
            <span
              className="text-[12px] font-medium truncate"
              style={{ color: "var(--ink-primary)" }}
            >
              {doneLabel}
            </span>
          ) : isError ? (
            <span
              className="text-[12px] font-medium truncate"
              style={{ color: "var(--signal-live)" }}
              title={pill.message}
            >
              {formattedError}
            </span>
          ) : (
            <span
              className="text-[12px] truncate"
              style={{ color: "var(--ink-secondary)" }}
            >
              {pill.message}
            </span>
          )}
        </div>

        {/* Right Telemetry & Cancel Zone */}
        {showRightZone && (
          <div className="flex items-center gap-1.5 shrink-0">
            <span
              className="w-px h-3.5 shrink-0"
              style={{ background: "var(--border-hairline)" }}
              aria-hidden="true"
            />
            {isListening ? (
              <>
                <span
                  className="font-mono-num text-[11.5px] leading-none min-w-[30px] text-right"
                  style={{ color: "var(--ink-secondary)" }}
                >
                  {formatElapsed(audio.elapsedMs)}
                </span>
                <button
                  type="button"
                  onClick={() => ondaApi.cancelDictation()}
                  aria-label={isCommand ? "Befehl verwerfen" : "Diktat verwerfen"}
                  title={isCommand ? "Befehl verwerfen" : "Aufnahme verwerfen"}
                  className="w-5 h-5 rounded-[6px] flex items-center justify-center text-[var(--ink-tertiary)] hover:text-[var(--ink-primary)] hover:bg-[var(--bg-raised)] active:scale-[0.98] transition-[background-color,color,transform] duration-150 cursor-pointer border-0 bg-transparent shrink-0"
                >
                  <X size={12} strokeWidth={1.75} />
                </button>
              </>
            ) : (
              <span
                className="font-mono-num text-[11.5px] leading-none"
                style={{ color: "var(--ink-tertiary)" }}
              >
                {doneTelemetry}
              </span>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
