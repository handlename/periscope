use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::pr::PrKey;

pub const DEFAULT_POLL_INTERVAL_SECS: u64 = 300;
pub const MIN_POLL_INTERVAL_SECS: u64 = 60;

/// App settings. The PAT is kept in the Keychain, never here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub query: String,
    pub prompt: String,
    #[serde(deserialize_with = "clamped_poll_interval")]
    poll_interval_secs: u64,
    pub repos: Vec<RepoSetting>,
    pub locale: Locale,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            query: "is:open review-requested:@me".into(),
            prompt: String::new(),
            poll_interval_secs: DEFAULT_POLL_INTERVAL_SECS,
            repos: Vec::new(),
            locale: Locale::En,
        }
    }
}

impl Settings {
    pub fn poll_interval_secs(&self) -> u64 {
        self.poll_interval_secs
    }

    /// Values under the minimum are raised to it.
    pub fn set_poll_interval_secs(&mut self, secs: u64) {
        self.poll_interval_secs = secs.max(MIN_POLL_INTERVAL_SECS);
    }

    pub fn clone_path(&self, key: &PrKey) -> Option<&Path> {
        let full = key.repo_full_name();
        self.repos
            .iter()
            .find(|r| r.repo.eq_ignore_ascii_case(&full))
            .map(|r| r.clone_path.as_path())
    }
}

fn clamped_poll_interval<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    Ok(u64::deserialize(d)?.max(MIN_POLL_INTERVAL_SECS))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoSetting {
    /// `owner/repo`
    pub repo: String,
    pub clone_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    #[default]
    En,
    Ja,
}

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Ja => "ja",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut s = Settings {
            query: "is:open author:@me".into(),
            prompt: "Review carefully.".into(),
            repos: vec![RepoSetting {
                repo: "acme/app".into(),
                clone_path: "/src/app".into(),
            }],
            locale: Locale::Ja,
            ..Settings::default()
        };
        s.set_poll_interval_secs(120);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
    }

    #[test]
    fn poll_interval_clamped() {
        let s: Settings = serde_json::from_str(r#"{"poll_interval_secs": 10}"#).unwrap();
        assert_eq!(s.poll_interval_secs(), MIN_POLL_INTERVAL_SECS);
        let mut s = Settings::default();
        s.set_poll_interval_secs(0);
        assert_eq!(s.poll_interval_secs(), MIN_POLL_INTERVAL_SECS);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn clone_path_matches_repo_case_insensitively() {
        let s = Settings {
            repos: vec![RepoSetting {
                repo: "Acme/App".into(),
                clone_path: "/src/app".into(),
            }],
            ..Settings::default()
        };
        assert_eq!(
            s.clone_path(&PrKey::new("acme", "app", 1)),
            Some(Path::new("/src/app"))
        );
        assert_eq!(s.clone_path(&PrKey::new("acme", "other", 1)), None);
    }
}
