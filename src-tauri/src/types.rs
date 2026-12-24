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
    #[serde(rename = "de-en")]
    DeEn,
    Auto,
    De,
    En,
    Ar,
    Cs,
    Da,
    El,
    Es,
    Fi,
    Fr,
    Hi,
    Hu,
    It,
    Ja,
    Ko,
    Nl,
    No,
    Pl,
    Pt,
    Ro,
    Ru,
    Sv,
    Tr,
    Uk,
    Vi,
    Zh,
}

impl DictationLanguage {
    /// ISO 639-1 code of the main language, or `None` for automatic detection.
    pub fn code(self) -> Option<&'static str> {
        Some(match self {
            Self::Auto => return None,
            Self::DeEn | Self::De => "de",
            Self::En => "en",
            Self::Ar => "ar",
            Self::Cs => "cs",
            Self::Da => "da",
            Self::El => "el",
            Self::Es => "es",
            Self::Fi => "fi",
            Self::Fr => "fr",
            Self::Hi => "hi",
            Self::Hu => "hu",
            Self::It => "it",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Nl => "nl",
            Self::No => "no",
            Self::Pl => "pl",
            Self::Pt => "pt",
            Self::Ro => "ro",
            Self::Ru => "ru",
            Self::Sv => "sv",
            Self::Tr => "tr",
            Self::Uk => "uk",
            Self::Vi => "vi",
            Self::Zh => "zh",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SttProvider {
    #[default]
    Local,
    Groq,
    Openrouter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CleanupProvider {
    Local,
    Openrouter,
    #[default]
    Instant,
    /// The user's own signed-in Claude Code CLI.
    Claude,
    /// The user's own signed-in Codex CLI (ChatGPT plan).
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppTone {
    #[default]
    Default,
    Casual,
    Professional,
    Technical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStyleRule {
    pub id: String,
    pub app_pattern: String,
    pub label: String,
    pub tone: AppTone,
    #[serde(default)]
    pub custom_instruction: String,
}

pub fn default_app_style_rules() -> Vec<AppStyleRule> {
    vec![
        AppStyleRule {
            id: "rule-code".to_string(),
            app_pattern: "code,cursor,antigravity,windowsterminal,wt,iterm2,warp,idea,zed"
                .to_string(),
            label: "Code & Terminal".to_string(),
            tone: AppTone::Technical,
            custom_instruction: String::new(),
        },
        AppStyleRule {
            id: "rule-chat".to_string(),
            app_pattern: "slack,discord,whatsapp,telegram,teams,messages".to_string(),
            label: "Chat & Messaging".to_string(),
            tone: AppTone::Casual,
            custom_instruction: String::new(),
        },
        AppStyleRule {
            id: "rule-email".to_string(),
            app_pattern: "outlook,mail,thunderbird,superhuman,notion,word".to_string(),
            label: "E-Mail & Dokumente".to_string(),
            tone: AppTone::Professional,
            custom_instruction: String::new(),
        },
    ]
}

fn default_command_hotkey() -> String {
    "Control+Shift+Space".to_string()
}

fn default_openrouter_model() -> String {
    "mistralai/mistral-5-nano".to_string()
}

pub fn default_groq_stt_model() -> String {
    "whisper-large-v3-turbo".to_string()
}

pub fn default_openrouter_stt_model() -> String {
    "mistralai/voxtral-mini-transcribe-3-1".to_string()
}

fn default_summary_openrouter_model() -> String {
    "mistralai/mistral-5-flash".to_string()
}

fn default_claude_model() -> String {
    "haiku".to_string()
}

fn default_summary_claude_model() -> String {
    "sonnet".to_string()
}

fn default_paste_last_hotkey() -> String {
    "Alt+Shift+Z".to_string()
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
    #[serde(default = "default_groq_stt_model")]
    pub groq_stt_model: String,
    #[serde(default = "default_idle_unload_minutes")]
    pub idle_unload_minutes: u32,
    #[serde(default = "default_true")]
    pub streaming_enabled: bool,
    #[serde(default = "default_true")]
    pub sound_feedback: bool,
    #[serde(default = "default_command_hotkey")]
    pub command_hotkey: String,
    #[serde(default = "default_true")]
    pub command_mode_enabled: bool,
    #[serde(default)]
    pub whisper_mode: bool,
    #[serde(default = "default_true")]
    pub app_aware_styles: bool,
    #[serde(default = "default_app_style_rules")]
    pub app_style_rules: Vec<AppStyleRule>,
    #[serde(default = "default_openrouter_stt_model")]
    pub openrouter_stt_model: String,
    /// Only use OpenRouter hosts that neither store nor train on the data.
    #[serde(default = "default_true")]
    pub openrouter_private: bool,
    #[serde(default = "default_claude_model")]
    pub claude_model: String,
    /// Empty means the default model of the Codex CLI.
    #[serde(default)]
    pub codex_model: String,
    #[serde(default)]
    pub summary_provider: CleanupProvider,
    #[serde(default = "default_summary_openrouter_model")]
    pub summary_openrouter_model: String,
    #[serde(default = "default_summary_claude_model")]
    pub summary_claude_model: String,
    /// Keep the small bar on screen while nothing is being dictated.
    #[serde(default = "default_true")]
    pub pill_always_visible: bool,
    /// Where the user dragged the bar to: centre x and bottom y as a share of the work area.
    #[serde(default)]
    pub pill_position: Option<(f64, f64)>,
    #[serde(default = "default_paste_last_hotkey")]
    pub paste_last_hotkey: String,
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
            language: DictationLanguage::DeEn,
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
            groq_stt_model: default_groq_stt_model(),
            idle_unload_minutes: default_idle_unload_minutes(),
            streaming_enabled: true,
            sound_feedback: true,
            command_hotkey: default_command_hotkey(),
            command_mode_enabled: true,
            whisper_mode: false,
            app_aware_styles: true,
            app_style_rules: default_app_style_rules(),
            openrouter_stt_model: default_openrouter_stt_model(),
            openrouter_private: true,
            claude_model: default_claude_model(),
            codex_model: String::new(),
            summary_provider: CleanupProvider::Instant,
            summary_openrouter_model: default_summary_openrouter_model(),
            summary_claude_model: default_summary_claude_model(),
            pill_always_visible: true,
            pill_position: None,
            paste_last_hotkey: default_paste_last_hotkey(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    Stt,
    Llm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelRuntime {
    Whisper,
    LlamaAsr,
    Llama,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub kind: ModelKind,
    pub runtime: ModelRuntime,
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
    #[serde(default)]
    pub active_app: Option<String>,
    #[serde(default)]
    pub applied_tone: AppTone,
    #[serde(default)]
    pub is_command_mode: bool,
    #[serde(default)]
    pub wpm: u32,
    /// Why the configured text model was not used for this entry, if it was not.
    #[serde(default)]
    pub note: Option<String>,
    /// How long the microphone took to deliver sound after the key was pressed.
    #[serde(default)]
    pub mic_ready_ms: u64,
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
    /// Neutral information, for example that a recording was discarded.
    Notice,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PillMode {
    #[default]
    Dictation,
    Command,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PillPayload {
    pub status: PillStatus,
    pub message: String,
    pub elapsed_ms: u64,
    pub cleanup_level: CleanupLevel,
    pub hotkey: String,
    #[serde(default)]
    pub mode: PillMode,
    #[serde(default)]
    pub hands_free: bool,
    /// The button that goes with the message.
    #[serde(default)]
    pub action: Option<PillAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PillAction {
    /// Copy the text that could not be pasted.
    Copy,
    /// Transcribe the kept recording again.
    Retry,
    /// Take back the cancellation.
    Undo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevelPayload {
    /// Perceptually mapped, smoothed speech level in `0.0..=1.0` (kept equal to `level` for backward compatibility).
    pub rms: f32,
    /// Primary perceptual speech level in `0.0..=1.0`.
    pub level: f32,
    /// Fast-attack transient/syllable peak envelope in `0.0..=1.0`.
    pub peak: f32,
    /// 9 normalized voice-band levels in `0.0..=1.0` (130 Hz – 3800 Hz, low to high).
    pub bands: Vec<f32>,
    /// 18 backward-compatible center-weighted waveform bars in `0.0..=1.0`.
    pub bars: Vec<f32>,
    pub elapsed_ms: u64,
}
