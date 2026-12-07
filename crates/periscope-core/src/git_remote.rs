/// Picks the remote of a local clone that points at `github.com/{owner}/{repo}`.
/// When several match, `origin` wins; a fork cloned as origin still finds upstream.
pub fn pick_remote(remotes: &[(String, String)], owner: &str, repo: &str) -> Option<String> {
    let matching: Vec<&str> = remotes
        .iter()
        .filter(|(_, url)| {
            github_path(url)
                .is_some_and(|(o, r)| o.eq_ignore_ascii_case(owner) && r.eq_ignore_ascii_case(repo))
        })
        .map(|(name, _)| name.as_str())
        .collect();
    matching
        .iter()
        .find(|name| **name == "origin")
        .or(matching.first())
        .map(|name| name.to_string())
}

/// `(owner, repo)` from an ssh, scp-style or https GitHub URL.
fn github_path(url: &str) -> Option<(&str, &str)> {
    let (host, path) = match url.split_once("://") {
        Some((_, rest)) => {
            let rest = rest.split_once('@').map_or(rest, |(_, r)| r);
            let (authority, path) = rest.split_once('/')?;
            (authority.split(':').next()?, path)
        }
        None => {
            let rest = url.split_once('@').map_or(url, |(_, r)| r);
            rest.split_once(':')?
        }
    };
    if !matches!(
        host.to_ascii_lowercase().as_str(),
        "github.com" | "ssh.github.com"
    ) {
        return None;
    }
    let rest = path.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, repo) = rest.split_once('/')?;
    (!owner.is_empty() && !repo.is_empty() && !repo.contains('/')).then_some((owner, repo))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remotes(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(n, u)| (n.to_string(), u.to_string()))
            .collect()
    }

    #[test]
    fn picks_matching_remote_over_origin() {
        let r = remotes(&[
            ("origin", "git@github.com:me/app.git"),
            ("upstream", "https://github.com/Acme/app"),
        ]);
        assert_eq!(pick_remote(&r, "acme", "app").as_deref(), Some("upstream"));
    }

    #[test]
    fn prefers_origin_when_both_match() {
        let r = remotes(&[
            ("mirror", "ssh://git@github.com/acme/app.git"),
            ("origin", "git@github.com:acme/app"),
        ]);
        assert_eq!(pick_remote(&r, "acme", "app").as_deref(), Some("origin"));
    }

    #[test]
    fn none_when_no_match() {
        let r = remotes(&[
            ("origin", "git@github.com:acme/app-ui.git"),
            ("gitlab", "git@gitlab.com:acme/app.git"),
        ]);
        assert_eq!(pick_remote(&r, "acme", "app"), None);
    }

    #[test]
    fn url_forms() {
        for url in [
            "git@github.com:acme/app.git",
            "ssh://git@github.com/acme/app.git",
            "https://github.com/acme/app.git",
            "https://token@github.com/acme/app/",
            "ssh://git@ssh.github.com:443/acme/app.git",
            "git@GitHub.com:acme/app",
        ] {
            assert_eq!(github_path(url), Some(("acme", "app")), "{url}");
        }
        for url in [
            "https://notgithub.com/acme/app",
            "https://gitlab.com/github.com/acme/app",
            "/local/mirror/acme/app.git",
        ] {
            assert_eq!(github_path(url), None, "{url}");
        }
    }
}
