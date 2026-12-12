//! The design tokens of UI_DESIGN.md: color, type, radius, and alpha. Keep the
//! values in step with that document. UI code takes every color, font size,
//! radius, and opacity from here; `ui::kit` builds the shared pieces on top.

use std::sync::Arc;

use gpui::{App, Global, Hsla, Pixels, Rgba, SharedString, Window, WindowAppearance, px, rgb};
use gpui_component::highlighter::{HighlightTheme, SyntaxColors};
use gpui_component::{ActiveTheme, Theme, ThemeMode};
use periscope_core::note::Severity;
use periscope_core::settings::Appearance;

pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub fg: u32,
    pub muted: u32,
    pub line: u32,
    pub accent: u32,
    pub accent_soft: u32,
    pub ok: u32,
    /// (color, soft) for must, should, question, nit.
    pub severity: [(u32, u32); 4],
    /// keyword, string, number, comment, function, type, meta.
    pub syntax: [u32; 7],
}

pub const LIGHT: Palette = Palette {
    bg: 0xfbfbfc,
    surface: 0xffffff,
    fg: 0x18181b,
    muted: 0x5b5b63,
    line: 0xe4e4e7,
    accent: 0x4f56e8,
    accent_soft: 0xeef0ff,
    ok: 0x1d7a46,
    severity: [
        (0xc62f2f, 0xfbe9e9),
        (0xa35f00, 0xfcf1dd),
        (0x6b4fc7, 0xefebfb),
        (0x5b5b63, 0xefeff2),
    ],
    syntax: [
        0xa8327a, 0x1f7a3f, 0xb05a00, 0x6e7781, 0x5a3fc0, 0x0b6e99, 0x7a5c00,
    ],
};

pub const DARK: Palette = Palette {
    bg: 0x0e0e10,
    surface: 0x1c1c21,
    fg: 0xe6e6e9,
    muted: 0x8a8a93,
    line: 0x26262b,
    accent: 0x7c83ff,
    accent_soft: 0x1a1b33,
    ok: 0x5fd394,
    severity: [
        (0xff7b7b, 0x33191c),
        (0xf0b45a, 0x332816),
        (0xb5a2ff, 0x241f3d),
        (0x8a8a93, 0x1f1f24),
    ],
    syntax: [
        0xff8ac4, 0x8fd99a, 0xf5b26b, 0x8b95a7, 0xb9a4ff, 0x6fc6ec, 0xe3c36b,
    ],
};

/// The type scale (UI_DESIGN.md section 2). Pick the step by role, never by
/// eye: no other font size appears in UI code.
pub mod text {
    use super::*;
    /// Badges, list keys (`owner/repo#n`), group headings, captions, diagram
    /// sublabels and edge labels.
    pub const XS: Pixels = px(11.);
    /// Metadata, buttons, section headings, code and diffs, locations.
    pub const SM: Pixels = px(12.);
    /// PR titles in the list, diagram node labels, dialog headings.
    pub const MD: Pixels = px(13.);
    /// Body text.
    pub const BASE: Pixels = px(14.);
    /// The PR title in the right pane's sticky header.
    pub const LG: Pixels = px(15.);
    /// The PR title at the top of the note and page titles.
    pub const TITLE: Pixels = px(19.);
}

/// Corner radii (UI_DESIGN.md section 8).
pub mod radius {
    use super::*;
    /// Badges, chips, small toggles, inline buttons.
    pub const SM: Pixels = px(4.);
    /// Blocks inside a pane: code excerpts, cards, diagram nodes.
    pub const MD: Pixels = px(6.);
    /// Panels and overlays (settings, command palette).
    pub const LG: Pixels = px(8.);
}

/// Opacities (UI_DESIGN.md section 8). Mix a token color with one of these
/// instead of writing a new color.
pub mod alpha {
    /// Added / removed line backgrounds and other soft tints of a color.
    pub const TINT: f32 = 0.12;
    /// Selected diff lines; text selection.
    pub const SELECTED: f32 = 0.20;
    /// The backdrop behind a modal overlay.
    pub const SCRIM: f32 = 0.30;
    /// Things pushed back by a focus state, such as diagram nodes off the step.
    pub const DIMMED: f32 = 0.38;
    /// A softened accent or warning border.
    pub const SOFT_BORDER: f32 = 0.45;
    /// Disabled controls and items that cannot be opened.
    pub const DISABLED: f32 = 0.55;
    /// Settled content that stays readable, such as resolved threads.
    pub const SETTLED: f32 = 0.75;
}

/// The appearance chosen in Settings, kept as a global so that
/// [`apply`] can honor it whenever macOS changes its own appearance.
#[derive(Clone, Copy, Default)]
struct Chosen(Appearance);

impl Global for Chosen {}

/// Records the appearance from Settings for the next [`apply`], without
/// recoloring anything yet. Called once at startup.
pub fn choose(appearance: Appearance, cx: &mut App) {
    cx.set_global(Chosen(appearance));
}

/// Switches to `appearance` (from Settings) and recolors the UI.
pub fn set_appearance(appearance: Appearance, cx: &mut App) {
    choose(appearance, cx);
    let system = cx.window_appearance();
    apply_mode(mode_for(appearance, system), cx);
    cx.refresh_windows();
}

