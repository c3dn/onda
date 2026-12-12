import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AlertTriangle, Keyboard, X } from "lucide-react";
import { isTauri, ondaApi } from "../lib/tauri";

export interface HotkeyPreset {
  value: string;
  label?: string;
  hint?: string;
}

export interface HotkeyRecorderProps {
  value: string;
  onChange: (hotkey: string) => void;
  presets?: HotkeyPreset[];
  conflictHotkey?: string;
  conflictLabel?: string;
  disabled?: boolean;
  platform?: string;
  id?: string;
  ariaLabelledBy?: string;
  className?: string;
}

export const DEFAULT_DICTATION_PRESETS: HotkeyPreset[] = [
  { value: "Alt+Space" },
  { value: "ControlRight" },
  { value: "CapsLock" },
  { value: "Mouse4" },
  { value: "F9" },
];

export const DEFAULT_COMMAND_PRESETS: HotkeyPreset[] = [
  { value: "Control+Shift+Space" },
  { value: "Control+Super" },
  { value: "Control+Alt" },
  { value: "Mouse5" },
];

type GenericModifier = "Control" | "Alt" | "Shift" | "Super";

const GENERIC_MODIFIER_ORDER: readonly GenericModifier[] = [
  "Control",
  "Alt",
  "Shift",
  "Super",
];

const MODIFIER_CODE_MAP: Record<
  string,
  { generic: GenericModifier; sided: string }
> = {
  ControlLeft: { generic: "Control", sided: "ControlLeft" },
  ControlRight: { generic: "Control", sided: "ControlRight" },
  AltLeft: { generic: "Alt", sided: "AltLeft" },
  AltRight: { generic: "Alt", sided: "AltRight" },
  ShiftLeft: { generic: "Shift", sided: "ShiftLeft" },
  ShiftRight: { generic: "Shift", sided: "ShiftRight" },
  MetaLeft: { generic: "Super", sided: "SuperLeft" },
  MetaRight: { generic: "Super", sided: "SuperRight" },
  OSLeft: { generic: "Super", sided: "SuperLeft" },
  OSRight: { generic: "Super", sided: "SuperRight" },
};

const DIRECT_SPECIAL_CODES = new Set<string>([
  "Space",
  "CapsLock",
  "Tab",
  "Enter",
  "Backspace",
  "Insert",
  "Delete",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  "Pause",
  "PrintScreen",
  "ScrollLock",
  "NumLock",
  "ArrowLeft",
  "ArrowUp",
  "ArrowRight",
  "ArrowDown",
  "Semicolon",
  "Equal",
  "Comma",
  "Minus",
  "Period",
  "Slash",
  "Backquote",
  "BracketLeft",
  "Backslash",
  "BracketRight",
  "Quote",
]);

const BARE_ALLOWED_NON_MODIFIER_KEYS = new Set<string>([
  "CapsLock",
  "Pause",
  "PrintScreen",
  "ScrollLock",
  "NumLock",
  "Insert",
  "Mouse4",
  "Mouse5",
]);

const MODIFIER_ONLY_TOKENS = new Set<string>([
  "control",
  "ctrl",
  "controlleft",
  "ctrlleft",
  "lcontrol",
  "lctrl",
  "controlright",
  "ctrlright",
  "rcontrol",
  "rctrl",
  "alt",
  "option",
  "opt",
  "altleft",
  "optionleft",
  "lalt",
  "altright",
  "optionright",
  "ralt",
  "altgr",
  "shift",
  "shiftleft",
  "lshift",
  "shiftright",
  "rshift",
  "super",
  "meta",
  "command",
  "cmd",
  "win",
  "commandorcontrol",
  "superleft",
  "metaleft",
  "commandleft",
  "lwin",
  "superright",
  "metaright",
  "commandright",
  "rwin",
]);

const MOUSE_TOKENS = new Set<string>([
  "mouse4",
  "xbutton1",
  "mouseback",
  "mouse5",
  "xbutton2",
  "mouseforward",
]);

