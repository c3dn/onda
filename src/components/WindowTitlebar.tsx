import { useEffect, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { isTauri } from "../lib/tauri";

export function isMacOS(): boolean {
  if (typeof navigator === "undefined") return false;
  const ua = navigator.userAgent || "";
  const platform = (navigator as Navigator & { userAgentData?: { platform?: string } })
    .userAgentData?.platform || navigator.platform || "";
  return /mac|darwin/i.test(platform) || /macintosh|mac os x/i.test(ua);
}

interface WindowTitlebarProps {
  /** Optional left slot (e.g. brand mark in onboarding, or 214px aligned header in Hub) */
  left?: ReactNode;
  /** Optional center slot (e.g. step indicator in onboarding) */
  center?: ReactNode;
  /** When true, aligns a hairline vertical seam at 214px to merge cleanly with HubApp's sidebar */
  sidebarSeam?: boolean;
  /** Optional bottom hairline border */
  bordered?: boolean;
}

export function WindowTitlebar({
  left,
  center,
  sidebarSeam = false,
  bordered = false,
}: WindowTitlebarProps) {
  const isMac = isMacOS();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauri() || isMac) return;
    const win = getCurrentWindow();
    win.isMaximized().then(setMaximized).catch(() => {});

    let unlisten: (() => void) | undefined;
    win
      .onResized(() => {
        win.isMaximized().then(setMaximized).catch(() => {});
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      unlisten?.();
    };
  }, [isMac]);

  const handleMinimize = () => {
    if (!isTauri()) return;
    getCurrentWindow().minimize().catch(() => {});
  };

  const handleToggleMaximize = () => {
    if (!isTauri()) return;
    const win = getCurrentWindow();
    win
      .toggleMaximize()
      .then(() => win.isMaximized().then(setMaximized))
      .catch(() => {});
  };

  const handleClose = () => {
    if (!isTauri()) return;
    getCurrentWindow().close().catch(() => {});
  };

  return (
    <div
      className="h-[38px] w-full shrink-0 flex items-center select-none"
      style={{
        background: "var(--bg-canvas)",
        borderBottom: bordered ? "1px solid var(--border-hairline)" : undefined,
      }}
    >
      {/* Left slot — on macOS leaves 76px clearance on the left for native top-left traffic lights */}
      {sidebarSeam ? (
        <div
          data-tauri-drag-region
          className={`w-[214px] h-full shrink-0 flex items-center justify-between ${
            isMac ? "pl-[76px] pr-3" : "px-4"
          }`}
          style={{ borderRight: "1px solid var(--border-hairline)" }}
        >
          {left}
        </div>
      ) : (
        <div
          data-tauri-drag-region
          className={`h-full flex items-center shrink-0 ${
            isMac ? "pl-[76px] pr-2" : "pl-4 pr-2"
          }`}
        >
          {left}
        </div>
      )}

      {/* Draggable open middle region (Windows/Linux double-click toggles maximize; macOS uses native behavior) */}
      <div
        data-tauri-drag-region
        onDoubleClick={isMac ? undefined : handleToggleMaximize}
        className="flex-1 h-full flex items-center justify-center min-w-0 px-3"
      >
        {center}
      </div>

      {/* macOS uses native top-left traffic lights only — NEVER render top-right window controls on macOS */}
      {isMac ? (
        !sidebarSeam && center ? (
          <div data-tauri-drag-region className="w-[76px] h-full shrink-0" aria-hidden="true" />
        ) : null
      ) : (
        <div className="h-full flex items-center gap-0.5 pr-1.5 shrink-0">
          <button
            type="button"
            onClick={handleMinimize}
            aria-label="Fenster minimieren"
            title="Minimieren"
            className="w-[34px] h-[28px] rounded-[5px] flex items-center justify-center border-0 bg-transparent text-[var(--ink-tertiary)] hover:text-[var(--ink-primary)] hover:bg-[var(--bg-raised)] active:scale-[0.96] cursor-pointer transition-[background-color,color,transform] duration-120"
          >
            <Minus size={13} strokeWidth={1.75} aria-hidden="true" />
          </button>

          <button
            type="button"
            onClick={handleToggleMaximize}
            aria-label={maximized ? "Fenster wiederherstellen" : "Fenster maximieren"}
            title={maximized ? "Wiederherstellen" : "Maximieren"}
            className="w-[34px] h-[28px] rounded-[5px] flex items-center justify-center border-0 bg-transparent text-[var(--ink-tertiary)] hover:text-[var(--ink-primary)] hover:bg-[var(--bg-raised)] active:scale-[0.96] cursor-pointer transition-[background-color,color,transform] duration-120"
          >
            {maximized ? (
              <Copy size={11.5} strokeWidth={1.75} aria-hidden="true" />
            ) : (
              <Square size={11.5} strokeWidth={1.75} aria-hidden="true" />
            )}
          </button>

          <button
            type="button"
            onClick={handleClose}
            aria-label="Fenster schließen (in Tray minimieren)"
            title="Schließen (im Hintergrund weiterlaufen)"
            className="w-[34px] h-[28px] rounded-[5px] flex items-center justify-center border-0 bg-transparent text-[var(--ink-tertiary)] hover:text-[var(--signal-live)] hover:bg-[var(--signal-live-soft)] active:scale-[0.96] cursor-pointer transition-[background-color,color,transform] duration-120"
          >
            <X size={14} strokeWidth={1.75} aria-hidden="true" />
          </button>
        </div>
      )}
    </div>
  );
}
