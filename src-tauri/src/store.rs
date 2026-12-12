use crate::hardware::detect_hardware;
use crate::types::{DictationEntry, DictionaryTerm, OndaConfig, SnippetItem};
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use uuid::Uuid;

pub struct AppStore {
    data_dir: PathBuf,
    pub config: RwLock<OndaConfig>,
    pub history: RwLock<Vec<DictationEntry>>,
    pub dictionary: RwLock<Vec<DictionaryTerm>>,
    pub snippets: RwLock<Vec<SnippetItem>>,
}

impl AppStore {
    pub fn load(data_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&data_dir);

        let config_path = data_dir.join("config.json");
        let config: OndaConfig = if config_path.exists() {
            read_json(&config_path).unwrap_or_else(Self::default_config_for_hw)
        } else {
            let cfg = Self::default_config_for_hw();
            let _ = write_json(&config_path, &cfg);
            cfg
        };

        let history: Vec<DictationEntry> =
            read_json(&data_dir.join("history.json")).unwrap_or_default();

        let dictionary_path = data_dir.join("dictionary.json");
        let dictionary: Vec<DictionaryTerm> = if dictionary_path.exists() {
            read_json(&dictionary_path).unwrap_or_default()
        } else {
            let seed = vec![
                DictionaryTerm {
                    id: Uuid::new_v4().to_string(),
                    term: "Onda".to_string(),
                    hint: "Name dieser App".to_string(),
                    created_at: Utc::now().to_rfc3339(),
                },
                DictionaryTerm {
                    id: Uuid::new_v4().to_string(),
                    term: "Tauri".to_string(),
                    hint: "Rust Desktop-Framework".to_string(),
                    created_at: Utc::now().to_rfc3339(),
                },
            ];
            let _ = write_json(&dictionary_path, &seed);
            seed
        };

        let snippets_path = data_dir.join("snippets.json");
        let snippets: Vec<SnippetItem> = if snippets_path.exists() {
            read_json(&snippets_path).unwrap_or_default()
        } else {
            let seed = vec![SnippetItem {
                id: Uuid::new_v4().to_string(),
                trigger: "meine signatur".to_string(),
                replacement: "Viele Grüße,\nCedric".to_string(),
                created_at: Utc::now().to_rfc3339(),
            }];
            let _ = write_json(&snippets_path, &seed);
            seed
        };