function isFunctionKeyToken(token: string): boolean {
  return /^F([1-9]|1\d|2[0-4])$/.test(token);
}

function isNonWindowsPlatform(platform?: string): boolean {
  if (!platform) return false;
  const lower = platform.toLowerCase();
  return lower.includes("mac") || lower.includes("darwin") || lower.includes("linux");
}

function isMacPlatform(platform?: string): boolean {
  if (!platform) return false;
  const lower = platform.toLowerCase();
  return lower.includes("mac") || lower.includes("darwin");
}

function isWindowsOnlyHotkey(canonical: string): boolean {
  const tokens = canonical
    .split("+")
    .map((t) => t.trim().toLowerCase())
    .filter(Boolean);
  if (tokens.length === 0) return false;
  if (tokens.some((t) => MOUSE_TOKENS.has(t))) return true;
  if (tokens.every((t) => MODIFIER_ONLY_TOKENS.has(t))) return true;
  return false;
}

function codeToCanonicalKey(code: string): string | null {
  if (DIRECT_SPECIAL_CODES.has(code)) {
    return code;
  }
  if (isFunctionKeyToken(code)) {
    return code;
  }
  const keyMatch = /^Key([A-Z])$/.exec(code);
  if (keyMatch) {
    return keyMatch[1];
  }
  const digitMatch = /^Digit([0-9])$/.exec(code);
  if (digitMatch) {
    return digitMatch[1];
  }
  if (/^Numpad[0-9]$/.test(code)) {
    return code;
  }
  return null;
}

function normalizeGenericModifiers(codes: Iterable<string>): GenericModifier[] {
  const present = new Set<GenericModifier>();
  for (const code of codes) {
    const mapped = MODIFIER_CODE_MAP[code];
    if (mapped) {
      present.add(mapped.generic);
    }
  }
  return GENERIC_MODIFIER_ORDER.filter((mod) => present.has(mod));
}

function canonicalTokenForCompare(raw: string): string {
  const lower = raw.trim().toLowerCase();
  switch (lower) {
    case "ctrl":
    case "control":
      return "control";
    case "ctrlleft":
    case "lcontrol":
    case "lctrl":
    case "controlleft":
      return "controlleft";
    case "ctrlright":
    case "rcontrol":
    case "rctrl":
    case "controlright":
      return "controlright";
    case "alt":
    case "option":
    case "opt":
      return "alt";
    case "altleft":
    case "optionleft":
    case "lalt":
      return "altleft";
    case "altright":
    case "optionright":
    case "ralt":
    case "altgr":
      return "altright";
    case "shift":
      return "shift";
    case "shiftleft":
    case "lshift":
      return "shiftleft";
    case "shiftright":
    case "rshift":
      return "shiftright";
    case "super":
    case "meta":
    case "command":
    case "cmd":
    case "win":
    case "commandorcontrol":
      return "super";
    case "superleft":
    case "metaleft":
    case "commandleft":
    case "lwin":
      return "superleft";
    case "superright":
    case "metaright":
    case "commandright":
    case "rwin":
      return "superright";
    case "mouse4":
    case "xbutton1":
    case "mouseback":
      return "mouse4";
    case "mouse5":
    case "xbutton2":
    case "mouseforward":
      return "mouse5";
    case "capslock":
    case "caps":
      return "capslock";
    case "space":
    case "spacebar":
      return "space";
    case "enter":
    case "return":
      return "enter";
    case "escape":
    case "esc":
      return "escape";
    default: {
      if (lower.startsWith("key") && lower.length === 4) {
        return lower.slice(3);
      }
      if (lower.startsWith("digit") && lower.length === 6) {
        return lower.slice(5);
      }
      return lower;
    }
  }
}

