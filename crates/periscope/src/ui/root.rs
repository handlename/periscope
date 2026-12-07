use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div};
use gpui_component::ActiveTheme;

pub struct RootView;

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child("periscope")
    }
}
