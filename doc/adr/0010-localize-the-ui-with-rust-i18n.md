# 10. Localize the UI with rust-i18n

Date: 2026-12-07

## Status

Accepted

## Context

The user asked on 2026-12-07 for an English UI by default with a switch to Japanese. This is outside the approved plan and was approved by the user. Spec AC wording (for example the job states 待ち / 実行中 / 失敗 / 完了) becomes the Japanese locale's labels.

gpui-component 0.13.0 already depends on `rust-i18n` 4.x and localizes its own strings with it.

Options considered:

- A. `rust-i18n`, the crate gpui-component already uses: YAML files per locale, a `t!("key")` macro, a global `set_locale`.
- B. A hand-written `match (locale, key)` table in Rust.
- C. Fluent (`fluent-bundle`): richer plural and grammar handling, a new dependency and a bundle to pass around.

## Decision

Use option A.

- Strings live in `crates/periscope/locales/en.yml` and `ja.yml`, keyed by message ID. UI code uses `t!(...)` and never writes literal copy.
- `en` is the default and the fallback for missing keys.
- The choice is `Settings.locale` (`en` / `ja`) in `settings.json`, edited on the Settings screen.
- On change, the app calls `rust_i18n::set_locale` and refreshes the windows; no restart is needed. gpui-component's own strings follow the same global locale.
- The "UI label" columns in GLOSSARY.md are the reference for domain terms in both locales.
- Pure core code returns typed values (for example `JobState`), not strings; the shell maps them to messages.

## Consequences

- No new crate enters the dependency tree (only a direct dependency on one already there).
- The locale is global; periscope has one window, so that is enough.
- A missing Japanese string shows the English one instead of failing.
- Agent output (notes, answers) and GitHub content are shown as is.

## Note language

Decided by the user on 2026-12-08: the agent writes review notes in the UI language. `build_review_prompt` takes `Settings.locale` and tells the agent to write every prose field in English or Japanese, keeping code, identifiers and paths as they are. A note written before the language is switched is kept as it is, not rewritten. Answers to questions are not given a language; the agent answers in the language of the question.