export function hotkeysMatch(a?: string, b?: string): boolean {
  if (!a || !b) return false;
  const normA = a
    .split("+")
    .map(canonicalTokenForCompare)
    .filter(Boolean)
    .sort()
    .join("+");
  const normB = b
    .split("+")
    .map(canonicalTokenForCompare)
    .filter(Boolean)
    .sort()
    .join("+");
  return normA.length > 0 && normA === normB;
}

export function formatHotkeyToken(token: string, platform?: string): string {
  const trimmed = token.trim();
  if (!trimmed) return "";
  const isMac = isMacPlatform(platform);
  const lower = trimmed.toLowerCase();

  switch (lower) {
    case "control":
    case "ctrl":
      return "Strg";
    case "controlright":
    case "ctrlright":
    case "rcontrol":
    case "rctrl":
      return "Rechts-Strg";
    case "controlleft":
    case "ctrlleft":
    case "lcontrol":
    case "lctrl":
      return "Links-Strg";
    case "alt":
    case "option":
    case "opt":
      return isMac ? "Option" : "Alt";
    case "altright":
    case "optionright":
    case "ralt":
    case "altgr":
      return isMac ? "Rechts-Option" : "AltGr";
    case "altleft":
    case "optionleft":
    case "lalt":
      return isMac ? "Links-Option" : "Links-Alt";
    case "shift":
      return "Shift";
    case "shiftright":
    case "rshift":
      return "Rechts-Shift";
    case "shiftleft":
    case "lshift":
      return "Links-Shift";
    case "super":
    case "meta":
    case "command":
    case "cmd":
    case "win":
    case "commandorcontrol":
      return isMac ? "⌘" : "Win";
    case "superleft":
    case "metaleft":
    case "commandleft":
    case "lwin":
      return isMac ? "Links-⌘" : "Links-Win";
    case "superright":
    case "metaright":
    case "commandright":
    case "rwin":
      return isMac ? "Rechts-⌘" : "Rechts-Win";
    case "capslock":
    case "caps":
      return "Feststell";
    case "space":
    case "spacebar":
      return "Space";
    case "mouse4":
    case "xbutton1":
    case "mouseback":
      return "Maus 4";
    case "mouse5":
    case "xbutton2":
    case "mouseforward":
      return "Maus 5";
    case "tab":
      return "Tab";
    case "enter":
    case "return":
      return "Enter";
    case "backspace":
      return "Backspace";
    case "escape":
    case "esc":
      return "Esc";
    case "insert":
    case "ins":
      return "Einfg";
    case "delete":
    case "del":
      return "Entf";
    case "home":
      return "Pos1";
    case "end":
      return "Ende";
    case "pageup":
    case "pgup":
      return "Bild ↑";
    case "pagedown":
    case "pgdn":
      return "Bild ↓";
    case "arrowup":
    case "up":
      return "↑";
    case "arrowdown":
    case "down":
      return "↓";
    case "arrowleft":
    case "left":
      return "←";
    case "arrowright":
    case "right":
      return "→";
    case "printscreen":
    case "prtsc":
      return "Druck";
    case "pause":
      return "Pause";
    case "scrolllock":
      return "Rollen";
    case "numlock":
      return "Num";
    case "semicolon":
      return ";";
    case "equal":
      return "=";
    case "comma":
      return ",";
    case "minus":
      return "-";
    case "period":
      return ".";
    case "slash":
      return "/";
    case "backquote":
      return "`";
    case "bracketleft":
      return "[";
    case "backslash":
      return "\\";
    case "bracketright":
      return "]";
    case "quote":
      return "'";
    default: {
      if (lower.startsWith("key") && lower.length === 4) {
        return lower.slice(3).toUpperCase();
      }
      if (lower.startsWith("digit") && lower.length === 6) {
        return lower.slice(5);
      }
      if (lower.startsWith("numpad") && lower.length === 7) {
        return `Num ${lower.slice(6)}`;
      }
      if (/^f([1-9]|1\d|2[0-4])$/.test(lower)) {
        return lower.toUpperCase();
      }
      if (trimmed.length === 1) {
        return trimmed.toUpperCase();
      }
      return trimmed;
    }
  }
}

