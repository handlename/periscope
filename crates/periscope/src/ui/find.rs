//! Find in a pane. The Markdown views a pane draws are kept here as
//! `TextViewState`s, so their text can be searched, highlighted, scrolled to
//! and, for quoting, read back as selected.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, Pixels, ScrollHandle, SharedString, StyleRefinement, Styled,
    Subscription, Window, WindowId, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Escape, Input, InputEvent, InputState};
use gpui_component::text::{RangeHighlight, TextView, TextViewState, TextViewStyle};
use gpui_component::{Icon, IconName, Sizable, h_flex, v_flex};
use periscope_core::find::{DiffMatch, find_all, find_in_diff};
use periscope_core::prompt::FileChange;
use rust_i18n::t;

use crate::theme::{Palette, c};
use crate::theme::{alpha, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pane {
    Note,
    Pr,
    Agent,
}

struct Entry {
    pane: Pane,
    state: Entity<TextViewState>,
    text: String,
    /// The pane's frame it was last drawn in, and its place in that frame.
    frame: u64,
    seq: usize,
}

struct Pending {
    id: String,
    pane: Pane,
    text: String,
    frame: u64,
    seq: usize,
}

#[derive(Default)]
struct Registry {
    entries: HashMap<String, Entry>,
    /// Views drawn without a kept state for their text yet.
    pending: Vec<Pending>,
    /// Per pane: its frame, and how many views it drew in it.
    frames: HashMap<Pane, (u64, usize)>,
    scrolls: HashMap<Pane, ScrollHandle>,
}

struct Started;

impl gpui::Global for Started {}

thread_local! {
    /// Per window, as views of the same id in two windows show their own text.
    static REGISTRIES: RefCell<HashMap<WindowId, Registry>> = RefCell::default();
    /// The window being drawn or searched.
    static CURRENT: Cell<Option<WindowId>> = const { Cell::new(None) };
}

fn reg<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let window = CURRENT.get();
    REGISTRIES.with_borrow_mut(|all| {
        f(all
            .entry(window.unwrap_or_else(|| unreachable!("find used outside a window")))
            .or_default())
    })
}

/// Starts a frame of `pane`, forgetting the views its last frame did not
/// draw, and returns the handle its scroll container tracks. Call
/// [`flush`] once the pane has built its views.
pub fn begin(pane: Pane, window: &Window, cx: &mut App) -> ScrollHandle {
    // The registries are per thread; a new App (as in tests) starts them over.
    if !cx.has_global::<Started>() {
        cx.set_global(Started);
        REGISTRIES.with_borrow_mut(HashMap::clear);
    }
    CURRENT.set(Some(window.window_handle().window_id()));
    flush(cx);
    reg(|r| {
        let (frame, drawn) = r.frames.entry(pane).or_default();
        let last = *frame;
        *frame += 1;
        *drawn = 0;
        r.entries.retain(|_, e| e.pane != pane || e.frame >= last);
        r.scrolls.entry(pane).or_default().clone()
    })
}

/// Makes kept states for the views drawn without one.
pub fn flush(cx: &mut App) {
    let pending = reg(|r| std::mem::take(&mut r.pending));
    for p in pending {
        let existing = reg(|r| r.entries.get(&p.id).map(|e| e.state.clone()));
        let state = match existing {
            Some(state) => {
                state.update(cx, |s, cx| s.set_text(&p.text, cx));
                state
            }
            None => cx.new(|cx| TextViewState::markdown(&p.text, cx).selectable(true)),
        };
        reg(|r| {
            r.entries.insert(
                p.id,
                Entry {
                    pane: p.pane,
                    state,
                    text: p.text,
                    frame: p.frame,
                    seq: p.seq,
                },
            );
        });
    }
}

/// A Markdown view of `pane`. It draws on its own the first time it shows
/// a text, and from a kept state after that.
pub fn view(pane: Pane, id: SharedString, text: String) -> TextView {
    reg(|r| {
        let (frame, drawn) = r.frames.entry(pane).or_default();
        let (frame, seq) = (*frame, *drawn);
        *drawn += 1;
        let scroll = r.scrolls.entry(pane).or_default().clone();
        let view = match r.entries.get_mut(id.as_ref()) {
            Some(e) if e.text == text => {
                e.frame = frame;
                e.seq = seq;
                TextView::new(&e.state)
            }
            _ => {
                r.pending.push(Pending {
                    id: id.to_string(),
                    pane,
                    text: text.clone(),
                    frame,
                    seq,
                });
                TextView::markdown(id, text)
            }
        };
        // Table headers are semibold, after Zed's Markdown.
        let head = StyleRefinement::default().font_weight(FontWeight::SEMIBOLD);
        view.style(TextViewStyle::default().table_head(head))
            .on_reveal(move |line, window, _| reveal(&scroll, line, window))
            .on_link_click(|url, _, window, cx| super::open_link(url, window, cx))
    })
}

