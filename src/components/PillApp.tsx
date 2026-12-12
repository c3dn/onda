import { useEffect, useState } from "react";
import { Check, Sparkles, X, AlertCircle } from "lucide-react";
import { ondaApi } from "../lib/tauri";
import type { AudioLevelPayload, PillPayload } from "../types/onda";
import { LiveWaveform } from "./OndaMark";

const INITIAL_BARS = Array.from({ length: 18 }, () => 0.14);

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

    ondaApi.onPillState((payload) => {
      setPill(payload);
      if (payload.status !== "listening") {
        setAudio((prev) => ({ ...prev, bars: INITIAL_BARS }));
      }
    }).then((fn) => {
      unlistenPill = fn;
    });

    ondaApi.onAudioLevel((payload) => {
      setAudio(payload);
    }).then((fn) => {
      unlistenAudio = fn;
    });

    return () => {
      unlistenPill?.();
      unlistenAudio?.();
    };
  }, []);

  const isListening = pill.status === "listening";
  const isProcessing = pill.status === "transcribing" || pill.status === "cleaning";
  const isDone = pill.status === "done";
  const isError = pill.status === "error";

  const borderColor = isListening
    ? "rgba(240, 93, 78, 0.45)"
    : isProcessing
      ? "rgba(232, 155, 76, 0.42)"
      : isDone
        ? "rgba(76, 195, 138, 0.42)"
        : isError
          ? "rgba(240, 93, 78, 0.55)"
          : "rgba(255, 255, 255, 0.12)";

  return (
    <div className="w-screen h-screen flex items-center justify-center p-2 bg-transparent">
      <div
        className="flex items-center justify-between gap-3 px-4 h-[50px] min-w-[264px] max-w-[280px] rounded-full"
        style={{
          background: "rgba(13, 15, 19, 0.94)",
          backdropFilter: "blur(18px)",
          WebkitBackdropFilter: "blur(18px)",
          boxShadow: `0 12px 30px rgba(0, 0, 0, 0.52), 0 0 0 1px ${borderColor}`,
          transition: "box-shadow 180ms cubic-bezier(0.23, 1, 0.32, 1)",
        }}
      >
        {/* Left Status Indicator */}
        <div className="flex items-center gap-2 shrink-0">
          {isListening && (
            <span
              className="w-2.5 h-2.5 rounded-full animate-pulse"
              style={{
                background: "var(--signal-live)",
                boxShadow: "0 0 10px rgba(240, 93, 78, 0.8)",
              }}
            />
          )}
          {isProcessing && (
            <Sparkles size={14} style={{ color: "var(--accent)" }} className="animate-pulse" />
          )}
          {isDone && <Check size={15} style={{ color: "var(--signal-ok)" }} />}
          {isError && <AlertCircle size={15} style={{ color: "var(--signal-live)" }} />}
          {!isListening && !isProcessing && !isDone && !isError && (
            <span className="w-2 h-2 rounded-full" style={{ background: "var(--ink-tertiary)" }} />
          )}
        </div>

        {/* Center Live Waveform or Status Copy */}
        <div className="flex-1 flex items-center justify-center min-w-0">
          {isListening ? (
            <LiveWaveform bars={audio.bars} mode="listening" height={24} />
          ) : isProcessing ? (
            <div className="flex items-center gap-2.5">
              <LiveWaveform bars={INITIAL_BARS} mode="processing" height={18} />
              <span className="text-[12px] font-medium tracking-tight text-[#F3F2EE] truncate">
                {pill.message}
              </span>
            </div>
          ) : isDone ? (
            <span className="text-[12px] font-medium text-[#E9F8F0] truncate">
              Eingefügt · <span className="font-mono-num opacity-80">{pill.message}</span>
            </span>
          ) : isError ? (
            <span className="text-[11.5px] font-medium text-[#FCA5A5] truncate">
              {pill.message}
            </span>
          ) : (
            <span className="text-[12px] text-[#A8A6A0]">{pill.message}</span>
          )}
        </div>

        {/* Right Timer or Cancel */}
        <div className="flex items-center gap-1.5 shrink-0">
          {isListening && (
            <>
              <span className="font-mono-num text-[11px] text-[#A8A6A0]">
                {formatElapsed(audio.elapsedMs)}
              </span>
              <button
                type="button"
                onClick={() => ondaApi.cancelDictation()}
                title="Abbrechen"
                className="w-6 h-6 rounded-full flex items-center justify-center text-[#8B8983] hover:text-[#F3F2EE] hover:bg-white/10 transition-colors cursor-pointer border-0 bg-transparent"
              >
                <X size={13} />
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
