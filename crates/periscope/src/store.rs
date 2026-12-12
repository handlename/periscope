use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use periscope_core::knowledge::KnowledgeState;
use periscope_core::pr::PrKey;
use periscope_core::record::PrRecord;
use periscope_core::settings::Settings;
use periscope_core::usage::Quota;
use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// PR records, logs and worktrees under a data directory, by default
/// `~/Library/Application Support/periscope`, and the files the user may edit
/// (`settings.json`, `keymap.json`) under a config directory, by default
/// `~/.config/periscope`. Only `AppState` writes through it.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
    config: PathBuf,
}

impl Store {
    /// One directory for both data and config, as tests use.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        Self {
            config: dir.clone(),
            dir,
        }
    }

    pub fn with_config(dir: impl Into<PathBuf>, config: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            config: config.into(),
        }
    }

    pub fn default_dir() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("periscope"))
    }

    /// `$XDG_CONFIG_HOME/periscope`, or `~/.config/periscope`.
    pub fn default_config_dir() -> Option<PathBuf> {
        config_dir_from(std::env::var_os("XDG_CONFIG_HOME"), dirs::home_dir())
    }

    /// Copies a settings file an older version kept in the data directory to
    /// the config directory, once. The old file stays where it was.
    pub fn migrate_settings(&self) -> Result<bool, StoreError> {
        let old = self.dir.join("settings.json");
        let new = self.settings_path();
        if old == new || new.exists() || !old.exists() {
            return Ok(false);
        }
        let io = |source| StoreError::Io {
            path: new.clone(),
            source,
        };
        fs::create_dir_all(&self.config).map_err(io)?;
        fs::copy(&old, &new).map_err(io)?;
        Ok(true)
    }

    pub fn keymap_path(&self) -> PathBuf {
        self.config.join("keymap.json")
    }

    /// A missing file gives the defaults; a broken one is an error, and the caller
    /// starts with the defaults and shows it.
    pub fn load_settings(&self) -> Result<Settings, StoreError> {
        let path = self.settings_path();
        if !path.exists() {
            return Ok(Settings::default());
        }
        read_json(&path)
    }

    /// The text of keymap.json, if there is one.
    pub fn load_keymap(&self) -> Result<Option<String>, StoreError> {
        let path = self.keymap_path();
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    /// Replaces keymap.json with `text`, as the keybinding editor saves it.
    pub fn save_keymap(&self, text: &str) -> Result<(), StoreError> {
        write_atomic(&self.keymap_path(), text.as_bytes())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StoreError> {
        write_json(&self.settings_path(), settings)
    }

    /// Loads every readable record; unreadable ones are returned as errors.
    pub fn load_records(&self) -> (HashMap<PrKey, PrRecord>, Vec<StoreError>) {
        let dir = self.records_dir();
        let mut records = HashMap::new();
        let mut errors = Vec::new();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (records, errors),
            Err(source) => {
                errors.push(StoreError::Io { path: dir, source });
                return (records, errors);
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(key) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(PrKey::from_file_stem)
            else {
                continue;
            };
            match read_json(&path) {
                Ok(record) => {
                    records.insert(key, record);
                }
                Err(e) => errors.push(e),
            }
        }
        (records, errors)
    }

    /// The plan usage last reported by Claude Code; nothing known yet when the
    /// file is missing or unreadable.
    pub fn load_quota(&self) -> Quota {
        read_json(&self.dir.join("usage.json")).unwrap_or_default()
    }

    pub fn save_quota(&self, quota: &Quota) -> Result<(), StoreError> {
        write_json(&self.dir.join("usage.json"), quota)
    }

    pub fn save_record(&self, key: &PrKey, record: &PrRecord) -> Result<(), StoreError> {
        write_json(&self.record_path(key), record)
    }

    /// The knowledge profile, a Markdown file the user may edit; empty when
    /// there is none yet.
    pub fn knowledge_path(&self) -> PathBuf {
        self.config.join("knowledge.md")
    }

    pub fn load_knowledge(&self) -> Result<String, StoreError> {
        let path = self.knowledge_path();
        match fs::read_to_string(&path) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    pub fn save_knowledge(&self, profile: &str) -> Result<(), StoreError> {
        write_atomic(&self.knowledge_path(), profile.as_bytes())
    }

    /// Which questions the profile has read; nothing yet when the file is
    /// missing or unreadable.
    pub fn load_knowledge_state(&self) -> KnowledgeState {
        read_json(&self.dir.join("knowledge.json")).unwrap_or_default()
    }

    pub fn save_knowledge_state(&self, state: &KnowledgeState) -> Result<(), StoreError> {
        write_json(&self.dir.join("knowledge.json"), state)
    }

    /// An empty directory for profile runs to start in, created on demand.
    pub fn knowledge_work_dir(&self) -> Result<PathBuf, StoreError> {
        let dir = self.dir.join("knowledge");
        fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;
        Ok(dir)
    }

    /// A new log for a profile run.
    pub fn new_knowledge_log_path(&self) -> PathBuf {
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        self.dir
            .join("logs")
            .join("knowledge")
            .join(format!("{millis}-profile.log"))
    }

    pub fn worktree_path(&self, key: &PrKey) -> PathBuf {
        self.dir
            .join("worktrees")
            .join(&key.owner)
            .join(&key.repo)
            .join(key.number.to_string())
    }

    /// A new log for a Claude Code session of `key`; `kind` is `review` or
    /// `ask-{question id}`.
    pub fn new_log_path(&self, key: &PrKey, kind: &str) -> PathBuf {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        self.logs_dir(key).join(format!("{secs}-{kind}.log"))
    }

    /// The newest session log of `key`.
    pub fn latest_log(&self, key: &PrKey) -> Option<PathBuf> {
        self.latest_log_of(key, "")
    }

    /// The newest session log of `key` whose kind ends with `kind`, as
    /// `new_log_path` named it.
    pub fn latest_log_of(&self, key: &PrKey, kind: &str) -> Option<PathBuf> {
        let suffix = format!("{kind}.log");
        fs::read_dir(self.logs_dir(key))
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "log")
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.ends_with(&suffix))
            })
            .max_by_key(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.split('-').next())
                    .and_then(|n| n.parse::<u128>().ok())
            })
    }

    fn logs_dir(&self, key: &PrKey) -> PathBuf {
        self.dir.join("logs").join(key.file_stem())
    }

    pub fn settings_path(&self) -> PathBuf {
        self.config.join("settings.json")
    }

    fn records_dir(&self) -> PathBuf {
        self.dir.join("prs")
    }

    fn record_path(&self, key: &PrKey) -> PathBuf {
        self.records_dir().join(format!("{}.json", key.file_stem()))
    }
}

