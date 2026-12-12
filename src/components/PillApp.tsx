import { useEffect, useState } from "react";
import { AlertCircle, Check, Sparkles, X } from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type { AudioLevelPayload, PillPayload } from "../types/onda";
import { LiveWaveform } from "./OndaMark";

const INITIAL_BARS = Array.from({ length: 16 }, () => 0.16);

function formatElapsed(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export function PillApp() {
  const [pill, setPill] = useState<PillPayload>({
    status: "idle",
    message: "Bereit",
    elapsedMs: 0,
    cleanupLevel: "light",
    hotkey: "Alt+Space",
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
        setPill(payload);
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

  const isListening = pill.status === "listening";
  const isHandsFree = isListening && pill.message.toLowerCase().includes("hands-free");
  const isProcessing = pill.status === "transcribing" || pill.status === "cleaning";
  const isDone = pill.status === "done";
  const isError = pill.status === "error";

  const borderColor = isHandsFree
    ? "rgba(232, 164, 88, 0.78)"
    : isListening
      ? "rgba(240, 100, 88, 0.72)"
    : isProcessing
      ? "rgba(232, 164, 88, 0.64)"
      : isDone
        ? "rgba(90, 200, 144, 0.62)"
        : isError
          ? "rgba(240, 100, 88, 0.78)"
          : "rgba(255, 255, 255, 0.12)";

  return (
    <div className="w-screen h-screen flex items-center justify-center p-2 bg-transparent">
      <div
        role="status"
        aria-live="polite"
        className="w-[256px] h-[44px] flex items-center justify-between gap-2.5 px-3.5 rounded-full"
        style={{
          background: "rgba(16, 16, 20, 0.96)",
          border: `1px solid ${borderColor}`,
          transition: "border-color 180ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
      >
        {/* Left Status Cue */}
        <div className="flex items-center justify-center w-4 shrink-0">
          {isListening && (
            <span
              className="w-2 h-2 rounded-full live-dot-pulse"
              style={{ background: "var(--signal-live)" }}
            />
          )}
          {isProcessing && (
            <Sparkles size={14} strokeWidth={1.75} style={{ color: "var(--accent)" }} />
          )}
          {isDone && (
            <Check size={14} strokeWidth={1.75} style={{ color: "var(--signal-ok)" }} />
          )}
          {isError && (
            <AlertCircle size={14} strokeWidth={1.75} style={{ color: "var(--signal-live)" }} />
          )}
          {!isListening && !isProcessing && !isDone && !isError && (
            <span
              className="w-1.5 h-1.5 rounded-full"
              style={{ background: "var(--ink-tertiary)" }}
            />
          )}
        </div>

        {/* Center Waveform or Copy */}
        <div className="flex-1 flex items-center justify-center min-w-0">
          {isListening ? (
            <div className="flex items-center gap-2 min-w-0">
              <LiveWaveform
                bars={audio.bars}
                mode="listening"
                height={20}
                barCount={isHandsFree ? 10 : 16}
              />
              {isHandsFree && (
                <span
                  className="text-[10.5px] font-medium px-1.5 py-0.5 rounded-full shrink-0"
                  style={{ background: "var(--accent-soft)", color: "var(--accent)" }}
                >
                  Hands-Free
                </span>
              )}
            </div>
          ) : isProcessing ? (
            <div className="flex items-center gap-2 min-w-0">
              <LiveWaveform bars={INITIAL_BARS} mode="processing" height={15} barCount={10} />
              <span className="text-[12px] font-medium text-[#F5F4F0] truncate">
                {pill.message}
              </span>
            </div>
          ) : isDone ? (
            <span className="text-[12px] font-medium text-[#F5F4F0] truncate">
              Eingefügt{" "}
              <span className="font-mono-num text-[#AAA8A2] ml-1">{pill.message}</span>
            </span>
          ) : isError ? (
            <span className="text-[11.5px] font-medium text-[#F06458] truncate">
              {pill.message}
            </span>
          ) : (
            <span className="text-[12px] text-[#AAA8A2] truncate">{pill.message}</span>
          )}
        </div>

        {/* Right Telemetry / Cancel */}
        <div className="flex items-center gap-1 shrink-0">
          {isListening ? (
            <>
              <span className="font-mono-num text-[11px] text-[#AAA8A2]">
                {formatElapsed(audio.elapsedMs)}
              </span>
              <button
                type="button"
                onClick={() => ondaApi.cancelDictation()}
                aria-label="Diktat abbrechen"
                title="Abbrechen"
                className="w-6 h-6 rounded-full flex items-center justify-center text-[#7D7B76] hover:text-[#F5F4F0] hover:bg-white/10 transition-colors cursor-pointer border-0 bg-transparent"
              >
                <X size={13} strokeWidth={1.75} />
              </button>
            </>
          ) : (
            <span className="w-3" aria-hidden="true" />
          )}
        </div>
      </div>
    </div>
  );
}
