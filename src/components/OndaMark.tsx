import React from "react";

export function OndaMark({ size = 28 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <rect width="32" height="32" rx="8.5" fill="#121215" />
      <rect
        x="0.5"
        y="0.5"
        width="31"
        height="31"
        rx="8"
        stroke="rgba(255,255,255,0.10)"
      />
      <rect x="6.5" y="13" width="2.4" height="6" rx="1.2" fill="#E8A458" opacity="0.65" />
      <rect x="10.6" y="9.5" width="2.4" height="13" rx="1.2" fill="#E8A458" opacity="0.88" />
      <rect x="14.8" y="6.5" width="2.4" height="19" rx="1.2" fill="#F5F4F0" />
      <rect x="19" y="9.5" width="2.4" height="13" rx="1.2" fill="#E8A458" opacity="0.88" />
      <rect x="23.1" y="13" width="2.4" height="6" rx="1.2" fill="#E8A458" opacity="0.65" />
    </svg>
  );
}

interface WaveformProps {
  bars: number[];
  mode: "idle" | "listening" | "processing" | "done";
  height?: number;
  barCount?: number;
}

export const LiveWaveform: React.FC<WaveformProps> = ({
  bars,
  mode,
  height = 22,
  barCount = 16,
}) => {
  const source =
    bars.length > 0 ? bars : Array.from({ length: barCount }, () => 0.16);
  const displayBars =
    source.length === barCount
      ? source
      : Array.from({ length: barCount }, (_, idx) => {
          const mapped = Math.floor((idx / barCount) * source.length);
          return source[mapped] ?? 0.16;
        });

  const isProcessing = mode === "processing";
  const color =
    mode === "listening"
      ? "var(--signal-live)"
      : mode === "processing"
        ? "var(--accent)"
        : mode === "done"
          ? "var(--signal-ok)"
          : "var(--ink-tertiary)";

  return (
    <div
      className="flex items-center justify-center gap-[3px]"
      style={{ height: `${height}px` }}
      aria-hidden="true"
    >
      {displayBars.map((level, idx) => {
        const clamped = Math.max(0.16, Math.min(1, level));
        return (
          <span
            key={idx}
            className={isProcessing ? "wave-processing-bar" : ""}
            style={{
              width: "2px",
              height: `${height}px`,
              borderRadius: "9999px",
              backgroundColor: color,
              transformOrigin: "center",
              transform: isProcessing ? undefined : `scaleY(${clamped.toFixed(3)})`,
              animationDelay: isProcessing ? `${idx * 42}ms` : undefined,
              transition: isProcessing
                ? undefined
                : "transform 70ms cubic-bezier(0.22, 1, 0.36, 1), background-color 180ms ease",
              willChange: "transform",
            }}
          />
        );
      })}
    </div>
  );
};