fn config_dir_from(xdg: Option<std::ffi::OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    match xdg.filter(|x| Path::new(x).is_absolute()) {
        Some(x) => Some(PathBuf::from(x).join("periscope")),
        None => home.map(|h| h.join(".config").join("periscope")),
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, StoreError> {
    let bytes = fs::read(path).map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| StoreError::Json {
        path: path.to_path_buf(),
        source,
    })
}

/// Writes a sibling `*.tmp`, syncs it, then renames it over the target, so a crash
/// leaves either the old file or the new one. Leftover `*.tmp` files are never read.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|source| StoreError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    write_atomic(path, &bytes)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let io = |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    // Unique per write: two saves of the same file must not rename each other's
    // temporary file away.
    static NEXT_TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT_TMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(format!(".{}.{n}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp_name);
    let mut file = fs::File::create(&tmp).map_err(io)?;
    file.write_all(bytes).map_err(io)?;
    file.sync_all().map_err(io)?;
    fs::rename(&tmp, path).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use periscope_core::settings::Locale;

    #[test]
    fn config_dir_follows_xdg() {
        let home = Some(PathBuf::from("/Users/u"));
        assert_eq!(
            config_dir_from(Some("/x".into()), home.clone()),
            Some(PathBuf::from("/x/periscope"))
        );
        assert_eq!(
            config_dir_from(Some("relative".into()), home.clone()),
            Some(PathBuf::from("/Users/u/.config/periscope"))
        );
        assert_eq!(
            config_dir_from(None, home),
            Some(PathBuf::from("/Users/u/.config/periscope"))
        );
    }

    #[test]
    fn knowledge_lives_in_config_and_its_state_in_data() {
        let data = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        let store = Store::with_config(data.path(), config.path());
        assert_eq!(store.load_knowledge().unwrap(), "");
        assert_eq!(store.load_knowledge_state(), KnowledgeState::default());
        store.save_knowledge("## Familiar\n- Rust\n").unwrap();
        assert_eq!(
            fs::read_to_string(config.path().join("knowledge.md")).unwrap(),
            "## Familiar\n- Rust\n"
        );
        let state = KnowledgeState {
            updated_through: Some("2026-12-01T00:00:00Z".into()),
        };
        store.save_knowledge_state(&state).unwrap();
        assert_eq!(store.load_knowledge_state(), state);
        assert!(data.path().join("knowledge.json").exists());
        let work = store.knowledge_work_dir().unwrap();
        assert!(work.is_dir() && work.starts_with(data.path()));
    }

    #[test]
    fn settings_move_to_the_config_dir_once() {
        let data = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        let store = Store::with_config(data.path(), config.path().join("periscope"));
        assert!(!store.migrate_settings().unwrap(), "nothing to move");

        let mut old = Settings::default();
        old.query = "is:open author:@me".into();
        Store::new(data.path()).save_settings(&old).unwrap();
        assert!(store.migrate_settings().unwrap());
        assert_eq!(store.load_settings().unwrap(), old);
        assert!(
            data.path().join("settings.json").exists(),
            "the old file stays"
        );

        let mut newer = old.clone();
        newer.query = "is:open".into();
        store.save_settings(&newer).unwrap();
        assert!(!store.migrate_settings().unwrap());
        assert_eq!(store.load_settings().unwrap(), newer);
    }

    #[test]
    fn latest_log_is_the_newest() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let key = PrKey::new("acme", "app", 1);
        assert_eq!(store.latest_log(&key), None);
        let logs = dir.path().join("logs/acme__app__1");
        fs::create_dir_all(&logs).unwrap();
        for name in [
            "900-review.log",
            "1000-ask-1.log",
            "1100-ask-11.log",
            "99-review.log",
        ] {
            fs::write(logs.join(name), "").unwrap();
        }
        assert_eq!(store.latest_log(&key), Some(logs.join("1100-ask-11.log")));
        assert_eq!(
            store.latest_log_of(&key, "-review"),
            Some(logs.join("900-review.log"))
        );
        assert_eq!(
            store.latest_log_of(&key, "-ask-1"),
            Some(logs.join("1000-ask-1.log"))
        );
        assert_eq!(store.latest_log_of(&key, "-ask-2"), None);
        assert!(store.new_log_path(&key, "review").starts_with(&logs));
    }

    #[test]
    fn concurrent_saves_do_not_share_a_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..50 {
                        store.save_settings(&Settings::default()).unwrap();
                    }
                });
            }
        });
        assert_eq!(store.load_settings().unwrap(), Settings::default());
    }

    #[test]
    fn save_load_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        assert_eq!(store.load_settings().unwrap(), Settings::default());

        let mut settings = Settings::default();
        settings.query = "is:open author:@me".into();
        settings.locale = Locale::Ja;
        settings.set_poll_interval_secs(120);
        store.save_settings(&settings).unwrap();
        assert_eq!(store.load_settings().unwrap(), settings);

        let key = PrKey::new("acme", "app", 3);
        let record = PrRecord {
            session_id: Some("s1".into()),
            worktree_present: true,
            ..PrRecord::default()
        };
        store.save_record(&key, &record).unwrap();
        let (records, errors) = store.load_records();
        assert!(errors.is_empty());
        assert_eq!(records.get(&key), Some(&record));

        let leftovers: Vec<_> = fs::read_dir(dir.path().join("prs"))
            .unwrap()
            .flatten()
            .filter(|e| e.path().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn ignores_leftover_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let key = PrKey::new("acme", "app", 1);
        store.save_record(&key, &PrRecord::default()).unwrap();
        let prs = dir.path().join("prs");
        fs::write(prs.join("acme__app__2.json.tmp"), "{ half written").unwrap();
        fs::write(dir.path().join("settings.json.tmp"), "{").unwrap();

        let (records, errors) = store.load_records();
        assert!(errors.is_empty());
        assert_eq!(records.len(), 1);
        assert!(store.load_settings().is_ok());
    }

    #[test]
    fn broken_files_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        fs::create_dir_all(dir.path().join("prs")).unwrap();
        fs::write(dir.path().join("prs/acme__app__1.json"), "not json").unwrap();
        fs::write(dir.path().join("settings.json"), "not json").unwrap();
        let (records, errors) = store.load_records();
        assert!(records.is_empty());
        assert_eq!(errors.len(), 1);
        assert!(matches!(
            store.load_settings(),
            Err(StoreError::Json { .. })
        ));
    }

    #[test]
    fn worktree_path_layout() {
        let store = Store::new("/data");
        assert_eq!(
            store.worktree_path(&PrKey::new("acme", "app", 9)),
            PathBuf::from("/data/worktrees/acme/app/9")
        );
    }
}
