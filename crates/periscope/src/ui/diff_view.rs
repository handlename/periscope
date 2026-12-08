use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::diff::{Diff, DiffFile, DiffState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{h_flex, v_flex};
use periscope_core::prompt::FileChange;
use rust_i18n::t;

use crate::theme::{Palette, c};

/// GitHub's per-file `patch` is a bare list of hunks; the diff component reads
/// git's format, so each file gets the headers back.
pub fn to_git_patch(files: &[FileChange]) -> String {
    let mut out = String::new();
    for f in files {
        let Some(patch) = &f.patch else { continue };
        let old = if f.status == "added" {
            "/dev/null".to_string()
        } else {
            format!("a/{}", f.filename)
        };
        let new = if f.status == "removed" {
            "/dev/null".to_string()
        } else {
            format!("b/{}", f.filename)
        };
        out.push_str(&format!(
            "diff --git a/{0} b/{0}\n--- {old}\n+++ {new}\n{patch}\n",
            f.filename
        ));
    }
    out
}

/// Files are parsed one by one so a patch the parser rejects drops only that file.
pub fn new_state(files: &[FileChange], cx: &mut App) -> Entity<DiffState> {
    let parsed: Vec<DiffFile> = files
        .iter()
        .filter_map(|f| DiffFile::parse(&to_git_patch(std::slice::from_ref(f))).ok())
        .flatten()
        .collect();
    cx.new(|cx| DiffState::new(parsed, cx))
}

/// The diff with a file list on the right; clicking a file scrolls to it.
pub fn render(
    state: &Entity<DiffState>,
    files: &[FileChange],
    show_files: bool,
    p: &Palette,
    mono: SharedString,
) -> impl IntoElement {
    let list = v_flex()
        .id("diff-files")
        .w(px(230.))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(c(p.line))
        .bg(c(p.bg))
        .overflow_y_scrollbar()
        .text_size(px(11.))
        .font_family(mono)
        .children(files.iter().map(|f| {
            let path = f.filename.clone();
            let state = state.clone();
            let has_patch = f.patch.is_some();
            div()
                .id(SharedString::from(format!("file-{}", f.filename)))
                .px_2()
                .py_1()
                .cursor_pointer()
                .hover(|d| d.bg(c(p.surface)))
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| s.scroll_to_file(&path, cx));
                })
                .child(
                    div()
                        .text_color(c(p.fg))
                        .truncate()
                        .child(f.filename.clone()),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().text_color(c(p.ok)).child(format!("+{}", f.additions)))
                        .child(
                            div()
                                .text_color(c(p.severity[0].0))
                                .child(format!("−{}", f.deletions)),
                        )
                        .when(!has_patch, |d| {
                            d.child(
                                div()
                                    .text_color(c(p.muted))
                                    .child(t!("diff.no_patch").to_string()),
                            )
                        }),
                )
        }));
    h_flex()
        .size_full()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(Diff::new(state).size_full()),
        )
        .when(show_files, |d| d.child(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_patch_headers() {
        let file = |name: &str, status: &str, patch: Option<&str>| FileChange {
            filename: name.into(),
            status: status.into(),
            additions: 1,
            deletions: 0,
            patch: patch.map(Into::into),
        };
        let patch = to_git_patch(&[
            file("a.rs", "modified", Some("@@ -1 +1 @@\n-x\n+y")),
            file("new.rs", "added", Some("@@ -0,0 +1 @@\n+z")),
            file("bin.png", "modified", None),
        ]);
        let parsed = DiffFile::parse(&patch).unwrap();
        let paths: Vec<_> = parsed.iter().map(|f| f.path().to_string()).collect();
        assert_eq!(paths, ["a.rs", "new.rs"]);
    }
}
