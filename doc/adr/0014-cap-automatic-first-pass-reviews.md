# 14. Cap automatic first-pass reviews

Date: 2026-12-08

## Status

Accepted

## Context

The poller queued a first-pass review for every PR of a configured repository whose head had not been attempted. A broad query or a first run with many open PRs then queued many reviews in a row, and each one costs Claude Code tokens. The user asked to limit how many PRs are processed at a time, to show which PRs are not reviewed yet, and to let them start a review by hand.

## Decision

- A new setting, `max_auto_reviews` (default 3), caps the reviews the poller queues by itself that are waiting or running. 0 means no automatic reviews.
- Candidates are taken most recently updated first. When a job ends, and after each poll and settings save, periscope queues more candidates up to the cap, so the rest are reviewed in turn.
- Reviews started by hand (**Review** / **Re-review**, ⌘R) are not counted and are not capped.
- A PR of a configured repository without a review is listed as "Not reviewed", with a **Review** button.
- Lowering the cap does not drop reviews that are already queued.

## Consequences

- With the default, at most 3 automatic reviews are queued at a time instead of all of them. The total number of reviews over time does not shrink: every listed PR is reviewed eventually unless it leaves the query first. Set the cap to 0 to review only by hand.
- A newly updated PR can wait behind the reviews already queued.
