/** The five bars of the app icon. */
export function OndaMark({ size = 20 }: { size?: number }) {
  const bars = [
    [2, 10, 6],
    [7, 6, 14],
    [12, 2, 22],
    [17, 6, 14],
    [22, 10, 6],
  ];
  return (
    <svg width={size} height={size} viewBox="0 0 26 26" aria-hidden="true">
      {bars.map(([x, y, height]) => (
        <rect key={x} x={x} y={y} width="2.6" height={height} rx="1.3" fill="var(--brand)" />
      ))}
    </svg>
  );
}

/** Level meter of the setup. The dictation bar has its own waveform in PillApp. */
export function LiveWaveform({ bars, barCount = 16 }: { bars: number[]; barCount?: number }) {
  const levels = Array.from(
    { length: barCount },
    (_, i) => bars[Math.floor((i / barCount) * bars.length)] ?? 0,
  );
  return (
    <div className="flex items-center gap-[3px] h-[22px]" aria-hidden="true">
      {levels.map((level, i) => (
        <span
          key={i}
          className="w-[2px] h-full rounded-[1px]"
          style={{
            background: "var(--ink-primary)",
            transform: `scaleY(${Math.min(1, Math.max(0.12, level)).toFixed(3)})`,
            transition: "transform 65ms linear",
          }}
        />
      ))}
    </div>
  );
}
