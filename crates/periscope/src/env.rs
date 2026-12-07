use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use periscope_core::bin_path::{FIXED_DIRS, SENTINEL, extract_sentinel, resolve_bin};

use crate::process;

const SHELL_TIMEOUT: Duration = Duration::from_secs(5);

/// Executables and the PATH for child processes, resolved once at startup.
/// An app launched from Finder only has launchd's minimal PATH.
#[derive(Debug, Clone)]
pub struct Tools {
    pub claude: Option<PathBuf>,
    pub git: Option<PathBuf>,
    pub path: OsString,
}

impl Tools {
    pub fn resolve() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let shell_path = login_shell_path();
        let find = |name: &str, var: &str| {
            let env_override = std::env::var(var).ok();
            resolve_bin(name, env_override.as_deref(), shell_path.as_deref(), &home)
                .into_iter()
                .find(|p| is_executable(p))
        };
        Self {
            claude: find("claude", "PERISCOPE_CLAUDE_BIN"),
            git: find("git", "PERISCOPE_GIT_BIN"),
            path: shell_path
                .map(OsString::from)
                .unwrap_or_else(|| fallback_path(&home)),
        }
    }
}

/// `$PATH` as an interactive login shell sees it: some directories such as
/// `~/.local/bin` are only added in `.zshrc`.
fn login_shell_path() -> Option<String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let mut cmd = Command::new(shell);
    cmd.args([
        "-l",
        "-i",
        "-c",
        &format!(r#"printf "{SENTINEL}%s{SENTINEL}" "$PATH""#),
    ]);
    let out = process::run(cmd, Vec::new(), SHELL_TIMEOUT).ok()?;
    extract_sentinel(&out.stdout)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}

fn fallback_path(home: &Path) -> OsString {
    let mut dirs: Vec<PathBuf> = FIXED_DIRS.iter().map(|d| home.join(d)).collect();
    if let Some(current) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&current));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_check() {
        assert!(is_executable(Path::new("/bin/sh")));
        assert!(!is_executable(Path::new("/etc/hosts")));
        assert!(!is_executable(Path::new("/bin")));
    }
}
