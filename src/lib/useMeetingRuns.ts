import { useEffect, useState } from "react";
import { isTauri, ondaApi } from "./tauri";

/** Whether a meeting is being recorded right now. */
export function useMeetingRuns(): boolean {
  const [runs, setRuns] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    // Older meetings that are still being written send events too, so always ask for the active one.
    const refresh = () => {
      ondaApi
        .activeMeeting()
        .then((id) => setRuns(id !== null))
        .catch(() => {});
    };
    refresh();
    const unlisten = ondaApi.onMeeting(refresh);
    return () => {
      void unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);
  return runs;
}
