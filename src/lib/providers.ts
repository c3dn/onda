import type {
  CleanupProvider,
  DictationLanguage,
  EngineStatus,
  ModelSpec,
  OndaConfig,
  SttProvider,
} from "../types/onda";

/** The recommendation comes first in every list. */
export const OPENROUTER_STT_MODELS = [
  { value: "mistralai/voxtral-mini-transcribe-3-1", label: "Voxtral Mini 3.1 (empfohlen)" },
  { value: "mistralai/voxtral-small-transcribe-3-1", label: "Voxtral Small 3.1 (langsamer)" },
];

export const OPENROUTER_TEXT_MODELS = [
  { value: "mistralai/mistral-5-nano", label: "Mistral 5 Nano (empfohlen)" },
  { value: "mistralai/mistral-5-flash", label: "Mistral 5 Flash" },
  { value: "mistralai/mistral-small-2603", label: "Mistral Small 2603 (etwas schneller)" },
  { value: "openai/gpt-6-luna", label: "GPT-6 Luna" },
  { value: "anthropic/claude-haiku-5.5", label: "Claude Haiku 5.5" },
];

export const OPENROUTER_SUMMARY_MODELS = [
  { value: "mistralai/mistral-5-flash", label: "Mistral 5 Flash (empfohlen)" },
  { value: "mistralai/mistral-5-nano", label: "Mistral 5 Nano (günstiger)" },
  { value: "anthropic/claude-haiku-5.5", label: "Claude Haiku 5.5" },
];

export const GROQ_STT_MODELS = [
  { value: "whisper-large-v3-turbo", label: "Whisper Turbo" },
  { value: "whisper-large-v3", label: "Whisper Large v3 (genauer)" },
];

export const CLAUDE_MODELS = [
  { value: "haiku", label: "Haiku (schneller)" },
  { value: "sonnet", label: "Sonnet (gründlicher)" },
];

export const LANGUAGES: { value: DictationLanguage; label: string }[] = [
  { value: "auto", label: "Automatisch erkennen" },
  { value: "de-en", label: "Deutsch mit englischen Wörtern" },
  { value: "de", label: "Deutsch" },
  { value: "en", label: "Englisch" },
  { value: "ar", label: "Arabisch" },
  { value: "zh", label: "Chinesisch" },
  { value: "da", label: "Dänisch" },
  { value: "fi", label: "Finnisch" },
  { value: "fr", label: "Französisch" },
  { value: "el", label: "Griechisch" },
  { value: "hi", label: "Hindi" },
  { value: "it", label: "Italienisch" },
  { value: "ja", label: "Japanisch" },
  { value: "ko", label: "Koreanisch" },
  { value: "nl", label: "Niederländisch" },
  { value: "no", label: "Norwegisch" },
  { value: "pl", label: "Polnisch" },
  { value: "pt", label: "Portugiesisch" },
  { value: "ro", label: "Rumänisch" },
  { value: "ru", label: "Russisch" },
  { value: "sv", label: "Schwedisch" },
  { value: "es", label: "Spanisch" },
  { value: "cs", label: "Tschechisch" },
  { value: "tr", label: "Türkisch" },
  { value: "uk", label: "Ukrainisch" },
  { value: "hu", label: "Ungarisch" },
  { value: "vi", label: "Vietnamesisch" },
];

const COHERE_LANGUAGES: DictationLanguage[] = [
  "auto", "de-en", "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
];

/** The active local model does not know this language. */
export function languageMissing(config: OndaConfig): boolean {
  return (
    config.sttProvider === "local" &&
    config.selectedSttModel.startsWith("cohere-") &&
    !COHERE_LANGUAGES.includes(config.language)
  );
}

export const PROVIDER_NAMES: Record<SttProvider | CleanupProvider, string> = {
  local: "Lokal",
  groq: "Groq",
  openrouter: "OpenRouter",
  instant: "Regeln",
  claude: "Claude-Abo",
  codex: "ChatGPT-Abo",
};

const hasText = (s: string | undefined) => Boolean(s?.trim());

export function sttReady(config: OndaConfig, engine: EngineStatus): boolean {
  if (config.sttProvider === "groq") return hasText(config.groqApiKey);
  if (config.sttProvider === "openrouter") return hasText(config.openrouterApiKey);
  return engine.whisperRunning;
}

export function cleanupReady(config: OndaConfig, engine: EngineStatus): boolean {
  if (config.cleanupLevel === "raw") return true;
  if (config.cleanupProvider === "openrouter") return hasText(config.openrouterApiKey);
  if (config.cleanupProvider === "local") return engine.llamaRunning;
  return true;
}

export function sttModelName(config: OndaConfig, models: ModelSpec[]): string {
  if (config.sttProvider === "groq") return config.groqSttModel || "whisper-large-v3-turbo";
  if (config.sttProvider === "openrouter") return config.openrouterSttModel.replace(/^.*\//, "");
  return models.find((m) => m.id === config.selectedSttModel)?.name ?? config.selectedSttModel;
}

export function cleanupModelName(config: OndaConfig, models: ModelSpec[]): string {
  switch (config.cleanupProvider) {
    case "openrouter":
      return config.openrouterModel.replace(/^.*\//, "");
    case "claude":
      return config.claudeModel;
    case "codex":
      return config.codexModel || "Standardmodell";
    case "instant":
      return "ohne KI-Modell";
    default:
      return models.find((m) => m.id === config.selectedLlmModel)?.name ?? config.selectedLlmModel;
  }
}

/**
 * Who writes meeting summaries. "instant" stands for "automatic" there. Follows
 * `summary_backend` in meeting.rs.
 */
export function summaryProvider(config: OndaConfig, models: ModelSpec[]): CleanupProvider | null {
  if (config.summaryProvider !== "instant") return config.summaryProvider;
  if (config.cleanupProvider === "claude" || config.cleanupProvider === "codex") {
    return config.cleanupProvider;
  }
  if (hasText(config.openrouterApiKey)) return "openrouter";
  return models.some((m) => m.id === config.selectedLlmModel && m.isInstalled) ? "local" : null;
}
