use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

/// The JSON Schema passed to the agent with `--json-schema`. Field names match the types below.
pub const REVIEW_NOTE_SCHEMA: &str = include_str!("schema/review_note.schema.json");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewNote {
    pub summary: String,
    pub key_changes: Vec<String>,
    pub focus: String,
    pub effort: Effort,
    pub group: String,
    pub depends_on: Vec<String>,
    pub ci: String,
    pub review_state: String,
    pub review_points: Vec<ReviewPoint>,
    pub open_threads: Vec<OpenThread>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<Diagram>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub call_tree: Vec<CallNode>,
}

impl ReviewNote {
    /// Turns the escaped line breaks an agent left in the Markdown fields
    /// into real ones (see [`crate::line_breaks::literal_breaks`]).
    pub fn unescape_breaks(&mut self) {
        let fields = std::iter::once(&mut self.summary)
            .chain(&mut self.key_changes)
            .chain(std::iter::once(&mut self.focus))
            .chain(self.review_points.iter_mut().map(|p| &mut p.detail))
            .chain(self.open_threads.iter_mut().map(|t| &mut t.summary));
        for field in fields {
            if let std::borrow::Cow::Owned(text) = crate::line_breaks::literal_breaks(field) {
                *field = text;
            }
        }
    }
}

/// One function of the call tree. The tree is flat: each node names its
/// caller, and callers come before the functions they call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub change: CallChange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CallChange {
    Added,
    Changed,
    Existing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effort {
    S,
    M,
    L,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Must,
    Should,
    Question,
    Nit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewPoint {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<CodeExcerpt>,
    /// Taken back after a conversation showed it does not hold. Set by
    /// periscope (`point_edits`), never by the agent's review.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub withdrawn: bool,
    /// How the point read before each change made after the review, oldest
    /// first. Set by periscope, never by the agent's review.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<crate::point_edits::Revision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeExcerpt {
    pub path: String,
    pub start_line: u32,
    pub lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight_line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenThread {
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diagram {
    pub title: String,
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub name: String,
    pub w: f32,
    pub h: f32,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    #[serde(default)]
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    #[default]
    Svc,
    Store,
    Ext,
    Note,
    Gate,
    Data,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<f32>,
    #[serde(default)]
    pub dashed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub text: String,
    #[serde(default)]
    pub on: Vec<String>,
    #[serde(default)]
    pub flow: Vec<String>,
    #[serde(default)]
    pub bad: Vec<String>,
    /// Replaces a node's `sub` text from this step on, keyed by node id.
    #[serde(default)]
    pub set: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NoteError {
    #[error("the note does not match the schema: {0}")]
    Schema(String),
    #[error("scene {scene:?} refers to an unknown id {id:?}")]
    UnknownId { scene: String, id: String },
}

/// Parses agent output into a note. Rejects anything the UI could not render, so a stored note is always drawable.
/// One line of the call tree as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct CallRow<'a> {
    pub node: &'a CallNode,
    pub depth: usize,
    /// For each ancestor level above this row, whether its line runs on past
    /// this row to a later sibling.
    pub rails: Vec<bool>,
    /// Whether this is the last child of its parent.
    pub last: bool,
    pub children: usize,
}

/// The rows of the call tree, depth first, leaving out what is under a
/// collapsed node. A node whose parent is unknown is drawn as an entry point,
/// and a node is drawn once even if the parents form a cycle.
pub fn call_rows<'a>(nodes: &'a [CallNode], collapsed: &HashSet<String>) -> Vec<CallRow<'a>> {
    let ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let children = |id: Option<&str>| -> Vec<&'a CallNode> {
        nodes
            .iter()
            .filter(|n| match (n.parent.as_deref(), id) {
                (Some(p), Some(id)) => p == id && n.id != id,
                (Some(p), None) => !ids.contains(p),
                (None, None) => true,
                (None, Some(_)) => false,
            })
            .collect()
    };
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<(&CallNode, usize, Vec<bool>, bool)> = Vec::new();
    let roots = children(None);
    let n = roots.len();
    for (i, root) in roots.into_iter().enumerate().rev() {
        stack.push((root, 0, vec![], i + 1 == n));
    }
    while let Some((node, depth, rails, last)) = stack.pop() {
        if !seen.insert(node.id.as_str()) {
            continue;
        }
        let kids = children(Some(&node.id));
        if !collapsed.contains(&node.id) {
            let mut below = rails.clone();
            if depth > 0 {
                below.push(!last);
            }
            let n = kids.len();
            for (i, kid) in kids.iter().enumerate().rev() {
                stack.push((kid, depth + 1, below.clone(), i + 1 == n));
            }
        }
        rows.push(CallRow {
            node,
            depth,
            rails,
            last,
            children: kids.len(),
        });
    }
    rows
}

