use std::collections::{BTreeSet, HashSet};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::scroll::ScrollableElement;
use gpui_component::text::TextView;
use gpui_component::{ActiveTheme, Selectable, Sizable, h_flex, v_flex};
use periscope_core::note::{CodeExcerpt, Effort, ReviewNote, ReviewPoint, Severity};
use periscope_core::pr::PrKey;
use periscope_core::session_log::{LogEntry, LogKind, parse_log};
use rust_i18n::t;
use std::time::Duration;

use crate::app_state::{AppState, PrBody, ReviewDisplay};
use crate::theme::{Palette, c, palette, severity_colors};
use crate::ui::pr_list::severity_label;
use crate::ui::question::QuestionBox;
use crate::ui::root::OpenSettings;
use crate::ui::{call_tree, diagram};

const SEVERITIES: [Severity; 4] = [
    Severity::Must,
    Severity::Should,
    Severity::Question,
    Severity::Nit,
];

pub struct NotePane {
    state: Entity<AppState>,
    /// Severities whose review points are shown.
    pub shown: BTreeSet<Severity>,
    pub scene: usize,
    /// `None` shows the diagram without step emphasis.
    pub step: Option<usize>,
    /// Call tree nodes folded shut.
    pub collapsed: HashSet<String>,
    /// The PR and reviewed head the diagram position belongs to; a new
    /// selection or a new note starts the diagram over.
    shown_for: Option<(PrKey, Option<String>)>,
    pub question: Entity<QuestionBox>,
    /// The session log of the selected PR, followed while shown.
    pub log: Option<Vec<LogEntry>>,
    _log_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl NotePane {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let question = cx.new(|cx| QuestionBox::new(state.clone(), window, cx));
        let subscriptions = vec![cx.observe(&state, |this, state, cx| {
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
        })];
        Self {
            state,
            shown: SEVERITIES.into_iter().collect(),
            scene: 0,
            step: None,
            collapsed: HashSet::new(),
            shown_for: None,
            question,
            log: None,
            _log_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the newest session log of the selected PR and rereads it every
    /// second, so a running review can be followed.
    pub fn set_log_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.log = shown.then(Vec::new);
        self._log_task = shown.then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    let Ok(path) = this.update(cx, |this, cx| {
                        let s = this.state.read(cx);
                        s.selected.as_ref().and_then(|k| s.latest_log(k))
                    }) else {
                        return;
                    };
                    let entries = cx
                        .background_spawn(async move {
                            path.and_then(|p| std::fs::read_to_string(p).ok())
                                .map(|text| parse_log(&text))
                                .unwrap_or_default()
                        })
                        .await;
                    let updated = this.update(cx, |this, cx| {
                        if this.log.as_ref() != Some(&entries) {
                            this.log = Some(entries);
                            cx.notify();
                        }
                    });
                    if updated.is_err() {
                        return;
                    }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
            })
        });
        cx.notify();
    }

    /// The review points the filter lets through.
    pub fn visible_points<'a>(&self, note: &'a ReviewNote) -> Vec<&'a ReviewPoint> {
        note.review_points
            .iter()
            .filter(|r| self.shown.contains(&r.severity))
            .collect()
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
    div()
        .mt_5()
        .mb_2()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(p.muted))
        .child(title.to_uppercase())
}

impl Render for NotePane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let state = self.state.read(cx);
        let body = v_flex()
            .id("note-pane")
            .debug_selector(|| "note-pane".into())
            .size_full()
            .bg(c(p.bg))
            .p_4()
            .overflow_y_scrollbar();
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

        let mut panel = v_flex()
            .id(SharedString::from(format!("note-{}", key.file_stem())))
            .debug_selector({
                let id = format!("note-{}", key.file_stem());
                move || id
            })
            .bg(c(p.surface))
            .border_1()
            .border_color(c(p.line))
            .rounded(px(8.))
            .p_6()
            .text_size(px(14.))
            .line_height(gpui::relative(1.65))
            .text_color(c(p.fg))
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(pr.title.clone()),
            )
            .child(self.facts(state, &key, note, p, &mono));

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
                            .rounded(px(6.))
                            .p_3()
                            .child(md("note-focus", &note.focus)),
                    )
                    .when(!note.call_tree.is_empty(), |el| {
                        el.child(section(t!("note.call_tree").into(), p))
                            .child(call_tree::render(
                                &note.call_tree,
                                &self.collapsed,
                                p,
                                &mono,
                                std::rc::Rc::new(
                                    cx.listener(|this, id: &String, _, cx| {
                                        this.toggle_call(id, cx)
                                    }),
                                ),
                            ))
                    })
                    .child(section(t!("note.review_points").into(), p))
                    .child(self.filters(note, p, cx))
                    .children(
                        self.visible_points(note)
                            .into_iter()
                            .enumerate()
                            .map(|(i, r)| point_view(r, i, p, &mono)),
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
                                        .text_size(px(11.5))
                                        .text_color(c(p.muted))
                                        .child(l)
                                }))
                        }));
                }
            }
        }

        let has_log = matches!(
            display,
            Some(ReviewDisplay::Waiting | ReviewDisplay::Running)
        ) || state.latest_log(&key).is_some();
        body.child(panel)
            .when(has_log, |el| el.child(self.log_view(p, &mono, cx)))
            .child(div().mt_4().child(self.question.clone()))
            .child(
                div()
                    .mt_3()
                    .text_size(px(12.))
                    .text_color(c(p.muted))
                    .child(t!("note.footer").to_string()),
            )
    }
}