/// Scrolls `line` to the middle of the container `scroll` tracks when it is
/// out of view.
fn reveal(scroll: &ScrollHandle, line: Bounds<Pixels>, window: &mut Window) {
    let view = scroll.bounds();
    if line.top() >= view.top() && line.bottom() <= view.bottom() {
        return;
    }
    let mut offset = scroll.offset();
    let max = scroll.max_offset().y;
    offset.y = (offset.y + view.top() + view.size.height / 2. - line.top()).clamp(-max, px(0.));
    scroll.set_offset(offset);
    window.refresh();
}

/// The handle `pane`'s scroll container tracks.
pub fn scroll_handle(pane: Pane) -> ScrollHandle {
    reg(|r| r.scrolls.entry(pane).or_default().clone())
}

/// The kept states of what `pane` drew in its last frame, in drawing order.
pub fn drawn(pane: Pane) -> Vec<Entity<TextViewState>> {
    reg(|r| {
        let frame = r.frames.get(&pane).map_or(0, |f| f.0);
        let mut entries: Vec<_> = r
            .entries
            .values()
            .filter(|e| e.pane == pane && e.frame == frame)
            .collect();
        entries.sort_by_key(|e| e.seq);
        entries.iter().map(|e| e.state.clone()).collect()
    })
}

/// The text selected in a Markdown view `pane` drew in `window`.
pub fn selected_text(pane: Pane, window: &Window, cx: &App) -> Option<String> {
    CURRENT.set(Some(window.window_handle().window_id()));
    drawn(pane)
        .into_iter()
        .map(|s| s.read(cx).selected_text())
        .find(|t| !t.trim().is_empty())
}

#[derive(Clone)]
pub enum Match {
    Text {
        state: Entity<TextViewState>,
        range: Range<usize>,
    },
    Diff(DiffMatch),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindOp {
    Open,
    /// The query changed.
    Update,
    Next,
    Previous,
    Close,
}

pub type OnFind = Rc<dyn Fn(FindOp, &mut Window, &mut App)>;

/// A pane with a find bar.
pub trait Findable: Sized + 'static {
    fn find(&mut self, op: FindOp, window: &mut Window, cx: &mut Context<Self>);
}

/// Runs the ops the find bar's input asks for: a changed query and Enter.
pub fn subscribe<V: Findable>(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    cx.subscribe_in(input, window, |this, _, event, window, cx| {
        let op = match event {
            InputEvent::Change => FindOp::Update,
            InputEvent::PressEnter { shift: false, .. } => FindOp::Next,
            InputEvent::PressEnter { shift: true, .. } => FindOp::Previous,
            _ => return,
        };
        this.find(op, window, cx);
    })
}

/// What the find bar's buttons call.
pub fn handler<V: Findable>(cx: &Context<V>) -> OnFind {
    let view = cx.entity().downgrade();
    Rc::new(move |op, window, cx| {
        view.update(cx, |this, cx| this.find(op, window, cx)).ok();
    })
}

/// `content` under the find bar, when it is open.
pub fn frame(bar: Option<AnyElement>, content: impl IntoElement) -> impl IntoElement {
    v_flex()
        .size_full()
        .children(bar)
        .child(div().flex_1().min_h_0().child(content))
}

/// A pane's find bar and what it found.
pub struct FindBar {
    pane: Pane,
    pub open: bool,
    pub input: Entity<InputState>,
    pub matches: Vec<Match>,
    pub current: usize,
}

impl FindBar {
    pub fn new(pane: Pane, window: &mut Window, cx: &mut App) -> Self {
        Self {
            pane,
            open: false,
            input: cx.new(|cx| InputState::new(window, cx).placeholder(t!("find.placeholder"))),
            matches: Vec::new(),
            current: 0,
        }
    }

    /// Carries out `op`, searching `diff` when the pane shows one.
    pub fn run(
        &mut self,
        op: FindOp,
        diff: Option<&[FileChange]>,
        window: &mut Window,
        cx: &mut App,
    ) {
        CURRENT.set(Some(window.window_handle().window_id()));
        match op {
            FindOp::Open => {
                self.open = true;
                self.input.update(cx, |s, cx| {
                    s.focus(window, cx);
                    s.select_all(window, cx);
                });
                self.search(diff, cx);
            }
            FindOp::Update => self.search(diff, cx),
            FindOp::Next | FindOp::Previous if !self.open => {
                self.run(FindOp::Open, diff, window, cx)
            }
            FindOp::Next | FindOp::Previous => {
                // Searched again, since what the pane shows may have changed.
                let current = self.current;
                self.search(diff, cx);
                if !self.matches.is_empty() {
                    self.current = current.min(self.matches.len() - 1);
                    self.step(if op == FindOp::Next { 1 } else { -1 }, cx);
                }
            }
            FindOp::Close => {
                self.open = false;
                self.matches.clear();
                self.apply(cx);
                crate::ui::root::focus_panes(window, cx);
            }
        }
    }

