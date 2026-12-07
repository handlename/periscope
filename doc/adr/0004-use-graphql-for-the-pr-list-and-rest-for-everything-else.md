# 4. Use GraphQL for the PR list and REST for everything else

Date: 2026-12-07

## Status

Accepted

## Context

Each poll must know the head SHA of every PR that matches the query. REST `GET /search/issues` does not return head SHAs, so REST alone needs one `GET /pulls/{n}` per PR per poll (about 370 requests per hour for 30 PRs every 5 minutes). Conditional requests with ETags reduce rate-limit cost but add per-PR state and branches.

Options considered:

- A. REST only (search plus `GET /pulls/{n}` per PR)
- A'. REST only with ETags
- B. GraphQL for everything, including writes
- C. GraphQL for the PR list only, REST for everything else

## Decision

Use option C. The poll runs one fixed GraphQL `search(query:, type: ISSUE, first: 100)` query that returns `headRefOid`, repository, title, author, and `updatedAt`, paging with `pageInfo` and comparing `issueCount` to decide whether the list is complete. PR details, commits, files, comments, replies, reactions, and review submissions use REST. Both go through one `GitHubClient` with an injectable base URL; it is not a trait.

## Consequences

- A poll costs one request per 100 PRs.
- The client speaks two formats; tests mock both `/graphql` and REST paths with mockito.
- Resolved-thread state (only available from GraphQL) is not fetched. If it is needed later, add `reviewThreads` to the list query.
