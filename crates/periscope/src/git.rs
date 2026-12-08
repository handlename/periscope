use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::process::{self, ProcessError};

const FETCH_TIMEOUT: Duration = Duration::from_secs(300);
const LOCAL_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("git {args} failed: {stderr}")]
    Failed { args: String, stderr: String },
}

/// The git operations of plan §3.5. Every command names its target with `-C`.
#[derive(Debug, Clone)]
pub struct Git {
    bin: PathBuf,
    path_env: OsString,
}

impl Git {
    pub fn new(bin: impl Into<PathBuf>, path_env: impl Into<OsString>) -> Self {
        Self {
            bin: bin.into(),
            path_env: path_env.into(),
        }
    }

    /// `(name, url)` for each remote, with the URL as configured: `remote -v` would show
    /// it after `insteadOf` rewriting, which may no longer name the GitHub repository.
    pub fn remotes(&self, clone: &Path) -> Result<Vec<(String, String)>, GitError> {
        let out = match self.run(
            clone,
            &["config", "--get-regexp", r"^remote\..*\.url$"],
            LOCAL_TIMEOUT,
        ) {
            Ok(out) => out,
            // Exit status 1 means no remote is configured.
            Err(GitError::Failed { ref stderr, .. }) if stderr.is_empty() => String::new(),
            Err(e) => return Err(e),
        };
        Ok(out
            .lines()
            .filter_map(|l| {
                let (key, url) = l.split_once(' ')?;
                let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
                Some((name.to_string(), url.to_string()))
            })
            .collect())
    }

    /// Fetches the PR head into `refs/periscope/pr/{n}`, leaving FETCH_HEAD's role
    /// and the user's branches alone. Authentication is the user's git setup.
    pub fn fetch_pr(&self, clone: &Path, remote: &str, number: u64) -> Result<(), GitError> {
        let refspec = format!("+refs/pull/{number}/head:{}", private_ref(number));
        self.run(
            clone,
            &[
                "fetch",
                "--no-write-fetch-head",
                "--no-tags",
                remote,
                &refspec,
            ],
            FETCH_TIMEOUT,
        )
        .map(drop)
    }

    /// Creates the worktree at `sha`, or moves an existing one there and drops
    /// whatever an earlier job left in it.
    pub fn ensure_worktree(&self, clone: &Path, wt: &Path, sha: &str) -> Result<(), GitError> {
        if wt.join(".git").exists() {
            self.run(wt, &["checkout", "--force", "--detach", sha], LOCAL_TIMEOUT)?;
            return self.run(wt, &["clean", "-ffdx"], LOCAL_TIMEOUT).map(drop);
        }
        if let Some(parent) = wt.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GitError::Failed {
                args: format!("worktree add {}", wt.display()),
                stderr: e.to_string(),
            })?;
        }
        // A worktree directory deleted by hand is still registered; prune it first.
        self.run(clone, &["worktree", "prune"], LOCAL_TIMEOUT)?;
        let wt = wt.to_string_lossy();
        self.run(
            clone,
            &["worktree", "add", "--detach", &wt, sha],
            LOCAL_TIMEOUT,
        )
        .map(drop)
    }

    /// The worktree's changed, untracked and ignored files, as `git status` lists them.
    pub fn status(&self, wt: &Path) -> Result<String, GitError> {
        self.run(wt, &["status", "--porcelain", "--ignored"], LOCAL_TIMEOUT)
    }

    pub fn remove_worktree(&self, clone: &Path, wt: &Path, number: u64) -> Result<(), GitError> {
        if wt.exists() {
            let wt = wt.to_string_lossy();
            self.run(
                clone,
                &["worktree", "remove", "--force", &wt],
                LOCAL_TIMEOUT,
            )?;
        }
        self.run(clone, &["worktree", "prune"], LOCAL_TIMEOUT)?;
        self.run(
            clone,
            &["update-ref", "-d", &private_ref(number)],
            LOCAL_TIMEOUT,
        )
        .map(drop)
    }

    fn run(&self, dir: &Path, args: &[&str], timeout: Duration) -> Result<String, GitError> {
        let mut cmd = Command::new(&self.bin);
        // The clone's hooks are the user's, for their own checkouts: one that
        // copies local files into a new worktree would look like agent edits.
        cmd.arg("-C")
            .arg(dir)
            .args(["-c", "core.hooksPath=/dev/null"])
            .args(args)
            .env("PATH", &self.path_env)
            .env("GIT_TERMINAL_PROMPT", "0");
        let out = process::run(cmd, Vec::new(), timeout)?;
        if !out.status.success() {
            return Err(GitError::Failed {
                args: args.join(" "),
                stderr: out.stderr.trim().to_string(),
            });
        }
        Ok(out.stdout)
    }
}

