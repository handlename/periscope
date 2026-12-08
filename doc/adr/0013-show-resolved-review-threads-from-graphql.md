# 13. Show resolved review threads from GraphQL

Date: 2026-12-08

## Status

Accepted

## Context

The Comments tab shows a PR's review threads so the user can reply and add reactions. REST `GET /pulls/{n}/comments` returns the comments but not whether their thread is resolved. Without that state, resolved threads look the same as open ones, and the open ones are harder to find. ADR 4 left resolved state out and said to add `reviewThreads` to the list query if it was needed.

## Decision

Show resolved state in the first release. The user decided this on 2026-12-08.

- `GitHubClient::resolved_threads` sends one GraphQL query when the Comments data of a PR is loaded: on selection, and again after each reply or reaction. It reads `isResolved` and the `databaseId` of the first comment of the first 100 review threads, and returns the ids of the resolved ones.
- REST still supplies the comments. A thread is matched by its root comment, whose REST `id` is the GraphQL `databaseId`.
- The Comments tab lists unresolved threads first. Resolved threads follow, dimmed and labeled.
- The query is not added to the poll's search query, as in ADR 12: only the selected PR needs it.

## Consequences

- Loading a PR's comments costs one GraphQL request on top of the REST requests.
- Threads after the first 100 show as unresolved.
- periscope does not resolve or unresolve threads; that stays on GitHub.
