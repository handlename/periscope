use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{
    Input, InputEvent, InputState, NumberInput, NumberInputEvent, StepAction, Textarea,
    TextareaState,
};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::scroll::ScrollableElement;
use gpui_component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, IconName, IndexPath, Selectable, Sizable, h_flex, v_flex};
use periscope_core::settings::{
    Appearance, CODE_FONT_SIZES, Locale, MODEL_CHOICES, RepoSetting, Settings, UI_FONT_SIZES,
    github_repo_from_git_config, parse_font_size, parse_model, parse_patterns, parse_usage_limit,
};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::keychain;
use crate::theme::{Palette, c, palette};
use crate::theme::{radius, text};
use crate::ui::keybindings::KeybindingsView;
use crate::ui::kit;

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
    collapsed_files: Entity<TextareaState>,
    interval: Entity<InputState>,
    max_auto_reviews: Entity<InputState>,
    pause_at_five_hour: Entity<InputState>,
    pause_at_seven_day: Entity<InputState>,
    editor: Entity<InputState>,
    review_model: Entity<InputState>,
    ask_model: Entity<InputState>,
    ui_font: Font,
    code_font: Font,
    repos: Vec<RepoRow>,
    next_row: u64,
    locale: Locale,
    appearance: Appearance,
    light_theme: ThemeMenu,
    dark_theme: ThemeMenu,
    hide_whitespace: bool,
    knowledge_profile: bool,
    allow_external_commands: bool,
    allow_network: bool,
    knowledge: Entity<TextareaState>,
    /// The profile as the view loaded or last saved it, so a save leaves an
    /// update made in the meantime alone unless the user edited the text.
    knowledge_loaded: String,
    message: Option<(bool, String)>,
    category: Category,
    search: Entity<InputState>,
    keybindings: Entity<KeybindingsView>,
    /// Holds the keyboard while no field inside has it, so the `Settings`
    /// key context (Esc, ⌘, to close) applies as soon as the view opens.
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

type FontMenu = SelectState<SearchableVec<SharedString>>;

/// A font setting: a menu of the installed families (the first entry is the
/// default font) and a size field with − and + steppers.
struct Font {
    family: Option<String>,
    menu: Entity<FontMenu>,
    size: Entity<InputState>,
    sizes: std::ops::RangeInclusive<u8>,
}

impl Font {
    fn new(
        family: Option<String>,
        size: u8,
        sizes: std::ops::RangeInclusive<u8>,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Self {
        let mut families = crate::theme::installed_families(cx);
        // A family from settings.json that is not installed stays listed, so
        // the menu shows what is set.
        if let Some(f) = &family
            && !families.iter().any(|i| i == f)
        {
            families.push(f.clone().into());
        }
        families.insert(0, t!("settings.font_default").into());
        let selected = match &family {
            Some(f) => families.iter().position(|i| i == f),
            None => Some(0),
        };
        let menu = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(families),
                selected.map(IndexPath::new),
                window,
                cx,
            )
            .searchable(true)
        });
        let size = cx.new(|cx| InputState::new(window, cx).default_value(size.to_string()));
        Self {
            family,
            menu,
            size,
            sizes,
        }
    }

    /// The family picked in a menu: `None` for its first entry, the default.
    fn picked(&mut self, value: Option<&SharedString>) {
        self.family = value
            .filter(|v| v.as_ref() != t!("settings.font_default").as_ref())
            .map(|v| v.to_string());
    }

    /// Steps the size by one point within its range.
    fn step(&self, action: StepAction, window: &mut Window, cx: &mut App) {
        let Some(size) = parse_font_size(&self.size.read(cx).value(), self.sizes.clone()) else {
            return;
        };
        let size = match action {
            StepAction::Increment => size.saturating_add(1).min(*self.sizes.end()),
            StepAction::Decrement => size.saturating_sub(1).max(*self.sizes.start()),
        };
        self.size
            .update(cx, |i, cx| i.set_value(size.to_string(), window, cx));
    }

    /// The control: the family menu beside the size field.
    fn control(&self, id: &'static str) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(move || format!("{id}-family"))
                    .child(
                        Select::new(&self.menu)
                            .id(SharedString::from(format!("{id}-family")))
                            .small()
                            .search_placeholder(t!("settings.font_search").to_string()),
                    ),
            )
            .child(
                div()
                    .w(px(FONT_SIZE_WIDTH))
                    .flex_none()
                    .debug_selector(move || format!("{id}-size"))
                    .child(NumberInput::new(&self.size).small()),
            )
    }
}

