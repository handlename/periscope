//! Mermaid diagrams drawn as SVG that resvg can paint, by Pele (vendored,
//! MIT) in an embedded QuickJS.

/// A piece of Markdown: plain Markdown, or the body of a fenced block.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Markdown(&'a str),
    Fenced(&'a str),
}

/// `text` cut at its ` ```mermaid ` blocks.
pub fn split(text: &str) -> Vec<Part<'_>> {
    fenced(text, "mermaid")
}

/// `text` cut at its blocks fenced as `lang`. A block that is never closed
/// stays Markdown.
pub fn fenced<'a>(text: &'a str, lang: &str) -> Vec<Part<'a>> {
    let mut parts = Vec::new();
    let mut rest = text;
    let mut markdown_start = 0;
    let mut offset = 0;
    let mut open: Option<(usize, usize)> = None;
    while !rest.is_empty() {
        let len = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let line = rest[..len].trim();
        match open {
            None if line.strip_prefix("```").is_some_and(|l| l.trim() == lang) => {
                open = Some((offset, offset + len));
            }
            Some((fence, body)) if line == "```" => {
                let before = text[markdown_start..fence].trim_matches('\n');
                if !before.trim().is_empty() {
                    parts.push(Part::Markdown(before));
                }
                parts.push(Part::Fenced(text[body..offset].trim_end()));
                markdown_start = offset + len;
                open = None;
            }
            _ => {}
        }
        offset += len;
        rest = &rest[len..];
    }
    let tail = text[markdown_start..].trim_matches('\n');
    if !tail.trim().is_empty() {
        parts.push(Part::Markdown(tail));
    }
    parts
}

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

/// The SVG of the Mermaid diagram `source` in the colors and fonts of
/// `theme` (Pele's CSS variables, such as `--pele-fg`), or why it could not
/// be drawn.
pub fn svg(source: &str, theme: &[(&str, &str)]) -> Result<String, String> {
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
        .map(|svg| resolve_vars(&svg, theme))
    })
}

/// `svg` with every `var(--name, fallback)` replaced by `theme`'s value for
/// `--name`, the value the SVG itself gives it, or the fallback, since
/// resvg does not read CSS variables.
fn resolve_vars(svg: &str, theme: &[(&str, &str)]) -> String {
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
    fn a_flowchart_is_drawn_without_html() {
        let svg = svg(
            "flowchart LR\n  A[Write] --> B[Review]",
            &[("--pele-fg", "#e3e7ee")],
        )
        .unwrap();
        assert!(svg.starts_with("<svg"), "{}", &svg[..80.min(svg.len())]);
        assert!(svg.contains("Review"));
        assert!(!svg.contains("foreignObject"));
        assert!(!svg.contains("var("), "resvg reads no CSS variables");
        assert!(svg.contains("#e3e7ee"));
    }

    #[test]
    fn mermaid_blocks_are_cut_out() {
        let text = "Intro\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\n```rust\nfn a() {}\n```\n";
        assert_eq!(
            split(text),
            vec![
                Part::Markdown("Intro"),
                Part::Fenced("flowchart LR\n  A --> B"),
                Part::Markdown("```rust\nfn a() {}\n```"),
            ]
        );
        assert_eq!(split("Plain"), vec![Part::Markdown("Plain")]);
        assert_eq!(
            split("```mermaid\nflowchart LR"),
            vec![Part::Markdown("```mermaid\nflowchart LR")],
            "never closed"
        );
    }

    #[test]
    fn a_broken_diagram_is_an_error() {
        assert!(svg("flowchart LR\n  A -->", &[]).is_err());
        assert!(svg("not a diagram", &[]).is_err());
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
