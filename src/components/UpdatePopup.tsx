import { useEffect } from "react";
import type { DownloadProgress, UpdateInfo } from "../types/onda";
import { Hint, Progress, Spinner } from "./ui";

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

  const showProgress =
    downloadProgress && ["downloading", "extracting", "done"].includes(downloadProgress.status);

  return (
    <div
      role="dialog"
      aria-labelledby="update-title"
      className="dialog fixed bottom-5 right-5 z-50 w-[340px] p-4"
    >
      <h2 id="update-title" className="section-title">
        Version {updateInfo.latestVersion} ist da
      </h2>
      <p className="muted text-[13px]">Installiert ist {updateInfo.currentVersion}.</p>

      {updateInfo.releaseNotes.trim() && (
        <p className="muted text-[13px] mt-2.5 line-clamp-4 whitespace-pre-line">
          {updateInfo.releaseNotes.trim()}
        </p>
      )}

      {showProgress && (
        <div className="mt-3.5">
          <div className="quiet numbers text-[13px] mb-1.5">
            {downloadProgress.status === "extracting"
              ? "Installation startet"
              : downloadProgress.status === "done"
                ? "Installation gestartet"
                : `${downloadProgress.percent.toFixed(0)} %, ${downloadProgress.speedMbS.toFixed(1)} MB/s`}
          </div>
          <Progress value={downloadProgress.percent / 100} />
        </div>
      )}

      {error && <Hint tone="error">{error}</Hint>}

      <div className="flex justify-end gap-2 mt-4">
        <button
          type="button"
          onClick={onDismiss}
          disabled={isDownloading}
          className="btn btn-small btn-quiet"
        >
          Später
        </button>
        {!isDone && (
          <button
            type="button"
            onClick={onInstall}
            disabled={isDownloading}
            className="btn btn-small btn-primary"
          >
            {isDownloading && <Spinner size={12} />}
            {isDownloading
              ? "Wird geladen"
              : canDirectInstall
                ? "Aktualisieren"
                : "Download-Seite öffnen"}
          </button>
        )}
      </div>
    </div>
  );
}
