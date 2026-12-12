use std::collections::{BTreeSet, HashSet};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Selectable, Sizable, h_flex, v_flex};
use periscope_core::note::{CodeExcerpt, Effort, PointTarget, ReviewNote, ReviewPoint, Severity};
use periscope_core::pr::{CiState, PrKey};
use periscope_core::quote::{Source, quote};
use rust_i18n::t;

use crate::app_state::{AppState, PrBody, ReviewDisplay};
use crate::icons::IconName;
use crate::theme::{Palette, c, palette, severity_colors};
use crate::theme::{alpha, radius, text};
use crate::ui::find::{self, FindBar, FindOp, Findable};
use crate::ui::kit;
use crate::ui::pr_list::severity_label;
use crate::ui::root::OpenSettings;
use crate::ui::{call_tree, diagram};

/// The width of the severity badge column beside review points.
const SEVERITY_COLUMN: f32 = 72.;

const SEVERITIES: [Severity; 4] = [
    Severity::Must,
    Severity::Should,
    Severity::Question,
    Severity::Nit,
];

/// Asks for the diff at a review point's lines.
pub struct RevealPoint(pub PointTarget);

impl gpui::EventEmitter<RevealPoint> for NotePane {}

/// Asks for a review point to be quoted into the question, as this Markdown.
pub struct QuotePoint(pub String);

impl gpui::EventEmitter<QuotePoint> for NotePane {}

pub struct NotePane {
    state: Entity<AppState>,
    /// Severities whose review points are shown.
    pub shown: BTreeSet<Severity>,
    pub scene: usize,
    /// `None` shows the diagram without step emphasis.
    pub step: Option<usize>,
    /// Call tree nodes folded shut.
    pub collapsed: HashSet<String>,
    /// The review point last clicked, by its place among those shown.
    pub last_point: Option<usize>,
    /// The PR and reviewed head the diagram position belongs to; a new
    /// selection or a new note starts the diagram over.
    shown_for: Option<(PrKey, Option<String>)>,
    pub find: FindBar,
    _subscriptions: Vec<Subscription>,
}

impl NotePane {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find = FindBar::new(find::Pane::Note, window, cx);
        let find_subscription = find::subscribe(&find.input, window, cx);
        let subscriptions = vec![
            find_subscription,
            cx.observe(&state, |this, state, cx| {
                let state = state.read(cx);
                let selected = state.selected.clone().map(|k| {
                    let head = state
                        .records
                        .get(&k)
                        .and_then(|r| r.reviewed_head_sha.clone());
                    (k, head)
                });
                if selected != this.shown_for {
                    this.shown_for = selected;
                    this.scene = 0;
                    this.step = None;
                    this.collapsed.clear();
                }
                cx.notify();
            }),
        ];
        Self {
            state,
            shown: SEVERITIES.into_iter().collect(),
            scene: 0,
            step: None,
            collapsed: HashSet::new(),
            last_point: None,
            shown_for: None,
            find,
            _subscriptions: subscriptions,
        }
    }

    /// The review points the filter lets through.
    pub fn visible_points<'a>(&self, note: &'a ReviewNote) -> Vec<&'a ReviewPoint> {
        note.review_points
            .iter()
            .filter(|r| self.shown.contains(&r.severity))
            .collect()
    }

    /// Review point `ix` among those shown, quoted for the question.
    pub fn point_quote(&self, ix: usize, cx: &App) -> Option<String> {
        let state = self.state.read(cx);
        let note = state
            .selected
            .as_ref()
            .and_then(|k| state.records.get(k))
            .and_then(|r| r.note.as_ref())?;
        let r = *self.visible_points(note).get(ix)?;
        Some(quote(
            &Source::ReviewPoint {
                severity: severity_label(r.severity),
                location: &r.location,
            },
            &format!("**{}**\n\n{}", r.title, r.detail),
        ))
    }

    pub fn set_shown(&mut self, severity: Severity, on: bool, cx: &mut Context<Self>) {
        if on {
            self.shown.insert(severity);
        } else {
            self.shown.remove(&severity);
        }
        cx.notify();
    }

    pub fn toggle_call(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.collapsed.remove(id) {
            self.collapsed.insert(id.to_string());
        }
        cx.notify();
    }

    pub fn step_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let Some(scene) = state
            .selected
            .as_ref()
            .and_then(|k| state.records.get(k))
            .and_then(|r| r.note.as_ref())
            .and_then(|n| n.diagram.as_ref())
            .and_then(|d| {
                d.scenes
                    .get(self.scene.min(d.scenes.len().saturating_sub(1)))
            })
        else {
            return;
        };
        let last = scene.steps.len() as isize - 1;
        let next = self
            .step
            .map_or(if delta > 0 { 0 } else { last }, |s| s as isize + delta);
        self.step = (0..=last).contains(&next).then_some(next as usize);
        cx.notify();
    }
}