/// A theme setting: a menu of the bundled themes for light or dark mode.
struct ThemeMenu {
    name: String,
    menu: Entity<FontMenu>,
}

impl ThemeMenu {
    fn new(name: &str, dark: bool, window: &mut Window, cx: &mut Context<SettingsView>) -> Self {
        let names: Vec<SharedString> = crate::theme::theme_names(dark).map(Into::into).collect();
        // A name the app does not bundle shows as the theme used in its place.
        let name = crate::theme::theme_named(name, dark).name;
        let selected = names.iter().position(|n| n == name).map(IndexPath::new);
        let menu = cx.new(|cx| SelectState::new(SearchableVec::new(names), selected, window, cx));
        Self {
            name: name.to_string(),
            menu,
        }
    }

    fn control(&self, id: &'static str) -> impl IntoElement {
        div()
            .debug_selector(move || id.into())
            .child(Select::new(&self.menu).id(id).small())
    }
}

/// The width of a font size field with its steppers.
const FONT_SIZE_WIDTH: f32 = 96.;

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
                .auto_grow(6, super::GROWN_ROWS)
                .default_value(settings.prompt.clone())
        });
        let collapsed_files = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, super::GROWN_ROWS)
                .placeholder("*.lock\npackage-lock.json\ndocs/**")
                .default_value(settings.collapsed_files.join("\n"))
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
        let ui_font = Font::new(
            settings.ui_font_family.clone(),
            settings.ui_font_size,
            UI_FONT_SIZES,
            window,
            cx,
        );
        let code_font = Font::new(
            settings.code_font_family.clone(),
            settings.code_font_size,
            CODE_FONT_SIZES,
            window,
            cx,
        );
        let light_theme = ThemeMenu::new(&settings.light_theme, false, window, cx);
        let dark_theme = ThemeMenu::new(&settings.dark_theme, true, window, cx);
        let knowledge_loaded = state.read(cx).knowledge().unwrap_or_default();
        let knowledge = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(8, super::GROWN_ROWS)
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
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("settings.search_placeholder")));
        let keybindings = cx.new(|cx| KeybindingsView::new(state.clone(), window, cx));
        let mut subscriptions = vec![round];
        subscriptions.push(cx.subscribe_in(&search, window, |_, _, event, _, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        }));
        // Settings apply as they change: a text field saves when it loses
        // focus or on Return, a textarea when it loses focus.
        for input in [
            &pat,
            &query,
            &interval,
            &max_auto_reviews,
            &pause_at_five_hour,
            &pause_at_seven_day,
            &editor,
            &review_model,
            &ask_model,
            &ui_font.size,
            &code_font.size,
        ] {
            subscriptions.push(
                cx.subscribe_in(input, window, |this, _, event, window, cx| {
                    if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.save(window, cx);
                    }
                }),
            );
        }
        for (menu, code) in [(&ui_font.menu, false), (&code_font.menu, true)] {
            subscriptions.push(cx.subscribe_in(
                menu,
                window,
                move |this, _, event: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                    let SelectEvent::Confirm(value) = event;
                    let font = if code {
                        &mut this.code_font
                    } else {
                        &mut this.ui_font
                    };
                    font.picked(value.as_ref());
                    this.save(window, cx);
                },
            ));
        }
        for (menu, dark) in [(&light_theme.menu, false), (&dark_theme.menu, true)] {
            subscriptions.push(cx.subscribe_in(
                menu,
                window,
                move |this, _, event: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                    let SelectEvent::Confirm(Some(value)) = event else {
                        return;
                    };
                    let theme = if dark {
                        &mut this.dark_theme
                    } else {
                        &mut this.light_theme
                    };
                    theme.name = value.to_string();
                    this.save(window, cx);
                },
            ));
        }
        for (size, code) in [(&ui_font.size, false), (&code_font.size, true)] {
            subscriptions.push(cx.subscribe_in(
                size,
                window,
                move |this, _, event: &NumberInputEvent, window, cx| {
                    let NumberInputEvent::Step(action) = event;
                    let font = if code { &this.code_font } else { &this.ui_font };
                    font.step(*action, window, cx);
                    this.save(window, cx);
                },
            ));
        }
        for area in [&prompt, &collapsed_files, &knowledge] {
            subscriptions.push(cx.subscribe_in(area, window, |this, _, event, window, cx| {
                if let InputEvent::Blur = event {
                    this.save(window, cx);
                }
            }));
        }
        let mut this = Self {
            state,
            pat,
            query,
            prompt,
            collapsed_files,
            interval,
            max_auto_reviews,
            pause_at_five_hour,
            pause_at_seven_day,
            editor,
            review_model,
            ask_model,
            ui_font,
            code_font,
            repos: Vec::new(),
            next_row: 0,
            locale: settings.locale,
            appearance: settings.appearance,
            light_theme,
            dark_theme,
            hide_whitespace: settings.hide_whitespace,
            knowledge_profile: settings.knowledge_profile,
            allow_external_commands: settings.allow_external_commands,
            allow_network: settings.allow_network,
            knowledge,
            knowledge_loaded,
            message: None,
            category: Category::General,
            search,
            keybindings,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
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
    fn pick_repo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("settings.pick_clone").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| match github_repo_of(&path) {
                Some(repo) => {
                    this.repos.retain(|r| !r.repo.eq_ignore_ascii_case(&repo));
                    this.add_repo(repo, path, cx);
                    this.save(window, cx);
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

    /// Validates and saves every setting. Called whenever one changes, and
    /// when the view closes so a field still being edited is kept.
    pub(crate) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut settings = self.state.read(cx).settings.clone();
        settings.query = self.query.read(cx).value().to_string();
        settings.prompt = self.prompt.read(cx).value().to_string();
        settings.collapsed_files = parse_patterns(&self.collapsed_files.read(cx).value());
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
        for (font, family, size) in [
            (
                &self.ui_font,
                &mut settings.ui_font_family,
                &mut settings.ui_font_size,
            ),
            (
                &self.code_font,
                &mut settings.code_font_family,
                &mut settings.code_font_size,
            ),
        ] {
            let typed = font.size.read(cx).value();
            let Some(points) = parse_font_size(&typed, font.sizes.clone()) else {
                self.message = Some((
                    false,
                    t!(
                        "settings.bad_font_size",
                        min = font.sizes.start(),
                        max = font.sizes.end()
                    )
                    .to_string(),
                ));
                cx.notify();
                return;
            };
            if points.to_string() != typed.as_ref() {
                font.size
                    .update(cx, |i, cx| i.set_value(points.to_string(), window, cx));
            }
            *family = font.family.clone();
            *size = points;
        }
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
        settings.light_theme = self.light_theme.name.clone();
        settings.dark_theme = self.dark_theme.name.clone();
        settings.hide_whitespace = self.hide_whitespace;
        settings.knowledge_profile = self.knowledge_profile;
        settings.allow_external_commands = self.allow_external_commands;
        settings.allow_network = self.allow_network;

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
    view: WeakEntity<SettingsView>,
) -> impl IntoElement {
    let input = input.clone();
    h_flex()
        .gap_2()
        .child(div().w(px(120.)).child(label))
        .child(div().flex_1().min_w_0().child(Input::new(&input)))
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
                            let view = view.clone();
                            let selector = format!("model-choice-{id}-{value}");
                            PopupMenuItem::element(move |_, _| {
                                let selector = selector.clone();
                                div().debug_selector(move || selector).child(label.clone())
                            })
                            .on_click(move |_, window, cx| {
                                input.update(cx, |i, cx| i.set_value(value, window, cx));
                                view.update(cx, |v, cx| v.save(window, cx)).ok();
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

/// A group of settings, listed on the left of the settings view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    General,
    GitHub,
    Reviews,
    Claude,
    Repositories,
    Keybindings,
    Tools,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::General,
        Category::GitHub,
        Category::Reviews,
        Category::Claude,
        Category::Repositories,
        Category::Keybindings,
        Category::Tools,
    ];

    fn id(self) -> &'static str {
        match self {
            Category::General => "general",
            Category::GitHub => "github",
            Category::Reviews => "reviews",
            Category::Claude => "claude",
            Category::Repositories => "repositories",
            Category::Keybindings => "keys",
            Category::Tools => "tools",
        }
    }

    fn label(self) -> String {
        match self {
            Category::General => t!("settings.cat_general"),
            Category::GitHub => t!("settings.cat_github"),
            Category::Reviews => t!("settings.cat_reviews"),
            Category::Claude => t!("settings.cat_claude"),
            Category::Repositories => t!("settings.repos"),
            Category::Keybindings => t!("settings.cat_keys"),
            Category::Tools => t!("settings.tools"),
        }
        .to_string()
    }
}

/// One setting: its label and hint (both searched) and its control.
struct Entry {
    category: Category,
    label: String,
    hint: Option<String>,
    /// Puts the control under the label instead of beside it, for wide ones.
    stacked: bool,
    control: AnyElement,
}

impl Entry {
    fn matches(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        self.label.to_lowercase().contains(&query)
            || self
                .hint
                .as_ref()
                .is_some_and(|h| h.to_lowercase().contains(&query))
    }
}

fn entry(
    category: Category,
    label: impl Into<String>,
    hint: Option<String>,
    control: impl IntoElement,
) -> Entry {
    Entry {
        category,
        label: label.into(),
        hint,
        stacked: false,
        control: control.into_any_element(),
    }
}

fn stacked(
    category: Category,
    label: impl Into<String>,
    hint: Option<String>,
    control: impl IntoElement,
) -> Entry {
    Entry {
        stacked: true,
        ..entry(category, label, hint, control)
    }
}

/// The size of a theme card's picture of the window.
const THEME_CARD_WIDTH: f32 = 92.;
const THEME_CARD_HEIGHT: f32 = 56.;
/// The width of the list column in a theme card's picture.
const THEME_CARD_LIST: f32 = 24.;

/// A small picture of the window in `p`'s colors: a list column, two text
/// lines, and an accent pill.
fn window_picture(p: &Palette) -> gpui::Div {
    h_flex()
        .size_full()
        .bg(c(p.bg))
        .child(
            v_flex()
                .h_full()
                .w(px(THEME_CARD_LIST))
                .flex_none()
                .gap_1()
                .p_1()
                .border_r_1()
                .border_color(c(p.line))
                .child(
                    div()
                        .h_1()
                        .rounded(radius::SM)
                        .bg(c(p.surface))
                        .border_1()
                        .border_color(c(p.line)),
                )
                .child(div().h_1().rounded(radius::SM).bg(c(p.line))),
        )
        .child(
            v_flex()
                .flex_1()
                .gap_1()
                .p_1p5()
                .child(div().h_1().w_3_4().rounded(radius::SM).bg(c(p.fg)))
                .child(div().h_1().w_1_2().rounded(radius::SM).bg(c(p.muted)))
                .child(div().h_1().w_1_3().rounded(radius::SM).bg(c(p.accent))),
        )
}

/// An appearance choice: a picture of the window in the chosen light or
/// dark theme (half and half for System) above its name. The chosen card
/// has an accent outline.
fn theme_card(
    p: &Palette,
    (light, dark): (&Palette, &Palette),
    appearance: Appearance,
    id: &'static str,
    label: String,
    selected: bool,
) -> gpui::Stateful<gpui::Div> {
    let picture = match appearance {
        Appearance::Light => window_picture(light),
        Appearance::Dark => window_picture(dark),
        // The light window's left half beside the dark window's right half.
        Appearance::System => {
            let half = |p: &Palette, right: bool| {
                div().w_1_2().h_full().relative().overflow_hidden().child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .w(px(THEME_CARD_WIDTH))
                        .when(right, |d| d.right_0())
                        .child(window_picture(p)),
                )
            };
            h_flex()
                .size_full()
                .child(half(light, false))
                .child(half(dark, true))
        }
    };
    v_flex()
        .id(id)
        .debug_selector(move || id.into())
        .gap_1()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .w(px(THEME_CARD_WIDTH))
                .h(px(THEME_CARD_HEIGHT))
                .overflow_hidden()
                .rounded(radius::LG)
                .border_2()
                .border_color(c(if selected { p.accent } else { p.line }))
                .child(picture),
        )
        .child(
            div()
                .text_size(text::SM)
                .text_color(c(if selected { p.fg } else { p.muted }))
                .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(label),
        )
}

