use gpui::{App, AppContext, Bounds, TaskExt, WindowBounds, WindowOptions, px, size};
use gpui_component::{Root, TitleBar};

use periscope::app_state::AppState;
use periscope::env::Tools;
use periscope::store::Store;
use periscope::{keychain, process, theme, ui};

fn main() {
    let tools = Tools::resolve();
    let store = Store::with_config(
        Store::default_dir().expect("no Application Support directory"),
        Store::default_config_dir().expect("no home directory"),
    );
    match store.migrate_settings() {
        Ok(true) => eprintln!("settings copied to {}", store.settings_path().display()),
        Ok(false) => {}
        Err(e) => eprintln!("settings could not be copied to the config directory: {e}"),
    }
    let settings = store.load_settings().unwrap_or_else(|e| {
        eprintln!("settings could not be read, using defaults: {e}");
        Default::default()
    });
    let keymap = store.load_keymap();
    let (records, errors) = store.load_records();
    for e in errors {
        eprintln!("skipped a PR record: {e}");
    }
    // PERISCOPE_GITHUB_TOKEN is for development: it runs the app against GitHub
    // without touching the Keychain entry.
    let pat = std::env::var("PERISCOPE_GITHUB_TOKEN").ok().or_else(|| {
        keychain::get_pat().unwrap_or_else(|e| {
            eprintln!("the Keychain could not be read: {e}");
            None
        })
    });
    let jobs = AppState::make_jobs(pat, &tools, &store);

    // Without an asset source every icon, such as the diff's add-comment "+",
    // draws blank.
    gpui_platform::application()
        .with_assets(periscope::icons::Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            #[cfg(target_os = "macos")]
            periscope::dock_icon::set();
            rust_i18n::set_locale(settings.locale.code());
            theme::choose(&settings, cx);
            let keymap_errors = match &keymap {
                Ok(text) => ui::root::bind_keys(text.as_deref(), cx),
                Err(e) => {
                    let mut errors = ui::root::bind_keys(None, cx);
                    errors.push(e.to_string());
                    errors
                }
            };
            for e in &keymap_errors {
                eprintln!("keymap: {e}");
            }
            ui::root::set_menus(cx);
            // PERISCOPE_PREVIEW=light|dark (debug builds only) shows fixture PRs
            // without GitHub, to check the look of the UI.
            // PERISCOPE_PREVIEW_LOCALE=en|ja picks its language (default ja).
            // PERISCOPE_PREVIEW_THEME picks a bundled theme by name.
            #[cfg(debug_assertions)]
            let preview = std::env::var("PERISCOPE_PREVIEW").ok();
            #[cfg(not(debug_assertions))]
            let preview: Option<String> = None;
            let state = cx.new(|cx| {
                #[cfg(debug_assertions)]
                if let Some(mode) = &preview {
                    let locale = std::env::var("PERISCOPE_PREVIEW_LOCALE").ok();
                    let mut state = periscope::preview::state(mode == "dark", locale.as_deref());
                    // PERISCOPE_PREVIEW_THEME names the theme to show it in.
                    if let Ok(name) = std::env::var("PERISCOPE_PREVIEW_THEME") {
                        state.settings.light_theme = name.clone();
                        state.settings.dark_theme = name;
                    }
                    rust_i18n::set_locale(state.settings.locale.code());
                    theme::choose(&state.settings, cx);
                    return state;
                }
                let _ = &preview;
                let mut state = AppState::new(settings, records, store, tools, jobs);
                state.keymap_errors = keymap_errors;
                state.start(cx);
                state
            });
            #[cfg(all(feature = "dev-mcp", debug_assertions))]
            periscope::dev_mcp::start(state.clone(), cx);
            cx.on_app_quit(|_| {
                process::kill_running();
                async {}
            })
            .detach();
            // PERISCOPE_PREVIEW_WINDOW=WIDTHxHEIGHT (in points) sizes the
            // preview window, for screenshots.
            #[cfg(debug_assertions)]
            let window_size = preview
                .as_ref()
                .and_then(|_| std::env::var("PERISCOPE_PREVIEW_WINDOW").ok())
                .and_then(|s| {
                    let (w, h) = s.split_once('x')?;
                    Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?))
                })
                .unwrap_or((1400., 900.));
            #[cfg(not(debug_assertions))]
            let window_size = (1400., 900.);
            let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(900.), px(600.))),
                    ..TitleBar::window_options()
                },
                |window, cx| {
                    theme::apply(window, cx);
                    window.observe_window_appearance(theme::apply).detach();
                    let view = cx.new(|cx| ui::root::RootView::new(state, window, cx));
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
