use std::path::{Path, PathBuf};

use gpui::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Render, SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, IconName, Selectable, Sizable, h_flex, v_flex};
use periscope_core::settings::{
    Appearance, Locale, MODEL_CHOICES, RepoSetting, Settings, github_repo_from_git_config,
    parse_model, parse_usage_limit,
};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::keychain;
use crate::theme::text;
use crate::theme::{c, palette};

struct RepoRow {
    id: u64,
    repo: String,
    path: PathBuf,
}

pub struct SettingsView {
    state: Entity<AppState>,
    pat: Entity<InputState>,
    query: Entity<InputState>,
    prompt: Entity<TextareaState>,
    interval: Entity<InputState>,
    max_auto_reviews: Entity<InputState>,
    pause_at_five_hour: Entity<InputState>,
    pause_at_seven_day: Entity<InputState>,
    editor: Entity<InputState>,
    review_model: Entity<InputState>,
    ask_model: Entity<InputState>,
    repos: Vec<RepoRow>,
    next_row: u64,
    locale: Locale,
    appearance: Appearance,
    hide_whitespace: bool,
    knowledge_profile: bool,
    knowledge: Entity<TextareaState>,
    /// The profile as the view loaded or last saved it, so a save leaves an
    /// update made in the meantime alone unless the user edited the text.
    knowledge_loaded: String,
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
        let max_auto_reviews = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.max_auto_reviews.to_string())
        });
        let limit = |value: Option<u8>, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value.map(|v| v.to_string()).unwrap_or_default())
                    .placeholder(t!("settings.usage_off"))
            })
        };
        let pause_at_five_hour = limit(settings.pause_at_five_hour, window, cx);
        let pause_at_seven_day = limit(settings.pause_at_seven_day, window, cx);
        let editor = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.editor.clone())
                .placeholder("code")
        });
        let model = |value: &Option<String>, window: &mut Window, cx: &mut Context<Self>| {
            let value = value.clone().unwrap_or_default();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value)
                    .placeholder(t!("settings.model_default"))
            })
        };
        let review_model = model(&settings.review_model, window, cx);
        let ask_model = model(&settings.ask_model, window, cx);
        let knowledge_loaded = state.read(cx).knowledge().unwrap_or_default();
        let knowledge = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(8)
                .default_value(knowledge_loaded.clone())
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
            max_auto_reviews,
            pause_at_five_hour,
            pause_at_seven_day,
            editor,
            review_model,
            ask_model,
            repos: Vec::new(),
            next_row: 0,
            locale: settings.locale,
            appearance: settings.appearance,
            hide_whitespace: settings.hide_whitespace,
            knowledge_profile: settings.knowledge_profile,
            knowledge,
            knowledge_loaded,
            message: None,
            _subscriptions: vec![round],
        };
        for r in &settings.repos {
            this.add_repo(r.repo.clone(), r.clone_path.clone(), cx);
        }
        this
    }

    fn add_repo(&mut self, repo: String, path: PathBuf, cx: &mut Context<Self>) {
        self.repos.push(RepoRow {
            id: self.next_row,
            repo,
            path,
        });
        self.next_row += 1;
        cx.notify();
    }

    /// Asks for a clone in Finder and takes `owner/repo` from its GitHub remote.
    fn pick_repo(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("settings.pick_clone").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| match github_repo_of(&path) {
                Some(repo) => {
                    this.repos.retain(|r| !r.repo.eq_ignore_ascii_case(&repo));
                    this.add_repo(repo, path, cx);
                    this.message = None;
                }
                None => {
                    this.message = Some((
                        false,
                        t!("settings.no_github_remote", path = path.display()).to_string(),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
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
        let Ok(max_auto_reviews) = self.max_auto_reviews.read(cx).value().trim().parse() else {
            self.message = Some((false, t!("settings.bad_max_auto_reviews").to_string()));
            cx.notify();
            return;
        };
        settings.max_auto_reviews = max_auto_reviews;
        let (Some(five_hour), Some(seven_day)) = (
            parse_usage_limit(&self.pause_at_five_hour.read(cx).value()),
            parse_usage_limit(&self.pause_at_seven_day.read(cx).value()),
        ) else {
            self.message = Some((false, t!("settings.bad_usage_limit").to_string()));
            cx.notify();
            return;
        };
        settings.pause_at_five_hour = five_hour;
        settings.pause_at_seven_day = seven_day;
        settings.editor = self.editor.read(cx).value().trim().to_string();
        let (Some(review_model), Some(ask_model)) = (
            parse_model(&self.review_model.read(cx).value()),
            parse_model(&self.ask_model.read(cx).value()),
        ) else {
            self.message = Some((false, t!("settings.bad_model").to_string()));
            cx.notify();
            return;
        };
        settings.review_model = review_model;
        settings.ask_model = ask_model;
        settings.repos = self
            .repos
            .iter()
            .map(|r| RepoSetting {
                repo: r.repo.clone(),
                clone_path: r.path.clone(),
            })
            .collect();
        settings.locale = self.locale;
        settings.appearance = self.appearance;
        settings.hide_whitespace = self.hide_whitespace;
        settings.knowledge_profile = self.knowledge_profile;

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
        let profile = self.knowledge.read(cx).value().to_string();
        if profile != self.knowledge_loaded {
            if let Err(e) = self
                .state
                .update(cx, |s, cx| s.save_knowledge(&profile, cx))
            {
                self.message = Some((false, e));
                cx.notify();
                return;
            }
            self.knowledge_loaded = profile;
        }
        let saved = self.state.update(cx, |s, cx| s.save_settings(settings, cx));
        self.message = Some(match saved {
            Err(e) => (false, e),
            Ok(()) => (true, t!("settings.saved").to_string()),
        });
        cx.notify();
    }
}

/// The GitHub `owner/repo` of the clone at `dir`, read from its git config.
/// A linked worktree's `.git` file points at the config of its main clone.
pub(crate) fn github_repo_of(dir: &Path) -> Option<String> {
    let dot_git = dir.join(".git");
    let git_dir = if dot_git.is_file() {
        let pointer = std::fs::read_to_string(&dot_git).ok()?;
        let linked = dir.join(pointer.trim().strip_prefix("gitdir:")?.trim());
        match std::fs::read_to_string(linked.join("commondir")) {
            Ok(common) => linked.join(common.trim()),
            Err(_) => linked,
        }
    } else {
        dot_git
    };
    github_repo_from_git_config(&std::fs::read_to_string(git_dir.join("config")).ok()?)
}

/// A model input with a menu of [`MODEL_CHOICES`] that fills it in.
fn model_row(
    id: &'static str,
    label: SharedString,
    input: &Entity<InputState>,
) -> impl IntoElement {
    let input = input.clone();
    h_flex()
        .gap_2()
        .child(div().w(px(120.)).child(label))
        .child(div().w(px(260.)).child(Input::new(&input)))
        .child(
            div().debug_selector(move || format!("{id}-menu")).child(
                Button::new(id)
                    .small()
                    .outline()
                    .icon(IconName::ChevronDown)
                    .tooltip(t!("settings.model_choose").to_string())
                    .dropdown_menu(move |menu, _, _| {
                        let choice = |label: String, value: &'static str| {
                            let input = input.clone();
                            let selector = format!("model-choice-{id}-{value}");
                            PopupMenuItem::element(move |_, _| {
                                let selector = selector.clone();
                                div().debug_selector(move || selector).child(label.clone())
                            })
                            .on_click(move |_, window, cx| {
                                input.update(cx, |i, cx| i.set_value(value, window, cx))
                            })
                        };
                        MODEL_CHOICES.iter().fold(
                            menu.item(choice(t!("settings.model_default").to_string(), ""))
                                .separator(),
                            |menu, m| menu.item(choice(m.to_string(), m)),
                        )
                    }),
            ),
        )
}

fn field(label: SharedString, control: impl IntoElement) -> impl IntoElement {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_size(text::SM)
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
        let knowledge_status = {
            let state = self.state.read(cx);
            if state.knowledge_updating() {
                Some((true, t!("settings.knowledge_updating").to_string()))
            } else {
                state.knowledge_error.as_ref().map(|e| {
                    (
                        false,
                        t!("settings.knowledge_failed", reason = e).to_string(),
                    )
                })
            }
        };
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
                .child(div().w(px(200.)).child(r.repo.clone()))
                .child(
                    div()
                        .flex_1()
                        .font_family(mono.clone())
                        .text_color(c(p.muted))
                        .child(r.path.display().to_string()),
                )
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
        let appearance_button = |appearance: Appearance| {
            let (id, label) = match appearance {
                Appearance::System => ("appearance-system", t!("settings.appearance_system")),
                Appearance::Light => ("appearance-light", t!("settings.appearance_light")),
                Appearance::Dark => ("appearance-dark", t!("settings.appearance_dark")),
            };
            Button::new(id)
                .small()
                .outline()
                .selected(self.appearance == appearance)
                .label(label.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.appearance = appearance;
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
                    .text_size(text::MD)
                    .text_color(c(p.fg))
                    .child(
                        div()
                            .text_size(text::TITLE)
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
                        t!("settings.max_auto_reviews").into(),
                        h_flex()
                            .gap_2()
                            .child(div().w(px(120.)).child(Input::new(&self.max_auto_reviews)))
                            .child(
                                div()
                                    .text_color(c(p.muted))
                                    .child(t!("settings.max_auto_reviews_hint").to_string()),
                            ),
                    ))
                    .child(field(
                        t!("settings.usage_limit").into(),
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(t!("settings.five_hour").to_string())
                                    .child(
                                        div()
                                            .w(px(80.))
                                            .child(Input::new(&self.pause_at_five_hour)),
                                    )
                                    .child("%")
                                    .child(div().w_4())
                                    .child(t!("settings.seven_day").to_string())
                                    .child(
                                        div()
                                            .w(px(80.))
                                            .child(Input::new(&self.pause_at_seven_day)),
                                    )
                                    .child("%"),
                            )
                            .child(
                                div()
                                    .text_color(c(p.muted))
                                    .child(t!("settings.usage_limit_hint").to_string()),
                            ),
                    ))
                    .child(field(
                        t!("settings.diff").into(),
                        div().debug_selector(|| "hide-whitespace".into()).child(
                            Checkbox::new("hide-whitespace")
                                .checked(self.hide_whitespace)
                                .label(t!("settings.hide_whitespace").to_string())
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    this.hide_whitespace = *on;
                                    cx.notify();
                                })),
                        ),
                    ))
                    .child(field(
                        t!("settings.knowledge").into(),
                        v_flex()
                            .gap_1()
                            .child(
                                div().debug_selector(|| "knowledge-profile".into()).child(
                                    Checkbox::new("knowledge-profile")
                                        .checked(self.knowledge_profile)
                                        .label(t!("settings.knowledge_enabled").to_string())
                                        .on_click(cx.listener(|this, on: &bool, _, cx| {
                                            this.knowledge_profile = *on;
                                            cx.notify();
                                        })),
                                ),
                            )
                            .child(Textarea::new(&self.knowledge).h(px(180.)))
                            .child(
                                div()
                                    .text_color(c(p.muted))
                                    .child(t!("settings.knowledge_hint").to_string()),
                            )
                            .children(knowledge_status.map(|(ok, m)| {
                                div()
                                    .text_color(if ok { c(p.muted) } else { c(p.severity[0].0) })
                                    .child(m)
                            })),
                    ))
                    .child(field(
                        t!("settings.editor").into(),
                        v_flex().gap_1().child(Input::new(&self.editor)).child(
                            div()
                                .text_color(c(p.muted))
                                .child(t!("settings.editor_hint").to_string()),
                        ),
                    ))
                    .child(field(
                        t!("settings.models").into(),
                        v_flex()
                            .gap_1()
                            .child(model_row(
                                "review-model",
                                t!("settings.review_model").into(),
                                &self.review_model,
                            ))
                            .child(model_row(
                                "ask-model",
                                t!("settings.ask_model").into(),
                                &self.ask_model,
                            ))
                            .child(
                                div()
                                    .text_color(c(p.muted))
                                    .child(t!("settings.model_hint").to_string()),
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
                                    .on_click(cx.listener(|this, _, _, cx| this.pick_repo(cx))),
                            ),
                    ))
                    .child(field(
                        t!("settings.appearance").into(),
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(appearance_button(Appearance::System))
                                    .child(appearance_button(Appearance::Light))
                                    .child(appearance_button(Appearance::Dark)),
                            )
                            .child(crate::ui::kit::hint(
                                p,
                                t!("settings.appearance_hint").to_string(),
                            )),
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
                            .text_size(text::SM)
                            .child(tool_line("claude", tools.claude.clone()))
                            .child(tool_line("git", tools.git.clone())),
                    ))
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                div().debug_selector(|| "settings-save".into()).child(
                                    Button::new("settings-save")
                                        .primary()
                                        .label(t!("settings.save").to_string())
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.save(window, cx)
                                            }),
                                        ),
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

    #[test]
    fn repo_from_clone_and_linked_worktree() {
        let root = tempfile::tempdir().unwrap();
        let clone = root.path().join("app");
        std::fs::create_dir_all(clone.join(".git/worktrees/wt")).unwrap();
        std::fs::write(
            clone.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/app.git\n",
        )
        .unwrap();
        std::fs::write(clone.join(".git/worktrees/wt/commondir"), "../..\n").unwrap();
        let wt = root.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", clone.join(".git/worktrees/wt").display()),
        )
        .unwrap();
        assert_eq!(github_repo_of(&clone).as_deref(), Some("acme/app"));
        assert_eq!(github_repo_of(&wt).as_deref(), Some("acme/app"));
        assert_eq!(github_repo_of(root.path()), None);
    }
}