fn section(title: SharedString, p: &Palette) -> impl IntoElement {
    kit::section_heading(p, title).mt_4().mb_2()
}

impl Findable for NotePane {
    fn find(&mut self, op: FindOp, window: &mut Window, cx: &mut Context<Self>) {
        self.find.run(op, None, window, cx);
        cx.notify();
    }
}

impl Render for NotePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scroll = find::begin(find::Pane::Note, window, cx);
        let body = self.body(&scroll, cx);
        find::flush(cx);
        let bar = self.find.render(palette(cx), find::handler(cx), cx);
        find::frame(bar, body)
    }
}

impl NotePane {
    fn body(&mut self, scroll: &ScrollHandle, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let state = self.state.read(cx);
        let body = v_flex()
            .id("note-pane")
            .debug_selector(|| "note-pane".into())
            .size_full()
            .bg(c(p.bg))
            .p_4()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .vertical_scrollbar(scroll);
        let Some(pr) = state.selected_summary() else {
            return body.child(
                div()
                    .text_color(c(p.muted))
                    .child(t!("note.no_selection").to_string()),
            );
        };
        let key = pr.key.clone();
        let record = state.records.get(&key);
        let note = record.and_then(|r| r.note.as_ref());
        let display = state.review_display(&key);

        let mut panel = kit::panel(p)
            .id(SharedString::from(format!("note-{}", key.file_stem())))
            .debug_selector({
                let id = format!("note-{}", key.file_stem());
                move || id
            })
            .text_size(text::BASE)
            .line_height(gpui::relative(1.65))
            .text_color(c(p.fg))
            .child(self.meta_line(state, &key, p))
            .child(
                div()
                    .mt_1()
                    .text_size(text::TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(gpui::relative(1.3))
                    .child(pr.title.clone()),
            )
            .child(self.facts(state, &key, note, p));

        if let Some(ReviewDisplay::Failed(reason)) = &display {
            panel = panel.child(self.failure(reason.clone(), &key, state, p));
        }
        if let Some(ReviewDisplay::Interrupted) = &display {
            panel = panel.child(self.failure(t!("job.interrupted").to_string(), &key, state, p));
        }

        match note {
            None => {
                let msg = match display {
                    Some(ReviewDisplay::Waiting) => t!("job.waiting"),
                    Some(ReviewDisplay::Running) => t!("note.running"),
                    _ if state.is_unconfigured(&key) => t!("list.unconfigured"),
                    _ => t!("note.none"),
                };
                panel = panel
                    .child(div().mt_4().text_color(c(p.muted)).child(msg.to_string()))
                    .when_some(self.start_button(state, &key, display.as_ref()), |el, b| {
                        el.child(div().mt_3().child(b))
                    });
            }
            Some(note) => {
                panel = panel
                    .child(section(t!("note.summary").into(), p))
                    .child(
                        div()
                            .debug_selector(|| "note-summary".into())
                            .child(md("note-summary", &note.summary)),
                    )
                    .children(note.key_changes.iter().enumerate().map(|(i, k)| {
                        h_flex().items_start().gap_2().child("•").child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(md(format!("note-change-{i}"), k)),
                        )
                    }))
                    .child(section(t!("note.focus").into(), p))
                    .child(
                        div()
                            .bg(c(p.accent_soft))
                            .border_1()
                            .border_color(c(p.accent).opacity(alpha::SOFT_BORDER))
                            .rounded(radius::MD)
                            .p_3()
                            .child(md("note-focus", &note.focus)),
                    )
                    .when(!note.call_tree.is_empty(), |el| {
                        el.child(section(t!("note.call_tree").into(), p))
                            .child(call_tree::render(
                                &note.call_tree,
                                &self.collapsed,
                                &match state.bodies.get(&key) {
                                    Some(PrBody::Loaded { files, .. }) => note
                                        .call_tree
                                        .iter()
                                        .filter_map(|n| Some((n.id.clone(), n.target(files)?)))
                                        .collect(),
                                    _ => Default::default(),
                                },
                                p,
                                &mono,
                                std::rc::Rc::new(
                                    cx.listener(|this, id: &String, _, cx| {
                                        this.toggle_call(id, cx)
                                    }),
                                ),
                                std::rc::Rc::new(cx.listener(|_, target: &PointTarget, _, cx| {
                                    cx.emit(RevealPoint(target.clone()))
                                })),
                            ))
                    })
                    .child(section(t!("note.review_points").into(), p))
                    .child(self.filters(note, p, cx))
                    .children(
                        self.visible_points(note)
                            .into_iter()
                            .enumerate()
                            .map(|(i, r)| point_view(r, i, p, &mono, cx)),
                    );
                if let Some(d) = &note.diagram {
                    panel = panel
                        .child(section(
                            format!("{} · {}", t!("note.diagram"), d.title).into(),
                            p,
                        ))
                        .child(self.diagram_view(d, p, &mono, cx));
                }
                if !note.open_threads.is_empty() {
                    panel = panel
                        .child(section(t!("note.open_threads").into(), p))
                        .children(note.open_threads.iter().enumerate().map(|(i, o)| {
                            v_flex()
                                .mb_2()
                                .child(md(format!("note-thread-{i}"), &o.summary))
                                .children(o.location.clone().map(|l| {
                                    div()
                                        .font_family(mono.clone())
                                        .text_size(text::SM)
                                        .text_color(c(p.muted))
                                        .child(l)
                                }))
                        }));
                }
            }
        }

        body.child(panel).child(
            div()
                .mt_3()
                .text_size(text::SM)
                .text_color(c(p.muted))
                .child(t!("note.footer").to_string()),
        )
    }
}

