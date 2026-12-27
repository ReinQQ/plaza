use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_repr::{Deserialize_repr, Serialize_repr};
use tempfile::NamedTempFile;
use thiserror::Error;

use crate::{
    api::{BackgroundImage, Reaction},
    credentials::{SystemTokenStore, TokenStore},
};

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("user configuration directory is unavailable")]
    NoConfigDir,
    #[error("volume must be between 0 and 100")]
    InvalidVolume,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Worker(#[from] tokio::task::JoinError),
}

/// Application settings persisted as JSON. The legacy `auth_token` field is
/// deserialized only to migrate older plaintext configs into the OS credential
/// store and is never serialized back to disk. Keep the token out of logs and
/// UI snapshots.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub settings: Settings,
    #[serde(skip_serializing)]
    pub auth_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub language: String,
    pub volume: u8,
    pub low_quality: bool,
    pub taskbar_position: TaskbarPosition,
    pub use_hls: bool,
    pub minimize_to_tray: bool,
    pub background: Background,
    pub background_mode: BackgroundMode,
    pub user_reaction: UserReaction,
    #[serde(rename = "reactionTip")]
    pub reaction_tip: u8,
    #[serde(rename = "latestNewsRead")]
    pub latest_news_read: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "win98".into(),
            language: "en-US".into(),
            volume: 100,
            low_quality: false,
            taskbar_position: TaskbarPosition::Bottom,
            use_hls: true,
            minimize_to_tray: cfg!(windows),
            background: Background::default(),
            background_mode: BackgroundMode::Random,
            user_reaction: UserReaction::default(),
            reaction_tip: 0,
            latest_news_read: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskbarPosition {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize_repr, Deserialize_repr)]
#[repr(u8)]
pub enum BackgroundMode {
    Random = 0,
    Single = 1,
    Color = 2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    pub image: Option<BackgroundImage>,
    pub color: String,
    pub index: usize,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            image: None,
            color: "#008080".into(),
            index: 0,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UserReaction {
    pub rate: Reaction,
    pub song_id: Option<String>,
}

impl Settings {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.volume > 100 {
            return Err(ConfigError::InvalidVolume);
        }
        Ok(())
    }
}

impl Config {
    pub fn path() -> Result<PathBuf, ConfigError> {
        Ok(dirs::config_dir()
            .ok_or(ConfigError::NoConfigDir)?
            .join("nightwave-plaza")
            .join("config.json"))
    }

    pub async fn load() -> Result<Self, ConfigError> {
        tokio::task::spawn_blocking(|| {
            Self::load_with_store(&Self::path()?, &SystemTokenStore::default())
        })
        .await?
    }

    pub async fn save(&self) -> Result<(), ConfigError> {
        let config = self.clone();
        tokio::task::spawn_blocking(move || config.save_to(&Self::path()?)).await?
    }

    fn load_with_store(path: &Path, store: &impl TokenStore) -> Result<Self, ConfigError> {
        let mut config = match fs::read(path) {
            Ok(bytes) => {
                let config: Self = serde_json::from_slice(&bytes)?;
                config.settings.validate()?;
                config
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };

        let legacy_present = config.auth_token.is_some();
        let legacy_token = config
            .auth_token
            .take()
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty());

        match store.load() {
            Ok(Some(stored)) => {
                config.auth_token = Some(stored);
                if legacy_present && let Err(err) = config.save_to(path) {
                    tracing::warn!("Could not strip legacy auth token from config file: {err}");
                }
            }
            Ok(None) => {
                if let Some(token) = legacy_token {
                    match store.save(&token) {
                        Ok(()) => {
                            if let Err(err) = config.save_to(path) {
                                tracing::warn!(
                                    "Migrated token to credential store, but could not rewrite config file: {err}"
                                );
                            }
                        }
                        Err(err) => {
                            tracing::warn!(
                                "Could not migrate legacy auth token to credential store: {err}"
                            );
                        }
                    }
                    config.auth_token = Some(token);
                } else if legacy_present && let Err(err) = config.save_to(path) {
                    tracing::warn!(
                        "Could not strip empty legacy auth token from config file: {err}"
                    );
                }
            }
            Err(err) => {
                tracing::warn!("Could not read auth token from credential store: {err}");
                config.auth_token = legacy_token;
            }
        }

        Ok(config)
    }