impl NotePane {
    fn log_view(&self, p: &Palette, mono: &SharedString, cx: &Context<Self>) -> AnyElement {
        let toggle = Button::new("session-log-toggle")
            .ghost()
            .xsmall()
            .label(if self.log.is_some() {
                t!("note.hide_log").to_string()
            } else {
                t!("note.show_log").to_string()
            })
            .on_click(cx.listener(|this, _, _, cx| {
                let shown = this.log.is_none();
                this.set_log_shown(shown, cx);
            }));
        let mut view = v_flex()
            .id("session-log")
            .debug_selector(|| "session-log".into())
            .mt_3()
            .items_start()
            .child(toggle);
        let Some(entries) = &self.log else {
            return view.into_any_element();
        };
        let rows = v_flex()
            .w_full()
            .mt_1()
            .p_3()
            .gap_1()
            .rounded(px(6.))
            .border_1()
            .border_color(c(p.line))
            .bg(c(p.surface))
            .text_size(px(12.))
            .when(entries.is_empty(), |el| {
                el.child(
                    div()
                        .text_color(c(p.muted))
                        .child(t!("note.log_empty").to_string()),
                )
            })
            .children(entries.iter().map(|e| {
                let secs = e.elapsed_ms / 1000;
                let color = match e.kind {
                    LogKind::ToolError | LogKind::Failed => p.severity[0].0,
                    LogKind::Tool | LogKind::Info => p.muted,
                    LogKind::Text | LogKind::Done => p.fg,
                };
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_shrink_0()
                            .w(px(44.))
                            .font_family(mono.clone())
                            .text_color(c(p.muted))
                            .child(format!("{}:{:02}", secs / 60, secs % 60)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(matches!(e.kind, LogKind::Tool), |d| {
                                d.font_family(mono.clone())
                            })
                            .text_color(c(color))
                            .child(e.text.clone()),
                    )
            }));
        view = view.child(rows);
        view.into_any_element()
    }

    fn facts(
        &self,
        state: &AppState,
        key: &PrKey,
        note: Option<&ReviewNote>,
        p: &Palette,
        mono: &SharedString,
    ) -> impl IntoElement {
        let pr = state.selected_summary();
        let mut facts: Vec<(SharedString, String)> = Vec::new();
        if let Some(pr) = pr {
            facts.push((t!("facts.author").into(), pr.author.clone()));
        }
        if let Some(PrBody::Loaded { meta, files }) = state.bodies.get(key) {
            facts.push((t!("facts.base").into(), meta.base_ref.clone()));
            let (add, del) = files
                .iter()
                .fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
            facts.push((
                t!("facts.files").into(),
                format!("{} (+{add} −{del})", files.len()),
            ));
        }
        if let Some(pr) = pr {
            facts.push((
                t!("facts.head").into(),
                pr.head_sha.chars().take(7).collect(),
            ));
        }
        if let Some(n) = note {
            facts.push(("CI".into(), n.ci.clone()));
            facts.push((t!("facts.review_state").into(), n.review_state.clone()));
            let effort = match n.effort {
                Effort::S => "S",
                Effort::M => "M",
                Effort::L => "L",
            };
            facts.push((t!("facts.effort").into(), effort.into()));
        }
        h_flex()
            .flex_wrap()
            .gap_x_4()
            .gap_y_1()
            .mt_2()
            .text_size(px(12.))
            .children(facts.into_iter().map(|(label, value)| {
                h_flex()
                    .gap_1()
                    .child(div().text_color(c(p.muted)).child(label))
                    .child(div().font_family(mono.clone()).child(value))
            }))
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
            .rounded(px(6.))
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

fn point_view(r: &ReviewPoint, ix: usize, p: &Palette, mono: &SharedString) -> impl IntoElement {
    let (fg, soft) = severity_colors(p, r.severity);
    h_flex()
        .id(SharedString::from(format!("point-{ix}")))
        .debug_selector(move || format!("point-{}", severity_label(r.severity)))
        .items_start()
        .gap_3()
        .py_2()
        .border_t_1()
        .border_color(c(p.line))
        .child(
            div()
                .w(px(72.))
                .flex_none()
                .text_center()
                .rounded(px(4.))
                .bg(soft)
                .text_color(fg)
                .text_size(px(11.))
                .child(severity_label(r.severity)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::BOLD).child(r.title.clone()))
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(11.5))
                        .text_color(c(p.muted))
                        .child(r.location.clone()),
                )
                .child(md(format!("point-detail-{ix}"), &r.detail))
                .children(r.code.as_ref().map(|code| excerpt(code, p, mono))),
        )
}

fn md(id: impl Into<SharedString>, text: &str) -> TextView {
    TextView::markdown(id.into(), text.to_string()).selectable(true)
}

fn excerpt(code: &CodeExcerpt, p: &Palette, mono: &SharedString) -> impl IntoElement {
    v_flex()
        .mt_2()
        .border_1()
        .border_color(c(p.line))
        .rounded(px(6.))
        .overflow_hidden()
        .font_family(mono.clone())
        .text_size(px(12.))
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
