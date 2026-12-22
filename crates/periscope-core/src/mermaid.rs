//! Mermaid diagrams drawn as SVG that resvg can paint, by Pele (vendored,
//! MIT) in an embedded QuickJS, and SVG images written in Markdown.

/// A piece of Markdown: plain Markdown, or the body of a fenced block.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Markdown(&'a str),
    Fenced(&'a str),
}

/// `text` cut at its ` ```mermaid ` blocks.
pub fn split(text: &str) -> Vec<Part<'_>> {
    fenced(text, "mermaid")
        .into_iter()
        .map(|part| match part {
            Part::Fenced(body) => Part::Fenced(body.trim_end()),
            markdown => markdown,
        })
        .collect()
}

/// `text` cut at its blocks fenced as `lang`. A block that is never closed
/// stays Markdown. Bodies keep their last newline, which tells one blank line
/// from none.
pub fn fenced<'a>(text: &'a str, lang: &str) -> Vec<Part<'a>> {
    fenced_any(text, &[lang])
        .into_iter()
        .map(|(lang, body)| match lang {
            Some(_) => Part::Fenced(body),
            None => Part::Markdown(body),
        })
        .collect()
}

/// A piece of Markdown as it is shown: plain Markdown, a Mermaid diagram or
/// an SVG image.
#[derive(Debug, PartialEq, Eq)]
pub enum Drawing<'a> {
    Markdown(&'a str),
    Mermaid(&'a str),
    Svg(&'a str),
}

/// `text` cut at its ` ```mermaid ` and ` ```svg ` blocks.
pub fn drawings(text: &str) -> Vec<Drawing<'_>> {
    fenced_any(text, &["mermaid", "svg"])
        .into_iter()
        .map(|(lang, body)| match lang {
            Some("mermaid") => Drawing::Mermaid(body.trim_end()),
            Some(_) => Drawing::Svg(body.trim_end()),
            None => Drawing::Markdown(body),
        })
        .collect()
}

/// `text` cut at its blocks fenced as one of `langs`: each piece with the
/// language of its fence, or `None` for Markdown.
fn fenced_any<'a, 'l>(text: &'a str, langs: &[&'l str]) -> Vec<(Option<&'l str>, &'a str)> {
    let mut parts = Vec::new();
    let mut rest = text;
    let mut markdown_start = 0;
    let mut offset = 0;
    // The language, the fence's length, and where the fence and the body start.
    let mut open: Option<(&'l str, usize, usize, usize)> = None;
    while !rest.is_empty() {
        let len = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let line = rest[..len].trim();
        let info = line.trim_start_matches('`');
        let ticks = line.len() - info.len();
        match open {
            None => {
                if ticks >= 3
                    && let Some(lang) = langs.iter().find(|lang| info.trim() == **lang)
                {
                    open = Some((lang, ticks, offset, offset + len));
                }
            }
            Some((lang, opened, fence, body)) if info.is_empty() && ticks >= opened => {
                let before = text[markdown_start..fence].trim_matches('\n');
                if !before.trim().is_empty() {
                    parts.push((None, before));
                }
                parts.push((Some(lang), &text[body..offset]));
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
        parts.push((None, tail));
    }
    parts
}

/// Added after every question, so the agent knows it can answer with a
/// diagram or an image, and how periscope draws them.
pub const ANSWER_INSTRUCTIONS: &str = "## Diagrams\n\n\
When a diagram or a picture explains your answer better than text (a flow, a sequence of calls, a state machine, dependencies, a layout), you may include one:\n\n\
- A fenced code block whose info string is `mermaid` is drawn as a Mermaid diagram. Prefer it for flowcharts, sequence, class, state and ER diagrams.\n\
- A fenced code block whose info string is `svg` holding one complete `<svg xmlns=\"http://www.w3.org/2000/svg\" ...>` element is drawn as an image, for figures Mermaid cannot express. Give it a `viewBox` and a `width`, keep it under 1 MiB, use no scripts, CSS animations or external resources, give text `font-family=\"Helvetica, Hiragino Sans, sans-serif\"`, and give text and shapes explicit colors that read on both light and dark backgrounds.\n\
- Write the block inline in your answer; do not write it to a file.\n";

/// The most bytes of an SVG image drawn from a ` ```svg ` block.
pub const SVG_LIMIT_BYTES: usize = 1024 * 1024;

/// Whether the SVG image `source` can be drawn, or why not.
pub fn check_svg(source: &str) -> Result<(), String> {
    svg_size(source).map(|_| ())
}

/// The width and height the SVG image `source` is drawn at, in pixels, or
/// why it cannot be drawn.
pub fn svg_size(source: &str) -> Result<(f32, f32), String> {
    if source.len() > SVG_LIMIT_BYTES {
        return Err(format!(
            "the image is larger than {} KiB",
            SVG_LIMIT_BYTES / 1024
        ));
    }
    usvg::Tree::from_str(source, &usvg::Options::default())
        .map(|tree| (tree.size().width(), tree.size().height()))
        .map_err(|e| e.to_string())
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
    fn a_longer_fence_holds_shorter_ones() {
        let text = "````suggestion\n```rust\nx\n```\n````\nafter";
        assert_eq!(
            fenced(text, "suggestion"),
            vec![Part::Fenced("```rust\nx\n```\n"), Part::Markdown("after")]
        );
        assert_eq!(
            fenced("```suggestion\n\n```", "suggestion"),
            vec![Part::Fenced("\n")],
            "one blank line"
        );
        assert_eq!(
            fenced("```suggestion\n```", "suggestion"),
            vec![Part::Fenced("")],
            "a deletion"
        );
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
    fn mermaid_and_svg_blocks_are_cut_out() {
        let text =
            "Intro\n\n```mermaid\nflowchart LR\n```\n\n```svg\n<svg/>\n```\n\n```xml\n<a/>\n```";
        assert_eq!(
            drawings(text),
            vec![
                Drawing::Markdown("Intro"),
                Drawing::Mermaid("flowchart LR"),
                Drawing::Svg("<svg/>"),
                Drawing::Markdown("```xml\n<a/>\n```"),
            ]
        );
    }

    #[test]
    fn an_svg_image_is_checked() {
        let ok = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#;
        assert_eq!(check_svg(ok), Ok(()));
        assert!(check_svg("<svg").is_err(), "not XML");
        assert!(check_svg("<html/>").is_err(), "not SVG");
        let big = format!("<svg>{}</svg>", " ".repeat(SVG_LIMIT_BYTES));
        assert!(check_svg(&big).unwrap_err().contains("KiB"));
    }

    #[test]
    fn an_svg_image_has_its_size() {
        let sized = r#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="120"/>"#;
        assert_eq!(svg_size(sized), Ok((300., 120.)));
        let boxed = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 40"/>"#;
        assert_eq!(svg_size(boxed), Ok((80., 40.)));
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
