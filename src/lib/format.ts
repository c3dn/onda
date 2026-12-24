const DAY_MS = 86_400_000;

function daysAgo(date: Date): number {
  return Math.round(
    (new Date().setHours(0, 0, 0, 0) - new Date(date).setHours(0, 0, 0, 0)) / DAY_MS,
  );
}

export function formatTime(iso: string): string {
  return new Date(iso).toLocaleTimeString("de-DE", { hour: "2-digit", minute: "2-digit" });
}

/** "Heute", "Gestern" or "Montag, 21. Dezember". */
export function formatDay(iso: string): string {
  const date = new Date(iso);
  const days = daysAgo(date);
  if (days === 0) return "Heute";
  if (days === 1) return "Gestern";
  return date.toLocaleDateString("de-DE", {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: date.getFullYear() === new Date().getFullYear() ? undefined : "numeric",
  });
}

export function formatSeconds(ms: number): string {
  return `${(ms / 1000).toFixed(1).replace(".", ",")} s`;
}

/** 0:07, 12:40, 1:02:03 */
export function formatClock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  return s >= 3600
    ? `${Math.floor(s / 3600)}:${two(Math.floor((s % 3600) / 60))}:${two(s % 60)}`
    : `${Math.floor(s / 60)}:${two(s % 60)}`;
}

export function formatMinutes(ms: number): string {
  const minutes = Math.max(1, Math.round(ms / 60_000));
  if (minutes < 60) return `${minutes} Min.`;
  return `${Math.floor(minutes / 60)} Std. ${minutes % 60} Min.`;
}

export function formatSize(mb: number): string {
  return mb >= 1000 ? `${(mb / 1024).toFixed(1).replace(".", ",")} GB` : `${Math.ceil(mb)} MB`;
}

const APP_NAMES: Record<string, string> = {
  code: "VS Code",
  windowsterminal: "Terminal",
  wt: "Terminal",
  iterm2: "iTerm2",
  idea: "IntelliJ IDEA",
  idea64: "IntelliJ IDEA",
  olk: "Outlook",
  "ms-teams": "Teams",
  whatsapp: "WhatsApp",
  winword: "Word",
  msedge: "Edge",
};

export function formatAppName(raw: string | null | undefined): string | null {
  const name = raw?.trim().replace(/\.exe$/i, "");
  if (!name) return null;
  return APP_NAMES[name.toLowerCase()] ?? name.charAt(0).toUpperCase() + name.slice(1);
}
