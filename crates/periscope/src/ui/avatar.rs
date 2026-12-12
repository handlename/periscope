//! GitHub avatars, fetched like inline images: without the token.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedUri, Styled,
    StyledImage, div, img, px,
};

use crate::theme::{Palette, c};

/// The avatar of a user or bot. A team slug or a deleted account has none.
pub fn avatar_url(login: &str) -> Option<String> {
    let login = login.strip_suffix("[bot]").unwrap_or(login);
    let valid = !login.is_empty()
        && login != "ghost"
        && login
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-');
    // 40 px covers the largest avatar drawn, at 2x.
    valid.then(|| format!("https://avatars.githubusercontent.com/{login}?s=40"))
}

fn initials(login: &str, size: f32, p: &Palette) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(c(p.line))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(size * 0.5)) // design-token: allow half the avatar size
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(p.muted))
        .child(
            login
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string(),
        )
        .into_any_element()
}

/// A round avatar `size` px wide; the login's initial while it loads, when it
/// cannot be had, and for teams.
pub fn avatar(login: &str, team: bool, size: f32, p: &'static Palette) -> AnyElement {
    let Some(url) = avatar_url(login).filter(|_| !team) else {
        return initials(login, size, p);
    };
    let (login_a, login_b) = (login.to_string(), login.to_string());
    img(crate::images::source(&SharedUri::from(url)))
        .debug_selector({
            let id = format!("avatar-{login}");
            move || id
        })
        .size(px(size))
        .flex_none()
        .rounded_full()
        .with_fallback(move || initials(&login_a, size, p))
        .with_loading(move || initials(&login_b, size, p))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::avatar_url;

    #[test]
    fn avatars_come_from_github_without_odd_logins() {
        assert_eq!(
            avatar_url("octocat").as_deref(),
            Some("https://avatars.githubusercontent.com/octocat?s=40")
        );
        assert_eq!(
            avatar_url("github-actions[bot]").as_deref(),
            Some("https://avatars.githubusercontent.com/github-actions?s=40")
        );
        assert_eq!(avatar_url("ghost"), None);
        assert_eq!(avatar_url("../x"), None);
        assert_eq!(avatar_url(""), None);
    }
}
