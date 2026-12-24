use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Icon, Selectable, Sizable, h_flex, v_flex};
use periscope_core::diff::{DiffLine, LineKind, Side};
use periscope_core::mermaid::{self, Part};
use periscope_core::pr::PrKey;
use periscope_core::suggestion;
use periscope_core::thread::CommentThread;
use periscope_core::{issue_refs, line_breaks};
use rust_i18n::t;

use crate::app_state::{AppState, ReplyTarget, ThreadsBody, UnsentTarget};
use crate::github::{
    IssueComment, PrReview, Reaction, ReactionGroup, ReactionTarget, Reactions, ReviewVerdict,
};
use crate::icons::IconName;
use crate::theme::{Palette, c, palette};
use crate::theme::{alpha, radius, text};
use crate::ui::details;
use crate::ui::kit::{self, Tone};
use crate::ui::root::InsertSuggestion;
use crate::ui::suggest;

/// The icon and the name of a reaction, in GitHub's order.
pub fn reaction_icon(reaction: Reaction) -> (IconName, &'static str) {
    match reaction {
        Reaction::ThumbsUp => (IconName::ThumbsUp, "thumbs_up"),
        Reaction::ThumbsDown => (IconName::ThumbsDown, "thumbs_down"),
        Reaction::Laugh => (IconName::FaceGrinning, "laugh"),
        Reaction::Hooray => (IconName::PartyPopper, "hooray"),
        Reaction::Confused => (IconName::FaceSlightlyFrowning, "confused"),
        Reaction::Heart => (IconName::Heart, "heart"),
        Reaction::Rocket => (IconName::Rocket, "rocket"),
        Reaction::Eyes => (IconName::Eye, "eyes"),
    }
}

/// Unresolved threads first, each with whether it is resolved; order is kept otherwise.
pub fn ordered<'a>(
    review: &'a [CommentThread],
    resolved: &HashSet<u64>,
) -> Vec<(&'a CommentThread, bool)> {
    let mut out: Vec<_> = review
        .iter()
        .map(|t| (t, resolved.contains(&t.root.id)))
        .collect();
    out.sort_by_key(|(_, r)| *r);
    out
}

/// Asks to show the review thread with this root comment in the diff.
pub struct JumpToThread(pub u64);

impl gpui::EventEmitter<JumpToThread> for ThreadsView {}

/// Review threads and conversation comments of the selected PR, with replies
/// and reactions.
pub struct ThreadsView {
    state: Entity<AppState>,
    pub input: Entity<TextareaState>,
    pub replying: Option<ReplyTarget>,
    /// The PR of the reply being written.
    reply_key: Option<PrKey>,
    /// Folded sections of comments the user opened or closed.
    details: details::Toggled,
}

