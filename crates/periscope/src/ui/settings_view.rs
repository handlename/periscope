use std::path::PathBuf;

use gpui::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Selectable, Sizable, h_flex, v_flex};
use periscope_core::settings::{Locale, RepoSetting, Settings};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::keychain;
use crate::theme::{c, palette};

struct RepoRow {
    id: u64,
    repo: Entity<InputState>,
    path: Entity<InputState>,
}

pub struct SettingsView {
    state: Entity<AppState>,
    pat: Entity<InputState>,
    query: Entity<InputState>,
    prompt: Entity<TextareaState>,
    interval: Entity<InputState>,
    repos: Vec<RepoRow>,
    next_row: u64,
    locale: Locale,
    message: Option<(bool, String)>,
    _subscriptions: Vec<Subscription>,
}

/// The poll interval as typed, rounded up to the minimum. `None` when it is not a number.
pub fn parse_interval(text: &str) -> Option<u64> {
    let mut s = Settings::default();
    s.set_poll_interval_secs(text.trim().parse().ok()?);
    Some(s.poll_interval_secs())
}

impl SettingsView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = state.read(cx).settings.clone();
        let has_pat = state.read(cx).has_pat;
        let pat = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(if has_pat {
                    t!("settings.pat_saved")
                } else {
                    t!("settings.pat_placeholder")
                })
        });
        let query = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.query.clone())
                .placeholder("is:open review-requested:@me")
        });
        let prompt = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(6)
                .default_value(settings.prompt.clone())
        });
        let interval = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.poll_interval_secs().to_string())
        });
        let round = cx.subscribe_in(&interval, window, |_, input, event, window, cx| {
            if let InputEvent::Blur = event {
                let text = input.read(cx).value();
                if let Some(secs) = parse_interval(&text)
                    && secs.to_string() != text.as_ref()
                {
                    input.update(cx, |i, cx| i.set_value(secs.to_string(), window, cx));
                }
            }
        });
        let mut this = Self {
            state,
            pat,
            query,
            prompt,
            interval,
            repos: Vec::new(),
            next_row: 0,
            locale: settings.locale,
            message: None,
            _subscriptions: vec![round],
        };
        for r in &settings.repos {
            this.add_repo(&r.repo, &r.clone_path.to_string_lossy(), window, cx);
        }
        this
    }

    fn add_repo(&mut self, repo: &str, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let repo = repo.to_string();
        let path = path.to_string();
        self.repos.push(RepoRow {
            id: self.next_row,
            repo: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(repo)
                    .placeholder("owner/repo")
            }),
            path: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(path)
                    .placeholder("/Users/me/src/repo")
            }),
        });
        self.next_row += 1;
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut settings = self.state.read(cx).settings.clone();
        settings.query = self.query.read(cx).value().to_string();
        settings.prompt = self.prompt.read(cx).value().to_string();
        let interval = self.interval.read(cx).value();
        let Some(secs) = parse_interval(&interval) else {
            self.message = Some((false, t!("settings.bad_interval").to_string()));
            cx.notify();
            return;
        };
        settings.set_poll_interval_secs(secs);
        self.interval
            .update(cx, |i, cx| i.set_value(secs.to_string(), window, cx));
        settings.repos = self
            .repos
            .iter()
            .map(|r| RepoSetting {
                repo: r.repo.read(cx).value().trim().to_string(),
                clone_path: PathBuf::from(r.path.read(cx).value().trim()),
            })
            .filter(|r| !r.repo.is_empty())
            .collect();
        settings.locale = self.locale;

        let pat = self.pat.read(cx).value().trim().to_string();
        if !pat.is_empty() {
            if let Err(e) = keychain::set_pat(&pat) {
                self.message = Some((false, format!("{}: {e}", t!("settings.pat_failed"))));
                cx.notify();
                return;
            }
            self.pat.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.set_placeholder(t!("settings.pat_saved"), window, cx);
            });
            self.state.update(cx, |s, cx| s.set_pat(Some(pat), cx));
        }
        let saved = self.state.update(cx, |s, cx| s.save_settings(settings, cx));
        self.message = Some(match saved {
            Err(e) => (false, e),
            Ok(()) => (true, t!("settings.saved").to_string()),
        });
        cx.notify();
    }
}