impl NotePane {
    /// The line above the title: `owner/repo#n · author → base · head`,
    /// mono and `muted`.
    fn meta_line(&self, state: &AppState, key: &PrKey, p: &'static Palette) -> impl IntoElement {
        let pr = state.selected_summary();
        let base = match state.bodies.get(key) {
            Some(PrBody::Loaded { meta, .. }) => Some(meta.base_ref.clone()),
            _ => pr.map(|pr| pr.base_ref.clone()).filter(|b| !b.is_empty()),
        };
        let mut line = h_flex()
            .debug_selector(|| "note-meta".into())
            .flex_wrap()
            .gap_1p5()
            .text_size(text::XS)
            .text_color(c(p.muted))
            .child(key.to_string());
        if let Some(pr) = pr {
            line = line
                .child("·")
                .child(crate::ui::avatar::avatar(&pr.author, false, 14., p))
                .child(match &base {
                    Some(base) => format!("{} → {base}", pr.author),
                    None => pr.author.clone(),
                })
                .child("·")
                .child(pr.head_sha.chars().take(7).collect::<String>());
        }
        match crate::theme::mono_family() {
            Some(mono) => line.font_family(mono),
            None => line,
        }
    }

    /// The facts under the title as quiet chips: the diff's size with its
    /// additions and deletions colored, CI in its state's color, the review
    /// state, and the effort.
    fn facts(
        &self,
        state: &AppState,
        key: &PrKey,
        note: Option<&ReviewNote>,
        p: &'static Palette,
    ) -> impl IntoElement {
        let pr = state.selected_summary();
        let mut chips: Vec<gpui::Div> = Vec::new();
        if let Some(PrBody::Loaded { files, .. }) = state.bodies.get(key) {
            let (add, del) = files
                .iter()
                .fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
            chips.push(
                kit::fact_chip(p)
                    .debug_selector(|| "fact-files".into())
                    .child(t!("facts.file_count", n = files.len()).to_string())
                    .child(div().text_color(c(p.ok)).child(format!("+{add}")))
                    .child(
                        div()
                            .text_color(c(p.severity[0].0))
                            .child(format!("−{del}")),
                    ),
            );
        }
        let ci = pr.and_then(|pr| pr.ci).map(|ci| match ci {
            CiState::Passed => (p.ok, t!("ci.passed")),
            CiState::Failed => (p.severity[0].0, t!("ci.failed")),
            CiState::Running => (p.severity[1].0, t!("ci.running")),
        });
        if let Some((color, label)) = ci {
            chips.push(
                kit::fact_chip(p)
                    .debug_selector(|| "fact-ci".into())
                    .text_color(c(color))
                    .child("●")
                    .child(label.to_string()),
            );
        } else if let Some(n) = note.filter(|n| !n.ci.is_empty()) {
            chips.push(kit::fact_chip(p).child(format!("CI {}", n.ci)));
        }
        if let Some(n) = note {
            if !n.review_state.is_empty() {
                chips.push(kit::fact_chip(p).child(n.review_state.clone()));
            }
            let effort = match n.effort {
                Effort::S => "S",
                Effort::M => "M",
                Effort::L => "L",
            };
            chips.push(
                kit::fact_chip(p)
                    .child(t!("facts.effort").to_string())
                    .child(div().text_color(c(p.fg)).child(effort)),
            );
        }
        h_flex().flex_wrap().gap_1p5().mt_2().children(chips)
    }

