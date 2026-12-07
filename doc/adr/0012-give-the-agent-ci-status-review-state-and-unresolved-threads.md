# 12. Give the agent CI status, review state and unresolved threads

Date: 2026-12-08

## Status

Accepted

## Context

The review note schema has `ci`, `review_state` and `open_threads`. The agent has only Read, Grep and Glob (ADR 8) and cannot reach GitHub, so without help it can only guess or write "unknown" in them.

## Decision

The app fetches this data and puts it in the review prompt. The user decided this on 2026-12-08.

- `GitHubClient::pr_status` sends one GraphQL query per review. It reads the combined check state of the head commit (`statusCheckRollup.state`), the review decision (`reviewDecision`), and the unresolved threads among the first 100 review threads. For each thread it reads the path, the line, and the first comment with its author and reply count.
- `build_review_prompt` adds a Status section. The agent fills `ci` and `review_state` from it, and summarizes each unresolved thread in `open_threads`. A thread's first comment is cut at 600 characters.
- The query runs in the review job, right before the prompt is built, not in the poll's search query. Adding threads to the search for up to 100 PRs per page would make every poll heavier, and the data is only needed when a review runs.

## Consequences

- The note shows the CI state and review state as they were when the review ran. Later changes appear only in the next review.
- A PR with more than 100 review threads may have unresolved ones that are not listed.
- Each review costs one more GraphQL request.
