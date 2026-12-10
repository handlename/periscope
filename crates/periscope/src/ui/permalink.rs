//! Code of the GitHub permalinks in Markdown, shown under it as GitHub does.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, Styled,
    div,
};
use gpui_component::text::TextView;
use gpui_component::v_flex;
use periscope_core::permalink::{self, Permalink};

use crate::app_state::AppState;

/// A file at a revision: owner, repo, revision and path.
type FileKey = (String, String, String, String);

enum Entry {
    Loading,
    Loaded(Arc<str>),
    Failed,
}

thread_local! {
    // ponytail: files are kept for the life of the app; evict if memory matters.
    static FILES: RefCell<HashMap<FileKey, Entry>> = RefCell::default();
    static WANTED: RefCell<Vec<Permalink>> = RefCell::default();
}

fn key(p: &Permalink) -> FileKey {
    (
        p.owner.clone(),
        p.repo.clone(),
        p.rev.clone(),
        p.path.clone(),
    )
}

/// The file of `p` once it is fetched; asks for it the first time.
fn file(p: &Permalink) -> Option<Arc<str>> {
    FILES.with_borrow_mut(|files| match files.get(&key(p)) {
        Some(Entry::Loaded(text)) => Some(text.clone()),
        Some(_) => None,
        None => {
            files.insert(key(p), Entry::Loading);
            WANTED.with_borrow_mut(|w| w.push(p.clone()));
            None
        }
    })
}

/// Fetches the files asked for since the last call through the PR's GitHub
/// client, which only talks to its own API, and redraws when each arrives.
/// A file that cannot be fetched leaves its link as it is.
pub fn fetch_wanted(state: &Entity<AppState>, cx: &mut App) {
    let wanted = WANTED.with_borrow_mut(std::mem::take);
    let Some(github) = state.read(cx).github() else {
        return;
    };
    for link in wanted {
        let github = github.clone();
        let state = state.clone();
        cx.spawn(async move |cx| {
            let key = key(&link);
            let fetched = cx
                .background_spawn(async move { github.permalink_file(&link) })
                .await;
            let entry = match fetched {
                Ok(text) => Entry::Loaded(text.into()),
                Err(_) => Entry::Failed,
            };
            FILES.with_borrow_mut(|f| f.insert(key, entry));
            state.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}

/// `el` with a card under it for each permalink in `text` whose file is
/// fetched: the repository, path and revision, then the lines.
pub fn with_cards(
    id: &str,
    text: &str,
    el: AnyElement,
    md: &dyn Fn(String, String) -> TextView,
) -> AnyElement {
    let cards: Vec<AnyElement> = permalink::find(text)
        .into_iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let file = file(&p)?;
            let lines = p.lines(&file)?;
            let width = lines.last()?.0.to_string().len();
            let code: Vec<String> = lines
                .iter()
                .map(|(n, l)| format!("{n:>width$}  {l}"))
                .collect();
            let lang = p.path.rsplit_once('.').map_or("", |(_, ext)| ext);
            let rev = &p.rev[..p.rev.len().min(7)];
            let card = format!(
                "`{}/{}` · `{}` · `{rev}`\n\n```{lang}\n{}\n```",
                p.owner,
                p.repo,
                p.path,
                code.join("\n")
            );
            let selector = format!("permalink-{id}-{i}");
            Some(
                div()
                    .debug_selector(move || selector)
                    .child(md(format!("{id}-permalink-{i}"), card))
                    .into_any_element(),
            )
        })
        .collect();
    if cards.is_empty() {
        return el;
    }
    v_flex()
        .gap_2()
        .child(el)
        .children(cards)
        .into_any_element()
}