pub fn parse_note(json: &serde_json::Value) -> Result<ReviewNote, NoteError> {
    let mut note: ReviewNote =
        serde_json::from_value(json.clone()).map_err(|e| NoteError::Schema(e.to_string()))?;
    note.unescape_breaks();
    if let Some(diagram) = &note.diagram {
        for scene in &diagram.scenes {
            check_scene_ids(scene)?;
        }
    }
    Ok(note)
}

fn check_scene_ids(scene: &Scene) -> Result<(), NoteError> {
    let nodes: HashSet<&str> = scene.nodes.iter().map(|n| n.id.as_str()).collect();
    let edges: HashSet<&str> = scene.edges.iter().map(|e| e.id.as_str()).collect();
    let unknown = |id: &str| NoteError::UnknownId {
        scene: scene.name.clone(),
        id: id.to_string(),
    };
    for edge in &scene.edges {
        for end in [&edge.from, &edge.to] {
            if !nodes.contains(end.as_str()) {
                return Err(unknown(end));
            }
        }
    }
    for step in &scene.steps {
        let ids = step.on.iter().chain(step.set.keys());
        if let Some(id) = ids.into_iter().find(|id| !nodes.contains(id.as_str())) {
            return Err(unknown(id));
        }
        if let Some(id) = step.flow.iter().find(|id| !edges.contains(id.as_str())) {
            return Err(unknown(id));
        }
        // `bad` may mark either nodes or edges.
        if let Some(id) = step
            .bad
            .iter()
            .find(|id| !nodes.contains(id.as_str()) && !edges.contains(id.as_str()))
        {
            return Err(unknown(id));
        }
    }
    Ok(())
}

/// Where a review point is in the PR: a file and a range of its lines on
/// the new side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointTarget {
    pub path: String,
    pub start: u32,
    pub end: u32,
}

impl PointTarget {
    /// Whether the PR's diff shows any of the lines: the file is among the
    /// PR's `files` and one of its hunks covers a line of the range.
    pub fn in_diff(&self, files: &[crate::prompt::FileChange]) -> bool {
        let Some(patch) = files
            .iter()
            .find(|f| f.filename == self.path)
            .and_then(|f| f.patch.as_deref())
        else {
            return false;
        };
        let (start, end) = (self.start.min(self.end), self.start.max(self.end));
        crate::diff::parse_patch(patch)
            .iter()
            .any(|h| h.new_start <= end && start < h.new_start + h.new_len)
    }
}

/// Reads `path:line`, and the forms agents also write: `path:10-20`,
/// `path:L10-L20` and `path#L10`.
pub fn parse_location(location: &str) -> Option<PointTarget> {
    let (path, lines) = location.trim().rsplit_once([':', '#'])?;
    let line = |s: &str| {
        s.trim()
            .trim_start_matches('L')
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
    };
    let (start, end) = match lines.split_once('-') {
        Some((a, b)) => (line(a)?, line(b)?),
        None => (line(lines)?, line(lines)?),
    };
    (!path.trim().is_empty()).then(|| PointTarget {
        path: path.trim().to_string(),
        start: start.min(end),
        end: start.max(end),
    })
}

impl CallNode {
    /// Where the function is defined, read from its location. The PR's diff
    /// may not show it; the caller checks with [`PointTarget::in_diff`].
    pub fn target(&self) -> Option<PointTarget> {
        parse_location(self.location.as_deref()?)
    }
}

