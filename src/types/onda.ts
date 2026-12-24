export type GpuBackend = "cuda" | "vulkan" | "metal" | "cpu";
export type CleanupLevel = "raw" | "light" | "polished";
export type HotkeyMode = "smart" | "pushToTalk" | "toggle";
export type DictationLanguage =
  | "de-en"
  | "auto"
  | "ar"
  | "cs"
  | "da"
  | "de"
  | "el"
  | "en"
  | "es"
  | "fi"
  | "fr"
  | "hi"
  | "hu"
  | "it"
  | "ja"
  | "ko"
  | "nl"
  | "no"
  | "pl"
  | "pt"
  | "ro"
  | "ru"
  | "sv"
  | "tr"
  | "uk"
  | "vi"
  | "zh";
export type ModelKind = "stt" | "llm";
export type ModelRuntime = "whisper" | "llama-asr" | "llama";
export type SttProvider = "local" | "groq" | "openrouter";
export type CleanupProvider = "local" | "openrouter" | "instant" | "claude" | "codex";
export type AppTone = "default" | "casual" | "professional" | "technical";
export type PillMode = "dictation" | "command";
export type PillAction = "copy" | "retry" | "undo";
export type PillStatus =
  | "hidden"
  | "idle"
  | "listening"
  | "transcribing"
  | "cleaning"
  | "done"
  | "notice"
  | "error";

export interface HardwareInfo {
  os: string;
  arch: string;
  cpuName: string;
  cpuCores: number;
  totalMemoryGb: number;
  gpuName: string;
  gpuVramGb: number | null;
  cudaVersion: string | null;
  recommendedBackend: GpuBackend;
  recommendedSttModel: string;
  recommendedLlmModel: string;
  summaryBadge: string;
}

export interface AppStyleRule {
  id: string;
  appPattern: string;
  label: string;
  tone: AppTone;
  customInstruction: string;
}

export interface OndaConfig {
  onboardingCompleted: boolean;
  hotkey: string;
  hotkeyMode: HotkeyMode;
  language: DictationLanguage;
  cleanupLevel: CleanupLevel;
  selectedSttModel: string;
  selectedLlmModel: string;
  enableAiCleanup: boolean;
  gpuBackend: GpuBackend;
  microphoneName: string | null;
  autoPaste: boolean;
  restoreClipboard: boolean;
  showPill: boolean;
  launchAtLogin: boolean;
  theme: "dark" | "light";
  sttProvider: SttProvider;
  cleanupProvider: CleanupProvider;
  openrouterApiKey: string;
  openrouterModel: string;
  groqApiKey: string;
  groqSttModel?: string;
  idleUnloadMinutes: number;
  streamingEnabled: boolean;
  soundFeedback: boolean;
  commandHotkey: string;
  commandModeEnabled: boolean;
  whisperMode: boolean;
  appAwareStyles: boolean;
  appStyleRules: AppStyleRule[];
  openrouterSttModel: string;
  openrouterPrivate: boolean;
  claudeModel: string;
  codexModel: string;
  summaryProvider: CleanupProvider;
  summaryOpenrouterModel: string;
  summaryClaudeModel: string;
  pillAlwaysVisible: boolean;
  pillPosition: [number, number] | null;
  pasteLastHotkey: string;
}

export interface ModelSpec {
  id: string;
  name: string;
  kind: ModelKind;
  runtime: ModelRuntime;
  description: string;
  sizeMb: number;
  minVramGb: number;
  filename: string;
  downloadUrl: string;
  isInstalled: boolean;
  isActive: boolean;
  installedBytes: number;
}

export interface DownloadProgress {
  id: string;
  label: string;
  downloadedBytes: number;
  totalBytes: number;
  speedMbS: number;
  percent: number;
  status: "downloading" | "extracting" | "done" | "error";
  error: string | null;
}

export interface EngineStatus {
  whisperInstalled: boolean;
  whisperRunning: boolean;
  whisperModel: string | null;
  llamaInstalled: boolean;
  llamaRunning: boolean;
  llamaModel: string | null;
  gpuBackend: GpuBackend;
  whisperPort: number;
  llamaPort: number;
  lastError: string | null;
}

export interface DictationEntry {
  id: string;
  createdAt: string;
  rawText: string;
  cleanedText: string;
  appliedText: string;
  cleanupLevel: CleanupLevel;
  language: DictationLanguage;
  durationMs: number;
  sttMs: number;
  llmMs: number;
  totalMs: number;
  sttModel: string;
  llmModel: string | null;
  usedAiCleanup: boolean;
  revertedToRaw: boolean;
  isSandbox: boolean;
  sttProviderLabel?: string;
  cleanupProviderLabel?: string;
  activeApp: string | null;
  appliedTone: AppTone;
  isCommandMode: boolean;
  wpm: number;
  /** Why the configured text model was not used, if it was not. */
  note?: string | null;
  micReadyMs?: number;
}

export interface DictionaryTerm {
  id: string;
  term: string;
  hint: string;
  createdAt: string;
}

export interface SnippetItem {
  id: string;
  trigger: string;
  replacement: string;
  createdAt: string;
}

export interface PillPayload {
  status: PillStatus;
  message: string;
  elapsedMs: number;
  cleanupLevel: CleanupLevel;
  hotkey: string;
  mode: PillMode;
  handsFree: boolean;
  action: PillAction | null;
}

/** Area of the pill window that takes clicks, in CSS pixels. */
export interface PillHotRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AudioLevelPayload {
  rms: number;
  level?: number;
  peak?: number;
  bands?: number[];
  bars: number[];
  elapsedMs: number;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseNotes: string;
  downloadUrl: string | null;
  releasePageUrl: string;
  assetName: string | null;
  publishedAt: string | null;
}

export type MeetingSpeaker = "me" | "others";
export type MeetingStatus =
  | "recording"
  | "transcribing"
  | "summarizing"
  | "ready"
  | "interrupted";

export interface MeetingSegment {
  speaker: MeetingSpeaker;
  startMs: number;
  endMs: number;
  text: string;
}

export interface MeetingNextStep {
  task: string;
  owner: string | null;
  due: string | null;
  done: boolean;
}

export interface MeetingSummary {
  tldr: string;
  topics: { title: string; points: string[] }[];
  decisions: string[];
  nextSteps: MeetingNextStep[];
  openQuestions: string[];
  model: string;
}

export interface Meeting {
  id: string;
  title: string;
  titleIsCustom: boolean;
  createdAt: string;
  durationMs: number;
  status: MeetingStatus;
  hasSystemAudio: boolean;
  segments: MeetingSegment[];
  notes: string;
  summary: MeetingSummary | null;
  answers: { question: string; answer: string }[];
  /** Number of passages that could not be transcribed. */
  missing: number;
  problem: string | null;
  audioBytes: number;
}

export interface MeetingInfo {
  id: string;
  title: string;
  createdAt: string;
  durationMs: number;
  status: MeetingStatus;
  tldr: string;
}

/** A passage that is still being spoken. An empty text takes the last one back. */
export interface MeetingLive {
  id: string;
  speaker: MeetingSpeaker;
  startMs: number;
  text: string;
}

export interface MeetingLevels {
  id: string;
  me: number;
  others: number;
  elapsedMs: number;
}