impl ThreadsView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, super::GROWN_ROWS)
                .placeholder(t!("threads.reply_placeholder").to_string())
        });
        cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter {
                secondary: true, ..
            } = ev
            {
                this.send_reply(window, cx);
            }
        })
        .detach();
        Self {
            state,
            input,
            replying: None,
            reply_key: None,
            details: details::Toggled::new(),
        }
    }

    pub fn start_reply(
        &mut self,
        target: ReplyTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_reply(cx);
        let key = self.state.read(cx).selected.clone();
        let text = key.as_ref().and_then(|key| {
            self.state
                .update(cx, |s, _| s.take_unsent(key, &unsent_target(&target)))
        });
        self.input.update(cx, |s, cx| {
            super::fill(s, text.unwrap_or_default(), window, cx);
            s.focus(window, cx);
        });
        self.replying = Some(target);
        self.reply_key = key;
        cx.notify();
    }

    /// Closes the reply box, keeping what was written in it for when the
    /// reply to the same comment opens again.
    pub fn close_reply(&mut self, cx: &mut Context<Self>) {
        let (Some(target), Some(key)) = (self.replying.take(), self.reply_key.take()) else {
            return;
        };
        let text = self.input.read(cx).value().to_string();
        self.state
            .update(cx, |s, _| s.keep_unsent(&key, unsent_target(&target), text));
        cx.notify();
    }

    pub fn send_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        let body = self.input.read(cx).value().trim().to_string();
        if body.is_empty() || self.replying.is_none() {
            return;
        }
        let Some(target) = self.replying.take() else {
            return;
        };
        self.reply_key = None;
        self.state
            .update(cx, |s, cx| s.reply(key, target, body, cx));
        self.input.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    /// `reply_box` of a review thread.
    pub fn thread_reply_box(&self, thread: &CommentThread, cx: &mut Context<Self>) -> AnyElement {
        self.reply_box(
            ReplyTarget::Thread(thread.root.id),
            suggested_code(&thread.root),
            cx,
        )
    }

    /// The reply button of `target`, or the box to write the reply in, which
    /// offers to suggest a change to `code` when given.
    fn reply_box(
        &self,
        target: ReplyTarget,
        code: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.replying.as_ref() != Some(&target) {
            let state = self.state.read(cx);
            let unsent = state
                .selected
                .as_ref()
                .is_some_and(|key| state.unsent(key, &unsent_target(&target)).is_some());
            return h_flex()
                .child(
                    Button::new(SharedString::from(format!("reply-{}", target_id(&target))))
                        .ghost()
                        .xsmall()
                        .label(if unsent {
                            t!("threads.reply_unsent").to_string()
                        } else {
                            t!("threads.reply").to_string()
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_reply(target.clone(), window, cx)
                        })),
                )
                .into_any_element();
        }
        let suggest = code.map(|code| {
            let input = self.input.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                suggest::insert(&input, &code, window, cx)
            }
        });
        v_flex()
            .id("reply-box")
            .debug_selector(|| "reply-box".into())
            .when_some(suggest.clone(), |el, suggest| {
                el.key_context("ReplyBox")
                    .on_action(move |_: &InsertSuggestion, window, cx| suggest(window, cx))
            })
            .gap_1()
            .child(Textarea::new(&self.input))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("reply-send")
                            .primary()
                            .xsmall()
                            .label(t!("threads.send").to_string())
                            .tooltip_with_action(
                                t!("threads.send_tip").to_string(),
                                &super::send_action(),
                                Some("Input"),
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.send_reply(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("reply-cancel")
                            .ghost()
                            .xsmall()
                            .label(t!("draft.close").to_string())
                            .tooltip(t!("draft.close_tip").to_string())
                            .on_click(cx.listener(|this, _, _, cx| this.close_reply(cx))),
                    )
                    .when_some(suggest, |el, suggest| {
                        el.child(div().flex_1()).child(suggest::button(
                            "reply-suggest",
                            &self.input,
                            suggest,
                        ))
                    }),
            )
            .into_any_element()
    }
}

/// The code a suggestion in a reply to `root` starts from. None where GitHub
/// takes no suggestion: on a whole file, deleted lines or an outdated line.
fn suggested_code(root: &periscope_core::thread::ReviewComment) -> Option<String> {
    if root.on_file || root.line.is_none() || root.side == Some(Side::Left) {
        return None;
    }
    suggestion::code(&root.code(), root.line_count.max(1) as usize)
}

/// What a reply to `target` is kept under when its box closes unsent.
fn unsent_target(target: &ReplyTarget) -> UnsentTarget {
    UnsentTarget::Reply(target_id(target))
}

fn target_id(target: &ReplyTarget) -> String {
    match target {
        ReplyTarget::Thread(id) => format!("thread-{id}"),
        ReplyTarget::Issue(c) => format!("issue-{}", c.id),
    }
}

pub struct Folding<'a> {
    pub toggled: &'a details::Toggled,
    pub on_toggle: &'a details::OnToggle,
    /// The font suggested changes are shown in.
    pub code: crate::theme::CodeFont,
    /// The PR the text is in: issue references (`#12`) link into its
    /// repository.
    pub key: &'a PrKey,
    /// What commit hashes in the comments link to.
    pub commits: super::CommitLinks,
}

#[allow(clippy::too_many_arguments)]
fn comment_view(
    id: u64,
    url: String,
    author: &str,
    created_at: &str,
    body: &str,
    original: &[DiffLine],
    reactions: AnyElement,
    folding: &Folding,
    p: &'static Palette,
) -> impl IntoElement {
    said_view(
        format!("comment-{id}"),
        url,
        None,
        author,
        created_at,
        body,
        original,
        reactions,
        folding,
        p,
    )
}

