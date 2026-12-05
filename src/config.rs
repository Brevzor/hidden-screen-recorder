use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::hotkeys::Shortcuts;
use crate::{
    i18n::{Language, Message},
    msg,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseSuppressionMethod {
    Speex,
    #[default]
    Rnnoise,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    pub monitor_index: usize,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub show_cursor: bool,
    pub system_audio: bool,
    pub microphone: bool,
    pub microphone_device: Option<String>,
    pub system_volume: f32,
    pub microphone_volume: f32,
    pub microphone_threshold_db: Option<f32>,
    pub microphone_noise_suppression: bool,
    pub microphone_noise_method: NoiseSuppressionMethod,
    pub microphone_suppression_db: i32,
    #[serde(default)]
    pub microphone_filter_defaults_version: u8,
    pub audio_buffer_ms: u32,
    pub audio_device_timestamps: bool,
    pub duration_minutes: u32,
    pub output_dir: PathBuf,
    pub filename_template: String,
    pub hide_window: bool,
    pub show_tray_icon: bool,
    pub logging_enabled: bool,
    pub shortcuts: Shortcuts,
}

impl Default for AppConfig {
    fn default() -> Self {
        let output_dir = directories::UserDirs::new()
            .and_then(|dirs| {
                dirs.video_dir()
                    .map(|path| path.join("hidden-screen-recorder"))
            })
            .unwrap_or_else(|| PathBuf::from("recordings"));

        Self {
            language: None,
            monitor_index: 1,
            fps: 30,
            bitrate_mbps: 12,
            show_cursor: true,
            system_audio: true,
            microphone: false,
            microphone_device: None,
            system_volume: 1.0,
            microphone_volume: 1.0,
            microphone_threshold_db: None,
            microphone_noise_suppression: true,
            microphone_noise_method: NoiseSuppressionMethod::Rnnoise,
            microphone_suppression_db: -30,
            microphone_filter_defaults_version: 1,
            audio_buffer_ms: 250,
            audio_device_timestamps: true,
            duration_minutes: 0,
            output_dir,
            filename_template: crate::filename::DEFAULT_TEMPLATE.to_owned(),
            hide_window: true,
            show_tray_icon: false,
            logging_enabled: false,
            shortcuts: Shortcuts::default(),
        }
    }
}

impl AppConfig {
    pub fn language(&self) -> Language {
        self.language.unwrap_or_else(Language::system)
    }
    fn path() -> Option<PathBuf> {
        ProjectDirs::from("dev", "", "hidden-screen-recorder")
            .map(|dirs| dirs.config_dir().join("settings.json"))
    }

    pub fn load() -> Result<(Self, Option<Message>), Message> {
        let path = Self::path().ok_or(msg!(
            "The settings directory is unavailable",
            "Каталог настроек недоступен"
        ))?;
        let legacy = ProjectDirs::from("dev", "ScreenRecord", "ScreenRecord")
            .map(|dirs| dirs.config_dir().join("settings.json"));
        let source = if path.exists() {
            path
        } else {
            legacy.filter(|p| p.exists()).unwrap_or(path)
        };
        Self::load_from(&source)
    }

    fn load_from(path: &Path) -> Result<(Self, Option<Message>), Message> {
        let json = match fs::read_to_string(path) {
            Ok(json) => json,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok((Self::default(), None));
            }
            Err(error) => {
                return Err(msg!(
                    "Could not read {}: {error}",
                    "Не удалось прочитать {}: {error}",
                    path.display()
                ));
            }
        };
        let mut config: Self = serde_json::from_str(&json).map_err(|error| {
            let backup = path.with_extension(format!(
                "corrupt-{}.json",
                chrono::Local::now().format("%Y%m%d%H%M%S%f")
            ));
            match fs::copy(path, &backup) {
                Ok(_) => msg!(
                    "Invalid settings: {error}. Backup: {}",
                    "Повреждены настройки: {error}. Копия: {}",
                    backup.display()
                ),
                Err(copy_error) => msg!(
                    "Invalid settings: {error}. Backup failed: {copy_error}",
                    "Повреждены настройки: {error}. Не удалось сохранить копию: {copy_error}"
                ),
            }
        })?;
        // Apply the enabled RNNoise default once to existing installations.
        // Subsequent changes made by the user are saved and respected.
        if config.microphone_filter_defaults_version == 0 {
            config.microphone_noise_suppression = true;
            config.microphone_noise_method = NoiseSuppressionMethod::Rnnoise;
            config.microphone_filter_defaults_version = 1;
        }
        let before = serde_json::to_string(&config).map_err(|error| error.to_string())?;
        // Preserve documented advanced values and expose the same ranges in UI.
        config.fps = config.fps.clamp(1, 240);
        config.bitrate_mbps = config.bitrate_mbps.clamp(1, 100);
        config.system_volume = config.system_volume.clamp(0.0, 1.5);
        config.microphone_volume = config.microphone_volume.clamp(0.0, 1.5);
        config.microphone_suppression_db = config.microphone_suppression_db.clamp(-60, 0);
        config.microphone_threshold_db = config
            .microphone_threshold_db
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(-60.0, -10.0));
        config.audio_buffer_ms = config.audio_buffer_ms.clamp(100, 1000);
        config.duration_minutes = config.duration_minutes.min(24 * 60);
        if !config.shortcuts.is_valid() {
            config.shortcuts = Shortcuts::default();
        }
        if config.output_dir.as_os_str().is_empty() {
            config.output_dir = Self::default().output_dir;
        }
        let changed =
            before != serde_json::to_string(&config).map_err(|error| error.to_string())?;
        Ok((
            config,
            changed.then(|| {
                msg!(
                    "Invalid settings were corrected; check your preferences and shortcuts.",
                    "Некорректные настройки исправлены; проверьте значения и сочетания клавиш."
                )
            }),
        ))
    }

    pub fn save(&self) -> Result<(), Message> {
        let path = Self::path().ok_or(msg!(
            "The settings directory is unavailable",
            "Каталог настроек недоступен"
        ))?;
        self.save_to(&path).map_err(|error| {
            msg!(
                "Could not save {}: {error}",
                "Не удалось сохранить {}: {error}",
                path.display()
            )
        })
    }

    fn save_to(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let parent = path.parent().ok_or("Missing settings directory")?;
        fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
        temporary.as_file().sync_all()?;
        temporary.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rnnoise_is_enabled_by_default_and_migrates_existing_settings_once() {
        let defaults = AppConfig::default();
        assert!(defaults.microphone_noise_suppression);
        assert_eq!(
            defaults.microphone_noise_method,
            NoiseSuppressionMethod::Rnnoise
        );
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, r#"{"microphone_noise_suppression":false,"microphone_noise_method":"speex","microphone_volume":0.8}"#).unwrap();
        let (mut config, warning) = AppConfig::load_from(&path).unwrap();
        assert!(warning.is_none());
        assert!(config.microphone_noise_suppression);
        assert_eq!(
            config.microphone_noise_method,
            NoiseSuppressionMethod::Rnnoise
        );
        assert_eq!(config.microphone_volume, 0.8);
        config.microphone_noise_suppression = false;
        config.microphone_noise_method = NoiseSuppressionMethod::Speex;
        config.save_to(&path).unwrap();
        let (loaded, warning) = AppConfig::load_from(&path).unwrap();
        assert!(warning.is_none());
        assert!(
            !loaded.microphone_noise_suppression,
            "an explicit choice after migration must persist"
        );
        assert_eq!(
            loaded.microphone_noise_method,
            NoiseSuppressionMethod::Speex
        );
    }

    #[test]
    fn atomic_save_replaces_existing_valid_settings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, "previous contents").unwrap();
        let config = AppConfig {
            fps: 144,
            duration_minutes: 1000,
            ..Default::default()
        };
        config.save_to(&path).unwrap();
        let (loaded, warning) = AppConfig::load_from(&path).unwrap();
        assert_eq!(loaded.fps, 144);
        assert_eq!(loaded.duration_minutes, 1000);
        assert!(warning.is_none());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn corrupt_settings_are_reported_and_backed_up() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, "{broken").unwrap();
        assert!(
            AppConfig::load_from(&path)
                .unwrap_err()
                .render(Language::Ru)
                .contains("Повреждены настройки")
        );
        let files: Vec<_> = fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(files.len(), 2);
        assert!(
            files
                .iter()
                .all(|file| fs::read_to_string(file).unwrap() == "{broken")
        );
    }

    #[test]
    fn invalid_values_are_corrected_with_a_warning() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, r#"{"fps":0,"bitrate_mbps":300,"microphone_threshold_db":-100,"duration_minutes":99999,"shortcuts":{"stop":{"key":120,"ctrl":true,"alt":false,"shift":false}}}"#).unwrap();
        let (loaded, warning) = AppConfig::load_from(&path).unwrap();
        assert_eq!(loaded.fps, 1);
        assert_eq!(loaded.bitrate_mbps, 100);
        assert_eq!(loaded.microphone_threshold_db, Some(-60.0));
        assert_eq!(loaded.duration_minutes, 1440);
        assert!(loaded.shortcuts.is_valid());
        assert!(warning.is_some());
    }

    #[test]
    fn failed_save_preserves_original_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, "original").unwrap();
        let guard = fs::OpenOptions::new().read(true).open(&path).unwrap();
        assert!(AppConfig::default().save_to(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "original");
        drop(guard);
    }

    #[test]
    fn old_settings_use_defaults_and_disable_logging() {
        let config: AppConfig = serde_json::from_str(r#"{"fps":60,"microphone":true}"#).unwrap();
        assert_eq!(config.fps, 60);
        assert!(config.microphone);
        assert_eq!(config.microphone_threshold_db, None);
        assert!(config.microphone_noise_suppression);
        assert_eq!(
            config.microphone_noise_method,
            NoiseSuppressionMethod::Rnnoise
        );
        assert_eq!(config.microphone_suppression_db, -30);
        assert!(config.hide_window);
        assert!(!config.show_tray_icon);
        assert!(!config.logging_enabled);
        assert_eq!(config.shortcuts, Shortcuts::default());
        assert_eq!(config.language, None);
        assert_eq!(config.language(), Language::system());
    }

    #[test]
    fn new_preferences_survive_serialization() {
        let config = AppConfig {
            hide_window: false,
            show_tray_icon: true,
            logging_enabled: true,
            audio_buffer_ms: 500,
            audio_device_timestamps: false,
            microphone_threshold_db: Some(-38.0),
            microphone_noise_suppression: true,
            microphone_noise_method: NoiseSuppressionMethod::Rnnoise,
            microphone_suppression_db: -42,
            filename_template: "Game_{d}_{t}".to_owned(),
            shortcuts: Shortcuts {
                start: crate::hotkeys::Shortcut {
                    key: 0x52,
                    ctrl: true,
                    alt: false,
                    shift: true,
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let json = serde_json::to_string(&config).unwrap();
        let restored: AppConfig = serde_json::from_str(&json).unwrap();
        assert!(!restored.hide_window);
        assert!(restored.show_tray_icon);
        assert!(restored.logging_enabled);
        assert_eq!(restored.audio_buffer_ms, 500);
        assert!(!restored.audio_device_timestamps);
        assert_eq!(restored.microphone_threshold_db, Some(-38.0));
        assert!(restored.microphone_noise_suppression);
        assert_eq!(
            restored.microphone_noise_method,
            NoiseSuppressionMethod::Rnnoise
        );
        assert_eq!(restored.microphone_suppression_db, -42);
        assert_eq!(restored.filename_template, "Game_{d}_{t}");
        assert_eq!(restored.shortcuts, config.shortcuts);
    }

    #[test]
    fn explicit_language_survives_save_and_overrides_system_default() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        for language in [Language::En, Language::Ru] {
            let config = AppConfig {
                language: Some(language),
                ..Default::default()
            };
            config.save_to(&path).unwrap();
            let (restored, warning) = AppConfig::load_from(&path).unwrap();
            assert_eq!(restored.language, Some(language));
            assert_eq!(restored.language(), language);
            assert!(warning.is_none());
        }
    }
}
