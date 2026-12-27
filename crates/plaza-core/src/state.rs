use std::sync::Arc;

use arc_swap::ArcSwap;

use crate::{
    api::{Status, User},
    config::{ConfigError, Settings},
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Track, listeners, reactions and timing from the same status update.
    pub now_playing: Option<Status>,
    /// None until the server confirms the session.
    pub user: Option<User>,
    pub settings: Settings,
}

impl Snapshot {
    pub fn is_authenticated(&self) -> bool {
        self.user.is_some()
    }
}

/// A single state owner publishes complete generations. UI readers retain
/// one snapshot per frame and pass references to it to child components.
#[derive(Default)]
pub struct AppState {
    current: ArcSwap<Snapshot>,
}

impl AppState {
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.current.load_full()
    }

    /// Replaces all fields at once. Serialize read-modify-write operations
    /// in the state owner so competing updates do not overwrite each other.
    pub fn publish(&self, next: Snapshot) -> Result<(), ConfigError> {
        next.settings.validate()?;
        self.current.store(Arc::new(next));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn generation(id: &str, listeners: u64, volume: u8) -> Snapshot {
        let status = serde_json::from_value(json!({
            "song": {"id": id, "artist":"A", "title":"T", "length":180},
            "listeners":listeners, "reactions":0, "updated_at":100, "position":5
        }))
        .unwrap();
        Snapshot {
            now_playing: Some(status),
            settings: Settings {
                volume,
                ..Settings::default()
            },
            user: None,
        }
    }

    #[test]
    fn one_load_keeps_track_listeners_auth_and_settings_together() {
        let state = AppState::default();
        let first = generation("a", 12, 45);
        let mut second = generation("b", 20, 90);
        second.user = Some(User {
            id: 1,
            username: "test".into(),
            email: "u@example.org".into(),
            created_at: 1,
        });
        state.publish(first.clone()).unwrap();
        let frame = state.snapshot();
        std::thread::scope(|scope| {
            scope.spawn(|| state.publish(second.clone()).unwrap());
        });
        let next = state.snapshot();
        assert_eq!(*frame, first);
        assert!(!frame.is_authenticated());
        assert_eq!(*next, second);
        assert!(next.is_authenticated());
        assert!(state.publish(generation("c", 30, 101)).is_err());
        assert!(Arc::ptr_eq(&next, &state.snapshot()));
    }
}
