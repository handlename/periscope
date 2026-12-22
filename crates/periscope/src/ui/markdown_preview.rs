//! A Markdown file of the PR's diff, rendered as it is at the PR's head.
//! Modeled on Zed's Markdown preview (`markdown::OpenPreview`), opened from
//! the Eye button in the file's diff header.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::link::Link;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Sizable, h_flex, v_flex};
use rust_i18n::t;

use crate::app_state::{FileAt, FileBody};
use crate::icons::IconName;
use crate::theme::{Palette, c, text};
use crate::ui::{find, kit};

/// Whether the diff offers a preview of the file at `path`: a Markdown file,
/// as Zed opens its preview for.
pub fn is_markdown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty()
            && ["md", "markdown", "mdown", "mkd", "mkdn"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
    })
}

/// The file's page on GitHub at the previewed revision.
pub fn html_url(file: &FileAt) -> String {
    format!(
        "https://github.com/{}/{}/blob/{}/{}",
        file.key.owner, file.key.repo, file.rev, file.path
    )
}

/// The preview: a bar back to the diff with the file's path and a link to
/// it on GitHub, then the file rendered, or why it is not.
pub fn view(
    file: &FileAt,
    body: Option<&FileBody>,
    scroll: &ScrollHandle,
    on_back: impl Fn(&mut Window, &mut App) + 'static,
    p: &'static Palette,
    mono: SharedString,
) -> AnyElement {
    let bar = h_flex()
        .px_2()
        .py_1()
        .gap_2()
        .border_b_1()
        .border_color(c(p.line))
        .child(
            div().debug_selector(|| "preview-back".into()).child(
                Button::new("preview-back")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronLeft)
                    .label(t!("diff.back_to_diff").to_string())
                    .tooltip_with_action(
                        t!("diff.back_to_diff").to_string(),
                        &crate::ui::root::PreviewMarkdown,
                        Some("Panes"),
                    )
                    .on_click(move |_, window, cx| on_back(window, cx)),
            ),
        )
        .child(
            div()
                .debug_selector(|| "preview-title".into())
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(text::SM)
                .text_color(c(p.muted))
                .font_family(mono)
                .child(t!("diff.preview_title", path = file.path).to_string()),
        )
        .child(
            div().text_size(text::SM).child(
                Link::new("preview-open-github")
                    .href(html_url(file))
                    .child(t!("diff.preview_open_github").to_string()),
            ),
        );
    let root = v_flex()
        .id("markdown-preview")
        .debug_selector(|| "markdown-preview".into())
        .size_full()
        .child(bar);
    let content = match body {
        None | Some(FileBody::Loading) => div()
            .p_4()
            .child(kit::hint(p, t!("diff.preview_loading").to_string()))
            .into_any_element(),
        Some(FileBody::Missing) => div()
            .p_4()
            .child(kit::hint(p, t!("diff.preview_missing").to_string()))
            .into_any_element(),
        Some(FileBody::Failed(reason)) => div()
            .p_4()
            .child(kit::error_line(
                p,
                t!("diff.preview_load_failed", reason = reason).to_string(),
            ))
            .into_any_element(),
        Some(FileBody::Loaded(text)) => div()
            .id("markdown-preview-body")
            .debug_selector(|| "markdown-preview-body".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .vertical_scrollbar(scroll)
            .p_4()
            .child(super::markdown(
                find::Pane::Pr,
                format!("preview-{}-{}", file.rev, file.path),
                text.to_string(),
            ))
            .into_any_element(),
    };
    root.child(content).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_files_are_known_by_their_extension() {
        assert!(is_markdown("README.md"));
        assert!(is_markdown("docs/Guide.MARKDOWN"));
        assert!(!is_markdown("src/md.rs"));
        assert!(!is_markdown("docs/.md"));
        assert!(!is_markdown("Makefile"));
    }
}
