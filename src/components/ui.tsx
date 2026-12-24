import { useEffect, useId, useRef, useState } from "react";
import { AlertTriangle, Loader2 } from "lucide-react";

export interface ControlIds {
  labelId: string;
  controlId: string;
}

export function PageHeader({
  title,
  children,
  action,
}: {
  title: string;
  children?: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <header className="flex items-start justify-between gap-6 mb-7">
      <div className="min-w-0">
        <h1 className="page-title">{title}</h1>
        {children && <div className="muted mt-1.5 max-w-[68ch] text-pretty">{children}</div>}
      </div>
      {action}
    </header>
  );
}

/** A titled group of rows. */
export function Section({
  title,
  aside,
  children,
}: {
  title: string;
  aside?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section className="mb-8">
      <div className="flex items-center justify-between gap-4 mb-2.5 min-h-7">
        <h2 className="section-title">{title}</h2>
        {aside}
      </div>
      <div className="panel">{children}</div>
    </section>
  );
}

export function SettingRow({
  title,
  description,
  hint,
  disabled,
  stacked,
  children,
}: {
  title: string;
  description?: React.ReactNode;
  /** Shown under the description, for example a warning. */
  hint?: React.ReactNode;
  disabled?: boolean;
  /** The control needs the full width and goes below the text. */
  stacked?: boolean;
  children: React.ReactNode | ((ids: ControlIds) => React.ReactNode);
}) {
  const labelId = useId();
  const controlId = useId();
  return (
    <div
      className={`row flex gap-x-6 gap-y-3 ${
        stacked ? "flex-col" : "items-center justify-between"
      } ${disabled ? "opacity-50" : ""}`}
    >
      <div className="min-w-0">
        <label id={labelId} htmlFor={controlId} className="block font-medium">
          {title}
        </label>
        {description && <div className="muted text-[13px] mt-0.5 max-w-[58ch]">{description}</div>}
        {hint}
      </div>
      <div className={stacked ? "min-w-0" : "shrink-0"}>
        {typeof children === "function" ? children({ labelId, controlId }) : children}
      </div>
    </div>
  );
}

export function Toggle({
  ids,
  checked,
  onChange,
  disabled,
}: {
  ids: ControlIds;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      id={ids.controlId}
      aria-checked={checked}
      aria-labelledby={ids.labelId}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className="switch block"
    />
  );
}

export function Select<T extends string>({
  ids,
  label,
  value,
  options,
  onChange,
  width = 240,
  disabled,
}: {
  ids?: ControlIds;
  label?: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  width?: number;
  disabled?: boolean;
}) {
  return (
    <select
      id={ids?.controlId}
      aria-labelledby={ids?.labelId}
      aria-label={label}
      value={value}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value as T)}
      className="field"
      style={{ width }}
    >
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

export function Segmented<T extends string>({
  label,
  labelledBy,
  value,
  options,
  onChange,
}: {
  label?: string;
  labelledBy?: string;
  value: T;
  options: { value: T; label: string; hint?: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="segmented" role="group" aria-label={label} aria-labelledby={labelledBy}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          title={o.hint}
          aria-pressed={value === o.value}
          onClick={() => onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** A shortcut as key caps, from a label such as "Strg + Alt". */
export function Keys({ label }: { label: string }) {
  return (
    <span className="inline-flex items-center gap-1 align-middle">
      {label.split(" + ").map((key) => (
        <kbd key={key} className="key">
          {key}
        </kbd>
      ))}
    </span>
  );
}

export function Spinner({ size = 14 }: { size?: number }) {
  return <Loader2 size={size} strokeWidth={2} className="animate-spin shrink-0" />;
}

export function Notice({
  tone,
  children,
  action,
}: {
  tone: "warn" | "error";
  children: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <div className="notice" role={tone === "error" ? "alert" : "status"}>
      <AlertTriangle
        size={16}
        strokeWidth={1.75}
        className="shrink-0 mt-[2px]"
        style={{ color: tone === "error" ? "var(--signal-live)" : "var(--signal-warn)" }}
      />
      <div className="flex-1 min-w-0">{children}</div>
      {action}
    </div>
  );
}

/** One line under a control. */
export function Hint({
  tone,
  children,
}: {
  tone: "warn" | "error" | "ok";
  children: React.ReactNode;
}) {
  const color = { warn: "--signal-warn", error: "--signal-live", ok: "--signal-ok" }[tone];
  return (
    <div
      className="text-[13px] mt-1.5"
      role={tone === "error" ? "alert" : undefined}
      style={{ color: `var(${color})` }}
    >
      {children}
    </div>
  );
}

export function Empty({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="py-14 text-center">
      <div className="font-medium">{title}</div>
      <p className="muted mt-1 mx-auto max-w-[46ch]">{children}</p>
    </div>
  );
}

export function Progress({ value }: { value: number }) {
  return (
    <div className="progress" role="progressbar" aria-valuenow={Math.round(value * 100)}>
      <span style={{ transform: `scaleX(${Math.min(1, Math.max(0, value)).toFixed(3)})` }} />
    </div>
  );
}

/** A delete button that asks once more in place. */
export function ConfirmButton({
  label,
  confirmLabel,
  onConfirm,
  disabled,
}: {
  label: string;
  confirmLabel: string;
  onConfirm: () => void;
  disabled?: boolean;
}) {
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    if (!asking) return;
    const timer = window.setTimeout(() => setAsking(false), 4000);
    return () => window.clearTimeout(timer);
  }, [asking]);

  return (
    <button
      type="button"
      disabled={disabled}
      onClick={() => {
        if (!asking) return setAsking(true);
        setAsking(false);
        onConfirm();
      }}
      onBlur={() => setAsking(false)}
      className={`btn btn-small ${asking ? "btn-danger" : "btn-quiet"}`}
    >
      {asking ? confirmLabel : label}
    </button>
  );
}

/**
 * Text that is saved shortly after the last key press and when the field loses focus. Saving on
 * every key press would let a slow answer overwrite what was typed in the meantime, so the field
 * also ignores new values from outside once the user has typed.
 */
export function useDraft(
  value: string,
  save: (value: string) => void,
): { draft: string; change: (next: string) => void; flush: () => void } {
  const [draft, setDraft] = useState(value);
  const timer = useRef<number | null>(null);
  const pending = useRef<string | null>(null);
  const typed = useRef(false);

  useEffect(() => {
    if (!typed.current) setDraft(value);
  }, [value]);

  const flush = () => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
    if (pending.current === null) return;
    const next = pending.current;
    pending.current = null;
    save(next);
  };
  const flushRef = useRef(flush);
  flushRef.current = flush;
  useEffect(() => () => flushRef.current(), []);

  const change = (next: string) => {
    setDraft(next);
    typed.current = true;
    pending.current = next;
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => flushRef.current(), 600);
  };
  return { draft, change, flush };
}