    fn save_to(&self, path: &Path) -> Result<(), ConfigError> {
        self.settings.validate()?;
        let dir = path.parent().ok_or(ConfigError::NoConfigDir)?;
        fs::create_dir_all(dir)?;
        // A sibling temporary file keeps the atomic replacement on one filesystem.
        let mut file = NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::credentials::CredentialError;

    #[derive(Default)]
    struct MemoryStore {
        token: RefCell<Option<String>>,
        fail_load: bool,
        fail_save: bool,
    }

    impl TokenStore for MemoryStore {
        fn load(&self) -> Result<Option<String>, CredentialError> {
            if self.fail_load {
                return Err(CredentialError::Os(io::Error::other("load failed")));
            }
            Ok(self.token.borrow().clone())
        }

        fn save(&self, token: &str) -> Result<(), CredentialError> {
            if self.fail_save {
                return Err(CredentialError::Os(io::Error::other("save failed")));
            }
            *self.token.borrow_mut() = Some(token.to_owned());
            Ok(())
        }

        fn delete(&self) -> Result<(), CredentialError> {
            *self.token.borrow_mut() = None;
            Ok(())
        }
    }

    #[test]
    fn config_round_trip_replaces_existing_file_and_never_writes_plaintext_token() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app/config.json");
        let store = MemoryStore::default();
        let mut config = Config::load_with_store(&path, &store).unwrap();
        assert!(config == Config::default());
        config.settings.volume = 37;
        config.settings.theme = "rose".into();
        config.settings.language = "ru-RU".into();
        config.settings.user_reaction = UserReaction {
            rate: Reaction::Star,
            song_id: Some("track".into()),
        };
        config.auth_token = Some("super-secret-session-token".into());
        config.save_to(&path).unwrap();

        let serialized = fs::read_to_string(&path).unwrap();
        assert!(!serialized.contains("auth_token"));
        assert!(!serialized.contains("super-secret-session-token"));

        let reloaded = Config::load_with_store(&path, &store).unwrap();
        assert_eq!(reloaded.settings, config.settings);
        assert_eq!(reloaded.auth_token, None);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn legacy_plaintext_token_migrates_to_secure_store_and_strips_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{"settings":{"volume":55},"auth_token":"legacy-bearer-42"}"#,
        )
        .unwrap();

        let store = MemoryStore::default();
        let loaded = Config::load_with_store(&path, &store).unwrap();
        assert_eq!(loaded.settings.volume, 55);
        assert_eq!(loaded.auth_token.as_deref(), Some("legacy-bearer-42"));
        assert_eq!(store.load().unwrap().as_deref(), Some("legacy-bearer-42"));

        let rewritten = fs::read_to_string(&path).unwrap();
        assert!(!rewritten.contains("auth_token"));
        assert!(!rewritten.contains("legacy-bearer-42"));

        let second_load = Config::load_with_store(&path, &store).unwrap();
        assert_eq!(second_load.settings.volume, 55);
        assert_eq!(second_load.auth_token.as_deref(), Some("legacy-bearer-42"));
    }

    #[test]
    fn existing_secure_token_takes_precedence_and_strips_stale_legacy_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{"settings":{"volume":60},"auth_token":"stale-legacy-token"}"#,
        )
        .unwrap();

        let store = MemoryStore {
            token: RefCell::new(Some("fresh-secure-token".into())),
            ..MemoryStore::default()
        };
        let loaded = Config::load_with_store(&path, &store).unwrap();
        assert_eq!(loaded.auth_token.as_deref(), Some("fresh-secure-token"));
        assert_eq!(store.load().unwrap().as_deref(), Some("fresh-secure-token"));

        let rewritten = fs::read_to_string(&path).unwrap();
        assert!(!rewritten.contains("auth_token"));
        assert!(!rewritten.contains("stale-legacy-token"));
    }

    #[test]
    fn credential_store_failures_are_handled_without_crashing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"settings":{"volume":42}}"#).unwrap();

        let failing_read = MemoryStore {
            fail_load: true,
            ..MemoryStore::default()
        };
        let loaded = Config::load_with_store(&path, &failing_read).unwrap();
        assert_eq!(loaded.settings.volume, 42);
        assert_eq!(loaded.auth_token, None);

        fs::write(
            &path,
            r#"{"settings":{"volume":42},"auth_token":"legacy-keep-on-error"}"#,
        )
        .unwrap();
        let failing_save = MemoryStore {
            fail_save: true,
            ..MemoryStore::default()
        };
        let loaded = Config::load_with_store(&path, &failing_save).unwrap();
        assert_eq!(loaded.auth_token.as_deref(), Some("legacy-keep-on-error"));
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("legacy-keep-on-error")
        );
    }

    #[test]
    fn failed_validation_preserves_previous_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let store = MemoryStore::default();
        fs::write(&path, r#"{"settings":{"volume":42}}"#).unwrap();
        let mut config = Config::load_with_store(&path, &store).unwrap();
        assert!(config.settings.use_hls);
        config.settings.volume = 101;
        assert!(matches!(
            config.save_to(&path),
            Err(ConfigError::InvalidVolume)
        ));
        assert_eq!(
            Config::load_with_store(&path, &store)
                .unwrap()
                .settings
                .volume,
            42
        );
        fs::write(&path, "{").unwrap();
        assert!(matches!(
            Config::load_with_store(&path, &store),
            Err(ConfigError::Json(_))
        ));
    }
}
