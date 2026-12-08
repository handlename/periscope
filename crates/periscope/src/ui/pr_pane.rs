use std::collections::HashMap;

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::diff::DiffState;
use gpui_component::link::Link;
use gpui_component::scroll::ScrollableElement;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::text::TextView;
use gpui_component::{ActiveTheme, Sizable, h_flex, v_flex};
use periscope_core::pr::PrKey;
use rust_i18n::t;

use crate::app_state::{AppState, PrBody};
use crate::theme::{c, palette};
use crate::ui::diff_view;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrTab {
    Description,
    Diff,
}

pub struct PrPane {
    state: Entity<AppState>,
    pub tab: PrTab,
    show_files: bool,
    diffs: HashMap<PrKey, Entity<DiffState>>,
    _subscriptions: Vec<Subscription>,
}

impl PrPane {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![cx.observe(&state, |this, state, cx| {
            // Drop diffs whose PR body was refetched or dropped.
            let bodies = &state.read(cx).bodies;
            this.diffs
                .retain(|k, _| matches!(bodies.get(k), Some(PrBody::Loaded { .. })));
            cx.notify();
        })];
        Self {
            state,
            tab: PrTab::Description,
            show_files: true,
            diffs: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    pub fn set_tab(&mut self, tab: PrTab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }
}

impl Render for PrPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let state = self.state.read(cx);
        let root = v_flex()
            .id("pr-pane")
            .debug_selector(|| "pr-pane".into())
            .size_full()
            .bg(c(p.surface));
        let Some(pr) = state.selected_summary().cloned() else {
            return root;
        };
        let key = pr.key.clone();
        let body = state.bodies.get(&key).cloned();
        let url = format!(
            "https://github.com/{}/pull/{}",
            key.repo_full_name(),
            key.number
        );
        let tabs = TabBar::new("pr-tabs")
            .underline()
            .selected_index(match self.tab {
                PrTab::Description => 0,
                PrTab::Diff => 1,
            })
            .child(Tab::new().label(t!("pr.description").to_string()))
            .child(Tab::new().label(t!("pr.diff").to_string()))
            .on_click(cx.listener(|this, ix: &usize, _, cx| {
                this.set_tab(
                    if *ix == 0 {
                        PrTab::Description
                    } else {
                        PrTab::Diff
                    },
                    cx,
                )
            }));
        let header =
            v_flex()
                .px_4()
                .pt_3()
                .border_b_1()
                .border_color(c(p.line))
                .child(
                    div()
                        .id(SharedString::from(format!("pr-title-{}", key.file_stem())))
                        .debug_selector({
                            let id = format!("pr-title-{}", key.file_stem());
                            move || id
                        })
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(p.fg))
                        .child(pr.title.clone()),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .text_size(px(12.))
                        .text_color(c(p.muted))
                        .child(div().font_family(mono.clone()).child(key.to_string()))
                        .child(
                            Link::new("open-github")
                                .href(url)
                                .child(t!("pr.open_github").to_string()),
                        ),
                )
                .child(h_flex().justify_between().child(tabs).when(
                    self.tab == PrTab::Diff,
                    |el| {
                        el.child(
                            Button::new("toggle-files")
                                .ghost()
                                .xsmall()
                                .label(if self.show_files {
                                    t!("pr.hide_files").to_string()
                                } else {
                                    t!("pr.show_files").to_string()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_files = !this.show_files;
                                    cx.notify();
                                })),
                        )
                    },
                ));
        let content = match body {
            None if !state.has_pat => div()
                .p_4()
                .text_color(c(p.muted))
                .child(t!("list.no_pat").to_string())
                .into_any_element(),
            None | Some(PrBody::Loading) => div()
                .p_4()
                .text_color(c(p.muted))
                .child(t!("pr.loading").to_string())
                .into_any_element(),
            Some(PrBody::Failed(reason)) => div()
                .p_4()
                .text_color(c(p.severity[0].0))
                .child(format!("{}: {reason}", t!("pr.load_failed")))
                .into_any_element(),
            Some(PrBody::Loaded { meta, files }) => match self.tab {
                PrTab::Description => div()
                    .id("pr-description")
                    .debug_selector(|| "pr-description".into())
                    .size_full()
                    .overflow_y_scrollbar()
                    .p_4()
                    .child(
                        TextView::markdown(
                            SharedString::from(format!("md-{}", key.file_stem())),
                            if meta.body.trim().is_empty() {
                                t!("pr.no_description").to_string()
                            } else {
                                meta.body.clone()
                            },
                        )
                        .selectable(true),
                    )
                    .into_any_element(),
                PrTab::Diff => {
                    let diff = self
                        .diffs
                        .entry(key.clone())
                        .or_insert_with(|| diff_view::new_state(&files, cx))
                        .clone();
                    div()
                        .id("pr-diff")
                        .debug_selector(|| "pr-diff".into())
                        .size_full()
                        .child(diff_view::render(&diff, &files, self.show_files, p, mono))
                        .into_any_element()
                }
            },
        };
        root.child(header)
            .child(div().flex_1().min_h_0().child(content))
    }
}
