import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AudioLevelPayload,
  DictationEntry,
  DictionaryTerm,
  DownloadProgress,
  EngineStatus,
  HardwareInfo,
  ModelSpec,
  OndaConfig,
  PillPayload,
  SnippetItem,
  UpdateInfo,
} from "../types/onda";

export const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const ondaApi = {
  getHardwareInfo: () => invoke<HardwareInfo>("get_hardware_info"),
  getConfig: () => invoke<OndaConfig>("get_config"),
  updateConfig: (config: OndaConfig) => invoke<OndaConfig>("update_config", { config }),
  testProviderConnection: (
    provider: "openrouter" | "groq",
    apiKey: string,
    model?: string,
  ): Promise<string> =>
    invoke<string>("test_provider_connection", {
      provider,
      apiKey,
      model: model ?? null,
    }),
  listModels: () => invoke<ModelSpec[]>("list_available_models"),
  downloadModel: (modelId: string) => invoke<ModelSpec[]>("download_model_by_id", { modelId }),
  removeModel: (modelId: string) => invoke<ModelSpec[]>("remove_model_by_id", { modelId }),
  getEngineStatus: () => invoke<EngineStatus>("get_engine_status"),
  runAllInOneSetup: (sttModelId: string, llmModelId: string | null) =>
    invoke<EngineStatus>("run_all_in_one_setup", { sttModelId, llmModelId }),
  restartEngines: () => invoke<EngineStatus>("restart_engines"),
  listMicrophones: () => invoke<string[]>("list_microphones"),
  startMicTest: (deviceName: string | null) => invoke<void>("start_mic_test", { deviceName }),
  stopMicTest: () => invoke<void>("stop_mic_test"),
  startDictation: () => invoke<void>("start_dictation"),
  stopDictation: () => invoke<DictationEntry | null>("stop_dictation"),
  cancelDictation: () => invoke<void>("cancel_dictation"),
  setSandboxMode: (active: boolean) => invoke<void>("set_sandbox_mode", { active }),
  pauseHotkeys: (paused: boolean) => invoke<void>("pause_hotkeys", { paused }),
  getHistory: () => invoke<DictationEntry[]>("get_history"),
  toggleUndoAiEdit: (id: string) => invoke<DictationEntry | null>("toggle_undo_ai_edit", { id }),
  deleteHistoryEntry: (id: string) => invoke<void>("delete_history_entry", { id }),
  clearHistory: () => invoke<void>("clear_history"),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  checkAccessibilityPermission: () => invoke<boolean>("check_accessibility_permission"),
  requestAccessibilityPermission: (openSettings = true) =>
    invoke<boolean>("request_accessibility_permission", { openSettings }),
  getDictionary: () => invoke<DictionaryTerm[]>("get_dictionary"),
  addDictionaryTerm: (term: string, hint: string) =>
    invoke<DictionaryTerm>("add_dictionary_term", { term, hint }),
  deleteDictionaryTerm: (id: string) => invoke<void>("delete_dictionary_term", { id }),
  getSnippets: () => invoke<SnippetItem[]>("get_snippets"),
  addSnippet: (trigger: string, replacement: string) =>
    invoke<SnippetItem>("add_snippet", { trigger, replacement }),
  deleteSnippet: (id: string) => invoke<void>("delete_snippet", { id }),
  checkForUpdates: () => invoke<UpdateInfo>("check_for_updates"),
  installOnlineUpdate: (downloadUrl: string, assetName: string) =>
    invoke<void>("install_online_update", { downloadUrl, assetName }),

  onDownloadProgress: (cb: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
    listen<DownloadProgress>("onda://download-progress", (e) => cb(e.payload)),
  onEngineStatus: (cb: (s: EngineStatus) => void): Promise<UnlistenFn> =>
    listen<EngineStatus>("onda://engine-status", (e) => cb(e.payload)),
  onDictationComplete: (cb: (entry: DictationEntry) => void): Promise<UnlistenFn> =>
    listen<DictationEntry>("onda://dictation-complete", (e) => cb(e.payload)),
  onPillState: (cb: (p: PillPayload) => void): Promise<UnlistenFn> =>
    listen<PillPayload>("onda://pill-state", (e) => cb(e.payload)),
  onAudioLevel: (cb: (a: AudioLevelPayload) => void): Promise<UnlistenFn> =>
    listen<AudioLevelPayload>("onda://audio-level", (e) => cb(e.payload)),
};