fn mode_for(appearance: Appearance, system: WindowAppearance) -> ThemeMode {
    match appearance {
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
        Appearance::System => match system {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
        },
    }
}

/// The palette for the current appearance.
pub fn palette(cx: &App) -> &'static Palette {
    if cx.theme().is_dark() { &DARK } else { &LIGHT }
}

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn severity_colors(p: &Palette, s: Severity) -> (Hsla, Hsla) {
    let (fg, soft) = p.severity[match s {
        Severity::Must => 0,
        Severity::Should => 1,
        Severity::Question => 2,
        Severity::Nit => 3,
    }];
    (c(fg), c(soft))
}

const SANS: &[&str] = &["Inter", ".SystemUIFont"];
const MONO: &[&str] = &["JetBrains Mono", "Menlo"];

/// The monospace family picked at the first theme change, for kit components
/// that are built without a context (headings). Installed fonts do not change
/// while the app runs.
static MONO_FAMILY: std::sync::OnceLock<SharedString> = std::sync::OnceLock::new();

/// The monospace family in use, once a theme has been applied.
pub fn mono_family() -> Option<SharedString> {
    MONO_FAMILY.get().cloned()
}

/// Takes the appearance chosen in Settings (macOS's own for System) and maps
/// the tokens onto the gpui-component theme. Called at startup and whenever
/// the window appearance changes.
pub fn apply(window: &mut Window, cx: &mut App) {
    let chosen = cx.try_global::<Chosen>().copied().unwrap_or_default().0;
    apply_mode(mode_for(chosen, window.appearance()), cx);
}

fn apply_mode(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    let installed = cx.text_system().all_font_names();
    let pick = |choices: &[&str]| -> SharedString {
        choices
            .iter()
            .find(|f| f.starts_with('.') || installed.iter().any(|i| i == *f))
            .copied()
            .unwrap_or(choices[choices.len() - 1])
            .into()
    };
    let (sans, mono) = (pick(SANS), pick(MONO));
    let _ = MONO_FAMILY.set(mono.clone());
    Theme::update(cx, |theme| {
        let p = if theme.is_dark() { &DARK } else { &LIGHT };
        let t = &mut theme.colors;
        t.background = c(p.bg);
        t.foreground = c(p.fg);
        t.muted_foreground = c(p.muted);
        t.border = c(p.line);
        t.input = c(p.line);
        t.ring = c(p.accent);
        t.primary = c(p.accent);
        t.primary_hover = c(p.accent).opacity(0.9);
        t.primary_active = c(p.accent).opacity(0.8);
        t.primary_foreground = c(p.surface);
        t.button_primary = c(p.accent);
        t.button_primary_hover = c(p.accent).opacity(0.9);
        t.button_primary_active = c(p.accent).opacity(0.8);
        t.button_primary_foreground = c(p.surface);
        t.link = c(p.accent);
        t.accent = c(p.accent_soft);
        t.accent_foreground = c(p.fg);
        t.popover = c(p.surface);
        t.list = c(p.bg);
        t.list_active = c(p.surface);
        t.list_active_border = c(p.accent);
        t.list_hover = c(p.surface);
        t.tab_bar = c(p.surface);
        t.tab_active_foreground = c(p.fg);
        t.tab_foreground = c(p.muted);
        t.danger = c(p.severity[0].0);
        t.warning = c(p.severity[1].0);
        t.success = c(p.ok);
        t.selection = c(p.accent).opacity(alpha::SELECTED);
        theme.font_family = sans.clone();
        theme.mono_font_family = mono.clone();
        theme.font_size = text::BASE;
        theme.mono_font_size = text::SM;
        theme.highlight_theme = highlight_theme(theme.is_dark(), p);
    });
}

fn highlight_theme(dark: bool, p: &Palette) -> Arc<HighlightTheme> {
    let base = if dark {
        HighlightTheme::default_dark()
    } else {
        HighlightTheme::default_light()
    };
    let hex = |v: u32| format!("#{:06x}", v);
    let [kw, st, num, cm, fun, ty, meta] = p.syntax.map(hex);
    let style = |color: &str| serde_json::json!({ "color": color });
    let syntax = serde_json::json!({
        "keyword": style(&kw),
        "string": style(&st), "string.escape": style(&st), "string.special": style(&st),
        "number": style(&num), "boolean": style(&num), "constant": style(&num),
        "comment": { "color": cm, "font_style": "italic" },
        "comment.doc": { "color": cm, "font_style": "italic" },
        "function": style(&fun), "title": style(&fun),
        "type": style(&ty), "attribute": style(&ty), "constructor": style(&ty), "tag": style(&ty),
        "variable": style(&meta), "property": style(&meta), "preproc": style(&meta),
    });
    let Ok(syntax) = serde_json::from_value::<SyntaxColors>(syntax) else {
        return base;
    };
    let mut theme = (*base).clone();
    theme.style.syntax = syntax;
    Arc::new(theme)
}

/// `Rgba` mixed onto a background, for diff line tints.
pub fn tint(hex: u32, amount: f32) -> Hsla {
    let mut color: Rgba = rgb(hex);
    color.a = amount;
    color.into()
}
