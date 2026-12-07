# 11. Remove a worktree only after GitHub confirms the PR is closed

Date: 2026-12-08

## Status

Accepted

## Context

`plan_poll` marks a PR as removed when its worktree exists and the PR is missing from a complete search result. The list counts as complete when every page was read and the number of items equals `issueCount`. That check has a gap: if one PR closes while the pages are being read, the later pages shift by one, so an open PR can be skipped. The PR that closed is gone from the count as well, so the counts still agree. The skipped PR would lose its worktree. It would also not be reviewed again, because its head has not changed.

A PR can also leave the query while still open, for example when a review request is withdrawn.

## Decision

Before removing worktrees, the shell asks REST `GET /pulls/{n}` about each PR that `plan_poll` marked as removed. Only PRs that GitHub reports as closed or merged get a RemoveWorktree job. A PR that is still open, or whose state could not be read, keeps its worktree. `plan_poll` stays pure; the check is `poller::confirm_closed`.

The user chose this option on 2026-12-08. The alternatives were comparing `issueCount` before and after paging, which narrows the race without closing it, and accepting the gap.

## Consequences

- A paging race can no longer delete the worktree of an open PR.
- Each PR marked as removed costs one REST request per poll. A PR that leaves the query while open keeps its worktree, so it is checked again on every poll until it closes.
- If a removal fails, the worktree is still marked present, and the next poll tries again.
