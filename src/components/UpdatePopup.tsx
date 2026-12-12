import { useEffect } from "react";
import { Download, ExternalLink, Loader2, X } from "lucide-react";
import type { DownloadProgress, UpdateInfo } from "../types/onda";

interface UpdatePopupProps {
  updateInfo: UpdateInfo;
  installing: boolean;
  downloadProgress?: DownloadProgress;
  error: string | null;
  onInstall: () => void;
  onDismiss: () => void;
}

export function UpdatePopup({
  updateInfo,
  installing,
  downloadProgress,
  error,
  onInstall,
  onDismiss,
}: UpdatePopupProps) {
  const isDownloading =
    installing ||
    downloadProgress?.status === "downloading" ||
    downloadProgress?.status === "extracting";
  const isDone = downloadProgress?.status === "done";
  const canDirectInstall = Boolean(updateInfo.downloadUrl && updateInfo.assetName);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !isDownloading) {
        onDismiss();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isDownloading, onDismiss]);

  return (
    <div
      role="dialog"
      aria-labelledby="onda-update-popup-title"
      aria-live="polite"
      className="fixed bottom-5 right-5 z-50 w-[356px] max-w-[calc(100vw-40px)] rounded-[10px] p-4 space-y-3"
      style={{
        background: "var(--bg-surface)",
        border: "1px solid var(--accent-ring)",
        boxShadow: "0 18px 42px rgba(0, 0, 0, 0.55)",
      }}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="space-y-1 min-w-0">
          <div className="flex items-center gap-2">
            <span
              className="w-2 h-2 rounded-[2px] shrink-0"
              style={{ background: "var(--accent)" }}
            />
            <h2
              id="onda-update-popup-title"
              className="text-[14px] font-semibold tracking-tight m-0"
              style={{ color: "var(--ink-primary)" }}
            >
              Update v{updateInfo.latestVersion} verfügbar
            </h2>
          </div>
          <p className="text-[12.5px] leading-snug m-0" style={{ color: "var(--ink-secondary)" }}>
            Aktuell installiert: <span className="font-mono-num">v{updateInfo.currentVersion}</span>
          </p>
        </div>

        <button
          type="button"
          onClick={onDismiss}
          disabled={isDownloading}
          className="onda-icon-btn shrink-0"
          aria-label="Update-Hinweis schließen"
          title="Später erinnern"
        >
          <X size={14} strokeWidth={1.75} />
        </button>
      </div>

      {updateInfo.releaseNotes.trim() && (
        <p
          className="text-[12px] leading-relaxed m-0 line-clamp-3 whitespace-pre-line rounded-[6px] px-2.5 py-2"
          style={{
            background: "var(--bg-well)",
            border: "1px solid var(--border-hairline)",
            color: "var(--ink-secondary)",
          }}
        >
          {updateInfo.releaseNotes.trim()}
        </p>
      )}

      {downloadProgress &&
        (downloadProgress.status === "downloading" ||
          downloadProgress.status === "extracting" ||
          downloadProgress.status === "done") && (
          <div className="space-y-1.5">
            <div
              className="flex items-center justify-between text-[11.5px] font-mono-num"
              style={{ color: "var(--ink-secondary)" }}
            >
              <span>
                {downloadProgress.status === "extracting"
                  ? "Startet Installer…"
                  : downloadProgress.status === "done"
                    ? "Installer gestartet"
                    : `${downloadProgress.percent.toFixed(0)} %`}
              </span>
              {downloadProgress.status === "downloading" && (
                <span>{downloadProgress.speedMbS.toFixed(1)} MB/s</span>
              )}
            </div>
            <div
              className="h-[3px] w-full rounded-[2px] overflow-hidden"
              style={{ background: "var(--bg-raised)" }}
            >
              <div
                className="h-full origin-left"
                style={{
                  transform: `scaleX(${Math.max(0.02, Math.min(1, downloadProgress.percent / 100))})`,
                  background:
                    downloadProgress.status === "done" ? "var(--signal-ok)" : "var(--accent)",
                  transition: "transform 160ms cubic-bezier(0.22, 1, 0.36, 1)",
                }}
              />
            </div>
          </div>
        )}

      {error && (
        <div
          role="alert"
          className="text-[12px] px-2.5 py-2 rounded-[6px]"
          style={{
            background: "var(--signal-live-soft)",
            color: "var(--signal-live)",
          }}
        >
          {error}
        </div>
      )}

      <div className="flex items-center justify-end gap-2 pt-0.5">
        <button
          type="button"
          onClick={onDismiss}
          disabled={isDownloading}
          className="onda-btn onda-btn-ghost onda-btn-sm"
        >
          Später
        </button>

        {!isDone && (
          <button
            type="button"
            onClick={onInstall}
            disabled={isDownloading}
            className="onda-btn onda-btn-primary onda-btn-sm"
          >
            {isDownloading ? (
              <>
                <Loader2 size={13} strokeWidth={1.75} className="animate-spin" />
                <span>Lädt…</span>
              </>
            ) : canDirectInstall ? (
              <>
                <Download size={13} strokeWidth={1.75} />
                <span>Jetzt aktualisieren</span>
              </>
            ) : (
              <>
                <ExternalLink size={13} strokeWidth={1.75} />
                <span>Release öffnen</span>
              </>
            )}
          </button>
        )}
      </div>
    </div>
  );
}
