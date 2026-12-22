use std::collections::{BTreeSet, HashSet};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Selectable, Sizable, h_flex, v_flex};
use periscope_core::note::{CodeExcerpt, PointTarget, ReviewNote, ReviewPoint, Severity};
use periscope_core::pr::PrKey;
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

/// Where the focused review point was last painted, by its place.
type FocusBounds = std::rc::Rc<std::cell::Cell<Option<(usize, gpui::Bounds<gpui::Pixels>)>>>;

/// The width of the severity badge column beside review points.
const SEVERITY_COLUMN: f32 = 72.;
/// The room left above or below a point scrolled into view.
const FOCUS_SCROLL_MARGIN: f32 = 16.;

const SEVERITIES: [Severity; 4] = [
    Severity::Must,
    Severity::Should,
    Severity::Question,
    Severity::Nit,
];

/// Asks for the diff at a review point's lines.
pub struct RevealPoint(pub PointTarget);

impl gpui::EventEmitter<RevealPoint> for NotePane {}

/// How much of a review point the PR's diff shows: its file, and its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InDiff {
    pub file: bool,
    pub lines: bool,
}

/// Where `target` stands in the selected PR's diff; `None` while the PR's
/// files are loading.
fn diff_presence(state: &AppState, key: &PrKey, target: &PointTarget) -> Option<InDiff> {
    match state.bodies.get(key)? {
        PrBody::Loaded { files, .. } => Some(InDiff {
            file: files.iter().any(|f| f.filename == target.path),
            lines: target.in_diff(files),
        }),
        _ => None,
    }
}