fn field(label: SharedString, control: impl IntoElement) -> impl IntoElement {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label),
        )
        .child(control)
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let tools = self.state.read(cx).tools.clone();
        let tool_line = |name: &str, path: Option<PathBuf>| {
            h_flex()
                .gap_2()
                .child(
                    div()
                        .w(px(60.))
                        .text_color(c(p.muted))
                        .child(name.to_string()),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_color(if path.is_some() {
                            c(p.fg)
                        } else {
                            c(p.severity[0].0)
                        })
                        .child(
                            path.map(|p| p.display().to_string())
                                .unwrap_or_else(|| t!("settings.not_found").to_string()),
                        ),
                )
        };
        let repos = v_flex().gap_2().children(self.repos.iter().map(|r| {
            let id = r.id;
            h_flex()
                .gap_2()
                .child(div().w(px(200.)).child(Input::new(&r.repo).small()))
                .child(div().flex_1().child(Input::new(&r.path).small()))
                .child(
                    Button::new(SharedString::from(format!("repo-remove-{id}")))
                        .ghost()
                        .small()
                        .label(t!("settings.remove_repo").to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.repos.retain(|r| r.id != id);
                            cx.notify();
                        })),
                )
        }));
        let locale_button = |locale: Locale, label: &'static str| {
            Button::new(SharedString::from(format!("locale-{}", locale.code())))
                .small()
                .outline()
                .selected(self.locale == locale)
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.locale = locale;
                    cx.notify();
                }))
        };
        v_flex()
            .id("settings-view")
            .debug_selector(|| "settings-view".into())
            .size_full()
            .bg(c(p.bg))
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .max_w(px(760.))
                    .p_6()
                    .gap_4()
                    .text_size(px(13.))
                    .text_color(c(p.fg))
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("settings.title").to_string()),
                    )
                    .child(field(
                        t!("settings.pat").into(),
                        Input::new(&self.pat).mask_toggle(),
                    ))
                    .child(field(t!("settings.query").into(), Input::new(&self.query)))
                    .child(field(
                        t!("settings.prompt").into(),
                        Textarea::new(&self.prompt).h(px(140.)),
                    ))
                    .child(field(
                        t!("settings.poll_interval").into(),
                        h_flex()
                            .gap_2()
                            .child(div().w(px(120.)).child(Input::new(&self.interval)))
                            .child(
                                div()
                                    .text_color(c(p.muted))
                                    .child(t!("settings.seconds_min").to_string()),
                            ),
                    ))
                    .child(field(
                        t!("settings.repos").into(),
                        v_flex()
                            .gap_2()
                            .items_start()
                            .child(div().w_full().child(repos))
                            .child(
                                Button::new("repo-add")
                                    .small()
                                    .outline()
                                    .label(t!("settings.add_repo").to_string())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_repo("", "", window, cx)
                                    })),
                            ),
                    ))
                    .child(field(
                        t!("settings.language").into(),
                        h_flex()
                            .gap_2()
                            .child(locale_button(Locale::En, "English"))
                            .child(locale_button(Locale::Ja, "日本語")),
                    ))
                    .child(field(
                        t!("settings.tools").into(),
                        v_flex()
                            .gap_1()
                            .text_size(px(12.))
                            .child(tool_line("claude", tools.claude.clone()))
                            .child(tool_line("git", tools.git.clone())),
                    ))
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                Button::new("settings-save")
                                    .primary()
                                    .label(t!("settings.save").to_string())
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                                    ),
                            )
                            .children(self.message.as_ref().map(|(ok, m)| {
                                div()
                                    .text_color(if *ok { c(p.ok) } else { c(p.severity[0].0) })
                                    .child(m.clone())
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_rounds_up_to_minimum() {
        assert_eq!(parse_interval("30"), Some(60));
        assert_eq!(parse_interval(" 600 "), Some(600));
        assert_eq!(parse_interval("abc"), None);
    }
}
