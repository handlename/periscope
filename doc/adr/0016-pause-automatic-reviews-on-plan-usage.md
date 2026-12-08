# 16. Pause automatic reviews on plan usage

Date: 2026-12-08

## Status

Accepted

## Context

The user asked to stop automatic first-pass reviews once the agent has used a given share of its daily or weekly limit. Claude plans do not have a daily limit: their limits are a 5-hour window and a 7-day window. Claude Code reports how much of each is used in its own output: with `--output-format stream-json`, the session stream carries `rate_limit_event` lines whose `rate_limit_info.unifiedWindows` holds `five_hour` and `seven_day`, each with a `utilization` from 0 to 1 and a `resetsAt` time. periscope already writes that stream to the session logs.

Other sources were set aside. The `result` event's `total_cost_usd` is an API-price estimate of one session and says nothing about the plan's limits. Asking Anthropic's servers directly would mean calling an undocumented endpoint with the user's credentials.

## Decision

- After each review or question, periscope reads the last `rate_limit_event` of the session log and keeps its two windows in `usage.json` in the data directory.
- Two settings, `pause_at_five_hour` and `pause_at_seven_day`, are percentages from 1 to 100, or off. While either window is at or over its limit, the poller queues no automatic review and drops those not yet started. A window whose reset time has passed counts as unused.
- Manual reviews and questions are not stopped. The status bar shows the usage, and a warning while automatic reviews are paused.

## Consequences

- The usage is only as fresh as the last Claude Code run started by periscope. Usage from other Claude Code sessions or claude.ai is included in the windows, but periscope sees it only at its next run.
- With an API key instead of a plan, Claude Code reports no windows, and the limits never pause anything.
- The figures are Claude Code's own and undocumented as a stable format; if they change shape, the limits stop working rather than pausing reviews by mistake.
