//! Mermaid diagrams drawn as SVG that resvg can paint.

use merman::Renderer;
use merman::svg::SvgPipeline;

/// A piece of Markdown: plain Markdown, or the source of a fenced
/// ` ```mermaid ` block.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Markdown(&'a str),
    Diagram(&'a str),
}

/// `text` cut at its ` ```mermaid ` blocks. A block that is never closed
/// stays Markdown.
pub fn split(text: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let mut rest = text;
    let mut markdown_start = 0;
    let mut offset = 0;
    let mut open: Option<(usize, usize)> = None;
    while !rest.is_empty() {
        let len = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let line = rest[..len].trim();
        match open {
            None if line
                .strip_prefix("```")
                .is_some_and(|l| l.trim() == "mermaid") =>
            {
                open = Some((offset, offset + len));
            }
            Some((fence, body)) if line == "```" => {
                let before = text[markdown_start..fence].trim_matches('\n');
                if !before.trim().is_empty() {
                    parts.push(Part::Markdown(before));
                }
                parts.push(Part::Diagram(text[body..offset].trim_end()));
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

/// The SVG of the Mermaid diagram `source`, or why it could not be drawn.
pub fn svg(source: &str) -> Result<String, String> {
    let renderer = Renderer::builder()
        .with_svg_pipeline(SvgPipeline::resvg_safe())
        .build()
        .map_err(|e| e.to_string())?;
    renderer
        .render_svg(source)
        .map(|out| out.svg().to_string())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flowchart_is_drawn_without_html() {
        let svg = svg("flowchart LR\n  A[Write] --> B[Review]").unwrap();
        assert!(svg.starts_with("<svg"), "{}", &svg[..80.min(svg.len())]);
        assert!(svg.contains("Review"));
        assert!(!svg.contains("foreignObject"));
    }

    #[test]
    fn mermaid_blocks_are_cut_out() {
        let text = "Intro\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\n```rust\nfn a() {}\n```\n";
        assert_eq!(
            split(text),
            vec![
                Part::Markdown("Intro"),
                Part::Diagram("flowchart LR\n  A --> B"),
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
        assert!(svg("flowchart LR\n  A -->").is_err());
        assert!(svg("not a diagram").is_err());
    }
}
