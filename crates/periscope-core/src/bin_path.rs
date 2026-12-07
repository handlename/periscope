use std::path::{Path, PathBuf};

/// Wraps `$PATH` in the login shell's output so rc-file noise can be cut away.
pub const SENTINEL: &str = "__PERISCOPE__";

/// Directories tried after the shell's PATH, relative to the home directory when not absolute.
pub const FIXED_DIRS: [&str; 4] = [
    ".local/bin",
    "/opt/homebrew/bin",
    ".nix-profile/bin",
    "/usr/local/bin",
];

/// Candidate paths for an executable, best first: the env override, then the
/// login shell's PATH, then fixed directories.
pub fn resolve_bin(
    name: &str,
    env_override: Option<&str>,
    shell_path: Option<&str>,
    home: &Path,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let overridden = env_override.filter(|s| !s.is_empty()).map(PathBuf::from);
    let from_shell = shell_path
        .into_iter()
        .flat_map(|p| p.split(':'))
        .map(Path::new)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name));
    let fixed = FIXED_DIRS.iter().map(|d| home.join(d).join(name));
    for candidate in overridden.into_iter().chain(from_shell).chain(fixed) {
        if !out.contains(&candidate) {
            out.push(candidate);
        }
    }
    out
}

/// The text between the last pair of sentinels. The last pair, because a shell
/// that echoes commands (`set -v`) prints the printf format with `%s` first.
pub fn extract_sentinel(stdout: &str) -> Option<&str> {
    let end = stdout.rfind(SENTINEL)?;
    let start = stdout[..end].rfind(SENTINEL)? + SENTINEL.len();
    Some(&stdout[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> &'static Path {
        Path::new("/Users/me")
    }

    #[test]
    fn resolve_bin_prefers_env_override() {
        let c = resolve_bin(
            "claude",
            Some("/stub/claude"),
            Some("/usr/bin:/Users/me/.local/bin"),
            home(),
        );
        assert_eq!(c[0], PathBuf::from("/stub/claude"));
        assert_eq!(c[1], PathBuf::from("/usr/bin/claude"));
        assert_eq!(c[2], PathBuf::from("/Users/me/.local/bin/claude"));
        assert_eq!(
            c.iter()
                .filter(|p| *p == Path::new("/Users/me/.local/bin/claude"))
                .count(),
            1
        );
    }

    #[test]
    fn resolve_bin_falls_back_to_fixed_candidates() {
        let c = resolve_bin("git", Some(""), Some(".:bin"), home());
        assert_eq!(
            c,
            vec![
                PathBuf::from("/Users/me/.local/bin/git"),
                PathBuf::from("/opt/homebrew/bin/git"),
                PathBuf::from("/Users/me/.nix-profile/bin/git"),
                PathBuf::from("/usr/local/bin/git"),
            ]
        );
    }

    #[test]
    fn extract_sentinel_ignores_rc_noise() {
        let out =
            "Welcome!\nnvm loaded\n__PERISCOPE__/usr/bin:/opt/homebrew/bin__PERISCOPE__\nbye\n";
        assert_eq!(extract_sentinel(out), Some("/usr/bin:/opt/homebrew/bin"));
        assert_eq!(extract_sentinel("no markers"), None);
        assert_eq!(extract_sentinel("__PERISCOPE__unterminated"), None);
        let echoed = "printf \"__PERISCOPE__%s__PERISCOPE__\" \"$PATH\"\n__PERISCOPE__/usr/bin__PERISCOPE__\n";
        assert_eq!(extract_sentinel(echoed), Some("/usr/bin"));
    }
}
