use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::diff::{
    Diff, DiffFile, DiffGutterMarker, DiffLinePosition, DiffSide, DiffState,
};
use gpui_component::input::{Escape, Input, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Icon, IconName, Sizable, h_flex, v_flex};
use periscope_core::diff::{LineKind, parse_patch};
use periscope_core::prompt::FileChange;
use rust_i18n::t;

use crate::theme::text;
use crate::theme::{Palette, c};
use crate::ui::pr_pane::LINE_EDITOR_ID;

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

/// The files the diff starts collapsed: the `generated` ones and those
/// matching one of the user's `patterns` (`Settings::collapsed_files`).
pub fn starts_collapsed(
    files: &[FileChange],
    generated: &HashSet<String>,
    patterns: &[String],
) -> HashSet<String> {
    let mut out = generated.clone();
    out.extend(
        files
            .iter()
            .filter(|f| periscope_core::gitattributes::matches_any(patterns, &f.filename))
            .map(|f| f.filename.clone()),
    );
    out
}

/// `files` as the diff shows them: with `hide_whitespace`, changes of
/// whitespace alone are left out.
pub fn shown_files(files: &[FileChange], hide_whitespace: bool) -> Cow<'_, [FileChange]> {
    if !hide_whitespace {
        return files.into();
    }
    files
        .iter()
        .map(|f| FileChange {
            filename: f.filename.clone(),
            status: f.status.clone(),
            additions: f.additions,
            deletions: f.deletions,
            patch: f
                .patch
                .as_deref()
                .map(periscope_core::diff::ignore_whitespace),
        })
        .collect()
}

/// Files are parsed one by one so a patch the parser rejects drops only that
/// file. The `collapsed` files start collapsed, as generated files do on GitHub.
pub fn new_state(
    files: &[FileChange],
    collapsed: &HashSet<String>,
    cx: &mut App,
) -> Entity<DiffState> {
    let parsed: Vec<DiffFile> = files
        .iter()
        .filter_map(|f| DiffFile::parse(&to_git_patch(std::slice::from_ref(f))).ok())
        .flatten()
        .collect();
    cx.new(|cx| {
        let mut state = DiffState::new(parsed, cx);
        state.set_files_collapsed(collapsed.iter().cloned().map(SharedString::from), true, cx);
        state
    })
}

/// The lines the diff of `files` shows as added, by their place in the new
/// file.
pub fn added_lines(files: &[FileChange]) -> HashSet<DiffLinePosition> {
    let mut added = HashSet::new();
    for f in files {
        let Some(patch) = &f.patch else { continue };
        added.extend(
            parse_patch(patch)
                .into_iter()
                .flat_map(|h| h.lines)
                .filter(|l| l.kind == LineKind::Added)
                .filter_map(|l| l.new_line)
                .map(|n| DiffLinePosition::new(f.filename.clone(), DiffSide::Modified, n as usize)),
        );
    }
    added
}

/// The gutter marker of every line of a diff, which opens the line in the
/// editor, by file. They are made once for each diff, not each time it is
/// drawn: a large PR has tens of thousands.
pub struct LineMarkers {
    /// The language of the markers' labels.
    locale: String,
    files: Vec<(SharedString, Vec<DiffGutterMarker>)>,
}

impl LineMarkers {
    pub fn new(files: &[FileChange]) -> Self {
        let label = SharedString::from(t!("diff.open_line").to_string());
        let files = files
            .iter()
            .filter_map(|f| {
                let path = SharedString::from(f.filename.clone());
                let markers = parse_patch(f.patch.as_deref()?)
                    .into_iter()
                    .flat_map(|h| h.lines)
                    .map(|l| {
                        let (side, line) = match (l.kind, l.old_line, l.new_line) {
                            (LineKind::Removed, Some(old), _) => (DiffSide::Original, old),
                            (_, _, new) => (DiffSide::Modified, new.unwrap_or(0)),
                        };
                        DiffGutterMarker::new(
                            SharedString::from(format!("{LINE_EDITOR_ID}-{side:?}-{line}-{path}")),
                            DiffLinePosition::new(path.clone(), side, line as usize),
                        )
                        .with_label(label.clone())
                    })
                    .collect();
                Some((path, markers))
            })
            .collect();
        Self {
            locale: rust_i18n::locale().to_string(),
            files,
        }
    }

    /// Whether the labels are in the language the app shows now.
    pub fn is_current(&self) -> bool {
        self.locale == *rust_i18n::locale()
    }

