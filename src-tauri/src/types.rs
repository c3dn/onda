use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuBackend {
    Cuda,
    Vulkan,
    Metal,
    Cpu,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub os: String,
    pub arch: String,
    pub cpu_name: String,
    pub cpu_cores: usize,
    pub total_memory_gb: f64,
    pub gpu_name: String,
    pub gpu_vram_gb: Option<f64>,
    pub cuda_version: Option<String>,
    pub recommended_backend: GpuBackend,
    pub recommended_stt_model: String,
    pub recommended_llm_model: String,
    pub summary_badge: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CleanupLevel {
    Raw,
    Light,
    Polished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HotkeyMode {
    Smart,
    PushToTalk,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DictationLanguage {
    Auto,
    De,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SttProvider {
    #[default]
    Local,
    Groq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CleanupProvider {
    Local,
    Openrouter,
    #[default]
    Instant,
}

fn default_openrouter_model() -> String {
    "google/gemini-2.5-flash-lite".to_string()
}

fn default_idle_unload_minutes() -> u32 {
    5
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OndaConfig {
    pub onboarding_completed: bool,
    pub hotkey: String,
    pub hotkey_mode: HotkeyMode,
    pub language: DictationLanguage,
    pub cleanup_level: CleanupLevel,
    pub selected_stt_model: String,
    pub selected_llm_model: String,
    pub enable_ai_cleanup: bool,
    pub gpu_backend: GpuBackend,
    pub microphone_name: Option<String>,
    pub auto_paste: bool,
    pub restore_clipboard: bool,
    pub show_pill: bool,
    pub launch_at_login: bool,
    pub theme: String,
    #[serde(default)]
    pub stt_provider: SttProvider,
    #[serde(default)]
    pub cleanup_provider: CleanupProvider,
    #[serde(default)]
    pub openrouter_api_key: String,
    #[serde(default = "default_openrouter_model")]
    pub openrouter_model: String,
    #[serde(default)]
    pub groq_api_key: String,
    #[serde(default = "default_idle_unload_minutes")]
    pub idle_unload_minutes: u32,
    #[serde(default = "default_true")]
    pub streaming_enabled: bool,
    #[serde(default = "default_true")]
    pub sound_feedback: bool,
}

impl Default for OndaConfig {
    fn default() -> Self {
        Self {
            onboarding_completed: false,
            hotkey: if cfg!(target_os = "macos") {
                "Alt+Space".to_string()
            } else {
                "Alt+Space".to_string()
            },
            hotkey_mode: HotkeyMode::Smart,
            language: DictationLanguage::Auto,
            cleanup_level: CleanupLevel::Light,
            selected_stt_model: "whisper-large-v3-turbo-q5_0".to_string(),
            selected_llm_model: "qwen3-4b-q4_k_m".to_string(),
            enable_ai_cleanup: true,
            gpu_backend: if cfg!(target_os = "macos") {
                GpuBackend::Metal
            } else {
                GpuBackend::Vulkan
            },
            microphone_name: None,
            auto_paste: true,
            restore_clipboard: true,
            show_pill: true,
            launch_at_login: false,
            theme: "dark".to_string(),
            stt_provider: SttProvider::Local,
            cleanup_provider: CleanupProvider::Instant,
            openrouter_api_key: String::new(),
            openrouter_model: default_openrouter_model(),
            groq_api_key: String::new(),
            idle_unload_minutes: default_idle_unload_minutes(),
            streaming_enabled: true,
            sound_feedback: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    Stt,
    Llm,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub kind: ModelKind,
    pub tagline: String,
    pub description: String,
    pub size_mb: u64,
    pub min_vram_gb: f64,
    pub filename: String,
    pub download_url: String,
    pub is_installed: bool,
    pub is_active: bool,
    pub installed_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub id: String,
    pub label: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_mb_s: f64,
    pub percent: f64,
    pub status: String, // "downloading" | "extracting" | "done" | "error"
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub whisper_installed: bool,
    pub whisper_running: bool,
    pub whisper_model: Option<String>,
    pub llama_installed: bool,
    pub llama_running: bool,
    pub llama_model: Option<String>,
    pub gpu_backend: GpuBackend,
    pub whisper_port: u16,
    pub llama_port: u16,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationEntry {
    pub id: String,
    pub created_at: String,
    pub raw_text: String,
    pub cleaned_text: String,
    pub applied_text: String,
    pub cleanup_level: CleanupLevel,
    pub language: DictationLanguage,
    pub duration_ms: u64,
    pub stt_ms: u64,
    pub llm_ms: u64,
    pub total_ms: u64,
    pub stt_model: String,
    pub llm_model: Option<String>,
    pub used_ai_cleanup: bool,
    pub reverted_to_raw: bool,
    pub is_sandbox: bool,
    #[serde(default)]
    pub stt_provider_label: String,
    #[serde(default)]
    pub cleanup_provider_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryTerm {
    pub id: String,
    pub term: String,
    pub hint: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetItem {
    pub id: String,
    pub trigger: String,
    pub replacement: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PillStatus {
    Hidden,
    Idle,
    Listening,
    Transcribing,
    Cleaning,
    Done,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PillPayload {
    pub status: PillStatus,
    pub message: String,
    pub elapsed_ms: u64,
    pub cleanup_level: CleanupLevel,
    pub hotkey: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevelPayload {
    pub rms: f32,
    pub bars: Vec<f32>,
    pub elapsed_ms: u64,
}