/// What someone said: who, when, an optional `tag` after the time (a
/// review's verdict), and the body rendered as the element `body_id`. Its
/// permalink `url` can be opened or copied from the buttons that show on
/// hover at the end of the header, as in Zed.
#[allow(clippy::too_many_arguments)]
fn said_view(
    body_id: String,
    url: String,
    tag: Option<AnyElement>,
    author: &str,
    created_at: &str,
    body: &str,
    original: &[DiffLine],
    reactions: AnyElement,
    folding: &Folding,
    p: &'static Palette,
) -> impl IntoElement {
    let actions = link_actions(&body_id, url);
    v_flex()
        .group(SAID_GROUP)
        .gap_1()
        .child(
            h_flex()
                .gap_2()
                .text_size(text::SM)
                .child(crate::ui::avatar::avatar(author, false, 20., p))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(p.fg))
                        .child(author.to_string()),
                )
                .child(
                    div()
                        .text_color(c(p.muted))
                        .child(crate::ui::pr_list::time_ago(
                            SharedString::from(format!("time-{body_id}")),
                            created_at,
                        )),
                )
                .children(tag)
                .child(div().flex_1())
                .child(actions),
        )
        .child(body_view(
            &body_id,
            body,
            original,
            folding,
            &|id, text| {
                super::find::view(super::find::Pane::Pr, SharedString::from(id), text)
                    .image_source(crate::images::source)
                    .selectable(true)
            },
            p,
        ))
        .child(reactions)
}

const SAID_GROUP: &str = "said";

/// The buttons that open the permalink `url` of the comment shown as
/// `body_id` in the browser and copy it. The copy button shows a check for a
/// moment after copying, as Zed's copy-link buttons do.
fn link_actions(body_id: &str, url: String) -> AnyElement {
    let open_id = format!("open-link-{body_id}");
    let copy_id = format!("copy-link-{body_id}");
    let open_url = url.clone();
    h_flex()
        .id(SharedString::from(format!("link-actions-{body_id}")))
        .gap_0p5()
        .opacity(0.)
        .group_hover(SAID_GROUP, |s| s.opacity(1.))
        .child(
            div()
                .debug_selector({
                    let id = open_id.clone();
                    move || id
                })
                .child(
                    Button::new(SharedString::from(open_id))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::Github))
                        .tooltip(t!("threads.open_link").to_string())
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.open_url(&open_url);
                        }),
                ),
        )
        .child(
            div()
                .debug_selector({
                    let id = copy_id.clone();
                    move || id
                })
                .child(CopyLink {
                    id: SharedString::from(copy_id),
                    url,
                }),
        )
        .into_any_element()
}

/// A button that copies a link, then shows a check for two seconds.
#[derive(IntoElement)]
struct CopyLink {
    id: SharedString,
    url: String,
}

impl RenderOnce for CopyLink {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let copied = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let done = *copied.read(cx);
        Button::new(self.id)
            .ghost()
            .xsmall()
            .icon(Icon::new(if done {
                IconName::Check
            } else {
                IconName::Link
            }))
            .tooltip(if done {
                t!("threads.link_copied").to_string()
            } else {
                t!("threads.copy_link").to_string()
            })
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.url.clone()));
                copied.update(cx, |c, cx| {
                    *c = true;
                    cx.notify();
                });
                let copied = copied.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    copied.update(cx, |c, cx| {
                        *c = false;
                        cx.notify();
                    });
                })
                .detach();
            })
    }
}

/// `text` of the PR `key` as GitHub draws it: issue references made links
/// and single newlines made line breaks. Each parses the whole text, and
/// this runs for every comment shown each time they are drawn, so the
/// latest results are kept.
pub fn linked(text: &str, key: &PrKey) -> String {
    thread_local! {
        static LINKED: RefCell<Linked> = RefCell::default();
    }
    LINKED.with_borrow_mut(|linked| linked.get(text, key))
}

/// How many texts `Linked` holds in each of its two halves.
const LINKED_TEXTS: usize = 512;

