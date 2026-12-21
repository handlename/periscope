//! The imperative shell of periscope: GPUI views and all I/O.

pub mod app_state;
pub mod claude;
#[cfg(all(feature = "dev-mcp", debug_assertions))]
pub mod dev_mcp;
#[cfg(target_os = "macos")]
pub mod dock_icon;
pub mod env;
pub mod git;
pub mod github;
pub mod icons;
pub mod images;
pub mod keychain;
pub mod keymap;
pub mod poller;
#[cfg(debug_assertions)]
pub mod preview;
pub mod process;
pub mod store;
pub mod theme;
pub mod ui;

rust_i18n::i18n!("locales", fallback = "en");

/// The message `key` for a count `n`: `key.one` when `n` is 1 and
/// `key.other` otherwise, so English says "1 file" and "2 files".
pub fn counted(key: &str, n: usize) -> String {
    let form = if n == 1 { "one" } else { "other" };
    rust_i18n::t!(format!("{key}.{form}"), n = n).to_string()
}

#[cfg(test)]
mod tests {
    /// Every key the sources pass to `t!` is in each locale file, so the UI never
    /// shows a raw key.
    #[test]
    fn every_ui_key_is_translated() {
        let mut missing = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for (i, _) in text.match_indices("t!(\"") {
                    if text[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = &text[i + 4..];
                    let key = &rest[..rest.find('"').unwrap()];
                    for locale in ["en", "ja"] {
                        if crate::_rust_i18n_try_translate(locale, key).is_none() {
                            missing.push(format!("{locale}: {key}"));
                        }
                    }
                }
                for (i, _) in text.match_indices("counted(\"") {
                    let rest = &text[i + 9..];
                    let key = &rest[..rest.find('"').unwrap()];
                    for locale in ["en", "ja"] {
                        for form in ["one", "other"] {
                            let key = format!("{key}.{form}");
                            if crate::_rust_i18n_try_translate(locale, &key).is_none() {
                                missing.push(format!("{locale}: {key}"));
                            }
                        }
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{missing:#?}");
    }
}