pub struct NotePane {
    state: Entity<AppState>,
    /// Severities whose review points are shown.
    pub shown: BTreeSet<Severity>,
    pub scene: usize,
    /// `None` shows the diagram without step emphasis.
    pub step: Option<usize>,
    /// Call tree nodes folded shut.
    pub collapsed: HashSet<String>,
    /// Review points whose edit history is open, by their index in the note.
    pub history_open: HashSet<usize>,
    /// The review point last clicked or moved to with the keyboard, by its
    /// place among those shown.
    pub last_point: Option<usize>,
    /// Whether the keyboard works in this pane: the focused point is then
    /// outlined and shows its keys.
    pub pane_focused: bool,
    /// Where the focused point was last painted, by its place, so the pane
    /// can scroll it into view after a move.
    focus_bounds: FocusBounds,
    /// Set by a keyboard move until the focused point is in view.
    scroll_to_focus: bool,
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
                    this.last_point = None;
                    this.scene = 0;
                    this.step = None;
                    this.collapsed.clear();
                    this.history_open.clear();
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
            history_open: HashSet::new(),
            last_point: None,
            pane_focused: false,
            focus_bounds: Default::default(),
            scroll_to_focus: false,
            shown_for: None,
            find,
            _subscriptions: subscriptions,
        }
    }

    /// The review points the filter lets through.
    pub fn visible_points<'a>(&self, note: &'a ReviewNote) -> Vec<&'a ReviewPoint> {
        self.visible_indexed(note)
            .into_iter()
            .map(|(_, r)| r)
            .collect()
    }

    /// The review points the filter lets through, with their index in the note.
    fn visible_indexed<'a>(&self, note: &'a ReviewNote) -> Vec<(usize, &'a ReviewPoint)> {
        note.review_points
            .iter()
            .enumerate()
            .filter(|(_, r)| self.shown.contains(&r.severity))
            .collect()
    }

    /// Opens or closes the edit history of the note's review point `ix`.
    pub fn toggle_history(&mut self, ix: usize, cx: &mut Context<Self>) {
        if !self.history_open.remove(&ix) {
            self.history_open.insert(ix);
        }
        cx.notify();
    }

    /// The review points shown for the selected PR.
    fn shown_points(&self, cx: &App) -> Vec<ReviewPoint> {
        let state = self.state.read(cx);
        state
            .selected
            .as_ref()
            .and_then(|k| state.records.get(k))
            .and_then(|r| r.note.as_ref())
            .map(|n| self.visible_points(n).into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Moves the focused point by `delta` among those shown (0 keeps it, or
    /// starts on the first) and scrolls it into view.
    pub fn step_point(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = self.shown_points(cx).len();
        if n == 0 {
            self.last_point = None;
            return;
        }
        let next = match self.last_point {
            None => 0,
            Some(i) => (i as isize + delta).clamp(0, n as isize - 1) as usize,
        };
        self.last_point = Some(next);
        self.scroll_to_focus = true;
        cx.notify();
    }

    /// Focuses the review point at `ix` among all of the note's, showing its
    /// severity if the filter hid it, and scrolls it into view.
    pub fn focus_point(&mut self, ix: usize, cx: &mut Context<Self>) {
        let points = {
            let state = self.state.read(cx);
            state
                .selected
                .as_ref()
                .and_then(|k| state.records.get(k))
                .and_then(|r| r.note.as_ref())
                .map(|n| n.review_points.clone())
                .unwrap_or_default()
        };
        let Some(point) = points.get(ix) else {
            return;
        };
        self.shown.insert(point.severity);
        let shown = points[..ix]
            .iter()
            .filter(|r| self.shown.contains(&r.severity))
            .count();
        self.last_point = Some(shown);
        self.scroll_to_focus = true;
        cx.notify();
    }

    fn focused_point(&self, cx: &App) -> Option<ReviewPoint> {
        self.shown_points(cx).into_iter().nth(self.last_point?)
    }

    /// The lines of the focused point, when it names them.
    pub fn focused_target(&self, cx: &App) -> Option<PointTarget> {
        self.focused_point(cx)?.target()
    }

    /// Opens `target`'s file at its first line in the editor. The file need
    /// not be in the diff: the selected PR's worktree has it.
    fn open_in_editor(&mut self, target: &PointTarget, cx: &mut Context<Self>) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        self.state.update(cx, |s, cx| {
            s.open_line_in_editor(&key, &target.path, target.start, false, cx)
        });
    }

    /// Where the focused point stands in the diff, once the PR's files are in.
    pub fn focused_in_diff(&self, cx: &App) -> Option<InDiff> {
        let target = self.focused_target(cx)?;
        let state = self.state.read(cx);
        diff_presence(state, state.selected.as_ref()?, &target)
    }

    /// The focused point as the start of a review comment: its title in bold,
    /// then its detail.
    pub fn focused_comment(&self, cx: &App) -> Option<String> {
        let r = self.focused_point(cx)?;
        Some(format!("**{}**\n\n{}", r.title, r.detail))
    }

    /// Scrolls the focused point into view once it has been painted.
    fn scroll_focus_into_view(
        &mut self,
        scroll: &ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.scroll_to_focus {
            return;
        }
        match (self.focus_bounds.get(), self.last_point) {
            (Some((ix, b)), Some(want)) if ix == want => {
                let view = scroll.bounds();
                let mut offset = scroll.offset();
                let margin = gpui::px(FOCUS_SCROLL_MARGIN);
                if b.top() < view.top() {
                    offset.y += view.top() - b.top() + margin;
                } else if b.bottom() > view.bottom() {
                    offset.y -=
                        (b.bottom() - view.bottom() + margin).min(b.top() - view.top() - margin);
                }
                scroll.set_offset(offset);
                self.scroll_to_focus = false;
                window.refresh();
            }
            _ => {
                let this = cx.entity().downgrade();
                window.on_next_frame(move |_, cx| {
                    this.update(cx, |_, cx| cx.notify()).ok();
                });
            }
        }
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
        self.scroll_focus_into_view(&scroll, window, cx);
        let body = self.body(&scroll, window, cx);
        find::flush(cx);
        let bar = self.find.render(palette(cx), find::handler(cx), cx);
        find::frame(bar, body)
    }
}

impl NotePane {
    fn body(
        &mut self,
        scroll: &ScrollHandle,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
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
            .text_color(c(p.fg));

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
                    // The first heading starts at the top of the pane, as
                    // the PR pane's title does, without a section's top margin.
                    .child(kit::section_heading(p, t!("note.summary")).mb_2())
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
                                &note
                                    .call_tree
                                    .iter()
                                    .filter_map(|n| {
                                        let target = n.target()?;
                                        let in_diff = diff_presence(state, &key, &target);
                                        Some((n.id.clone(), (target, in_diff)))
                                    })
                                    .collect(),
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
                                std::rc::Rc::new(cx.listener(
                                    |this, target: &PointTarget, _, cx| {
                                        this.open_in_editor(target, cx)
                                    },
                                )),
                            ))
                    });
                if let Some(d) = &note.diagram {
                    panel = panel
                        .child(section(
                            format!("{} · {}", t!("note.diagram"), d.title).into(),
                            p,
                        ))
                        .child(self.diagram_view(d, p, &mono, cx));
                }
                panel = panel.child(self.points_heading(note, p, cx)).children(
                    self.visible_indexed(note)
                        .into_iter()
                        .enumerate()
                        .map(|(i, (note_ix, r))| {
                            let in_diff = r.target().and_then(|t| diff_presence(state, &key, &t));
                            let focus =
                                (self.pane_focused && self.last_point == Some(i)).then(|| {
                                    (
                                        self.focus_bounds.clone(),
                                        point_keys(p, in_diff, window, cx).into_any_element(),
                                    )
                                });
                            let history = self
                                .history_open
                                .contains(&note_ix)
                                .then(|| history_view(&key, r, note_ix, p, &mono, cx));
                            point_view(r, i, note_ix, in_diff, focus, history, p, &mono, cx)
                        }),
                );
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

    /// The review points' heading with the severity filters in it:
    /// `REVIEW POINTS · MUST 1 · SHOULD 2 …`. A click toggles a severity; one
    /// that is on is in its color, one that is off is `muted` and dimmed.
    fn points_heading(
        &self,
        note: &ReviewNote,
        p: &'static Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut row = h_flex()
            .debug_selector(|| "points-heading".into())
            .flex_wrap()
            .gap_x_2()
            .gap_y_1()
            .mt_4()
            .mb_2()
            .child(kit::section_heading(p, t!("note.review_points")));
        for s in SEVERITIES {
            let n = periscope_core::point_edits::standing(&note.review_points)
                .filter(|r| r.severity == s)
                .count();
            let on = self.shown.contains(&s);
            let (fg, _) = severity_colors(p, s);
            let label = severity_label(s);
            let id = format!("filter-{label}");
            row = row.child(kit::section_heading(p, "·")).child(
                kit::section_heading(p, format!("{label} {n}"))
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id)
                    .cursor_pointer()
                    .text_color(if on { fg } else { c(p.muted) })
                    .when(!on, |d| d.opacity(alpha::DIMMED))
                    .hover(|d| d.opacity(1.))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(if on {
                            t!("note.filter_hide").to_string()
                        } else {
                            t!("note.filter_show").to_string()
                        })
                        .build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.set_shown(s, !on, cx))),
            );
        }
        row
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
                    .icon(IconName::ChevronLeft)
                    .tooltip_with_action(
                        t!("diagram.prev").to_string(),
                        &crate::ui::root::PrevStep,
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.step_by(-1, cx))),
            )
            .child(dots)
            .child(
                div().debug_selector(|| "step-next".into()).child(
                    Button::new("step-next")
                        .small()
                        .outline()
                        .icon(IconName::ChevronRight)
                        .tooltip_with_action(
                            t!("diagram.next").to_string(),
                            &crate::ui::root::NextStep,
                            None,
                        )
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

/// What can be done with the focused review point, shown inside it: each
/// with its key, and each runs when clicked. A point whose lines the diff
/// does not show offers no comment, which GitHub would refuse, and one whose
/// file is not in the diff has nothing to open there either. Every point
/// opens in the editor, which reads the PR's worktree.
fn point_keys(
    p: &'static Palette,
    in_diff: Option<InDiff>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    use crate::ui::root::{CommentOnPoint, OpenPoint, OpenPointInEditor, QuoteReviewPoint};
    let item = |id: &'static str, action: Box<dyn gpui::Action>, label: String| {
        let kbd = crate::ui::root::panes_binding(action.as_ref(), window, cx);
        h_flex()
            .id(id)
            .debug_selector(move || id.into())
            .gap_1()
            .px_1()
            .rounded(radius::SM)
            .cursor_pointer()
            .text_size(text::XS)
            .text_color(c(p.muted))
            .hover(|s| s.bg(c(p.bg)).text_color(c(p.fg)))
            .children(kbd)
            .child(label)
            .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
    };
    h_flex()
        .debug_selector(|| "point-keys".into())
        .mt_1p5()
        .flex_wrap()
        .gap_x_2()
        .gap_y_1()
        .when(in_diff.is_none_or(|d| d.lines), |el| {
            el.child(item(
                "point-comment",
                Box::new(CommentOnPoint),
                t!("note.key_comment").to_string(),
            ))
        })
        .child(item(
            "point-ask",
            Box::new(QuoteReviewPoint),
            t!("note.key_ask").to_string(),
        ))
        .when(in_diff.is_none_or(|d| d.file), |el| {
            el.child(item(
                "point-open",
                Box::new(OpenPoint),
                t!("note.key_open").to_string(),
            ))
        })
        .child(item(
            "point-editor",
            Box::new(OpenPointInEditor),
            t!("note.key_editor").to_string(),
        ))
}

/// `focus` is set when the keyboard is on the point: the cell that records
/// where it is painted, and its keys. The focused point is a filled surface
/// with an `accent` outline at `alpha::SOFT_BORDER`.
#[allow(clippy::too_many_arguments)]
fn point_view(
    r: &ReviewPoint,
    ix: usize,
    note_ix: usize,
    in_diff: Option<InDiff>,
    focus: Option<(FocusBounds, AnyElement)>,
    history: Option<AnyElement>,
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
    // Lines the diff does not show are marked, so that "open in the diff"
    // is not expected to find them there.
    let history_shown = history.is_some();
    let location = h_flex()
        .gap_1()
        .child(location)
        .when(in_diff.is_some_and(|d| !d.lines), |el| {
            let id = format!("point-not-in-diff-{ix}");
            el.child(
                kit::not_in_diff_tag(p, SharedString::from(id.clone())).debug_selector(move || id),
            )
        })
        .when(!r.revisions.is_empty(), |el| {
            let id = format!("point-edited-{ix}");
            el.child(
                kit::edited_tag(p, SharedString::from(id.clone()), history_shown)
                    .debug_selector(move || id)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_history(note_ix, cx))),
            )
        });
    let withdrawn = r.withdrawn;
    h_flex()
        .id(SharedString::from(format!("point-{ix}")))
        .debug_selector(move || format!("point-{}", severity_label(r.severity)))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _, _, _| this.last_point = Some(ix)),
        )
        .relative()
        .items_start()
        .gap_3()
        .py_2()
        .px_2()
        .rounded(radius::MD)
        .border_1()
        .border_color(gpui::transparent_black())
        .when(focus.is_some(), |d| {
            d.bg(c(p.surface))
                .border_color(c(p.accent).opacity(alpha::SOFT_BORDER))
        })
        .children(focus.as_ref().map(|(cell, _)| {
            let cell = cell.clone();
            gpui::canvas(
                move |bounds, _, _| cell.set(Some((ix, bounds))),
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        }))
        .child(
            v_flex()
                .flex_none()
                .w(px(SEVERITY_COLUMN))
                .pt_0p5()
                .gap_0p5()
                .child(
                    kit::severity_tag(p, r.severity)
                        .font_family(mono.clone())
                        .when(withdrawn, |d| d.opacity(alpha::DIMMED)),
                )
                .when(withdrawn, |el| {
                    el.child(
                        kit::badge(p, kit::Tone::Neutral, t!("note.withdrawn").to_string())
                            .debug_selector(move || format!("point-withdrawn-{ix}")),
                    )
                }),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .when(withdrawn, |d| d.line_through().text_color(c(p.muted)))
                        .child(r.title.clone()),
                )
                .child(location)
                .child(
                    div()
                        .when(withdrawn, |d| d.opacity(alpha::SETTLED))
                        .child(md(format!("point-detail-{ix}"), &r.detail)),
                )
                .children(
                    r.code
                        .as_ref()
                        .map(|code| excerpt(code, p, crate::theme::code_font(cx))),
                )
                .children(history)
                .children(focus.map(|(_, keys)| keys)),
        )
}