/// Results of [`linked`], by repository and text. When `recent` fills up it
/// becomes `old`, and what `old` held is dropped unless it was used since.
#[derive(Default)]
struct Linked {
    recent: HashMap<LinkedKey, String>,
    old: HashMap<LinkedKey, String>,
}

/// Owner, repository and text.
type LinkedKey = (String, String, String);

impl Linked {
    fn get(&mut self, text: &str, key: &PrKey) -> String {
        let id = (key.owner.clone(), key.repo.clone(), text.to_string());
        if let Some(linked) = self.recent.get(&id) {
            return linked.clone();
        }
        let linked = self.old.remove(&id).unwrap_or_else(|| {
            line_breaks::hard_breaks(&issue_refs::link_refs(text, &key.owner, &key.repo))
        });
        if self.recent.len() >= LINKED_TEXTS {
            self.old = std::mem::take(&mut self.recent);
        }
        self.recent.insert(id, linked.clone());
        linked
    }
}

/// `body` rendered, each ` ```suggestion ` block in it shown as the change
/// it makes to the `original` lines, as GitHub shows a suggested change, and
/// each single newline as a line break, as GitHub does in comments.
pub fn body_view(
    id: &str,
    body: &str,
    original: &[DiffLine],
    folding: &Folding,
    md: &dyn Fn(String, String) -> gpui_component::text::TextView,
    p: &Palette,
) -> AnyElement {
    let linked_body = folding.commits.apply(body);
    let body = linked_body.as_str();
    let md = &|id: String, text: String| md(id, linked(&text, folding.key));
    let parts = mermaid::fenced(body, "suggestion");
    if !parts.iter().any(|part| matches!(part, Part::Fenced(_))) {
        return details::render(id, body, folding.toggled, folding.on_toggle, md, p);
    }
    v_flex()
        .gap_2()
        .children(parts.into_iter().enumerate().map(|(i, part)| {
            let id = format!("{id}-{i}");
            match part {
                Part::Markdown(text) => {
                    details::render(&id, text, folding.toggled, folding.on_toggle, md, p)
                }
                Part::Fenced(suggested) => v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_size(text::XS)
                            .text_color(c(p.muted))
                            .child(t!("threads.suggested_change").to_string()),
                    )
                    .child(code_view(
                        format!("suggestion-{id}"),
                        &suggestion::change(original, suggested),
                        p,
                        &folding.code,
                    ))
                    .into_any_element(),
            }
        }))
        .into_any_element()
}

/// The comment's reactions as chips with their counts, the viewer's own
/// marked, then a button for each kind; any of them adds the viewer's
/// reaction or takes it back.
fn reaction_row(
    key: &PrKey,
    target: ReactionTarget,
    reactions: &HashMap<ReactionTarget, Reactions>,
    state: &Entity<AppState>,
    p: &Palette,
) -> AnyElement {
    let id = match target {
        ReactionTarget::ReviewComment(id) => format!("r{id}"),
        ReactionTarget::IssueComment(id) => format!("i{id}"),
    };
    let toggle = |reaction: Reaction| {
        let key = key.clone();
        let state = state.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            state.update(cx, |s, cx| {
                s.toggle_reaction(key.clone(), target, reaction, cx)
            });
        }
    };
    let groups = reactions.get(&target).map_or(&[][..], |r| &r.groups[..]);
    let chips = groups.iter().map(|g| {
        let (icon, name) = reaction_icon(g.reaction);
        let selector = format!(
            "reaction-{id}-{name}{}",
            if g.viewer { "-mine" } else { "" }
        );
        div().debug_selector(move || selector).child(
            Button::new(SharedString::from(format!("reaction-{id}-{name}")))
                .outline()
                .xsmall()
                .icon(Icon::new(icon))
                .label(g.count.to_string())
                .selected(g.viewer)
                .when(g.viewer, |b| b.border_color(c(p.accent)))
                .tooltip(reactors_text(g))
                .on_click(toggle(g.reaction)),
        )
    });
    // One button opens the kinds of reaction, as GitHub's smiley does,
    // instead of a button per kind under every comment.
    let (menu_key, menu_state) = (key.clone(), state.clone());
    let picker = Button::new(SharedString::from(format!("react-{id}")))
        .ghost()
        .xsmall()
        .icon(Icon::new(IconName::FaceGrinning))
        .tooltip(t!("threads.add_reaction").to_string())
        .dropdown_menu(move |menu, _, _| {
            Reaction::ALL.into_iter().fold(menu, |menu, reaction| {
                let (icon, name) = reaction_icon(reaction);
                menu.item(
                    PopupMenuItem::new(t!(format!("reaction.{name}")).to_string())
                        .icon(Icon::new(icon))
                        .on_click({
                            let (key, state) = (menu_key.clone(), menu_state.clone());
                            move |_, _, cx| {
                                state.update(cx, |s, cx| {
                                    s.toggle_reaction(key.clone(), target, reaction, cx)
                                });
                            }
                        }),
                )
            })
        });
    h_flex()
        .gap_1()
        .flex_wrap()
        .children(chips)
        .child(picker)
        .into_any_element()
}

