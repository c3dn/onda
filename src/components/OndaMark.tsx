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
  variant?: "default" | "hud";
}

export const LiveWaveform: React.FC<WaveformProps> = ({
  bars,
  mode,
  height,
  barCount = 16,
  variant = "default",
}) => {
  const isHud = variant === "hud";
  const resolvedHeight = height ?? (isHud ? 16 : 22);
  const floor = isHud ? 0.14 : 0.16;

  const source =
    bars.length > 0 ? bars : Array.from({ length: barCount }, () => floor);
  const displayBars =
    source.length === barCount
      ? source
      : Array.from({ length: barCount }, (_, idx) => {
          const mapped = Math.floor((idx / barCount) * source.length);
          return source[mapped] ?? floor;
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

  const len = displayBars.length;
  const halfSpan = (len - 1) / 2 || 1;

  return (
    <div
      className={`flex items-center justify-center ${isHud ? "gap-[2px]" : "gap-[3px]"}`}
      style={{ height: `${resolvedHeight}px` }}
      aria-hidden="true"
    >
      {displayBars.map((level, idx) => {
        const clamped = Math.max(floor, Math.min(1, level));
        const centerDist = Math.abs(idx - (len - 1) / 2) / halfSpan;
        const edgeAttenuation = 1 - centerDist * 0.38;
        const barOpacity =
          isHud && !isProcessing
            ? Number((0.55 + 0.45 * clamped * edgeAttenuation).toFixed(3))
            : undefined;
        const isBarIdle =
          mode === "idle" || (mode === "listening" && clamped < 0.18);
        const barColor = isHud && isBarIdle ? "var(--ink-tertiary)" : color;

        return (
          <span
            key={idx}
            className={`rounded-[1px] ${isProcessing ? "wave-processing-bar" : ""}`.trim()}
            style={{
              width: isHud ? "1.5px" : "2px",
              height: `${resolvedHeight}px`,
              borderRadius: "1px",
              backgroundColor: barColor,
              opacity: barOpacity,
              transformOrigin: "center",
              transform: isProcessing ? undefined : `scaleY(${clamped.toFixed(3)})`,
              animationDelay: isProcessing ? `${idx * 42}ms` : undefined,
              transition: isProcessing
                ? undefined
                : "transform 70ms cubic-bezier(0.22, 1, 0.36, 1), background-color 180ms ease, opacity 120ms ease",
              willChange: "transform",
            }}
          />
        );
      })}
    </div>
  );
};
