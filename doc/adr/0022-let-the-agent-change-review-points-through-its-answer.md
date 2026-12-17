# 22. Let the agent change review points through its answer

Date: 2026-12-16

## Status

Accepted

## Context

A first-pass note is written before the reviewer has said anything. The conversation that follows often settles a review point: the reviewer explains context the diff does not show, or the agent finds on a second look that a point is wrong, already handled, or over- or understated. The user asked on 2026-12-16 that what the conversation finds be reflected in the review points (severity, withdrawal, wording), with the history of each change viewable but out of the way.

The user chose on 2026-12-16 that the agent applies such changes on its own, rather than only when asked or as proposals the user approves, because each change keeps the old version and can be undone.

The agent cannot reach periscope (ADR 7); ADR 18 already has it write draft comments in a fenced block of its answer.

## Decision

- Each question also carries `point_edits::instructions`: the note's review points as they read now, numbered, and how to change them. Only when the conversation bears on a point, the agent ends its answer with a ` ```periscope-points ` block holding a JSON array of `{point, severity?, title?, detail?, withdrawn?, reason}`. The list goes with every question, so the agent sees changes made since its review, and sessions that predate the feature learn the format.
- periscope takes the last such block out of the answer and applies each change to the stored note at once. A change that names no point or changes nothing is left out. A block that is not a JSON array of changes stays in the answer, and the answer says why nothing was applied.
- A withdrawn point stays in the note (`ReviewPoint::withdrawn`) so its place and history are kept, but no longer counts toward severity counts or gutter markers.
- Each change pushes a `Revision` on the point: the time, the question, the reason, and the point as it read before. The note marks a changed point with a small "edited" tag; the history opens only on a click. Restoring an earlier version is itself recorded as a revision.
- The stored answer ends with a list of the changes and of those left out, as with draft comments.
- `withdrawn` and `revisions` are not in the note schema: the review never writes them, and a new review replaces the note and its history.

## Consequences

- Nothing new reaches the agent's process: no tool, no MCP server, no flag.
- Each question grows by the list of review points, a line per point.
- The agent can change the note without asking. A change it should not have made is visible in the answer and in the point's history, and one click puts the point back.