/// Who reacted, as far as GitHub listed them.
fn reactors_text(g: &ReactionGroup) -> String {
    let (_, name) = reaction_icon(g.reaction);
    let kind = t!(format!("reaction.{name}"));
    let mut who = g.reactors.join(", ");
    let more = g.count.saturating_sub(g.reactors.len());
    if more > 0 {
        if who.is_empty() {
            who = t!("threads.reactors_count", n = more).to_string();
        } else {
            who = t!("threads.reactors_more", who = who, n = more).to_string();
        }
    }
    format!("{kind}: {who}")
}

/// A review thread under its line in the diff: a header that folds it, then
/// its comments with their reactions. A resolved thread starts folded.
#[allow(clippy::too_many_arguments)]
pub fn inline_thread(
    thread: &CommentThread,
    resolved: bool,
    folded: bool,
    on_fold: impl Fn(&mut gpui::App) + 'static,
    key: &PrKey,
    reactions: &HashMap<ReactionTarget, Reactions>,
    state: &Entity<AppState>,
    folding: &Folding,
    reply: AnyElement,
    p: &'static Palette,
) -> AnyElement {
    let root_id = thread.root.id;
    let selector = format!(
        "inline-thread-{root_id}{}{}",
        if resolved { "-resolved" } else { "" },
        if folded { "-folded" } else { "" }
    );
    let count = 1 + thread.replies.len();
    let header = h_flex()
        .id(SharedString::from(format!("inline-thread-fold-{root_id}")))
        .gap_2()
        .text_size(text::SM)
        .text_color(c(p.muted))
        .cursor_pointer()
        .child(Icon::new(if folded {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        }))
        .child(crate::ui::avatar::avatar(
            &thread.root.author,
            false,
            16.,
            p,
        ))
        .child(thread.root.author.clone())
        .child(crate::counted("threads.comments", count))
        .when(thread.root.line.is_none(), |el| {
            el.child(format!(
                "({})",
                if thread.root.on_file {
                    t!("threads.on_file")
                } else {
                    t!("threads.outdated")
                }
            ))
        })
        .when(resolved, |el| {
            el.child(kit::badge(p, Tone::Ok, t!("threads.resolved").to_string()))
        })
        .on_click(move |_, _, cx| on_fold(cx));
    let mut card = v_flex()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .gap_2()
        .mx_2()
        .my_1()
        .p_2()
        .rounded(radius::MD)
        .border_1()
        .border_color(c(p.line))
        .bg(c(if resolved { p.bg } else { p.surface }))
        .text_size(text::MD)
        .child(header);
    if !folded {
        let original = thread.root.code();
        for comment in std::iter::once(&thread.root).chain(&thread.replies) {
            card = card.child(comment_view(
                comment.id,
                key.review_comment_url(comment.id),
                &comment.author,
                &comment.created_at,
                &comment.body,
                &original,
                reaction_row(
                    key,
                    ReactionTarget::ReviewComment(comment.id),
                    reactions,
                    state,
                    p,
                ),
                folding,
                p,
            ));
        }
        card = card.child(reply);
    }
    card.into_any_element()
}

fn section(title: String, p: &Palette) -> impl IntoElement {
    super::kit::section_heading(p, title).mt_3()
}