impl ReviewPoint {
    /// The lines the point is about: its location, or else its code excerpt.
    pub fn target(&self) -> Option<PointTarget> {
        parse_location(&self.location).or_else(|| {
            let code = self.code.as_ref()?;
            let start = code.highlight_line.unwrap_or(code.start_line);
            Some(PointTarget {
                path: code.path.clone(),
                start,
                end: start,
            })
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{Value, json};

    pub(crate) const SAMPLE: &str = include_str!("../fixtures/review_note.json");

    fn sample() -> Value {
        serde_json::from_str(SAMPLE).unwrap()
    }

    #[test]
    fn a_target_is_in_the_diff_when_a_hunk_covers_one_of_its_lines() {
        let files = [crate::prompt::FileChange {
            filename: "src/a.rs".into(),
            status: "modified".into(),
            additions: 1,
            deletions: 1,
            patch: Some("@@ -10,3 +10,3 @@\n a\n-b\n+B\n c".into()),
        }];
        let target = |path: &str, start, end| PointTarget {
            path: path.into(),
            start,
            end,
        };
        assert!(target("src/a.rs", 11, 11).in_diff(&files));
        assert!(target("src/a.rs", 5, 10).in_diff(&files));
        assert!(target("src/a.rs", 12, 20).in_diff(&files));
        assert!(!target("src/a.rs", 13, 20).in_diff(&files));
        assert!(!target("src/a.rs", 1, 9).in_diff(&files));
        assert!(!target("src/b.rs", 11, 11).in_diff(&files));
    }

    #[test]
    fn parse_artifact_sample() {
        let note = parse_note(&sample()).unwrap();
        assert_eq!(note.effort, Effort::M);
        assert_eq!(note.review_points.len(), 4);
        assert_eq!(note.review_points[0].severity, Severity::Must);
        let diagram = note.diagram.unwrap();
        assert_eq!(diagram.scenes.len(), 2);
        assert_eq!(diagram.scenes[0].nodes[1].kind, NodeKind::Store);
    }

    #[test]
    fn parse_unescapes_line_breaks_in_markdown_fields() {
        let mut v = sample();
        v["summary"] = json!(r"First.\n\nSecond.");
        v["review_points"][0]["detail"] = json!(r"Steps:\n- a\n- b");
        v["review_points"][0]["title"] = json!(r"Split on \n\n");
        let note = parse_note(&v).unwrap();
        assert_eq!(note.summary, "First.\n\nSecond.");
        assert_eq!(note.review_points[0].detail, "Steps:\n- a\n- b");
        assert_eq!(note.review_points[0].title, r"Split on \n\n");
    }

    #[test]
    fn reject_invalid_severity() {
        let mut v = sample();
        v["review_points"][0]["severity"] = json!("blocker");
        assert!(matches!(parse_note(&v), Err(NoteError::Schema(_))));
    }

    #[test]
    fn reject_missing_summary() {
        let mut v = sample();
        v.as_object_mut().unwrap().remove("summary");
        assert!(matches!(parse_note(&v), Err(NoteError::Schema(_))));
    }

    #[test]
    fn reject_edge_to_unknown_node() {
        let mut v = sample();
        v["diagram"]["scenes"][0]["edges"][0]["to"] = json!("nowhere");
        assert_eq!(
            parse_note(&v),
            Err(NoteError::UnknownId {
                scene: "Before".into(),
                id: "nowhere".into()
            })
        );
    }

    #[test]
    fn reject_step_flow_on_unknown_edge() {
        let mut v = sample();
        v["diagram"]["scenes"][0]["steps"][0]["flow"] = json!(["e9"]);
        assert!(matches!(parse_note(&v), Err(NoteError::UnknownId { .. })));
    }

    fn call(id: &str, parent: Option<&str>) -> CallNode {
        CallNode {
            id: id.into(),
            parent: parent.map(Into::into),
            name: id.into(),
            location: None,
            change: CallChange::Existing,
            note: None,
        }
    }

    #[test]
    fn call_rows_walk_depth_first() {
        let nodes = [
            call("a", None),
            call("b", Some("a")),
            call("c", Some("b")),
            call("d", Some("a")),
            call("e", Some("gone")),
            call("x", Some("y")),
            call("y", Some("x")),
        ];
        let rows = call_rows(&nodes, &HashSet::new());
        let shape: Vec<_> = rows
            .iter()
            .map(|r| (r.node.id.as_str(), r.depth, r.rails.clone(), r.last))
            .collect();
        assert_eq!(
            shape,
            vec![
                ("a", 0, vec![], false),
                ("b", 1, vec![], false),
                ("c", 2, vec![true], true),
                ("d", 1, vec![], true),
                ("e", 0, vec![], true),
            ],
            "x and y only call each other, so neither is reachable"
        );
        assert_eq!(rows[0].children, 2);

        let collapsed = HashSet::from(["a".to_string()]);
        let rows = call_rows(&nodes, &collapsed);
        assert_eq!(
            rows.iter().map(|r| r.node.id.as_str()).collect::<Vec<_>>(),
            ["a", "e"]
        );
        assert_eq!(rows[0].children, 2);
    }

    fn keys(v: &Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }

    /// The fixture sets every optional field, so its keys are the full field set of each type.
    #[test]
    fn schema_matches_types() {
        let schema: Value = serde_json::from_str(REVIEW_NOTE_SCHEMA).unwrap();
        let note = serde_json::to_value(parse_note(&sample()).unwrap()).unwrap();
        let point = &note["review_points"][0];
        let scene = &note["diagram"]["scenes"][0];
        let cases = [
            ("#", &note),
            ("ReviewPoint", point),
            ("CodeExcerpt", &point["code"]),
            ("OpenThread", &note["open_threads"][0]),
            ("Diagram", &note["diagram"]),
            ("Scene", scene),
            ("Node", &scene["nodes"][0]),
            ("Edge", &scene["edges"][0]),
            ("Step", &scene["steps"][0]),
            ("CallNode", &note["call_tree"][1]),
        ];
        for (name, value) in cases {
            let def = if name == "#" {
                &schema
            } else {
                &schema["definitions"][name]
            };
            assert_eq!(keys(&def["properties"]), keys(value), "{name}");
            assert_eq!(def["additionalProperties"], json!(false), "{name}");
            for required in def["required"].as_array().unwrap() {
                assert!(value.get(required.as_str().unwrap()).is_some(), "{name}");
            }
        }
        let enum_of =
            |def: &str, prop: &str| schema["definitions"][def]["properties"][prop]["enum"].clone();
        assert_eq!(
            enum_of("ReviewPoint", "severity"),
            json!(["must", "should", "question", "nit"])
        );
        assert_eq!(
            schema["properties"]["effort"]["enum"],
            json!(["S", "M", "L"])
        );
        assert_eq!(
            enum_of("CallNode", "change"),
            json!(["added", "changed", "existing"])
        );
        assert_eq!(
            enum_of("Node", "kind"),
            json!(["svc", "store", "ext", "note", "gate", "data"])
        );
    }

    #[test]
    fn locations_become_targets() {
        let t = |path: &str, start, end| {
            Some(PointTarget {
                path: path.into(),
                start,
                end,
            })
        };
        assert_eq!(
            parse_location("src/config.rs:42"),
            t("src/config.rs", 42, 42)
        );
        assert_eq!(parse_location("src/a.rs:10-20"), t("src/a.rs", 10, 20));
        assert_eq!(parse_location("src/a.rs:L20-L10"), t("src/a.rs", 10, 20));
        assert_eq!(parse_location("src/a.rs#L7"), t("src/a.rs", 7, 7));
        assert_eq!(parse_location("src/a.rs"), None);
        assert_eq!(parse_location("overall design"), None);
        assert_eq!(parse_location(":3"), None);
        assert_eq!(parse_location("src/a.rs:0"), None);
    }

    #[test]
    fn a_point_without_a_location_falls_back_to_its_excerpt() {
        let point = ReviewPoint {
            severity: Severity::Nit,
            title: "t".into(),
            detail: "d".into(),
            location: "the cache".into(),
            code: Some(CodeExcerpt {
                path: "src/cache.rs".into(),
                start_line: 28,
                lines: vec!["a".into(), "b".into(), "c".into()],
                highlight_line: Some(30),
            }),
            withdrawn: false,
            revisions: vec![],
        };
        assert_eq!(
            point.target(),
            Some(PointTarget {
                path: "src/cache.rs".into(),
                start: 30,
                end: 30
            })
        );
        let point = ReviewPoint {
            code: None,
            ..point
        };
        assert_eq!(point.target(), None);
    }

    #[test]
    fn a_call_node_targets_its_location() {
        let node = |location: Option<&str>| CallNode {
            id: "n".into(),
            parent: None,
            name: "f".into(),
            location: location.map(String::from),
            change: CallChange::Existing,
            note: None,
        };
        let target = |n: CallNode| n.target().map(|t| (t.path, t.start));
        assert_eq!(
            target(node(Some("src/a.rs:40"))),
            Some(("src/a.rs".into(), 40))
        );
        assert_eq!(target(node(None)), None);
        assert_eq!(target(node(Some("main"))), None);
    }
}
