//! The checks on a PR's head commit, grouped by workflow, as the PR pane
//! shows them.

use crate::pr::CiState;

/// Where one check stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CheckState {
    /// Failed, timed out, cancelled or waiting for an action.
    Failed,
    /// Queued or in progress.
    Running,
    Passed,
    /// Skipped, neutral or stale: neither passed nor failed.
    Skipped,
}

impl CheckState {
    /// A check run's `status` and `conclusion` (GraphQL `CheckStatusState` and
    /// `CheckConclusionState`).
    pub fn of_run(status: &str, conclusion: Option<&str>) -> Self {
        if status != "COMPLETED" {
            return Self::Running;
        }
        match conclusion.unwrap_or_default() {
            "SUCCESS" => Self::Passed,
            "FAILURE" | "TIMED_OUT" | "CANCELLED" | "STARTUP_FAILURE" | "ACTION_REQUIRED" => {
                Self::Failed
            }
            _ => Self::Skipped,
        }
    }

    /// A commit status's `state` (GraphQL `StatusState`).
    pub fn of_status(state: &str) -> Self {
        match state {
            "SUCCESS" => Self::Passed,
            "FAILURE" | "ERROR" => Self::Failed,
            _ => Self::Running,
        }
    }
}

/// One check run (a workflow job) or commit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    /// Its own page: the job's log, or the status's target URL.
    pub url: Option<String>,
    /// The GitHub Actions workflow it ran in, if any.
    pub workflow: Option<String>,
    /// The page of the workflow run.
    pub workflow_url: Option<String>,
}

/// A workflow run and its jobs, or a check outside a workflow on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckGroup {
    pub name: String,
    /// The workflow run's page, or the lone check's.
    pub url: Option<String>,
    /// The worst state among its checks: failed, then running, passed,
    /// skipped.
    pub state: CheckState,
    pub checks: Vec<Check>,
}

/// The checks grouped by workflow run, in the order first seen, a check
/// outside a workflow as a group of its own. Groups are sorted failed first,
/// then running, passed and skipped, as GitHub lists them.
pub fn group(checks: &[Check]) -> Vec<CheckGroup> {
    let mut groups: Vec<CheckGroup> = Vec::new();
    for check in checks {
        let into = check.workflow.as_ref().and_then(|w| {
            groups.iter_mut().find(|g| {
                g.checks.first().is_some_and(|c| {
                    c.workflow.as_ref() == Some(w) && c.workflow_url == check.workflow_url
                })
            })
        });
        match into {
            Some(g) => {
                g.state = g.state.min(check.state);
                g.checks.push(check.clone());
            }
            None => groups.push(CheckGroup {
                name: check.workflow.clone().unwrap_or_else(|| check.name.clone()),
                url: match &check.workflow {
                    Some(_) => check.workflow_url.clone(),
                    None => check.url.clone(),
                },
                state: check.state,
                checks: vec![check.clone()],
            }),
        }
    }
    groups.sort_by_key(|g| g.state);
    groups
}

/// The rollup GitHub shows for `checks`: failed if any failed, else running
/// if any runs, else passed (skipped checks do not fail it); none without
/// checks.
pub fn rollup(checks: &[Check]) -> Option<CiState> {
    let worst = checks.iter().map(|c| c.state).min()?;
    Some(match worst {
        CheckState::Failed => CiState::Failed,
        CheckState::Running => CiState::Running,
        CheckState::Passed | CheckState::Skipped => CiState::Passed,
    })
}

/// How many checks stand in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub failed: usize,
    pub running: usize,
    pub passed: usize,
    pub skipped: usize,
}

impl Tally {
    pub fn of(checks: &[Check]) -> Self {
        let mut t = Self::default();
        for c in checks {
            match c.state {
                CheckState::Failed => t.failed += 1,
                CheckState::Running => t.running += 1,
                CheckState::Passed => t.passed += 1,
                CheckState::Skipped => t.skipped += 1,
            }
        }
        t
    }

    pub fn total(&self) -> usize {
        self.failed + self.running + self.passed + self.skipped
    }

    /// Each state with its count, worst first, leaving out empty ones: the
    /// segments of the bar.
    pub fn segments(&self) -> Vec<(CheckState, usize)> {
        [
            (CheckState::Failed, self.failed),
            (CheckState::Running, self.running),
            (CheckState::Passed, self.passed),
            (CheckState::Skipped, self.skipped),
        ]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(name: &str, workflow: Option<&str>, run: &str, state: CheckState) -> Check {
        Check {
            name: name.into(),
            state,
            url: Some(format!("https://example.com/{name}")),
            workflow: workflow.map(str::to_string),
            workflow_url: workflow.map(|_| format!("https://example.com/runs/{run}")),
        }
    }

    #[test]
    fn states_of_runs_and_statuses() {
        assert_eq!(CheckState::of_run("IN_PROGRESS", None), CheckState::Running);
        assert_eq!(CheckState::of_run("QUEUED", None), CheckState::Running);
        assert_eq!(
            CheckState::of_run("COMPLETED", Some("SUCCESS")),
            CheckState::Passed
        );
        assert_eq!(
            CheckState::of_run("COMPLETED", Some("CANCELLED")),
            CheckState::Failed
        );
        assert_eq!(
            CheckState::of_run("COMPLETED", Some("SKIPPED")),
            CheckState::Skipped
        );
        assert_eq!(CheckState::of_status("ERROR"), CheckState::Failed);
        assert_eq!(CheckState::of_status("PENDING"), CheckState::Running);
    }

    #[test]
    fn jobs_group_by_workflow_run_worst_first() {
        let checks = [
            job("build", Some("CI"), "1", CheckState::Passed),
            job("lint", Some("Lint"), "2", CheckState::Passed),
            job("test", Some("CI"), "1", CheckState::Failed),
            job("deploy-preview", None, "", CheckState::Running),
        ];
        let groups = group(&checks);
        let names: Vec<_> = groups.iter().map(|g| (g.name.as_str(), g.state)).collect();
        assert_eq!(
            names,
            [
                ("CI", CheckState::Failed),
                ("deploy-preview", CheckState::Running),
                ("Lint", CheckState::Passed),
            ]
        );
        assert_eq!(groups[0].checks.len(), 2);
        assert_eq!(groups[0].url.as_deref(), Some("https://example.com/runs/1"));
        assert_eq!(
            groups[1].url.as_deref(),
            Some("https://example.com/deploy-preview")
        );
    }

    #[test]
    fn the_rollup_is_the_worst_state() {
        let passed = job("a", None, "", CheckState::Passed);
        let skipped = job("b", None, "", CheckState::Skipped);
        let running = job("c", None, "", CheckState::Running);
        assert_eq!(rollup(&[]), None);
        assert_eq!(
            rollup(std::slice::from_ref(&skipped)),
            Some(CiState::Passed)
        );
        assert_eq!(rollup(&[passed, skipped, running]), Some(CiState::Running));
    }

    #[test]
    fn the_tally_counts_each_state() {
        let checks = [
            job("a", None, "", CheckState::Passed),
            job("b", None, "", CheckState::Passed),
            job("c", None, "", CheckState::Skipped),
        ];
        let t = Tally::of(&checks);
        assert_eq!(t.total(), 3);
        assert_eq!(
            t.segments(),
            [(CheckState::Passed, 2), (CheckState::Skipped, 1)]
        );
    }
}