impl Render for ThreadsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let view = cx.entity().downgrade();
        let on_toggle: details::OnToggle = std::rc::Rc::new(move |id, cx| {
            view.update(cx, |this, cx| {
                details::flip(&mut this.details, id);
                cx.notify();
            })
            .ok();
        });
        let toggled = self.details.clone();
        let scroll = super::find::scroll_handle(super::find::Pane::Pr);
        let root = v_flex()
            .id("threads")
            .debug_selector(|| "threads".into())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .vertical_scrollbar(&scroll)
            .p_4()
            .gap_2()
            .text_size(text::MD);
        let state = self.state.read(cx);
        let Some(key) = state.selected.clone() else {
            return root;
        };
        let folding = Folding {
            toggled: &toggled,
            on_toggle: &on_toggle,
            code: crate::theme::code_font(cx),
            key: &key,
            commits: super::CommitLinks::of(state, &key),
        };
        let error = state.thread_errors.get(&key).cloned();
        let body = state.threads.get(&key).cloned();
        let has_pat = state.has_pat;
        let (review, resolved, issue, reviews, reactions) = match body {
            Some(ThreadsBody::Loaded {
                review,
                resolved,
                issue,
                reviews,
                reactions,
            }) => (review, resolved, issue, reviews, reactions),
            Some(ThreadsBody::Failed(reason)) => {
                return root.child(
                    div()
                        .text_color(c(p.severity[0].0))
                        .child(format!("{}: {reason}", t!("threads.load_failed"))),
                );
            }
            _ => {
                let msg = if has_pat {
                    t!("pr.loading")
                } else {
                    t!("list.no_pat")
                };
                return root.child(div().text_color(c(p.muted)).child(msg.to_string()));
            }
        };
        let state_entity = self.state.clone();
        let mut items: Vec<AnyElement> = Vec::new();
        if let Some(e) = error {
            items.push(
                div()
                    .text_color(c(p.severity[0].0))
                    .child(format!("{}: {e}", t!("threads.action_failed")))
                    .into_any_element(),
            );
        }
        items.push(section(t!("threads.review").to_string(), p).into_any_element());
        if review.is_empty() {
            items.push(
                div()
                    .text_color(c(p.muted))
                    .child(t!("threads.no_review_threads").to_string())
                    .into_any_element(),
            );
        }
        for (thread, is_resolved) in ordered(&review, &resolved) {
            let root_id = thread.root.id;
            let location = location(&thread.root);
            let selector = format!(
                "thread-{root_id}{}",
                if is_resolved { "-resolved" } else { "" }
            );
            let mut card =
                v_flex()
                    .id(SharedString::from(selector.clone()))
                    .debug_selector(move || selector)
                    .gap_2()
                    .p_3()
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(c(p.line))
                    .bg(c(if is_resolved { p.bg } else { p.surface }))
                    .child(
                        h_flex()
                            .justify_between()
                            .text_size(text::SM)
                            .child(match thread.root.line {
                                Some(_) => div()
                                    .id(SharedString::from(format!("thread-location-{root_id}")))
                                    .debug_selector(move || format!("thread-location-{root_id}"))
                                    .text_color(c(p.accent))
                                    .cursor_pointer()
                                    .hover(|el| el.underline())
                                    .child(location)
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(JumpToThread(root_id))
                                    }))
                                    .into_any_element(),
                                None => div()
                                    .text_color(c(p.muted))
                                    .child(location)
                                    .into_any_element(),
                            })
                            .children(is_resolved.then(|| {
                                kit::badge(p, Tone::Ok, t!("threads.resolved").to_string())
                            })),
                    );
            let code = thread.root.code();
            if !code.is_empty() {
                card = card.child(code_view(
                    format!("thread-code-{root_id}"),
                    &code,
                    p,
                    &crate::theme::code_font(cx),
                ));
            }
            if is_resolved {
                card = card.opacity(alpha::SETTLED);
            }
            for comment in std::iter::once(&thread.root).chain(&thread.replies) {
                card = card.child(comment_view(
                    comment.id,
                    key.review_comment_url(comment.id),
                    &comment.author,
                    &comment.created_at,
                    &comment.body,
                    &code,
                    reaction_row(
                        &key,
                        ReactionTarget::ReviewComment(comment.id),
                        &reactions,
                        &state_entity,
                        p,
                    ),
                    &folding,
                    p,
                ));
            }
            card = card.child(self.thread_reply_box(thread, cx));
            items.push(card.into_any_element());
        }
        items.push(section(t!("threads.conversation").to_string(), p).into_any_element());
        let said = conversation(&issue, &reviews);
        if said.is_empty() {
            items.push(
                div()
                    .text_color(c(p.muted))
                    .child(t!("threads.no_conversation").to_string())
                    .into_any_element(),
            );
        }
        let card = |selector: String| {
            v_flex()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .gap_2()
                .p_3()
                .rounded(radius::MD)
                .border_1()
                .border_color(c(p.line))
                .bg(c(p.surface))
        };
        for entry in said {
            match entry {
                Said::Comment(comment) => {
                    let id = comment.id;
                    items.push(
                        card(format!("issue-{id}"))
                            .child(comment_view(
                                id,
                                key.issue_comment_url(id),
                                &comment.author,
                                &comment.created_at,
                                &comment.body,
                                &[],
                                reaction_row(
                                    &key,
                                    ReactionTarget::IssueComment(id),
                                    &reactions,
                                    &state_entity,
                                    p,
                                ),
                                &folding,
                                p,
                            ))
                            .child(self.reply_box(ReplyTarget::Issue(comment.clone()), None, cx))
                            .into_any_element(),
                    );
                }
                Said::Review(review) => {
                    let id = review.id;
                    items.push(
                        card(format!("review-{id}"))
                            .child(said_view(
                                format!("review-body-{id}"),
                                key.review_url(id),
                                Some(verdict_badge(review.verdict, p).into_any_element()),
                                &review.author,
                                &review.submitted_at,
                                &review.body,
                                &[],
                                div().into_any_element(),
                                &folding,
                                p,
                            ))
                            .into_any_element(),
                    );
                }
            }
        }
        root.children(items)
    }
}