export function formatHotkeyParts(hotkey: string, platform?: string): string[] {
  if (!hotkey) return [];
  return hotkey
    .split("+")
    .map((part) => formatHotkeyToken(part, platform))
    .filter(Boolean);
}

export function formatHotkeyLabel(hotkey: string, platform?: string): string {
  return formatHotkeyParts(hotkey, platform).join(" + ");
}

function previewModifierTokens(codes: Set<string>, platform?: string): string[] {
  if (codes.size === 0) return [];
  if (codes.size === 1) {
    const [only] = Array.from(codes);
    const sided = MODIFIER_CODE_MAP[only]?.sided ?? only;
    return [formatHotkeyToken(sided, platform)];
  }
  return normalizeGenericModifiers(codes).map((mod) =>
    formatHotkeyToken(mod, platform),
  );
}

export function HotkeyRecorder({
  value,
  onChange,
  presets,
  conflictHotkey,
  conflictLabel,
  disabled = false,
  platform,
  id,
  ariaLabelledBy,
  className = "",
}: HotkeyRecorderProps) {
  const [isRecording, setIsRecording] = useState(false);
  const [liveTokens, setLiveTokens] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");

  const activeModifiersRef = useRef<Set<string>>(new Set());
  const peakModifiersRef = useRef<Set<string>>(new Set());
  const lastControlLeftAtRef = useRef<number>(0);
  const isPausedRef = useRef<boolean>(false);

  const nonWindows = isNonWindowsPlatform(platform);

  const resolvedPresets = useMemo(() => {
    const base = presets === undefined ? DEFAULT_DICTATION_PRESETS : presets;
    if (!nonWindows) return base;
    return base.filter((preset) => !isWindowsOnlyHotkey(preset.value));
  }, [presets, nonWindows]);

  const setHotkeysPaused = useCallback((paused: boolean) => {
    if (isPausedRef.current === paused) return;
    isPausedRef.current = paused;
    if (isTauri()) {
      void ondaApi.pauseHotkeys(paused).catch(() => {});
    }
  }, []);

  const resetGestureRefs = useCallback(() => {
    activeModifiersRef.current.clear();
    peakModifiersRef.current.clear();
    lastControlLeftAtRef.current = 0;
    setLiveTokens([]);
  }, []);

  const stopRecording = useCallback(
    (announceMessage?: string) => {
      resetGestureRefs();
      setIsRecording(false);
      setHotkeysPaused(false);
      if (announceMessage) {
        setAnnouncement(announceMessage);
      }
    },
    [resetGestureRefs, setHotkeysPaused],
  );

  const commitCandidate = useCallback(
    (candidate: string) => {
      if (nonWindows && isWindowsOnlyHotkey(candidate)) {
        setError(
          "Auf macOS/Linux ist eine Kombination mit normaler Taste nötig (z. B. Alt + Space).",
        );
        stopRecording("Hotkey auf dieser Plattform nicht unterstützt.");
        return;
      }

      if (conflictHotkey && hotkeysMatch(candidate, conflictHotkey)) {
        const target = conflictLabel || "einen anderen Hotkey";
        setError(
          `Bereits durch ${target} belegt – bitte eine andere Taste wählen.`,
        );
        stopRecording(`Konflikt mit ${target}.`);
        return;
      }

      setError(null);
      stopRecording(`Hotkey gespeichert: ${formatHotkeyLabel(candidate, platform)}.`);
      onChange(candidate);
    },
    [conflictHotkey, conflictLabel, nonWindows, onChange, platform, stopRecording],
  );

  const startRecording = useCallback(() => {
    if (disabled) return;
    setError(null);
    resetGestureRefs();
    setHotkeysPaused(true);
    setIsRecording(true);
    setAnnouncement(
      "Hotkey-Aufnahme aktiv. Taste oder Kombination drücken, Escape bricht ab.",
    );
  }, [disabled, resetGestureRefs, setHotkeysPaused]);

  // Cancel recording if disabled changes to true
  useEffect(() => {
    if (disabled && isRecording) {
      stopRecording();
    }
  }, [disabled, isRecording, stopRecording]);

  // Guarantee hotkeys are unpaused if component unmounts while recording
  useEffect(() => {
    return () => {
      setHotkeysPaused(false);
    };
  }, [setHotkeysPaused]);

  // Attach global capture listeners only while recording
  useEffect(() => {
    if (!isRecording) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.repeat) return;

      const code = e.code;

      // Bare Escape cancels recording
      if (code === "Escape" && activeModifiersRef.current.size === 0) {
        setError(null);
        stopRecording("Hotkey-Aufnahme abgebrochen.");
        return;
      }

      // Modifier key pressed
      if (code in MODIFIER_CODE_MAP) {
        const now = performance.now();
        if (code === "ControlLeft") {
          lastControlLeftAtRef.current = now;
        }
        // Windows DE/ISO AltGr quirk: pressing AltRight injects a synthetic ControlLeft ~0-20ms prior
        if (code === "AltRight" || e.key === "AltGraph") {
          const isSyntheticCtrl =
            e.getModifierState?.("AltGraph") ||
            now - lastControlLeftAtRef.current < 40;
          if (isSyntheticCtrl) {
            activeModifiersRef.current.delete("ControlLeft");
            peakModifiersRef.current.delete("ControlLeft");
          }
        }

        activeModifiersRef.current.add(code);
        peakModifiersRef.current.add(code);
        setLiveTokens(previewModifierTokens(peakModifiersRef.current, platform));
        return;
      }

      // Non-modifier primary key pressed
      const primary = codeToCanonicalKey(code);
      if (!primary) {
        setError("Diese Taste wird nicht unterstützt.");
        return;
      }

      const heldModifiers = normalizeGenericModifiers(activeModifiersRef.current);
      if (
        heldModifiers.length === 0 &&
        !isFunctionKeyToken(primary) &&
        !BARE_ALLOWED_NON_MODIFIER_KEYS.has(primary)
      ) {
        setError(
          "Schreib- und Steuertasten benötigen einen Modifier (z. B. Strg oder Alt).",
        );
        return;
      }

      const candidate =
        heldModifiers.length > 0 ? [...heldModifiers, primary].join("+") : primary;
      commitCandidate(candidate);
    };

    const handleKeyUp = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      const code = e.code;
      if (!(code in MODIFIER_CODE_MAP)) return;

      activeModifiersRef.current.delete(code);

      // Clean up synthetic ControlLeft if AltRight is released and Ctrl is no longer held
      if (code === "AltRight" && !e.ctrlKey) {
        activeModifiersRef.current.delete("ControlLeft");
      }

      if (
        activeModifiersRef.current.size === 0 &&
        peakModifiersRef.current.size > 0
      ) {
        const peak = new Set(peakModifiersRef.current);
        peakModifiersRef.current.clear();

        if (peak.size === 1) {
          const [onlyCode] = Array.from(peak);
          const sided = MODIFIER_CODE_MAP[onlyCode]?.sided ?? onlyCode;
          commitCandidate(sided);
        } else {
          const generic = normalizeGenericModifiers(peak);
          if (generic.length > 0) {
            commitCandidate(generic.join("+"));
          } else {
            stopRecording();
          }
        }
      } else {
        setLiveTokens(previewModifierTokens(peakModifiersRef.current, platform));
      }
    };

    const handleMouseDown = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      e.stopPropagation();

      const mouseToken = e.button === 3 ? "Mouse4" : "Mouse5";
      const heldModifiers = normalizeGenericModifiers(activeModifiersRef.current);
      const candidate =
        heldModifiers.length > 0
          ? [...heldModifiers, mouseToken].join("+")
          : mouseToken;
      commitCandidate(candidate);
    };

    const handleAuxClick = (e: MouseEvent) => {
      if (e.button === 3 || e.button === 4) {
        e.preventDefault();
        e.stopPropagation();
      }
    };

    const handleBlur = () => {
      stopRecording("Hotkey-Aufnahme durch Fensterwechsel beendet.");
    };

    window.addEventListener("keydown", handleKeyDown, { capture: true });
    window.addEventListener("keyup", handleKeyUp, { capture: true });
    window.addEventListener("mousedown", handleMouseDown, { capture: true });
    window.addEventListener("auxclick", handleAuxClick, { capture: true });
    window.addEventListener("blur", handleBlur);

    return () => {
      window.removeEventListener("keydown", handleKeyDown, { capture: true });
      window.removeEventListener("keyup", handleKeyUp, { capture: true });
      window.removeEventListener("mousedown", handleMouseDown, { capture: true });
      window.removeEventListener("auxclick", handleAuxClick, { capture: true });
      window.removeEventListener("blur", handleBlur);
    };
  }, [commitCandidate, isRecording, platform, stopRecording]);

  const handlePresetClick = (presetValue: string) => {
    if (disabled) return;
    if (isRecording) {
      stopRecording();
    }
    if (conflictHotkey && hotkeysMatch(presetValue, conflictHotkey)) {
      const target = conflictLabel || "einen anderen Hotkey";
      setError(`Bereits durch ${target} belegt – bitte eine andere Taste wählen.`);
      return;
    }
    setError(null);
    setAnnouncement(
      `Hotkey gewählt: ${formatHotkeyLabel(presetValue, platform)}.`,
    );
    onChange(presetValue);
  };

  const formattedParts = useMemo(
    () => formatHotkeyParts(value, platform),
    [value, platform],
  );

  return (
    <div className={`flex flex-col gap-2 ${className}`.trim()}>
      {/* Screen-reader live region for recording transitions */}
      <span className="sr-only" role="status" aria-live="polite" aria-atomic="true">
        {announcement}
      </span>

      {/* Row 1: Display Well + Action Trigger */}
      <div className="flex flex-wrap items-center gap-2">
        <div
          role="status"
          aria-live="polite"
          title={value || undefined}
          onClick={!isRecording && !disabled ? startRecording : undefined}
          className={`h-8 px-2.5 inline-flex items-center gap-1.5 rounded-[6px] border min-w-[168px] transition-[background-color,border-color] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] ${
            isRecording
              ? "bg-[var(--accent-soft)] border-[var(--accent)]"
              : disabled
                ? "bg-[var(--bg-well)] border-[var(--border-hairline)] opacity-50"
                : "bg-[var(--bg-well)] border-[var(--border-subtle)] hover:border-[var(--border-emphasis)] cursor-pointer"
          }`}
        >
          {isRecording ? (
            <>
              <span
                className="w-1.5 h-1.5 rounded-[2px] bg-[var(--signal-live)] live-dot-pulse shrink-0"
                aria-hidden="true"
              />
              {liveTokens.length > 0 ? (
                <span className="inline-flex items-center gap-1">
                  {liveTokens.map((token, idx) => (
                    <span key={`${token}-${idx}`} className="inline-flex items-center gap-1">
                      {idx > 0 && (
                        <span
                          className="text-[11px] text-[var(--ink-tertiary)]"
                          aria-hidden="true"
                        >
                          +
                        </span>
                      )}
                      <kbd className="onda-kbd px-1.5 py-[1px]">{token}</kbd>
                    </span>
                  ))}
                  <span
                    className="text-[11px] text-[var(--ink-tertiary)]"
                    aria-hidden="true"
                  >
                    + …
                  </span>
                </span>
              ) : (
                <span className="text-[12px] text-[var(--ink-secondary)]">
                  Taste drücken… (Esc)
                </span>
              )}
            </>
          ) : formattedParts.length > 0 ? (
            <span className="inline-flex items-center gap-1">
              {formattedParts.map((part, idx) => (
                <span key={`${part}-${idx}`} className="inline-flex items-center gap-1">
                  {idx > 0 && (
                    <span
                      className="text-[11px] text-[var(--ink-tertiary)]"
                      aria-hidden="true"
                    >
                      +
                    </span>
                  )}
                  <kbd className="onda-kbd px-1.5 py-[1px]">{part}</kbd>
                </span>
              ))}
            </span>
          ) : (
            <span className="text-[12px] text-[var(--ink-tertiary)]">
              Nicht belegt
            </span>
          )}
        </div>

        {isRecording ? (
          <button
            type="button"
            id={id}
            aria-labelledby={ariaLabelledBy}
            onClick={() => {
              setError(null);
              stopRecording("Hotkey-Aufnahme abgebrochen.");
            }}
            className="onda-btn onda-btn-ghost onda-btn-sm"
          >
            <X size={13} strokeWidth={1.75} aria-hidden="true" />
            <span>Abbrechen</span>
          </button>
        ) : (
          <button
            type="button"
            id={id}
            aria-labelledby={ariaLabelledBy}
            disabled={disabled}
            onClick={startRecording}
            className="onda-btn onda-btn-secondary onda-btn-sm"
          >
            <Keyboard size={13} strokeWidth={1.75} aria-hidden="true" />
            <span>Taste aufnehmen</span>
          </button>
        )}
      </div>

      {/* Row 2: 1-Click Architectural Quick Presets (4px radius, zero pills) */}
      {resolvedPresets.length > 0 && (
        <div
          className="flex flex-wrap items-center gap-1.5"
          role="group"
          aria-label="Schnellauswahl Hotkeys"
        >
          {resolvedPresets.map((preset) => {
            const active = hotkeysMatch(value, preset.value);
            const isConflict =
              Boolean(conflictHotkey) &&
              hotkeysMatch(preset.value, conflictHotkey);
            const displayLabel =
              preset.label ?? formatHotkeyLabel(preset.value, platform);

            return (
              <button
                key={preset.value}
                type="button"
                disabled={disabled || isConflict}
                aria-pressed={active}
                title={
                  isConflict
                    ? `Bereits durch ${conflictLabel || "anderen Hotkey"} belegt`
                    : preset.hint || preset.value
                }
                onClick={() => handlePresetClick(preset.value)}
                className={`h-[26px] px-2 rounded-[4px] border font-mono-num text-[11px] font-medium inline-flex items-center gap-1 cursor-pointer active:scale-[0.98] transition-[background-color,border-color,color,transform] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] disabled:opacity-40 disabled:cursor-not-allowed ${
                  active
                    ? "bg-[var(--accent-soft)] border-[var(--accent-ring)] text-[var(--accent)]"
                    : "bg-[var(--bg-well)] border-[var(--border-hairline)] text-[var(--ink-secondary)] hover:bg-[var(--bg-raised)] hover:border-[var(--border-subtle)] hover:text-[var(--ink-primary)]"
                }`}
              >
                {displayLabel}
              </button>
            );
          })}
        </div>
      )}

      {/* Non-Windows platform hint while recording */}
      {isRecording && nonWindows && (
        <p className="m-0 text-[11.5px]" style={{ color: "var(--ink-tertiary)" }}>
          Auf macOS/Linux sind Kombinationen mit Modifier erforderlich (z. B. Alt + Space).
        </p>
      )}

      {/* Inline conflict / validation alert */}
      {error && (
        <p
          role="alert"
          className="m-0 inline-flex items-center gap-1.5 text-[12px] leading-[1.4]"
          style={{ color: "var(--signal-live)" }}
        >
          <AlertTriangle
            size={13}
            strokeWidth={1.75}
            className="shrink-0"
            aria-hidden="true"
          />
          <span>{error}</span>
        </p>
      )}
    </div>
  );
}
