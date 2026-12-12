//! Keeps UI code on the design system (UI_DESIGN.md section 8): files under
//! `src/ui/` take colors, font sizes, radii, and opacities from `theme.rs` and
//! use only the spacing steps of the scale.
//!
//! `BASELINE` lists files that still have violations from before the design
//! system, with their counts. The count may only go down: a change that adds a
//! violation fails, and a change that removes one must lower the count here
//! (to zero, which removes the entry).
//!
//! A value that is derived rather than chosen (say, a font size computed from
//! an avatar's size) may stay raw with a `// design-token: allow <reason>`
//! comment on its line.

use std::fs;
use std::path::Path;

/// Files and their remaining violation counts. Shrink this; never grow it.
const BASELINE: &[(&str, usize)] = &[
    ("agent_pane.rs", 2),
    ("avatar.rs", 1),
    ("call_tree.rs", 9),
    ("details.rs", 1),
    ("diagram.rs", 6),
    ("diff_view.rs", 1),
    ("find.rs", 2),
    ("mermaid.rs", 5),
    ("note_pane.rs", 15),
    ("palette.rs", 2),
    ("pr_list.rs", 18),
    ("pr_pane.rs", 8),
    ("question.rs", 6),
    ("review_form.rs", 1),
    ("root.rs", 5),
    ("settings_view.rs", 4),
    ("threads.rs", 17),
];

/// Files allowed to hold raw values: the kit itself and test code.
const EXEMPT: &[&str] = &["kit.rs", "tests.rs"];

/// Spacing steps of the scale (Tailwind units of 4px): 2, 4, 6, 8, 12, 16, 24px.
const SPACING_STEPS: &[&str] = &["0", "0p5", "1", "1p5", "2", "3", "4", "6"];
const SPACING_METHODS: &[&str] = &[
    "gap", "gap_x", "gap_y", "p", "px", "py", "pt", "pb", "pl", "pr", "m", "mx", "my", "mt", "mb",
    "ml", "mr",
];

fn violations(line: &str) -> Vec<String> {
    if line.contains("// design-token: allow") {
        return Vec::new();
    }
    let code = line.split("//").next().unwrap_or("");
    let mut found = Vec::new();
    for raw_color in ["rgb(", "rgba(", "hsla(", "gpui::black()", "gpui::white()"] {
        if code.contains(raw_color) {
            found.push(format!(
                "raw color `{raw_color}`: use a theme palette token"
            ));
        }
    }
    if has_hex_color(code) {
        found.push("raw hex color: use a theme palette token".into());
    }
    if code.contains("text_size(px(") {
        found.push("raw font size: use theme::text".into());
    }
    for helper in [
        "text_xs()",
        "text_sm()",
        "text_base()",
        "text_lg()",
        "text_xl()",
    ] {
        if code.contains(&format!(".{helper}")) {
            found.push(format!("`.{helper}` font size: use theme::text"));
        }
    }
    if code.contains("rounded(px(") {
        found.push("raw radius: use theme::radius".into());
    }
    for helper in [
        "rounded_sm()",
        "rounded_md()",
        "rounded_lg()",
        "rounded_xl()",
    ] {
        if code.contains(&format!(".{helper}")) {
            found.push(format!("`.{helper}`: use theme::radius"));
        }
    }
    for (i, _) in code.match_indices(".opacity(") {
        let arg = &code[i + ".opacity(".len()..];
        let arg = &arg[..arg.find(')').unwrap_or(arg.len())];
        // Fully hidden or fully shown is not a style choice.
        let hide_or_show = ["0.", "0.0", "1.", "1.0"].contains(&arg);
        if arg.starts_with(|ch: char| ch.is_ascii_digit()) && !hide_or_show {
            found.push("raw opacity: use theme::alpha".into());
        }
    }
    for (method, step) in spacing_calls(code) {
        if !SPACING_STEPS.contains(&step.as_str()) {
            found.push(format!(
                "`.{method}_{step}()` is off the spacing scale ({})",
                SPACING_STEPS.join(", ")
            ));
        }
    }
    found
}

fn has_hex_color(code: &str) -> bool {
    code.match_indices("0x").any(|(i, _)| {
        let digits: String = code[i + 2..]
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .collect();
        digits.len() == 6
    })
}

/// `(method, step)` for calls like `.mt_5()` or `.px_1p5()`.
fn spacing_calls(code: &str) -> Vec<(String, String)> {
    let mut calls = Vec::new();
    for (i, _) in code.match_indices('.') {
        let rest = &code[i + 1..];
        let Some(end) = rest.find("()") else { continue };
        let name = &rest[..end];
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        for method in SPACING_METHODS {
            if let Some(step) = name.strip_prefix(method).and_then(|s| s.strip_prefix('_'))
                && step.starts_with(|c: char| c.is_ascii_digit())
                && step.chars().all(|c| c.is_ascii_alphanumeric())
            {
                calls.push((method.to_string(), step.to_string()));
            }
        }
    }
    calls
}

#[test]
fn ui_code_uses_design_tokens() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .expect("read src/ui")
        .map(|e| e.expect("dir entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    entries.sort();
    let mut failures = Vec::new();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if EXEMPT.contains(&name.as_str()) {
            continue;
        }
        let source = fs::read_to_string(&path).expect("read source");
        // The unit test module at the bottom of a file may use raw values.
        let source = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .unwrap_or("");
        let mut found = Vec::new();
        for (n, line) in source.lines().enumerate() {
            for v in violations(line) {
                found.push(format!("  src/ui/{name}:{}: {v}", n + 1));
            }
        }
        let allowed = BASELINE
            .iter()
            .find(|(f, _)| *f == name)
            .map_or(0, |(_, n)| *n);
        if found.len() > allowed {
            failures.push(format!(
                "src/ui/{name}: {} design token violations (baseline {allowed}):\n{}",
                found.len(),
                found.join("\n")
            ));
        } else if found.len() < allowed {
            failures.push(format!(
                "src/ui/{name}: {} violations, below the baseline of {allowed}. \
                 Lower its BASELINE entry in tests/design_tokens.rs to {}.",
                found.len(),
                found.len()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "UI code must use the design tokens (UI_DESIGN.md section 8).\n{}",
        failures.join("\n")
    );
}

#[test]
fn the_checks_catch_raw_values() {
    assert_eq!(violations(".text_color(rgb(0xb42318))").len(), 2);
    assert_eq!(violations(".text_size(px(11.))").len(), 1);
    assert_eq!(violations(".text_xs()").len(), 1);
    assert_eq!(violations(".rounded(px(4.))").len(), 1);
    assert_eq!(violations(".rounded_lg()").len(), 1);
    assert_eq!(violations(".opacity(0.55)").len(), 1);
    assert_eq!(violations(".mt_5().px_1p5().gap_2()").len(), 1);
    assert!(violations(".text_size(text::XS).rounded(radius::SM)").is_empty());
    assert!(violations(".opacity(alpha::DISABLED).rounded_full().w(px(72.))").is_empty());
    assert!(violations("// .text_size(px(11.))").is_empty());
    assert!(violations(".opacity(0.).group_hover(\"row\", |s| s.opacity(1.))").is_empty());
    assert!(violations(".text_size(px(size * 0.5)) // design-token: allow derived").is_empty());
}