/// One entry of the conversation: a comment, or a submitted review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said<'a> {
    Comment(&'a IssueComment),
    Review(&'a PrReview),
}

impl Said<'_> {
    fn at(&self) -> &str {
        match self {
            Said::Comment(c) => &c.created_at,
            Said::Review(r) => &r.submitted_at,
        }
    }
}

/// The comments and reviews in the order they were written, as GitHub's
/// conversation lists them. GitHub's timestamps sort as text.
fn conversation<'a>(issue: &'a [IssueComment], reviews: &'a [PrReview]) -> Vec<Said<'a>> {
    let mut said: Vec<Said> = issue
        .iter()
        .map(Said::Comment)
        .chain(reviews.iter().map(Said::Review))
        .collect();
    said.sort_by(|a, b| a.at().cmp(b.at()));
    said
}

/// A review's verdict as a badge: approved in the ok color, changes
/// requested in the must color, the rest neutral.
fn verdict_badge(verdict: ReviewVerdict, p: &Palette) -> gpui::Div {
    let (tone, label) = match verdict {
        ReviewVerdict::Approved => (Tone::Ok, t!("reviewer.approved")),
        ReviewVerdict::ChangesRequested => (
            Tone::Severity(periscope_core::note::Severity::Must),
            t!("reviewer.changes_requested"),
        ),
        ReviewVerdict::Commented => (Tone::Neutral, t!("reviewer.commented")),
        ReviewVerdict::Dismissed => (Tone::Neutral, t!("reviewer.dismissed")),
    };
    kit::badge(p, tone, label.to_string())
}