/// The changes made to a review point after the review, newest first: when
/// and why each was made, what it changed, and a button that puts the point
/// back as it read before.
fn history_view(
    key: &PrKey,
    r: &ReviewPoint,
    note_ix: usize,
    p: &Palette,
    mono: &SharedString,
    cx: &Context<NotePane>,
) -> AnyElement {
    let entries = r.revisions.iter().enumerate().rev().map(|(rev, revision)| {
        let after = r.version_after(rev);
        let before = &revision.before;
        let source = match revision.question_id {
            Some(q) => t!("note.history_question", n = q).to_string(),
            None => t!("note.history_restored").to_string(),
        };
        let restore = {
            let key = key.clone();
            let id = format!("point-restore-{note_ix}-{rev}");
            div()
                .flex_none()
                .debug_selector({
                    let id = id.clone();
                    move || id
                })
                .child(
                    Button::new(SharedString::from(id))
                        .ghost()
                        .xsmall()
                        .label(t!("note.history_restore").to_string())
                        .tooltip(t!("note.history_restore_tip").to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state
                                .update(cx, |s, cx| s.restore_point(&key, note_ix, rev, cx));
                        })),
                )
        };
        let mut changes = v_flex().gap_0p5();
        if before.severity != after.severity || before.withdrawn != after.withdrawn {
            let word = |v: &periscope_core::point_edits::Version| {
                let tag = kit::severity_tag(p, v.severity).font_family(mono.clone());
                h_flex().gap_1().child(tag).when(v.withdrawn, |el| {
                    el.child(kit::badge(
                        p,
                        kit::Tone::Neutral,
                        t!("note.withdrawn").to_string(),
                    ))
                })
            };
            changes = changes.child(
                h_flex()
                    .gap_1()
                    .child(word(before))
                    .child(div().text_color(c(p.muted)).child("→"))
                    .child(word(&after)),
            );
        }
        if before.title != after.title {
            changes = changes.child(
                kit::meta_row(p)
                    .child(t!("note.history_title_was").to_string())
                    .child(div().line_through().child(before.title.clone())),
            );
        }
        if before.detail != after.detail {
            changes = changes
                .child(kit::hint(p, t!("note.history_detail_was").to_string()))
                .child(
                    div()
                        .pl_2()
                        .border_l_2()
                        .border_color(c(p.line))
                        .text_color(c(p.muted))
                        .child(md(format!("point-history-{note_ix}-{rev}"), &before.detail)),
                );
        }
        v_flex()
            .gap_1()
            .py_2()
            .border_t_1()
            .border_color(c(p.line))
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        kit::meta_row(p)
                            .text_size(text::XS)
                            .child(crate::ui::pr_list::github_time(&revision.at))
                            .child("·")
                            .child(source),
                    )
                    .child(restore),
            )
            .when(!revision.reason.is_empty(), |el| {
                el.child(div().text_size(text::SM).child(revision.reason.clone()))
            })
            .child(changes)
    });
    v_flex()
        .debug_selector(move || format!("point-history-{note_ix}"))
        .mt_2()
        .text_size(text::SM)
        .border_b_1()
        .border_color(c(p.line))
        .children(entries)
        .into_any_element()
}

fn md(id: impl Into<SharedString>, text: &str) -> AnyElement {
    // Notes saved before parse_note unescaped line breaks still have them.
    let text = periscope_core::line_breaks::literal_breaks(text);
    super::markdown(super::find::Pane::Note, id, text.into_owned())
}

fn excerpt(code: &CodeExcerpt, p: &Palette, font: crate::theme::CodeFont) -> impl IntoElement {
    kit::block(p)
        .mt_2()
        .font_family(font.family.clone())
        .text_size(font.size)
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