fn private_ref(number: u64) -> String {
    format!("refs/periscope/pr/{number}")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn git() -> Git {
        Git::new("git", std::env::var_os("PATH").unwrap_or_default())
    }

    pub(crate) fn sh(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "commit.gpgsign=false", "-c", "init.templateDir="])
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// A bare "origin" with `main` and `refs/pull/1/head`, and a clone of it whose
    /// remote is `https://github.com/acme/app.git`, rewritten to the bare repository.
    pub(crate) fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf, String) {
        let root = tempfile::tempdir().unwrap();
        let seed = root.path().join("seed");
        let bare = root.path().join("origin.git");
        let clone = root.path().join("clone");
        std::fs::create_dir(&seed).unwrap();
        sh(&seed, &["init", "-q", "-b", "main"]);
        std::fs::write(seed.join("a.txt"), "one\n").unwrap();
        sh(&seed, &["add", "."]);
        sh(&seed, &["commit", "-q", "-m", "one"]);
        sh(&seed, &["checkout", "-q", "-b", "feature"]);
        std::fs::write(seed.join("a.txt"), "two\n").unwrap();
        sh(&seed, &["commit", "-q", "-am", "two"]);
        let head = sh(&seed, &["rev-parse", "HEAD"]);
        sh(&seed, &["checkout", "-q", "main"]);
        sh(
            root.path(),
            &[
                "clone",
                "-q",
                "--bare",
                seed.to_str().unwrap(),
                bare.to_str().unwrap(),
            ],
        );
        sh(&bare, &["update-ref", "refs/pull/1/head", &head]);
        sh(&bare, &["update-ref", "-d", "refs/heads/feature"]);
        sh(
            root.path(),
            &[
                "clone",
                "-q",
                bare.to_str().unwrap(),
                clone.to_str().unwrap(),
            ],
        );
        let github = "https://github.com/acme/app.git";
        sh(&clone, &["remote", "set-url", "origin", github]);
        sh(
            &clone,
            &[
                "config",
                &format!("url.{}.insteadOf", bare.display()),
                github,
            ],
        );
        (root, clone, bare, head)
    }

    #[test]
    fn fetch_uses_private_ref() {
        let (_root, clone, _bare, head) = fixture();
        let fetch_head = clone.join(".git/FETCH_HEAD");
        let before = std::fs::read(&fetch_head).ok();
        let branches_before = sh(&clone, &["for-each-ref", "refs/heads", "refs/remotes"]);

        git().fetch_pr(&clone, "origin", 1).unwrap();

        assert_eq!(sh(&clone, &["rev-parse", "refs/periscope/pr/1"]), head);
        assert_eq!(std::fs::read(&fetch_head).ok(), before);
        assert_eq!(
            sh(&clone, &["for-each-ref", "refs/heads", "refs/remotes"]),
            branches_before
        );
        assert_eq!(
            git().remotes(&clone).unwrap(),
            vec![(
                "origin".to_string(),
                "https://github.com/acme/app.git".to_string()
            )]
        );
    }

    #[test]
    fn worktree_add_checkout_remove() {
        let (root, clone, _bare, head) = fixture();
        let g = git();
        g.fetch_pr(&clone, "origin", 1).unwrap();
        let wt = root.path().join("wts/acme/app/1");

        g.ensure_worktree(&clone, &wt, &head).unwrap();
        assert_eq!(std::fs::read_to_string(wt.join("a.txt")).unwrap(), "two\n");
        assert!(g.status(&wt).unwrap().is_empty());

        let base = sh(&clone, &["rev-parse", "main"]);
        g.ensure_worktree(&clone, &wt, &base).unwrap();
        assert_eq!(std::fs::read_to_string(wt.join("a.txt")).unwrap(), "one\n");

        std::fs::write(wt.join("ignored-or-not.txt"), "x").unwrap();
        assert!(!g.status(&wt).unwrap().is_empty());
        g.ensure_worktree(&clone, &wt, &head).unwrap();
        assert!(g.status(&wt).unwrap().is_empty());

        g.remove_worktree(&clone, &wt, 1).unwrap();
        assert!(!wt.exists());
        assert!(sh(&clone, &["for-each-ref", "refs/periscope"]).is_empty());
        assert_eq!(
            sh(&clone, &["worktree", "list", "--porcelain"])
                .matches("worktree ")
                .count(),
            1
        );
        g.remove_worktree(&clone, &wt, 1).unwrap();
    }

    #[test]
    fn recreates_worktree_deleted_by_hand() {
        let (root, clone, _bare, head) = fixture();
        let g = git();
        g.fetch_pr(&clone, "origin", 1).unwrap();
        let wt = root.path().join("wt");
        g.ensure_worktree(&clone, &wt, &head).unwrap();
        std::fs::remove_dir_all(&wt).unwrap();
        g.ensure_worktree(&clone, &wt, &head).unwrap();
        assert!(g.status(&wt).unwrap().is_empty());
    }

    #[test]
    fn clone_hooks_do_not_run_in_worktrees() {
        use std::os::unix::fs::PermissionsExt;
        let (root, clone, _bare, head) = fixture();
        let hook = clone.join(".git/hooks/post-checkout");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "#!/bin/sh\ntouch .env.local\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let g = git();
        g.fetch_pr(&clone, "origin", 1).unwrap();
        let wt = root.path().join("wt");
        g.ensure_worktree(&clone, &wt, &head).unwrap();
        assert!(!wt.join(".env.local").exists());
        assert!(g.status(&wt).unwrap().is_empty());
    }

    #[test]
    fn failure_carries_stderr() {
        let (_root, clone, _bare, _head) = fixture();
        let err = git().fetch_pr(&clone, "origin", 99).unwrap_err();
        assert!(
            matches!(err, GitError::Failed { ref stderr, .. } if !stderr.is_empty()),
            "{err}"
        );
    }
}
