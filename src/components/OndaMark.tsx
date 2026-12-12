import React from "react";

export function OndaMark({
  size = 28,
  className,
}: {
  size?: number;
  className?: string;
}) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-hidden="true"
    >
      {/* Architectural milled hardware chassis */}
      <rect width="32" height="32" rx="7" fill="var(--bg-surface)" />
      <rect
        x="0.5"
        y="0.5"
        width="31"
        height="31"
        rx="6.5"
        stroke="var(--border-subtle)"
      />
      {/* Subtle overhead specular top-edge highlight */}
      <line
        x1="7"
        y1="1.25"
        x2="25"
        y2="1.25"
        stroke="var(--bevel-top-strong)"
        strokeWidth="1"
      />
      {/* 5 precision acoustic harmonic bars (1px caps, zero pills) */}
      <rect
        x="6.4"
        y="13"
        width="2.4"
        height="6"
        rx="1"
        fill="var(--accent)"
        opacity="0.58"
      />
      <rect
        x="10.6"
        y="9.75"
        width="2.4"
        height="12.5"
        rx="1"
        fill="var(--accent)"
        opacity="0.88"
      />
      <rect
        x="14.8"
        y="6.5"
        width="2.4"
        height="19"
        rx="1"
        fill="var(--ink-primary)"
      />
      <rect
        x="19"
        y="9.75"
        width="2.4"
        height="12.5"
        rx="1"
        fill="var(--accent)"
        opacity="0.88"
      />
      <rect
        x="23.2"
        y="13"
        width="2.4"
        height="6"
        rx="1"
        fill="var(--accent)"
        opacity="0.58"
      />
    </svg>
  );
}

interface WaveformProps {
  bars: number[];
  mode: "idle" | "listening" | "processing" | "done";
  height?: number;
  barCount?: number;
  variant?: "default" | "hud";
  accent?: "live" | "command" | "accent" | "ok" | "idle";
}

export const LiveWaveform: React.FC<WaveformProps> = ({
  bars,
  mode,
  height,
  barCount = 16,
  variant = "default",
  accent,
}) => {
  const isHud = variant === "hud";
  const resolvedHeight = height ?? (isHud ? 14 : 22);
  const floor = isHud ? 0.16 : 0.16;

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
    accent === "command" || accent === "accent"
      ? "var(--accent)"
      : accent === "ok"
        ? "var(--signal-ok)"
        : accent === "live"
          ? "var(--signal-live)"
          : accent === "idle"
            ? "var(--ink-tertiary)"
            : mode === "listening"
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
        const edgeAttenuation = 1 - centerDist * 0.34;
        const barOpacity =
          !isProcessing
            ? Number((0.56 + 0.44 * clamped * edgeAttenuation).toFixed(3))
            : undefined;
        const isBarIdle =
          mode === "idle" || (mode === "listening" && clamped < 0.19);
        const barColor = isHud && isBarIdle ? "var(--ink-tertiary)" : color;

        return (
          <span
            key={idx}
            className={`rounded-[1px] ${isProcessing ? "wave-processing-bar" : ""}`.trim()}
            style={{
              width: "2px",
              height: `${resolvedHeight}px`,
              borderRadius: "1px",
              backgroundColor: barColor,
              opacity: barOpacity,
              transformOrigin: "center",
              transform: isProcessing ? undefined : `scaleY(${clamped.toFixed(3)})`,
              animationDelay: isProcessing ? `${idx * 40}ms` : undefined,
              transition: isProcessing
                ? undefined
                : "transform 65ms var(--ease-out), background-color 180ms var(--ease-out), opacity 110ms var(--ease-out)",
              willChange: "transform",
            }}
          />
        );
      })}
    </div>
  );
};
