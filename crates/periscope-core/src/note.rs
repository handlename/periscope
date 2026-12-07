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
pub fn parse_note(json: &serde_json::Value) -> Result<ReviewNote, NoteError> {
    let note: ReviewNote =
        serde_json::from_value(json.clone()).map_err(|e| NoteError::Schema(e.to_string()))?;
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{Value, json};

    pub(crate) const SAMPLE: &str = include_str!("../fixtures/review_note.json");

    fn sample() -> Value {
        serde_json::from_str(SAMPLE).unwrap()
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
            enum_of("Node", "kind"),
            json!(["svc", "store", "ext", "note", "gate", "data"])
        );
    }
}
