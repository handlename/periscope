use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PrKey {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

impl PrKey {
    pub fn new(owner: impl Into<String>, repo: impl Into<String>, number: u64) -> Self {
        Self {
            owner: owner.into(),
            repo: repo.into(),
            number,
        }
    }

    /// `owner/repo`, the form used in `RepoSetting::repo`.
    pub fn repo_full_name(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    /// The stem of the PR record file: `{owner}__{repo}__{number}`.
    pub fn file_stem(&self) -> String {
        format!("{}__{}__{}", self.owner, self.repo, self.number)
    }
}

impl fmt::Display for PrKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}#{}", self.owner, self.repo, self.number)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrSummary {
    pub key: PrKey,
    pub head_sha: String,
    pub title: String,
    pub author: String,
    pub updated_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let key = PrKey::new("acme", "app", 42);
        assert_eq!(key.repo_full_name(), "acme/app");
        assert_eq!(key.file_stem(), "acme__app__42");
        assert_eq!(key.to_string(), "acme/app#42");
    }
}