        Self {
            data_dir,
            config: RwLock::new(config),
            history: RwLock::new(history),
            dictionary: RwLock::new(dictionary),
            snippets: RwLock::new(snippets),
        }
    }

    fn default_config_for_hw() -> OndaConfig {
        let hw = detect_hardware();
        let mut cfg = OndaConfig::default();
        cfg.gpu_backend = hw.recommended_backend;
        cfg.selected_stt_model = hw.recommended_stt_model;
        cfg.selected_llm_model = hw.recommended_llm_model;
        cfg
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn get_config(&self) -> OndaConfig {
        self.config.read().unwrap().clone()
    }

    pub fn save_config(&self, cfg: OndaConfig) -> Result<(), String> {
        *self.config.write().unwrap() = cfg.clone();
        write_json(&self.data_dir.join("config.json"), &cfg)
    }

    pub fn get_history(&self) -> Vec<DictationEntry> {
        self.history.read().unwrap().clone()
    }

    pub fn push_history(&self, entry: DictationEntry) -> Result<(), String> {
        let mut guard = self.history.write().unwrap();
        guard.insert(0, entry);
        if guard.len() > 250 {
            guard.truncate(250);
        }
        write_json(&self.data_dir.join("history.json"), &*guard)
    }

    pub fn toggle_history_revert(&self, id: &str) -> Result<Option<DictationEntry>, String> {
        let mut guard = self.history.write().unwrap();
        let mut updated = None;
        for item in guard.iter_mut() {
            if item.id == id {
                item.reverted_to_raw = !item.reverted_to_raw;
                item.applied_text = if item.reverted_to_raw {
                    item.raw_text.clone()
                } else {
                    item.cleaned_text.clone()
                };
                updated = Some(item.clone());
                break;
            }
        }
        write_json(&self.data_dir.join("history.json"), &*guard)?;
        Ok(updated)
    }

    pub fn delete_history_entry(&self, id: &str) -> Result<(), String> {
        let mut guard = self.history.write().unwrap();
        guard.retain(|e| e.id != id);
        write_json(&self.data_dir.join("history.json"), &*guard)
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let mut guard = self.history.write().unwrap();
        guard.clear();
        write_json(&self.data_dir.join("history.json"), &*guard)
    }

    pub fn get_dictionary(&self) -> Vec<DictionaryTerm> {
        self.dictionary.read().unwrap().clone()
    }

    pub fn add_dictionary_term(&self, term: String, hint: String) -> Result<DictionaryTerm, String> {
        let entry = DictionaryTerm {
            id: Uuid::new_v4().to_string(),
            term: term.trim().to_string(),
            hint: hint.trim().to_string(),
            created_at: Utc::now().to_rfc3339(),
        };
        let mut guard = self.dictionary.write().unwrap();
        guard.insert(0, entry.clone());
        write_json(&self.data_dir.join("dictionary.json"), &*guard)?;
        Ok(entry)
    }

    pub fn delete_dictionary_term(&self, id: &str) -> Result<(), String> {
        let mut guard = self.dictionary.write().unwrap();
        guard.retain(|t| t.id != id);
        write_json(&self.data_dir.join("dictionary.json"), &*guard)
    }

    pub fn get_snippets(&self) -> Vec<SnippetItem> {
        self.snippets.read().unwrap().clone()
    }

    pub fn add_snippet(&self, trigger: String, replacement: String) -> Result<SnippetItem, String> {
        let item = SnippetItem {
            id: Uuid::new_v4().to_string(),
            trigger: trigger.trim().to_string(),
            replacement,
            created_at: Utc::now().to_rfc3339(),
        };
        let mut guard = self.snippets.write().unwrap();
        guard.insert(0, item.clone());
        write_json(&self.data_dir.join("snippets.json"), &*guard)?;
        Ok(item)
    }

    pub fn delete_snippet(&self, id: &str) -> Result<(), String> {
        let mut guard = self.snippets.write().unwrap();
        guard.retain(|s| s.id != id);
        write_json(&self.data_dir.join("snippets.json"), &*guard)
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_json<T: serde::Serialize>(path: &Path, val: &T) -> Result<(), String> {
    let serialized = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    std::fs::write(path, serialized).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AppTone, DictationLanguage};

    #[test]
    fn app_store_loads_legacy_config_and_history_with_v020_defaults() {
        let dir = std::env::temp_dir().join(format!("onda-store-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let legacy_config = r#"{
            "onboardingCompleted": true,
            "hotkey": "Alt+Space",
            "hotkeyMode": "smart",
            "language": "auto",
            "cleanupLevel": "light",
            "selectedSttModel": "whisper-large-v3-turbo-q5_0",
            "selectedLlmModel": "qwen3-4b-q4_k_m",
            "enableAiCleanup": true,
            "gpuBackend": "vulkan",
            "microphoneName": null,
            "autoPaste": true,
            "restoreClipboard": true,
            "showPill": true,
            "launchAtLogin": false,
            "theme": "dark"
        }"#;
        std::fs::write(dir.join("config.json"), legacy_config).unwrap();

        let legacy_history = r#"[{
            "id": "entry-1",
            "createdAt": "2026-01-01T00:00:00Z",
            "rawText": "test",
            "cleanedText": "Test.",
            "appliedText": "Test.",
            "cleanupLevel": "light",
            "language": "de",
            "durationMs": 1500,
            "sttMs": 120,
            "llmMs": 0,
            "totalMs": 120,
            "sttModel": "whisper-large-v3-turbo-q5_0",
            "llmModel": null,
            "usedAiCleanup": false,
            "revertedToRaw": false,
            "isSandbox": false
        }]"#;
        std::fs::write(dir.join("history.json"), legacy_history).unwrap();

        let store = AppStore::load(dir.clone());
        let cfg = store.get_config();
        assert_eq!(cfg.hotkey, "Alt+Space");
        assert_eq!(cfg.command_hotkey, "Control+Shift+Space");
        assert!(cfg.command_mode_enabled);
        assert!(!cfg.whisper_mode);
        assert!(cfg.app_aware_styles);
        assert_eq!(cfg.app_style_rules.len(), 3);
        assert_eq!(cfg.app_style_rules[0].tone, AppTone::Technical);
        assert_eq!(cfg.app_style_rules[1].tone, AppTone::Casual);
        assert_eq!(cfg.app_style_rules[2].tone, AppTone::Professional);
        assert_eq!(cfg.language, DictationLanguage::Auto);
        assert_eq!(cfg.groq_stt_model, "whisper-large-v3-turbo");

        let hist = store.get_history();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].active_app, None);
        assert_eq!(hist[0].applied_tone, AppTone::Default);
        assert!(!hist[0].is_command_mode);
        assert_eq!(hist[0].wpm, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_store_loads_de_en_and_defaults_missing_groq_stt_model() {
        let dir = std::env::temp_dir().join(format!("onda-store-deen-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let de_en_config = r#"{
            "onboardingCompleted": true,
            "hotkey": "Alt+Space",
            "hotkeyMode": "smart",
            "language": "de-en",
            "cleanupLevel": "light",
            "selectedSttModel": "whisper-large-v3-q5_0",
            "selectedLlmModel": "qwen3-4b-q4_k_m",
            "enableAiCleanup": true,
            "gpuBackend": "cuda",
            "microphoneName": null,
            "autoPaste": true,
            "restoreClipboard": true,
            "showPill": true,
            "launchAtLogin": false,
            "theme": "dark"
        }"#;
        std::fs::write(dir.join("config.json"), de_en_config).unwrap();

        let store = AppStore::load(dir.clone());
        let cfg = store.get_config();
        assert_eq!(cfg.language, DictationLanguage::DeEn);
        assert_eq!(cfg.selected_stt_model, "whisper-large-v3-q5_0");
        assert_eq!(cfg.groq_stt_model, "whisper-large-v3-turbo");

        // Fresh install defaults to Denglisch (de-en) and whisper-large-v3-turbo
        let fresh_dir =
            std::env::temp_dir().join(format!("onda-store-fresh-test-{}", Uuid::new_v4()));
        let fresh_store = AppStore::load(fresh_dir.clone());
        let fresh_cfg = fresh_store.get_config();
        assert_eq!(fresh_cfg.language, DictationLanguage::DeEn);
        assert_eq!(fresh_cfg.groq_stt_model, "whisper-large-v3-turbo");

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&fresh_dir);
    }
}