/// Where a thread sits: `path:line`, or `path:start-end` for a range.
/// The lines a review comment is on, with the lines before them, as a diff.
fn code_view(
    selector: String,
    lines: &[DiffLine],
    p: &Palette,
    font: &crate::theme::CodeFont,
) -> AnyElement {
    let number = |n: Option<u32>| {
        div()
            .w(px(36.))
            .flex_none()
            .px_1()
            .text_right()
            .text_color(c(p.muted))
            .child(n.map(|n| n.to_string()).unwrap_or_default())
    };
    v_flex()
        .debug_selector(move || selector)
        .border_1()
        .border_color(c(p.line))
        .rounded(radius::MD)
        .overflow_hidden()
        .font_family(font.family.clone())
        .text_size(font.size)
        .children(lines.iter().map(|l| {
            let (sign, bg) = match l.kind {
                LineKind::Added => ("+", Some(c(p.ok).opacity(alpha::TINT))),
                LineKind::Removed => ("-", Some(c(p.severity[0].0).opacity(alpha::TINT))),
                LineKind::Context => (" ", None),
            };
            h_flex()
                .when_some(bg, |d, bg| d.bg(bg))
                .child(number(l.old_line))
                .child(number(l.new_line))
                .child(
                    div()
                        .w(px(14.))
                        .flex_none()
                        .text_color(c(p.muted))
                        .child(sign),
                )
                .child(div().whitespace_nowrap().child(l.text.clone()))
        }))
        .into_any_element()
}

pub fn location(c: &periscope_core::thread::ReviewComment) -> String {
    match (c.start_line, c.line) {
        (Some(start), Some(end)) if start != end => format!("{}:{start}-{end}", c.path),
        (_, Some(l)) => format!("{}:{l}", c.path),
        (_, None) if c.on_file => format!("{} ({})", c.path, t!("threads.on_file")),
        (_, None) => format!("{} ({})", c.path, t!("threads.outdated")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use periscope_core::thread::ReviewComment;

    fn thread(id: u64) -> CommentThread {
        CommentThread {
            root: ReviewComment {
                id,
                in_reply_to_id: None,
                path: "a.rs".into(),
                line: Some(1),
                start_line: None,
                side: None,
                author: "dev".into(),
                body: String::new(),
                created_at: String::new(),
                diff_hunk: String::new(),
                line_count: 1,
                on_file: false,
            },
            replies: Vec::new(),
        }
    }

    #[test]
    fn unresolved_threads_first() {
        let review = [thread(1), thread(2), thread(3)];
        let order: Vec<_> = ordered(&review, &HashSet::from([1]))
            .iter()
            .map(|(t, r)| (t.root.id, *r))
            .collect();
        assert_eq!(order, [(2, false), (3, false), (1, true)]);
    }

    #[test]
    fn the_conversation_lists_comments_and_reviews_by_time() {
        let comment = |id, at: &str| IssueComment {
            id,
            author: "dev".into(),
            body: String::new(),
            created_at: at.into(),
        };
        let review = |id, at: &str| PrReview {
            id,
            author: "lead".into(),
            verdict: ReviewVerdict::Approved,
            body: String::new(),
            submitted_at: at.into(),
        };
        let issue = [
            comment(1, "2026-12-08T01:00:00Z"),
            comment(2, "2026-12-08T03:00:00Z"),
        ];
        let reviews = [review(9, "2026-12-08T02:00:00Z")];
        let order: Vec<_> = conversation(&issue, &reviews)
            .iter()
            .map(|s| match s {
                Said::Comment(c) => c.id,
                Said::Review(r) => r.id,
            })
            .collect();
        assert_eq!(order, [1, 9, 2]);
    }

    #[test]
    fn ranges_show_their_first_and_last_line() {
        let mut c = thread(1).root;
        assert_eq!(super::location(&c), "a.rs:1");
        c.start_line = Some(1);
        c.line = Some(4);
        assert_eq!(super::location(&c), "a.rs:1-4");
        c.line = None;
        c.start_line = None;
        assert_eq!(super::location(&c), "a.rs (outdated)");
        c.on_file = true;
        assert_eq!(super::location(&c), "a.rs (file)");
    }

    #[test]
    fn linked_texts_are_kept_by_repository_and_dropped_when_unused() {
        let (app, other) = (PrKey::new("acme", "app", 1), PrKey::new("acme", "other", 1));
        let mut linked = super::Linked::default();
        let first = linked.get("See #12", &app);
        assert!(first.contains("acme/app"), "{first}");
        assert!(linked.get("See #12", &other).contains("acme/other"));
        for round in 0..3 {
            for n in 0..super::LINKED_TEXTS {
                linked.get(&format!("text {round} {n}"), &app);
            }
            assert_eq!(linked.get("See #12", &app), first);
        }
        assert!(linked.recent.len() + linked.old.len() <= 2 * super::LINKED_TEXTS);
    }
}