    /// The markers of the files `diff` shows open. With every file collapsed
    /// one is left, which keeps the gutter's lane and so the lines' layout.
    pub fn shown(&self, diff: &DiffState) -> Vec<DiffGutterMarker> {
        let mut shown: Vec<_> = self
            .files
            .iter()
            .filter(|(path, _)| !diff.is_file_collapsed(path))
            .flat_map(|(_, markers)| markers.iter().cloned())
            .collect();
        if shown.is_empty() {
            shown.extend(self.files.iter().find_map(|(_, m)| m.first().cloned()));
        }
        shown
    }
}

/// A line of the file list: a folder, named by the folders it stands for
/// when they hold one folder each, or a file, by its index in the PR's files.
#[derive(Debug, PartialEq, Eq)]
pub enum Row {
    Dir {
        path: String,
        name: String,
        depth: usize,
        open: bool,
    },
    File {
        ix: usize,
        name: String,
        depth: usize,
    },
}

#[derive(Default)]
struct Node<'a> {
    dirs: BTreeMap<&'a str, Node<'a>>,
    files: Vec<(usize, &'a str)>,
}

/// The `paths` containing `filter`, case ignored, as a tree, folders first.
/// Without a filter the insides of `collapsed` folders are left out.
pub fn rows(paths: &[&str], collapsed: &HashSet<String>, filter: &str) -> Vec<Row> {
    let filter = filter.trim().to_lowercase();
    let none = HashSet::new();
    let collapsed = if filter.is_empty() { collapsed } else { &none };
    let mut root = Node::default();
    for (ix, path) in paths.iter().enumerate() {
        if !path.to_lowercase().contains(&filter) {
            continue;
        }
        let mut parts: Vec<&str> = path.split('/').collect();
        let name = parts.pop().unwrap_or_default();
        let mut node = &mut root;
        for part in parts {
            node = node.dirs.entry(part).or_default();
        }
        node.files.push((ix, name));
    }
    let mut out = Vec::new();
    walk(&root, "", 0, collapsed, &mut out);
    out
}

fn walk(node: &Node, prefix: &str, depth: usize, collapsed: &HashSet<String>, out: &mut Vec<Row>) {
    for (name, mut dir) in &node.dirs {
        let mut name = name.to_string();
        while dir.files.is_empty() && dir.dirs.len() == 1 {
            let (child, only) = dir.dirs.iter().next().unwrap();
            name = format!("{name}/{child}");
            dir = only;
        }
        let path = format!("{prefix}{name}");
        let open = !collapsed.contains(&path);
        out.push(Row::Dir {
            path: path.clone(),
            name,
            depth,
            open,
        });
        if open {
            walk(dir, &format!("{path}/"), depth + 1, collapsed, out);
        }
    }
    let mut files = node.files.clone();
    files.sort_by_key(|(_, name)| *name);
    out.extend(files.into_iter().map(|(ix, name)| Row::File {
        ix,
        name: name.to_string(),
        depth,
    }));
}

