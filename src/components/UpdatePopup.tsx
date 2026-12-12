import { useEffect } from "react";
import { AlertCircle, Download, ExternalLink, Loader2, X } from "lucide-react";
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

  const progressFraction = downloadProgress
    ? Math.max(0.02, Math.min(1, downloadProgress.percent / 100))
    : 0;

  return (
    <div
      role="dialog"
      aria-labelledby="onda-update-popup-title"
      aria-live="polite"
      className="onda-floating-dialog fixed bottom-5 right-5 z-50 w-[356px] max-w-[calc(100vw-40px)] p-4 space-y-3"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="space-y-1 min-w-0">
          <div className="flex items-center gap-2">
            <span
              className={`onda-led ${isDone ? "onda-led-ok" : "onda-led-accent"} ${
                isDownloading ? "live-dot-pulse" : ""
              }`.trim()}
              aria-hidden="true"
            />
            <h2
              id="onda-update-popup-title"
              className="text-[14px] font-semibold tracking-[-0.01em] m-0 text-[var(--ink-primary)]"
            >
              Update <span className="font-mono-num">v{updateInfo.latestVersion}</span> verfügbar
            </h2>
          </div>
          <p className="text-[12.5px] leading-snug m-0 text-[var(--ink-secondary)]">
            Aktuell installiert:{" "}
            <span className="font-mono-num text-[var(--ink-tertiary)]">
              v{updateInfo.currentVersion}
            </span>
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
        <div className="onda-well-sm px-3 py-2.5">
          <p className="text-[12px] leading-relaxed m-0 line-clamp-3 whitespace-pre-line text-[var(--ink-secondary)]">
            {updateInfo.releaseNotes.trim()}
          </p>
        </div>
      )}

      {downloadProgress &&
        (downloadProgress.status === "downloading" ||
          downloadProgress.status === "extracting" ||
          downloadProgress.status === "done") && (
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-[11.5px] font-mono-num text-[var(--ink-secondary)]">
              <span>
                {downloadProgress.status === "extracting"
                  ? "Startet Installer…"
                  : downloadProgress.status === "done"
                    ? "Installer gestartet"
                    : `${downloadProgress.percent.toFixed(0)} %`}
              </span>
              {downloadProgress.status === "downloading" && (
                <span className="text-[var(--ink-tertiary)]">
                  {downloadProgress.speedMbS.toFixed(1)} MB/s
                </span>
              )}
            </div>
            <div
              className="onda-progress-track"
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(downloadProgress.percent)}
            >
              <div
                className="onda-progress-fill"
                data-done={isDone ? "true" : undefined}
                style={{
                  transform: `scaleX(${progressFraction})`,
                }}
              />
            </div>
          </div>
        )}

      {error && (
        <div
          role="alert"
          className="onda-callout onda-callout-live flex items-start gap-2 text-[12px] leading-snug text-[var(--signal-live)]"
          style={{ padding: "8px 10px", borderRadius: "var(--radius-md)" }}
        >
          <AlertCircle
            size={13}
            strokeWidth={1.75}
            className="shrink-0 mt-[2px]"
            aria-hidden="true"
          />
          <span>{error}</span>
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