    /// Finds the input's text in the pane's Markdown, or in `diff` when the
    /// pane shows a diff.
    pub fn search(&mut self, diff: Option<&[FileChange]>, cx: &mut App) {
        let query = if self.open {
            self.input.read(cx).value().to_string()
        } else {
            String::new()
        };
        self.matches = match diff {
            Some(files) => find_in_diff(
                files
                    .iter()
                    .filter_map(|f| Some((f.filename.as_str(), f.patch.as_deref()?))),
                &query,
            )
            .into_iter()
            .map(Match::Diff)
            .collect(),
            None => {
                flush(cx);
                drawn(self.pane)
                    .into_iter()
                    .flat_map(|state| {
                        let text = state.read(cx).rendered_text();
                        find_all(text.as_str(), &query)
                            .into_iter()
                            .map(move |range| Match::Text {
                                state: state.clone(),
                                range,
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect()
            }
        };
        self.current = 0;
        self.apply(cx);
    }

    fn step(&mut self, delta: isize, cx: &mut App) {
        let n = self.matches.len() as isize;
        if n == 0 {
            return;
        }
        self.current = (self.current as isize + delta).rem_euclid(n) as usize;
        self.apply(cx);
    }

    pub fn current_diff(&self) -> Option<&DiffMatch> {
        match self.matches.get(self.current)? {
            Match::Diff(m) => Some(m),
            Match::Text { .. } => None,
        }
    }

    /// The diff matches, and which one is current.
    pub fn diff_matches(&self) -> impl Iterator<Item = (&DiffMatch, bool)> {
        self.matches
            .iter()
            .enumerate()
            .filter_map(move |(i, m)| match m {
                Match::Diff(m) => Some((m, i == self.current)),
                Match::Text { .. } => None,
            })
    }

    /// Paints the text matches, the current one stronger, and scrolls to it.
    fn apply(&self, cx: &mut App) {
        let p = crate::theme::palette(cx);
        let (soft, strong) = colors(p);
        for state in drawn(self.pane) {
            let highlights: Vec<_> = self
                .matches
                .iter()
                .enumerate()
                .filter_map(|(i, m)| match m {
                    Match::Text { state: s, range } if s == &state => Some(RangeHighlight::new(
                        range.clone(),
                        if i == self.current { strong } else { soft },
                    )),
                    _ => None,
                })
                .collect();
            state.update(cx, |s, cx| {
                if highlights.is_empty() {
                    s.clear_range_highlights(cx);
                } else {
                    s.set_range_highlights(highlights, cx).ok();
                }
            });
        }
        if let Some(Match::Text { state, range }) = self.matches.get(self.current) {
            let range = range.clone();
            state.update(cx, |s, cx| s.reveal_range(range, cx).ok());
        }
    }

    pub fn render(&self, p: &Palette, on: OnFind, cx: &App) -> Option<AnyElement> {
        if !self.open {
            return None;
        }
        let pane = format!("{:?}", self.pane).to_lowercase();
        let count = if self.matches.is_empty() {
            if self.input.read(cx).value().is_empty() {
                String::new()
            } else {
                t!("find.none").to_string()
            }
        } else {
            format!("{}/{}", self.current + 1, self.matches.len())
        };
        let button = |id: &str, icon: IconName, tip: String, op: FindOp| {
            let on = on.clone();
            Button::new(SharedString::from(format!("find-{id}-{pane}")))
                .ghost()
                .xsmall()
                .icon(Icon::new(icon))
                .tooltip(tip)
                .on_click(move |_, window, cx| on(op, window, cx))
        };
        Some(
            h_flex()
                .key_context("FindBar")
                .on_action({
                    let on = on.clone();
                    move |_: &Escape, window, cx| on(FindOp::Close, window, cx)
                })
                .debug_selector({
                    let id = format!("find-bar-{pane}");
                    move || id
                })
                .flex_none()
                .gap_1()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(c(p.line))
                .bg(c(p.surface))
                .child(div().flex_1().child(Input::new(&self.input).small()))
                .child(
                    div()
                        .debug_selector({
                            let id = format!("find-count-{pane}");
                            move || id
                        })
                        .min_w(px(48.))
                        .text_size(text::SM)
                        .text_color(c(p.muted))
                        .child(count),
                )
                .child(button(
                    "prev",
                    IconName::ChevronUp,
                    t!("find.previous").to_string(),
                    FindOp::Previous,
                ))
                .child(button(
                    "next",
                    IconName::ChevronDown,
                    t!("find.next").to_string(),
                    FindOp::Next,
                ))
                .child(button(
                    "close",
                    IconName::Close,
                    t!("find.close").to_string(),
                    FindOp::Close,
                ))
                .into_any_element(),
        )
    }
}

/// The background of a match, and of the current one.
pub fn colors(p: &Palette) -> (Hsla, Hsla) {
    (c(p.severity[1].1), c(p.accent).opacity(alpha::SOFT_BORDER))
}