/// The diff with the file tree on the right; clicking a file scrolls to it,
/// clicking a folder folds it. `generated` files are labelled as such.
/// `collapsed` holds the folded folders; `None`
/// hides the file tree. `filter` is the input narrowing it to the paths
/// containing its text.
#[allow(clippy::too_many_arguments)]
pub fn render(
    diff: Diff,
    state: &Entity<DiffState>,
    files: &[FileChange],
    generated: &HashSet<String>,
    collapsed: Option<&HashSet<String>>,
    filter: &Entity<InputState>,
    filter_text: &str,
    on_toggle: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    p: &Palette,
    mono: SharedString,
) -> impl IntoElement {
    let on_toggle = Rc::new(on_toggle);
    let paths: Vec<&str> = files.iter().map(|f| f.filename.as_str()).collect();
    let indent = |depth: usize| px(8. + 12. * depth as f32);
    let list = v_flex()
        .id("diff-files")
        .w(px(230.))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(c(p.line))
        .bg(c(p.bg))
        .overflow_y_scrollbar()
        .text_size(text::XS)
        .font_family(mono)
        .child(
            div()
                .debug_selector(|| "diff-files-filter".into())
                .p_1()
                .on_action({
                    let filter = filter.clone();
                    move |_: &Escape, window, cx| {
                        filter.update(cx, |f, cx| f.set_value("", window, cx))
                    }
                })
                .child(Input::new(filter).xsmall().cleanable(true)),
        )
        .children(
            rows(&paths, collapsed.unwrap_or(&HashSet::new()), filter_text)
                .into_iter()
                .map(|row| match row {
                    Row::Dir {
                        path,
                        name,
                        depth,
                        open,
                    } => {
                        let path = SharedString::from(path);
                        let on_toggle = on_toggle.clone();
                        h_flex()
                            .id(SharedString::from(format!("dir-{path}")))
                            .debug_selector({
                                let path = path.clone();
                                move || format!("dir-{path}")
                            })
                            .gap_1()
                            .pl(indent(depth))
                            .pr_2()
                            .py_1()
                            .cursor_pointer()
                            .text_color(c(p.muted))
                            .hover(|d| d.bg(c(p.surface)))
                            .on_click(move |_, window, cx| on_toggle(&path, window, cx))
                            .child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .xsmall(),
                            )
                            .child(div().truncate().child(name))
                            .into_any_element()
                    }
                    Row::File { ix, name, depth } => {
                        let f = &files[ix];
                        let path = f.filename.clone();
                        let state = state.clone();
                        div()
                            .id(SharedString::from(format!("file-{}", f.filename)))
                            .debug_selector(move || format!("file-{path}"))
                            .pl(indent(depth) + px(16.))
                            .pr_2()
                            .py_1()
                            .cursor_pointer()
                            .hover(|d| d.bg(c(p.surface)))
                            .on_click({
                                let path = f.filename.clone();
                                move |_, _, cx| {
                                    state.update(cx, |s, cx| s.scroll_to_file(&path, cx))
                                }
                            })
                            .child(div().text_color(c(p.fg)).truncate().child(name))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_color(c(p.ok))
                                            .child(format!("+{}", f.additions)),
                                    )
                                    .child(
                                        div()
                                            .text_color(c(p.severity[0].0))
                                            .child(format!("−{}", f.deletions)),
                                    )
                                    .when(generated.contains(&f.filename), |d| {
                                        d.child(
                                            div()
                                                .text_color(c(p.muted))
                                                .child(t!("diff.generated").to_string()),
                                        )
                                    })
                                    .when(f.patch.is_none(), |d| {
                                        d.child(
                                            div()
                                                .text_color(c(p.muted))
                                                .child(t!("diff.no_patch").to_string()),
                                        )
                                    }),
                            )
                            .into_any_element()
                    }
                }),
        );
    h_flex()
        .size_full()
        .child(div().flex_1().min_w_0().h_full().child(diff.size_full()))
        .when(collapsed.is_some(), |d| d.child(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_and_pattern_matched_files_start_collapsed() {
        let file = |name: &str| FileChange {
            filename: name.into(),
            status: "modified".into(),
            additions: 1,
            deletions: 0,
            patch: None,
        };
        let files = [
            file("Cargo.lock"),
            file("src/a.rs"),
            file("api/b.pb.go"),
            file("web/yarn.lock"),
        ];
        let generated = HashSet::from(["api/b.pb.go".to_string()]);
        let mut got: Vec<String> = starts_collapsed(&files, &generated, &["*.lock".to_string()])
            .into_iter()
            .collect();
        got.sort();
        assert_eq!(got, ["Cargo.lock", "api/b.pb.go", "web/yarn.lock"]);
        assert_eq!(starts_collapsed(&files, &generated, &[]), generated);
    }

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

    #[test]
    fn files_become_a_tree_with_lone_folders_joined() {
        let paths = [
            "src/ui/a.rs",
            "README.md",
            "src/ui/b.rs",
            "src/lib.rs",
            "docs/x/y/z.md",
        ];
        let short = |rows: Vec<Row>| {
            rows.into_iter()
                .map(|r| match r {
                    Row::Dir {
                        name, depth, open, ..
                    } => {
                        format!("{depth}{}{name}/", if open { "" } else { "+" })
                    }
                    Row::File { ix, name, depth } => format!("{depth}{name}#{ix}"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            short(rows(&paths, &HashSet::new(), "")),
            [
                "0docs/x/y/",
                "1z.md#4",
                "0src/",
                "1ui/",
                "2a.rs#0",
                "2b.rs#2",
                "1lib.rs#3",
                "0README.md#1"
            ]
        );
        let collapsed = HashSet::from(["src/ui".to_string(), "docs/x/y".to_string()]);
        assert_eq!(
            short(rows(&paths, &collapsed, "")),
            ["0+docs/x/y/", "0src/", "1+ui/", "1lib.rs#3", "0README.md#1"]
        );
        assert_eq!(
            short(rows(&paths, &collapsed, " UI/B")),
            ["0src/ui/", "1b.rs#2"],
            "a filter shows folded matches"
        );
    }
}