    /// What lets the user get a first note for a PR without one.
    fn start_button(
        &self,
        state: &AppState,
        key: &PrKey,
        display: Option<&ReviewDisplay>,
    ) -> Option<AnyElement> {
        let entity = self.state.clone();
        let key = key.clone();
        let (id, button) = if !state.has_pat {
            let id = "note-open-settings";
            (
                id,
                Button::new(id)
                    .label(t!("root.settings").to_string())
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx)),
            )
        } else if state.is_unconfigured(&key) {
            let repo = key.repo_full_name();
            let id = "note-set-clone";
            (
                id,
                Button::new(id)
                    .label(t!("list.set_clone").to_string())
                    .on_click(move |_, _, cx: &mut App| {
                        entity.update(cx, |s, cx| s.pick_clone_path(repo.clone(), cx));
                    }),
            )
        } else if display.is_none() {
            let id = "note-start-review";
            (
                id,
                Button::new(id)
                    .label(t!("note.start_review").to_string())
                    .on_click(move |_, _, cx: &mut App| {
                        entity.update(cx, |s, cx| s.rereview(&key, cx));
                    }),
            )
        } else {
            return None;
        };
        Some(
            div()
                .debug_selector(move || id.into())
                .child(button.primary())
                .into_any_element(),
        )
    }

    fn failure(&self, reason: String, key: &PrKey, state: &AppState, p: &Palette) -> AnyElement {
        let entity = self.state.clone();
        let key = key.clone();
        v_flex()
            .items_start()
            .mt_3()
            .p_3()
            .gap_2()
            .rounded(radius::MD)
            .bg(c(p.severity[0].1))
            .text_color(c(p.severity[0].0))
            .child(format!("{}: {reason}", t!("job.failed")))
            .when(state.has_pat && !state.is_unconfigured(&key), |el| {
                el.child(
                    Button::new("note-rereview")
                        .small()
                        .outline()
                        .label(t!("note.rereview", n = key.number).to_string())
                        .on_click(move |_, _, cx: &mut App| {
                            entity.update(cx, |s, cx| s.rereview(&key, cx));
                        }),
                )
            })
            .into_any_element()
    }

    fn filters(&self, note: &ReviewNote, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        h_flex().gap_3().mb_2().children(SEVERITIES.map(|s| {
            let n = note
                .review_points
                .iter()
                .filter(|r| r.severity == s)
                .count();
            let (fg, _) = severity_colors(p, s);
            Checkbox::new(SharedString::from(format!("filter-{}", severity_label(s))))
                .checked(self.shown.contains(&s))
                .label(format!("{} ({n})", severity_label(s)))
                .text_color(fg)
                .on_click(cx.listener(move |this, on: &bool, _, cx| this.set_shown(s, *on, cx)))
        }))
    }

    fn diagram_view(
        &self,
        d: &periscope_core::note::Diagram,
        p: &Palette,
        mono: &SharedString,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let scene_ix = self.scene.min(d.scenes.len().saturating_sub(1));
        let Some(scene) = d.scenes.get(scene_ix) else {
            return div().into_any_element();
        };
        let scenes = h_flex()
            .gap_1()
            .mb_2()
            .children(d.scenes.iter().enumerate().map(|(i, s)| {
                Button::new(SharedString::from(format!("scene-{i}-{}", s.name)))
                    .small()
                    .ghost()
                    .selected(i == scene_ix)
                    .label(s.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.scene = i;
                        this.step = None;
                        cx.notify();
                    }))
            }));
        let caption = self.step.and_then(|i| scene.steps.get(i)).map(|s| {
            let bad = !s.bad.is_empty();
            h_flex()
                .gap_2()
                .mt_2()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_color(c(p.muted))
                        .child(format!(
                            "{}/{}",
                            self.step.unwrap_or(0) + 1,
                            scene.steps.len()
                        )),
                )
                .child(
                    div()
                        .text_color(if bad { c(p.severity[0].0) } else { c(p.fg) })
                        .child(s.text.clone()),
                )
        });
        let dots = h_flex()
            .gap_1()
            .children(scene.steps.iter().enumerate().map(|(i, s)| {
                let current = self.step == Some(i);
                div()
                    .size(px(8.))
                    .rounded_full()
                    .bg(if current { c(p.accent) } else { c(p.line) })
                    .when(!s.bad.is_empty(), |d| {
                        d.border_1().border_color(c(p.severity[0].0))
                    })
            }));
        let nav = h_flex()
            .gap_2()
            .items_center()
            .child(
                Button::new("step-prev")
                    .small()
                    .outline()
                    .label(t!("diagram.prev").to_string())
                    .on_click(cx.listener(|this, _, _, cx| this.step_by(-1, cx))),
            )
            .child(dots)
            .child(
                div().debug_selector(|| "step-next".into()).child(
                    Button::new("step-next")
                        .small()
                        .outline()
                        .label(t!("diagram.next").to_string())
                        .on_click(cx.listener(|this, _, _, cx| this.step_by(1, cx))),
                ),
            );
        // The step controls sit above the diagram and its caption, so they stay
        // put while the caption's height changes from step to step.
        v_flex()
            .child(scenes)
            .when(!scene.steps.is_empty(), |el| el.child(nav))
            .children(caption)
            .child(
                div()
                    .id("diagram-scroll")
                    .mt_2()
                    .overflow_x_scrollbar()
                    .child(diagram::render(scene, self.step, p, mono.clone())),
            )
            .into_any_element()
    }
}

