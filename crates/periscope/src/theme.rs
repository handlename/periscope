//! The design tokens of UI_DESIGN.md: color, type, radius, and alpha. Keep the
//! values in step with that document. UI code takes every color, font size,
//! radius, and opacity from here; `ui::kit` builds the shared pieces on top.

use std::sync::Arc;

use gpui::{
    App, Global, Hsla, Pixels, Rems, Rgba, SharedString, Window, WindowAppearance, px, rems, rgb,
};
use gpui_component::highlighter::{HighlightTheme, SyntaxColors};
use gpui_component::{ActiveTheme, Theme, ThemeMode};
use periscope_core::note::Severity;
use periscope_core::settings::{Appearance, DEFAULT_DARK_THEME, DEFAULT_LIGHT_THEME, Settings};

pub struct Palette {
    /// The theme's name as Settings and settings.json spell it.
    pub name: &'static str,
    /// Whether the theme is for dark mode (listed under Dark theme).
    pub dark: bool,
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
    name: DEFAULT_LIGHT_THEME,
    dark: false,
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
    name: DEFAULT_DARK_THEME,
    dark: true,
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

/// `fg` laid over `bg` at `percent` opacity, as one opaque color.
const fn mix(fg: u32, bg: u32, percent: u32) -> u32 {
    let mut out = 0;
    let mut shift = 0;
    while shift < 24 {
        let f = (fg >> shift) & 0xff;
        let b = (bg >> shift) & 0xff;
        out |= ((f * percent + b * (100 - percent) + 50) / 100) << shift;
        shift += 8;
    }
    out
}

/// The colors a bundled theme takes from its source; the soft colors are
/// mixed from them onto `bg`.
struct Source {
    name: &'static str,
    dark: bool,
    bg: u32,
    surface: u32,
    fg: u32,
    muted: u32,
    line: u32,
    accent: u32,
    ok: u32,
    /// must (error), should (warning), question (a purple of the theme).
    marks: [u32; 3],
    syntax: [u32; 7],
}

const fn bundled(t: Source) -> Palette {
    // Soft colors read as tints: a little stronger on dark backgrounds,
    // matching the default palettes.
    let (soft, accent_soft) = if t.dark { (16, 14) } else { (12, 10) };
    let [must, should, question] = t.marks;
    Palette {
        name: t.name,
        dark: t.dark,
        bg: t.bg,
        surface: t.surface,
        fg: t.fg,
        muted: t.muted,
        line: t.line,
        accent: t.accent,
        accent_soft: mix(t.accent, t.bg, accent_soft),
        ok: t.ok,
        severity: [
            (must, mix(must, t.bg, soft)),
            (should, mix(should, t.bg, soft)),
            (question, mix(question, t.bg, soft)),
            (t.muted, mix(t.muted, t.bg, soft)),
        ],
        syntax: t.syntax,
    }
}

/// Every theme the app bundles, light and dark, in the order Settings lists
/// them. One, Ayu and Gruvbox take their colors from the themes Zed bundles;
/// Solarized and Catppuccin from their own palettes. All are MIT licensed
/// (see `THEME_LICENSES.md` at the repository root).
pub const THEMES: &[Palette] = &[
    LIGHT,
    DARK,
    bundled(Source {
        name: "One Light",
        dark: false,
        bg: 0xfafafa,
        surface: 0xebebec,
        fg: 0x242529,
        muted: 0x58585a,
        line: 0xdfdfe0,
        accent: 0x5c78e2,
        ok: 0x669f59,
        marks: [0xd36151, 0xa48819, 0xa449ab],
        syntax: [
            0xa449ab, 0x649f57, 0xad6e25, 0xa2a3a7, 0x5b79e3, 0x3882b7, 0xd3604f,
        ],
    }),
    bundled(Source {
        name: "One Dark",
        dark: true,
        bg: 0x282c33,
        surface: 0x2f343e,
        fg: 0xdce0e5,
        muted: 0xa9afbc,
        line: 0x363c46,
        accent: 0x74ade8,
        ok: 0xa1c181,
        marks: [0xd07277, 0xdec184, 0xb477cf],
        syntax: [
            0xb477cf, 0xa1c181, 0xbf956a, 0x5d636f, 0x73ade9, 0x6eb4bf, 0xd07277,
        ],
    }),
    bundled(Source {
        name: "Ayu Light",
        dark: false,
        bg: 0xfcfcfc,
        surface: 0xececed,
        fg: 0x5c6166,
        muted: 0x8b8e92,
        line: 0xdfe0e1,
        accent: 0x3b9ee5,
        ok: 0x85b304,
        marks: [0xef7271, 0xf1ad49, 0xa37acc],
        syntax: [
            0xfa8d3e, 0x86b300, 0xa37acc, 0xabb0b6, 0xf2ad48, 0x389ee6, 0x3b9ee5,
        ],
    }),
    bundled(Source {
        name: "Ayu Dark",
        dark: true,
        bg: 0x0d1016,
        surface: 0x1f2127,
        fg: 0xbfbdb6,
        muted: 0x8a8986,
        line: 0x2d2f34,
        accent: 0x5ac1fe,
        ok: 0xaad84c,
        marks: [0xef7177, 0xfeb454, 0xd2a6ff],
        syntax: [
            0xff8f3f, 0xa9d94b, 0xd2a6ff, 0x5c6773, 0xffb353, 0x59c2ff, 0x5ac1fe,
        ],
    }),
    bundled(Source {
        name: "Ayu Mirage",
        dark: true,
        bg: 0x242835,
        surface: 0x353944,
        fg: 0xcccac2,
        muted: 0x9a9a98,
        line: 0x43464f,
        accent: 0x72cffe,
        ok: 0xd5fe80,
        marks: [0xf18779, 0xfecf72, 0xdfbfff],
        syntax: [
            0xffad65, 0xd4fe7f, 0xdfbfff, 0x5c6773, 0xffd173, 0x73cfff, 0x72cffe,
        ],
    }),
    gruvbox_light("Gruvbox Light", 0xfbf1c7, 0xecddb4),
    gruvbox_light("Gruvbox Light Hard", 0xf9f5d7, 0xecddb5),
    gruvbox_light("Gruvbox Light Soft", 0xf2e5bc, 0xecdcb3),
    gruvbox_dark("Gruvbox Dark", 0x282828, 0x3a3735),
    gruvbox_dark("Gruvbox Dark Hard", 0x1d2021, 0x393634),
    gruvbox_dark("Gruvbox Dark Soft", 0x32302f, 0x3b3735),
    bundled(Source {
        name: "Solarized Light",
        dark: false,
        bg: 0xfdf6e3,
        surface: 0xeee8d5,
        fg: 0x657b83,
        muted: 0x93a1a1,
        line: mix(0x93a1a1, 0xfdf6e3, 35),
        ..SOLARIZED
    }),
    bundled(Source {
        name: "Solarized Dark",
        dark: true,
        bg: 0x002b36,
        surface: 0x073642,
        fg: 0x839496,
        muted: 0x586e75,
        line: mix(0x586e75, 0x002b36, 35),
        ..SOLARIZED
    }),
    bundled(Source {
        name: "Catppuccin Latte",
        dark: false,
        bg: 0xeff1f5,
        surface: 0xe6e9ef,
        fg: 0x4c4f69,
        muted: 0x6c6f85,
        line: 0xccd0da,
        accent: 0x1e66f5,
        ok: 0x40a02b,
        marks: [0xd20f39, 0xdf8e1d, 0x8839ef],
        syntax: [
            0x8839ef, 0x40a02b, 0xfe640b, 0x7c7f93, 0x1e66f5, 0xdf8e1d, 0x7287fd,
        ],
    }),
    bundled(Source {
        name: "Catppuccin Frappé",
        dark: true,
        bg: 0x303446,
        surface: 0x414559,
        fg: 0xc6d0f5,
        muted: 0xa5adce,
        line: 0x51576d,
        accent: 0x8caaee,
        ok: 0xa6d189,
        marks: [0xe78284, 0xe5c890, 0xca9ee6],
        syntax: [
            0xca9ee6, 0xa6d189, 0xef9f76, 0x949cbb, 0x8caaee, 0xe5c890, 0xbabbf1,
        ],
    }),
    bundled(Source {
        name: "Catppuccin Macchiato",
        dark: true,
        bg: 0x24273a,
        surface: 0x363a4f,
        fg: 0xcad3f5,
        muted: 0xa5adcb,
        line: 0x494d64,
        accent: 0x8aadf4,
        ok: 0xa6da95,
        marks: [0xed8796, 0xeed49f, 0xc6a0f6],
        syntax: [
            0xc6a0f6, 0xa6da95, 0xf5a97f, 0x939ab7, 0x8aadf4, 0xeed49f, 0xb7bdf8,
        ],
    }),
    bundled(Source {
        name: "Catppuccin Mocha",
        dark: true,
        bg: 0x1e1e2e,
        surface: 0x313244,
        fg: 0xcdd6f4,
        muted: 0xa6adc8,
        line: 0x45475a,
        accent: 0x89b4fa,
        ok: 0xa6e3a1,
        marks: [0xf38ba8, 0xf9e2af, 0xcba6f7],
        syntax: [
            0xcba6f7, 0xa6e3a1, 0xfab387, 0x9399b2, 0x89b4fa, 0xf9e2af, 0xb4befe,
        ],
    }),
];

/// The accents Solarized's light and dark variants share.
const SOLARIZED: Source = Source {
    name: "",
    dark: false,
    bg: 0,
    surface: 0,
    fg: 0,
    muted: 0,
    line: 0,
    accent: 0x268bd2,
    ok: 0x859900,
    marks: [0xdc322f, 0xb58900, 0x6c71c4],
    syntax: [
        0x859900, 0x2aa198, 0xd33682, 0x586e75, 0x268bd2, 0xb58900, 0xcb4b16,
    ],
};

const fn gruvbox_light(name: &'static str, bg: u32, surface: u32) -> Palette {
    bundled(Source {
        name,
        dark: false,
        bg,
        surface,
        fg: 0x282828,
        muted: 0x5f5650,
        line: 0xddcca7,
        accent: 0x0b6678,
        ok: 0x797410,
        marks: [0x9d0308, 0xb57615, 0x8f3e71],
        syntax: [
            0x9d0006, 0x79740e, 0x8f3e71, 0x7c6f64, 0x79740e, 0xb57613, 0x0b6678,
        ],
    })
}

const fn gruvbox_dark(name: &'static str, bg: u32, surface: u32) -> Palette {
    bundled(Source {
        name,
        dark: true,
        bg,
        surface,
        fg: 0xfbf1c7,
        muted: 0xc5b597,
        line: 0x494340,
        accent: 0x83a598,
        ok: 0xb7bb26,
        marks: [0xfb4a35, 0xf9bd2f, 0xd3869b],
        syntax: [
            0xfb4833, 0xb8bb25, 0xd3869b, 0xa89984, 0xb8bb25, 0xfabd2e, 0x83a598,
        ],
    })
}

/// The bundled theme named `name` for dark or light mode; the default one
/// when no theme of that mode has the name.
pub fn theme_named(name: &str, dark: bool) -> &'static Palette {
    THEMES
        .iter()
        .find(|t| t.dark == dark && t.name == name)
        .unwrap_or(if dark { &DARK } else { &LIGHT })
}

