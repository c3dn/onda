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
      <rect width="32" height="32" rx="8.5" fill="#14161B" />
      <rect
        x="0.5"
        y="0.5"
        width="31"
        height="31"
        rx="8"
        stroke="rgba(255,255,255,0.11)"
      />
      <rect x="6.5" y="12.5" width="2.5" height="7" rx="1.25" fill="#E89B4C" opacity="0.72" />
      <rect x="10.6" y="9" width="2.5" height="14" rx="1.25" fill="#EDA55A" opacity="0.9" />
      <rect x="14.75" y="6" width="2.5" height="20" rx="1.25" fill="#F4B770" />
      <rect x="18.9" y="9" width="2.5" height="14" rx="1.25" fill="#EDA55A" opacity="0.9" />
      <rect x="23" y="12.5" width="2.5" height="7" rx="1.25" fill="#E89B4C" opacity="0.72" />
    </svg>
  );
}

interface WaveformProps {
  bars: number[];
  mode: "idle" | "listening" | "processing" | "done";
  height?: number;
}

export const LiveWaveform: React.FC<WaveformProps> = ({ bars, mode, height = 26 }) => {
  const displayBars = bars.length > 0 ? bars : Array.from({ length: 18 }, () => 0.14);

  return (
    <div
      className="flex items-center justify-center gap-[3px]"
      style={{ height: `${height}px` }}
      aria-hidden="true"
    >
      {displayBars.map((level, idx) => {
        const clamped = Math.max(0.14, Math.min(1, level));
        const px = Math.round(clamped * height);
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
          <span
            key={idx}
            className={isProcessing ? "wave-processing-bar" : ""}
            style={{
              width: "2.5px",
              height: isProcessing ? `${Math.round(height * 0.65)}px` : `${px}px`,
              borderRadius: "9999px",
              backgroundColor: color,
              animationDelay: isProcessing ? `${idx * 45}ms` : undefined,
              transition: isProcessing ? undefined : "height 65ms ease-out, background-color 180ms ease",
            }}
          />
        );
      })}
    </div>
  );
};