fn point_view(
    r: &ReviewPoint,
    ix: usize,
    p: &Palette,
    mono: &SharedString,
    cx: &Context<NotePane>,
) -> impl IntoElement {
    let location = div()
        .font_family(mono.clone())
        .text_size(text::SM)
        .text_color(c(p.muted))
        .child(r.location.clone());
    let location = match r.target() {
        Some(target) => div()
            .id(SharedString::from(format!("point-open-{ix}")))
            .debug_selector(move || format!("point-open-{ix}"))
            .cursor_pointer()
            .text_color(c(p.accent))
            .hover(|s| s.underline())
            .tooltip(|window, cx| {
                gpui_component::tooltip::Tooltip::new(t!("note.open_in_diff").to_string())
                    .build(window, cx)
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(RevealPoint(target.clone()))))
            .child(location)
            .into_any_element(),
        None => location.into_any_element(),
    };
    let quote_button = div()
        .debug_selector(move || format!("quote-point-{ix}"))
        .child(
            Button::new(SharedString::from(format!("quote-point-{ix}")))
                .ghost()
                .xsmall()
                .icon(IconName::TextQuote)
                .tooltip(t!("note.quote_point").to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.last_point = Some(ix);
                    if let Some(text) = this.point_quote(ix, cx) {
                        cx.emit(QuotePoint(text));
                    }
                })),
        );
    h_flex()
        .id(SharedString::from(format!("point-{ix}")))
        .debug_selector(move || format!("point-{}", severity_label(r.severity)))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _, _, _| this.last_point = Some(ix)),
        )
        .items_start()
        .gap_3()
        .py_2()
        .border_t_1()
        .border_color(c(p.line))
        .child(
            kit::severity_tag(p, r.severity)
                .w(px(SEVERITY_COLUMN))
                .pt_0p5()
                .font_family(mono.clone()),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(r.title.clone()),
                )
                .child(location)
                .child(md(format!("point-detail-{ix}"), &r.detail))
                .children(r.code.as_ref().map(|code| excerpt(code, p, mono))),
        )
        .child(quote_button)
}

fn md(id: impl Into<SharedString>, text: &str) -> AnyElement {
    super::markdown(super::find::Pane::Note, id, text)
}

fn excerpt(code: &CodeExcerpt, p: &Palette, mono: &SharedString) -> impl IntoElement {
    kit::block(p)
        .mt_2()
        .font_family(mono.clone())
        .text_size(text::SM)
        .child(
            div()
                .px_2()
                .py_1()
                .bg(c(p.bg))
                .text_color(c(p.muted))
                .child(code.path.clone()),
        )
        .children(code.lines.iter().enumerate().map(|(i, line)| {
            let n = code.start_line + i as u32;
            let target = code.highlight_line == Some(n);
            h_flex()
                .when(target, |d| {
                    d.border_t_1()
                        .border_b_1()
                        .border_color(c(p.accent))
                        .bg(c(p.accent_soft))
                })
                .child(
                    div()
                        .w(px(44.))
                        .px_2()
                        .text_right()
                        .text_color(c(p.muted))
                        .child(n.to_string()),
                )
                .child(div().whitespace_nowrap().child(line.clone()))
        }))
}