/// The names of the bundled themes for dark or light mode.
pub fn theme_names(dark: bool) -> impl Iterator<Item = &'static str> {
    THEMES
        .iter()
        .filter(move |t| t.dark == dark)
        .map(|t| t.name)
}

/// The type scale (UI_DESIGN.md section 2). Pick the step by role, never by
/// eye: no other font size appears in UI code. The steps are relative to the
/// UI font size from Settings (the window's rem, the size of `BASE`), so the
/// whole scale follows it; the sizes noted are at the default 14pt.
pub mod text {
    use super::*;
    /// Body text: the UI font size itself.
    const BASE_PX: f32 = 14.;
    /// The number in a count badge laid over an icon (`kit::count_badge`),
    /// and nothing else. 9pt.
    pub const XXS: Rems = rems(9. / BASE_PX);
    /// Badges, list keys (`owner/repo#n`), group headings, captions, diagram
    /// sublabels and edge labels. 11pt.
    pub const XS: Rems = rems(11. / BASE_PX);
    /// Metadata, buttons, section headings, locations. 12pt.
    pub const SM: Rems = rems(12. / BASE_PX);
    /// PR titles in the list, diagram node labels, dialog headings. 13pt.
    pub const MD: Rems = rems(13. / BASE_PX);
    /// Body text. 14pt.
    pub const BASE: Rems = rems(1.);
    /// The PR title in the right pane's sticky header. 15pt.
    pub const LG: Rems = rems(15. / BASE_PX);
    /// The PR title at the top of the note and page titles. 19pt.
    pub const TITLE: Rems = rems(19. / BASE_PX);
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

/// The appearance and the light and dark themes chosen in Settings, kept as
/// a global so that [`apply`] can honor them whenever macOS changes its own
/// appearance.
#[derive(Clone, Copy)]
struct Chosen {
    appearance: Appearance,
    light: &'static Palette,
    dark: &'static Palette,
}

impl Global for Chosen {}

impl Chosen {
    fn of(settings: &Settings) -> Self {
        Self {
            appearance: settings.appearance,
            light: theme_named(&settings.light_theme, false),
            dark: theme_named(&settings.dark_theme, true),
        }
    }
}

fn chosen(cx: &App) -> Chosen {
    cx.try_global::<Chosen>()
        .copied()
        .unwrap_or_else(|| Chosen::of(&Settings::default()))
}

/// Records the appearance, themes and fonts from Settings for the next
/// [`apply`], without recoloring anything yet. Called once at startup.
pub fn choose(settings: &Settings, cx: &mut App) {
    cx.set_global(Chosen::of(settings));
    choose_fonts(settings, cx);
}

/// Switches to the appearance and themes in `settings` and recolors the UI.
pub fn set_theme(settings: &Settings, cx: &mut App) {
    cx.set_global(Chosen::of(settings));
    let system = cx.window_appearance();
    apply_mode(mode_for(settings.appearance, system), cx);
    cx.refresh_windows();
}

/// Switches to the fonts in `settings` and lays the UI out again.
pub fn set_fonts(settings: &Settings, cx: &mut App) {
    choose_fonts(settings, cx);
    let mode = cx.theme().mode;
    apply_mode(mode, cx);
    cx.refresh_windows();
}

/// The fonts chosen in Settings; a family is `None` for the default.
#[derive(Clone)]
struct Fonts {
    ui_family: Option<String>,
    ui_size: Pixels,
    code_family: Option<String>,
    code_size: Pixels,
}

impl Global for Fonts {}

impl Fonts {
    fn of(settings: &Settings) -> Self {
        Self {
            ui_family: settings.ui_font_family.clone(),
            ui_size: px(settings.ui_font_size.into()),
            code_family: settings.code_font_family.clone(),
            code_size: px(settings.code_font_size.into()),
        }
    }
}

fn choose_fonts(settings: &Settings, cx: &mut App) {
    cx.set_global(Fonts::of(settings));
}

fn fonts(cx: &App) -> Fonts {
    cx.try_global::<Fonts>()
        .cloned()
        .unwrap_or_else(|| Fonts::of(&Settings::default()))
}

/// The monospace family resolved at the last theme change, for kit
/// components that are built without a context (headings).
static MONO_FAMILY: std::sync::RwLock<Option<SharedString>> = std::sync::RwLock::new(None);

/// The monospace family in use, once a theme has been applied.
pub fn mono_family() -> Option<SharedString> {
    MONO_FAMILY.read().ok().and_then(|f| f.clone())
}

/// The font of code in diffs, code excerpts and review threads: the code
/// font from Settings, whose size does not follow the UI font size.
#[derive(Clone)]
pub struct CodeFont {
    pub family: SharedString,
    pub size: Pixels,
}

pub fn code_font(cx: &App) -> CodeFont {
    CodeFont {
        family: cx.theme().mono_font_family.clone(),
        size: fonts(cx).code_size,
    }
}

/// The families of the installed fonts, sorted, for the font menus in
/// Settings. Names starting with `.` are macOS's private system fonts.
pub fn installed_families(cx: &App) -> Vec<SharedString> {
    let mut names: Vec<String> = cx
        .text_system()
        .all_font_names()
        .into_iter()
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names.into_iter().map(SharedString::from).collect()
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

/// The palette of the theme in use: the chosen light or dark theme,
/// whichever the current appearance calls for.
pub fn palette(cx: &App) -> &'static Palette {
    let chosen = chosen(cx);
    if cx.theme().is_dark() {
        chosen.dark
    } else {
        chosen.light
    }
}

/// The chosen light and dark themes, for pictures of them in Settings.
pub fn chosen_themes(cx: &App) -> (&'static Palette, &'static Palette) {
    let chosen = chosen(cx);
    (chosen.light, chosen.dark)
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

/// Takes the appearance chosen in Settings (macOS's own for System) and maps
/// the tokens onto the gpui-component theme. Called at startup and whenever
/// the window appearance changes.
pub fn apply(window: &mut Window, cx: &mut App) {
    let appearance = chosen(cx).appearance;
    apply_mode(mode_for(appearance, window.appearance()), cx);
}

fn apply_mode(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    let installed = cx.text_system().all_font_names();
    // The family from Settings when it is installed, else the first of the
    // defaults that is.
    let pick = |chosen: Option<&str>, defaults: &[&str]| -> SharedString {
        chosen
            .into_iter()
            .chain(defaults.iter().copied())
            .find(|f| f.starts_with('.') || installed.iter().any(|i| i == *f))
            .unwrap_or(defaults[defaults.len() - 1])
            .to_string()
            .into()
    };
    let fonts = fonts(cx);
    let sans = pick(fonts.ui_family.as_deref(), SANS);
    let mono = pick(fonts.code_family.as_deref(), MONO);
    if let Ok(mut f) = MONO_FAMILY.write() {
        *f = Some(mono.clone());
    }
    let (ui_size, code_size) = (fonts.ui_size, fonts.code_size);
    let chosen = chosen(cx);
    Theme::update(cx, |theme| {
        let p = if theme.is_dark() {
            chosen.dark
        } else {
            chosen.light
        };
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
        t.primary_foreground = c(on_accent(p));
        t.button_primary = c(p.accent);
        t.button_primary_hover = c(p.accent).opacity(0.9);
        t.button_primary_active = c(p.accent).opacity(0.8);
        t.button_primary_foreground = c(on_accent(p));
        t.link = c(p.accent);
        t.accent = c(p.accent_soft);
        t.accent_foreground = c(p.fg);
        t.popover = c(p.surface);
        t.list = c(p.bg);
        t.list_active = c(p.surface);
        t.list_active_border = c(p.accent);
        t.list_hover = c(p.surface);
        t.tab_bar = c(p.surface);
        // Markdown table headers, after Zed's: `fg` on a tint of `fg`, which
        // stands out on both `bg` and `surface`. gpui-component's default
        // is its own muted gray, faint on a dark theme.
        t.table_head = c(p.fg).opacity(alpha::TINT);
        t.table_head_foreground = c(p.fg);
        t.tab_active_foreground = c(p.fg);
        t.tab_foreground = c(p.muted);
        t.danger = c(p.severity[0].0);
        t.warning = c(p.severity[1].0);
        t.success = c(p.ok);
        t.selection = c(p.accent).opacity(alpha::SELECTED);
        theme.font_family = sans.clone();
        theme.mono_font_family = mono.clone();
        // gpui-component makes the window's rem the theme's font size, so
        // the type scale and the spacing follow the UI font size.
        theme.font_size = ui_size;
        // gpui-component's diff draws its code at `mono_font_size` / 16 rem.
        theme.mono_font_size = px(f32::from(code_size) * 16. / f32::from(ui_size));
        theme.highlight_theme = highlight_theme(theme.is_dark(), p);
    });
}

/// The text color on an accent fill: `bg` or `fg`, whichever stands out
/// more against the theme's accent.
pub fn on_accent(p: &Palette) -> u32 {
    if contrast(p.bg, p.accent) >= contrast(p.fg, p.accent) {
        p.bg
    } else {
        p.fg
    }
}

/// The relative luminance of a color (WCAG).
fn luminance(hex: u32) -> f32 {
    let channel = |shift: u32| {
        let v = ((hex >> shift) & 0xff) as f32 / 255.;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// The WCAG contrast ratio of two colors.
fn contrast(a: u32, b: u32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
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
    // Text fields and code editors sit on the lighter of `bg` and `surface`
    // in a light theme and on `bg` in a dark one, as Zed's editor does.
    let field = if dark || luminance(p.bg) >= luminance(p.surface) {
        p.bg
    } else {
        p.surface
    };
    theme.style.editor_background = Some(c(field));
    theme.style.editor_foreground = Some(c(p.fg));
    theme.style.editor_line_number = Some(c(p.muted));
    theme.style.editor_active_line_number = Some(c(p.fg));
    Arc::new(theme)
}

/// The fill of a hovered list row: `line` mixed half onto `bg`, so it reads
/// apart from a selected row (`surface` with a `line` outline), as Zed's
/// `ghost_element_hover` does from `ghost_element_selected`.
pub fn hover_fill(p: &Palette) -> u32 {
    mix(p.line, p.bg, 50)
}

/// `Rgba` mixed onto a background, for diff line tints.
pub fn tint(hex: u32, amount: f32) -> Hsla {
    let mut color: Rgba = rgb(hex);
    color.a = amount;
    color.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_lays_one_color_over_another() {
        assert_eq!(mix(0xffffff, 0x000000, 50), 0x808080);
        assert_eq!(mix(0x123456, 0xabcdef, 100), 0x123456);
        assert_eq!(mix(0x123456, 0xabcdef, 0), 0xabcdef);
    }

    #[test]
    fn every_mode_has_its_default_and_unique_names() {
        for dark in [false, true] {
            let names: Vec<_> = theme_names(dark).collect();
            let default = if dark {
                DEFAULT_DARK_THEME
            } else {
                DEFAULT_LIGHT_THEME
            };
            assert_eq!(names.first(), Some(&default));
            let mut unique = names.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), names.len(), "{names:?}");
            assert!(names.len() > 4, "several bundled themes per mode");
        }
        assert_eq!(theme_named("One Dark", false).name, DEFAULT_LIGHT_THEME);
    }

    #[test]
    fn body_text_and_accent_buttons_stay_readable_in_every_theme() {
        for t in THEMES {
            // Solarized Light's own body text is the lowest, at about 4.1.
            assert!(contrast(t.fg, t.bg) >= 4.0, "{} fg", t.name);
            assert!(contrast(on_accent(t), t.accent) >= 2.5, "{} accent", t.name);
        }
    }
}