/// The width of a control beside its label.
const CONTROL_WIDTH: f32 = 300.;
/// The width of the category list.
const NAV_WIDTH: f32 = 200.;

fn row(e: Entry, p: &Palette) -> impl IntoElement {
    let text = v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(div().font_weight(FontWeight::MEDIUM).child(e.label.clone()))
        .children(e.hint.clone().map(|h| kit::hint(p, h)));
    let row = if e.stacked {
        v_flex()
            .gap_2()
            .child(text)
            .child(div().w_full().child(e.control))
    } else {
        h_flex()
            .items_start()
            .gap_6()
            .child(text)
            .child(div().flex_none().w(px(CONTROL_WIDTH)).child(e.control))
    };
    row.py_3().border_b_1().border_color(c(p.line))
}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let tools = self.state.read(cx).tools.clone();
        let view = cx.entity().downgrade();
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
                        .min_w_0()
                        .truncate()
                        .font_family(mono.clone())
                        .text_color(c(p.muted))
                        .child(r.path.display().to_string()),
                )
                .child(
                    kit::icon_button(
                        SharedString::from(format!("repo-remove-{id}")),
                        crate::icons::IconName::Trash,
                        t!("settings.remove_repo").to_string(),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.repos.retain(|r| r.id != id);
                        this.save(window, cx);
                    })),
                )
        }));
        // The chosen segment also gets an `accent` outline: the selected
        // fill alone is faint next to its neighbors.
        let segment = |id: &'static str, label: String, selected: bool| {
            Button::new(id)
                .small()
                .outline()
                .selected(selected)
                .when(selected, |b| b.border_color(c(p.accent)))
                .label(label)
        };
        let themes = (
            crate::theme::theme_named(&self.light_theme.name, false),
            crate::theme::theme_named(&self.dark_theme.name, true),
        );
        let appearance = h_flex().gap_2().children(
            [
                (
                    Appearance::System,
                    "appearance-system",
                    t!("settings.appearance_system"),
                ),
                (
                    Appearance::Light,
                    "appearance-light",
                    t!("settings.appearance_light"),
                ),
                (
                    Appearance::Dark,
                    "appearance-dark",
                    t!("settings.appearance_dark"),
                ),
            ]
            .map(|(a, id, label)| {
                theme_card(p, themes, a, id, label.to_string(), self.appearance == a).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.appearance = a;
                        this.save(window, cx);
                    }),
                )
            }),
        );
        let language = h_flex().gap_1().children(
            [
                (Locale::En, "locale-en", "English"),
                (Locale::Ja, "locale-ja", "日本語"),
            ]
            .map(|(l, id, label)| {
                div().debug_selector(move || id.into()).child(
                    segment(id, label.to_string(), self.locale == l).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.locale = l;
                            this.save(window, cx);
                        },
                    )),
                )
            }),
        );
        let percent = |input: &Entity<InputState>, name: String| {
            h_flex()
                .gap_1()
                .child(div().w(px(56.)).child(name))
                .child(div().w(px(72.)).child(Input::new(input)))
                .child("%")
        };
        use Category::*;
        let entries = vec![
            entry(
                General,
                t!("settings.appearance"),
                Some(t!("settings.appearance_hint").to_string()),
                appearance,
            ),
            entry(
                General,
                t!("settings.light_theme"),
                Some(t!("settings.light_theme_hint").to_string()),
                self.light_theme.control("light-theme"),
            ),
            entry(
                General,
                t!("settings.dark_theme"),
                Some(t!("settings.dark_theme_hint").to_string()),
                self.dark_theme.control("dark-theme"),
            ),
            entry(
                General,
                t!("settings.ui_font"),
                Some(t!("settings.ui_font_hint").to_string()),
                self.ui_font.control("ui-font"),
            ),
            entry(
                General,
                t!("settings.code_font"),
                Some(t!("settings.code_font_hint").to_string()),
                self.code_font.control("code-font"),
            ),
            entry(
                General,
                t!("settings.language"),
                Some(t!("settings.language_hint").to_string()),
                language,
            ),
            entry(
                General,
                t!("settings.editor"),
                Some(t!("settings.editor_hint").to_string()),
                Input::new(&self.editor),
            ),
            entry(
                General,
                t!("settings.hide_whitespace"),
                Some(t!("settings.hide_whitespace_hint").to_string()),
                div().debug_selector(|| "hide-whitespace".into()).child(
                    Switch::new("hide-whitespace")
                        .checked(self.hide_whitespace)
                        .on_click(cx.listener(|this, on: &bool, window, cx| {
                            this.hide_whitespace = *on;
                            this.save(window, cx);
                        })),
                ),
            ),
            stacked(
                General,
                t!("settings.collapsed_files"),
                Some(t!("settings.collapsed_files_hint").to_string()),
                div()
                    .debug_selector(|| "collapsed-files".into())
                    .child(Textarea::new(&self.collapsed_files)),
            ),
            entry(
                GitHub,
                t!("settings.pat"),
                None,
                Input::new(&self.pat).mask_toggle(),
            ),
            entry(GitHub, t!("settings.query"), None, Input::new(&self.query)),
            entry(
                GitHub,
                t!("settings.poll_interval"),
                Some(t!("settings.seconds_min").to_string()),
                div().w(px(120.)).child(Input::new(&self.interval)),
            ),
            entry(
                Reviews,
                t!("settings.max_auto_reviews"),
                Some(t!("settings.max_auto_reviews_hint").to_string()),
                div().w(px(120.)).child(Input::new(&self.max_auto_reviews)),
            ),
            entry(
                Reviews,
                t!("settings.usage_limit"),
                Some(t!("settings.usage_limit_hint").to_string()),
                v_flex()
                    .gap_2()
                    .child(percent(
                        &self.pause_at_five_hour,
                        t!("settings.five_hour").to_string(),
                    ))
                    .child(percent(
                        &self.pause_at_seven_day,
                        t!("settings.seven_day").to_string(),
                    )),
            ),
            stacked(
                Reviews,
                t!("settings.prompt"),
                None,
                Textarea::new(&self.prompt),
            ),
            stacked(
                Claude,
                t!("settings.models"),
                Some(t!("settings.model_hint").to_string()),
                v_flex()
                    .gap_2()
                    .child(model_row(
                        "review-model",
                        t!("settings.review_model").into(),
                        &self.review_model,
                        view.clone(),
                    ))
                    .child(model_row(
                        "ask-model",
                        t!("settings.ask_model").into(),
                        &self.ask_model,
                        view.clone(),
                    )),
            ),
            entry(
                Claude,
                t!("settings.knowledge_enabled"),
                Some(t!("settings.knowledge_hint").to_string()),
                div().debug_selector(|| "knowledge-profile".into()).child(
                    Switch::new("knowledge-profile")
                        .checked(self.knowledge_profile)
                        .on_click(cx.listener(|this, on: &bool, window, cx| {
                            this.knowledge_profile = *on;
                            this.save(window, cx);
                        })),
                ),
            ),
            entry(
                Claude,
                t!("settings.external_commands"),
                Some(t!("settings.external_commands_hint").to_string()),
                div().debug_selector(|| "external-commands".into()).child(
                    Switch::new("external-commands")
                        .checked(self.allow_external_commands)
                        .on_click(cx.listener(|this, on: &bool, window, cx| {
                            this.allow_external_commands = *on;
                            this.save(window, cx);
                        })),
                ),
            ),
            entry(
                Claude,
                t!("settings.network"),
                Some(t!("settings.network_hint").to_string()),
                div().debug_selector(|| "network".into()).child(
                    Switch::new("network")
                        .checked(self.allow_network)
                        .on_click(cx.listener(|this, on: &bool, window, cx| {
                            this.allow_network = *on;
                            this.save(window, cx);
                        })),
                ),
            ),
            stacked(
                Claude,
                t!("settings.knowledge"),
                None,
                v_flex()
                    .gap_1()
                    .child(Textarea::new(&self.knowledge))
                    .children(knowledge_status.map(|(ok, m)| {
                        div()
                            .text_size(text::SM)
                            .text_color(if ok { c(p.muted) } else { c(p.severity[0].0) })
                            .child(m)
                    })),
            ),
            stacked(
                Repositories,
                t!("settings.repos"),
                None,
                v_flex()
                    .gap_2()
                    .items_start()
                    .child(div().w_full().child(repos))
                    .child(
                        Button::new("repo-add")
                            .small()
                            .outline()
                            .label(t!("settings.add_repo").to_string())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.pick_repo(window, cx)),
                            ),
                    ),
            ),
            entry(
                Keybindings,
                t!("settings.cat_keys"),
                Some(t!("settings.keys_hint").to_string()),
                div().debug_selector(|| "settings-keys-open".into()).child(
                    Button::new("settings-keys-open")
                        .small()
                        .outline()
                        .label(t!("settings.keys_open").to_string())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.category = Category::Keybindings;
                            this.search.update(cx, |s, cx| s.set_value("", window, cx));
                            cx.notify();
                        })),
                ),
            ),
            stacked(
                Tools,
                t!("settings.tools_found"),
                None,
                v_flex()
                    .gap_1()
                    .text_size(text::SM)
                    .child(tool_line("claude", tools.claude.clone()))
                    .child(tool_line("git", tools.git.clone())),
            ),
        ];
        let query = self.search.read(cx).value().trim().to_string();
        let searching = !query.is_empty();
        let shown: Vec<Entry> = entries
            .into_iter()
            .filter(|e| {
                if searching {
                    e.matches(&query)
                } else {
                    e.category == self.category
                }
            })
            .collect();
        let mut content = v_flex()
            .id("settings-content")
            .flex_1()
            .min_w_0()
            .px_6()
            .py_4()
            .overflow_y_scrollbar();
        if searching {
            if shown.is_empty() {
                content = content.child(kit::hint(p, t!("settings.no_match").to_string()));
            }
            let mut last = None;
            for e in shown {
                if last != Some(e.category) {
                    last = Some(e.category);
                    content =
                        content.child(kit::section_heading(p, e.category.label()).mt_4().mb_1());
                }
                content = content.child(row(e, p));
            }
        } else {
            content = content.child(
                div()
                    .text_size(text::TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb_2()
                    .child(self.category.label()),
            );
            if self.category == Category::Keybindings {
                content = content.child(self.keybindings.clone());
            } else {
                content = content.children(shown.into_iter().map(|e| row(e, p)));
            }
        }
        let nav = v_flex()
            .flex_none()
            .w(px(NAV_WIDTH))
            .p_2()
            .gap_0p5()
            .border_r_1()
            .border_color(c(p.line))
            .child(
                div().pb_2().child(
                    Input::new(&self.search).small().prefix(
                        gpui_component::Icon::new(IconName::Search)
                            .small()
                            .text_color(c(p.muted)),
                    ),
                ),
            )
            .children(Category::ALL.map(|cat| {
                let selected = !searching && self.category == cat;
                let id = format!("settings-cat-{}", cat.id());
                div()
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id.clone())
                    .px_2()
                    .py_1p5()
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(if selected {
                        c(p.line)
                    } else {
                        gpui::transparent_black()
                    })
                    .when(selected, |d| d.bg(c(p.surface)))
                    .hover(|d| d.bg(c(p.surface)))
                    .cursor_pointer()
                    .text_color(if selected { c(p.fg) } else { c(p.muted) })
                    .child(cat.label())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.category = cat;
                        this.search.update(cx, |s, cx| s.set_value("", window, cx));
                        cx.notify();
                    }))
            }));
        let status = match &self.message {
            Some((ok, m)) => div()
                .debug_selector(|| "settings-status".into())
                .text_color(if *ok { c(p.ok) } else { c(p.severity[0].0) })
                .child(m.clone()),
            None => div()
                .debug_selector(|| "settings-status".into())
                .child(t!("settings.applies_now").to_string()),
        };
        // Escape and a click outside close the panel too; the button shows
        // how, as the close button of Zed's modals does.
        let close = div().absolute().top_2().right_2().child(
            Button::new("settings-close")
                .ghost()
                .xsmall()
                .icon(IconName::Close)
                .tooltip_with_action(
                    t!("root.close_settings").to_string(),
                    &crate::ui::root::CloseSettings,
                    Some("Settings"),
                )
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(crate::ui::root::CloseSettings), cx)
                }),
        );
        v_flex()
            .id("settings-view")
            .debug_selector(|| "settings-view".into())
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(c(p.bg))
            .text_size(text::MD)
            .text_color(c(p.fg))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(nav)
                    .child(content),
            )
            .child(
                h_flex()
                    .flex_none()
                    .px_3()
                    .py_1p5()
                    .border_t_1()
                    .border_color(c(p.line))
                    .font_family(mono.clone())
                    .text_size(text::XS)
                    .text_color(c(p.muted))
                    .child(status),
            )
            .child(close)
    }
}

#[cfg(test)]
impl SettingsView {
    pub fn keybindings_for_test(&self) -> Entity<KeybindingsView> {
        self.keybindings.clone()
    }

    pub fn search_for_test(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |s, cx| s.set_value(query.to_string(), window, cx));
        cx.notify();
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
