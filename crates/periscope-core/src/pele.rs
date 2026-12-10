//! Mermaid diagrams drawn by Pele (vendored, MIT) in an embedded QuickJS.

use std::cell::RefCell;
use std::collections::HashMap;

use rquickjs::{CatchResultExt, Context, Function, Object, Runtime};

const PELE: &str = include_str!("../vendor/pele/pele.global.js");

thread_local! {
    // Loading the bundle takes most of the time, so each thread keeps one.
    static ENGINE: RefCell<Option<(Runtime, Context)>> = const { RefCell::new(None) };
}

fn engine() -> Result<(Runtime, Context), String> {
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    ctx.with(|ctx| {
        ctx.eval::<(), _>(PELE)
            .catch(&ctx)
            .map_err(|e| e.to_string())
    })?;
    Ok((rt, ctx))
}

/// `source` drawn as SVG whose colors and fonts are Pele's CSS variables.
pub fn render(source: &str) -> Result<String, String> {
    ENGINE.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(engine()?);
        }
        let (_, ctx) = slot.as_ref().unwrap();
        ctx.with(|ctx| {
            let pele: Object = ctx.globals().get("pele").map_err(|e| e.to_string())?;
            let render: Function = pele.get("render").map_err(|e| e.to_string())?;
            let out: Object = render
                .call((source,))
                .catch(&ctx)
                .map_err(|e| e.to_string())?;
            out.get::<_, String>("svg").map_err(|e| e.to_string())
        })
    })
}

/// `svg` with every `var(--name, fallback)` replaced by `theme`'s value for
/// `--name`, the value the SVG itself gives it, or the fallback, since
/// resvg does not read CSS variables.
pub fn resolve_vars(svg: &str, theme: &[(&str, &str)]) -> String {
    let mut known: HashMap<String, String> = theme
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    // Declarations such as `--_bg:var(--pele-bg,#fff);` on the root element.
    for decl in svg.split(['"', ';']) {
        if let Some((name, value)) = decl.trim().split_once(':')
            && name.starts_with("--")
            && !known.contains_key(name)
        {
            let value = substitute(value, &known);
            known.insert(name.to_string(), value);
        }
    }
    // With the values in place the declarations are dropped: usvg stops
    // reading a style attribute at them, losing the font that follows.
    let mut out = substitute(svg, &known);
    for name in known.keys() {
        while let Some(i) = out.find(&format!("{name}:")) {
            let end = out[i..].find([';', '"']).map_or(out.len(), |j| i + j);
            let end = if out[end..].starts_with(';') {
                end + 1
            } else {
                end
            };
            out.replace_range(i..end, "");
        }
    }
    out
}

fn substitute(text: &str, known: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("var(--") {
        out.push_str(&rest[..i]);
        let body = &rest[i + 4..];
        // The matching parenthesis, past any nested var() in the fallback.
        let mut depth = 1;
        let Some(end) = body.char_indices().find_map(|(j, c)| {
            depth += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            (depth == 0).then_some(j)
        }) else {
            out.push_str(&rest[i..]);
            return out;
        };
        let inner = &body[..end];
        let (name, fallback) = inner.split_once(',').unwrap_or((inner, ""));
        match known.get(name.trim()) {
            Some(v) => out.push_str(v),
            None => out.push_str(&substitute(fallback.trim(), known)),
        }
        rest = &body[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flowchart_is_drawn_without_a_dom() {
        let svg = render("flowchart LR\n  A[Write] --> B[Review]").unwrap();
        assert!(svg.starts_with("<svg"), "{svg}");
        assert!(svg.contains("Review"));
    }

    #[test]
    fn variables_resolve_to_the_theme_or_their_fallbacks() {
        let svg = r#"<svg style="--_bg:var(--pele-bg,#fff);--_fg:var(--pele-fg,#111)" fill="var(--_fg)"><rect fill="var(--_bg)" stroke="var(--pele-line,var(--_fg))"/></svg>"#;
        assert_eq!(
            resolve_vars(svg, &[("--pele-fg", "#e3e7ee")]),
            r##"<svg style="" fill="#e3e7ee"><rect fill="#fff" stroke="#e3e7ee"/></svg>"##
        );
    }
}
