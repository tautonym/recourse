//! Conservative evidence and impact schema compatibility fixtures.

use crate::{
    diagnostic::{DiagnosticType, NoEvidence},
    http::{Fixed, HttpProblemType},
};

use super::{
    AcceptanceError, AcceptanceMode, Catalog, CatalogArtifact, CatalogLock, CatalogSpec, CodeNumber,
};

enum DispatchCatalog {}

impl CatalogSpec for DispatchCatalog {
    const NAME: &'static str = "dispatch";
    const PREFIX: &'static str = "DSP";
    const TYPE_BASE: &'static str = "https://dispatch.invalid/problems/";
}

enum Diagnostic {}

impl DiagnosticType for Diagnostic {
    type Catalog = DispatchCatalog;
    type Evidence = NoEvidence;

    const NUMBER: CodeNumber = CodeNumber::new(1001);
    const TITLE: &'static str = "Schema fixture";
    const DETAIL: &'static str = "Schema compatibility fixture.";
    const SUGGESTIONS: &'static [&'static str] = &[];
    const DOCS: &'static str = "Schema compatibility fixture.";
}

impl HttpProblemType for Diagnostic {
    type Policy = Fixed<400>;
}

fn artifact(schema: serde_json::Value) -> CatalogArtifact {
    let baseline = Catalog::<DispatchCatalog>::builder()
        .problem::<Diagnostic>()
        .build()
        .unwrap_or_else(|error| panic!("fixture catalog must build: {error}"))
        .artifact();
    let mut value = serde_json::to_value(baseline)
        .unwrap_or_else(|error| panic!("fixture artifact must encode: {error}"));
    value["diagnostics"][0]["evidence_schema"] = schema;
    parse(&value)
}

fn parse(value: &serde_json::Value) -> CatalogArtifact {
    let body = serde_json::to_vec(value)
        .unwrap_or_else(|error| panic!("schema fixture must encode: {error}"));
    CatalogArtifact::from_slice(&body)
        .unwrap_or_else(|error| panic!("schema fixture must remain valid: {error}"))
}

#[test]
fn removal_type_requiredness_enum_and_constraint_changes_break() {
    let previous = artifact(serde_json::json!({
        "type": "object",
        "properties": {
            "removed": {"type": "string"},
            "changed": {"type": "string"},
            "requiredness": {"type": "string"},
            "constrained": {"type": "string", "maxLength": 8},
            "choice": {"type": "string", "enum": ["a", "b"]}
        },
        "required": ["requiredness"]
    }));
    let current = artifact(serde_json::json!({
        "type": "object",
        "properties": {
            "renamed": {"type": "string"},
            "changed": {"type": "integer"},
            "requiredness": {"type": "string"},
            "constrained": {"type": "string", "maxLength": 9},
            "choice": {"type": "string", "enum": ["a", "b", "c"]}
        }
    }));
    let report = CatalogLock::from_artifact(&previous).check(&current);
    assert!(report.has_breaking());
    for (id, path) in [
        ("REC-COMPAT-014", "evidence_schema.properties.removed"),
        ("REC-COMPAT-012", "evidence_schema.properties.renamed"),
        ("REC-COMPAT-016", "evidence_schema.properties.changed.type"),
        ("REC-COMPAT-015", "evidence_schema.properties.requiredness"),
        (
            "REC-COMPAT-016",
            "evidence_schema.properties.constrained.maxLength",
        ),
        ("REC-COMPAT-016", "evidence_schema.properties.choice.enum"),
    ] {
        assert!(
            report
                .changes()
                .iter()
                .any(|change| change.id() == id && change.path() == path),
            "missing {id} at {path}"
        );
    }
}

#[test]
fn required_only_field_transitions_are_breaking() {
    let previous = serde_json::json!({
        "type": "object",
        "$defs": {"payload": {"type": "object", "properties": {"token": {"type": "string"}}}},
        "properties": {
            "nested": {"type": "object"},
            "list": {"type": "array", "items": {"$ref": "#/$defs/payload"}}
        }
    });
    let mut current = previous.clone();
    current["required"] = serde_json::json!(["token"]);
    current["properties"]["nested"]["required"] = serde_json::json!(["token"]);
    current["properties"]["list"]["items"]["required"] = serde_json::json!(["token"]);
    current["$defs"]["payload"]["required"] = serde_json::json!(["id"]);

    assert_breaking_requiredness(
        &artifact(previous),
        &artifact(current),
        &[
            "evidence_schema.properties.token",
            "evidence_schema.properties.nested.properties.token",
            "evidence_schema.properties.list.items.properties.token",
            "evidence_schema.$defs.payload.properties.id",
        ],
    );
}

#[test]
fn required_only_impact_field_transitions_are_breaking() {
    let previous = with_impact(&serde_json::json!({"type": "object"}));
    let current = with_impact(&serde_json::json!({"type": "object", "required": ["token"]}));

    assert_breaking_requiredness(
        &previous,
        &current,
        &["surfaces.operation.impact_schema.properties.token"],
    );
}

fn assert_breaking_requiredness(
    previous: &CatalogArtifact,
    current: &CatalogArtifact,
    paths: &[&str],
) {
    for (previous, current) in [(previous, current), (current, previous)] {
        let mut lock = CatalogLock::from_artifact(previous);
        let accepted = lock.clone();
        let report = lock.check(current);
        assert!(report.has_breaking());
        assert_eq!(report.changes().len(), paths.len());
        for path in paths {
            assert!(
                report
                    .changes()
                    .iter()
                    .any(|change| { change.id() == "REC-COMPAT-015" && change.path() == *path }),
                "missing requiredness change for {path}"
            );
        }
        assert!(matches!(
            lock.accept(current, AcceptanceMode::CompatibleOnly),
            Err(AcceptanceError::BreakingRequiresAcknowledgement(_))
        ));
        assert_eq!(lock, accepted);
    }
}

#[test]
fn optional_addition_breaks_when_the_accepted_schema_rejects_unknown_fields() {
    let previous = artifact(serde_json::json!({
        "type": "object",
        "properties": {},
        "additionalProperties": false
    }));
    let current = artifact(serde_json::json!({
        "type": "object",
        "properties": {"added": {"type": "string"}},
        "additionalProperties": false
    }));
    let report = CatalogLock::from_artifact(&previous).check(&current);

    assert!(report.has_breaking());
    assert!(report.changes().iter().any(|change| {
        change.id() == "REC-COMPAT-017" && change.path() == "evidence_schema.properties.added"
    }));
}

#[test]
fn equivalent_json_number_spellings_do_not_break_compatibility() {
    let previous = artifact(
        serde_json::from_str(r#"{"type":"object","properties":{"value":{"type":"number","minimum":1,"enum":[1,2]}}}"#)
            .unwrap_or_else(|error| panic!("previous schema must parse: {error}")),
    );
    let current = artifact(
        serde_json::from_str(r#"{"type":"object","properties":{"value":{"type":"number","minimum":1.00,"enum":[1.0,2.00]}}}"#)
            .unwrap_or_else(|error| panic!("current schema must parse: {error}")),
    );

    assert!(
        !CatalogLock::from_artifact(&previous)
            .check(&current)
            .has_breaking()
    );
}

#[test]
fn equivalent_numeric_enum_sets_ignore_spelling_dependent_order() {
    let previous = artifact(
        serde_json::from_str(
            r#"{"type":"object","properties":{"value":{"type":"number","enum":[0.11,0.2]}}}"#,
        )
        .unwrap_or_else(|error| panic!("previous schema must parse: {error}")),
    );
    let current = artifact(
        serde_json::from_str(
            r#"{"type":"object","properties":{"value":{"type":"number","enum":[11e-2,0.200]}}}"#,
        )
        .unwrap_or_else(|error| panic!("current schema must parse: {error}")),
    );

    assert!(
        !CatalogLock::from_artifact(&previous)
            .check(&current)
            .has_breaking()
    );
}

fn with_impact(schema: &serde_json::Value) -> CatalogArtifact {
    let baseline = artifact(serde_json::json!({"type": "object"}));
    let mut value = serde_json::to_value(baseline)
        .unwrap_or_else(|error| panic!("fixture artifact must encode: {error}"));
    value["diagnostics"][0]["surfaces"]["operation"] = serde_json::json!({"impact_schema": schema});
    parse(&value)
}
