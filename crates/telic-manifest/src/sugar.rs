//! Deterministic, lossless authoring sugar for `telic.manifest/1` YAML/JSON documents.
//!
//! All shorthands expand before `Manifest` deserialization into canonical
//! `telic.manifest/1` structures, producing byte-identical `PlanCandidate` JSON
//! and identical `PlanId` digests to verbose manifests.

use serde_json::{Map, Value, json};
use telic_core::COMPONENT_OUTPUT_ARTIFACT_KIND;

use crate::error::{ManifestError, ManifestResult};

const DEFAULT_OBJECT_SCHEMA_KEY: &str = "type";
const DEFAULT_OBJECT_SCHEMA_VAL: &str = "object";

/// Expand ergonomic `telic.yaml` authoring shorthands into canonical `telic.manifest/1` JSON.
///
/// Canonical verbose manifests pass through unchanged and produce identical `PlanId` values.
///
/// # Errors
///
/// Returns [`ManifestError::Validation`] if an unknown effect profile preset or
/// malformed `$`-shorthand binding expression is encountered.
pub fn desugar_manifest_value(mut value: Value) -> ManifestResult<Value> {
    let Some(root) = value.as_object_mut() else {
        return Ok(value);
    };

    if !root.contains_key("bindings") {
        root.insert("bindings".to_owned(), json!({ "providers": [] }));
    }
    if !root.contains_key("policy") {
        root.insert("policy".to_owned(), json!({}));
    }

    if let Some(flow) = root.get_mut("flow").and_then(Value::as_object_mut) {
        desugar_flow(flow)?;
    }

    if let Some(bindings) = root.get_mut("bindings").and_then(Value::as_object_mut)
        && let Some(providers) = bindings.get_mut("providers").and_then(Value::as_array_mut)
    {
        for provider in providers {
            desugar_provider(provider);
        }
    }

    Ok(value)
}

fn default_object_schema() -> Value {
    let mut map = Map::new();
    map.insert(
        DEFAULT_OBJECT_SCHEMA_KEY.to_owned(),
        Value::String(DEFAULT_OBJECT_SCHEMA_VAL.to_owned()),
    );
    Value::Object(map)
}

fn desugar_flow(flow: &mut Map<String, Value>) -> ManifestResult<()> {
    if let Some(components) = flow.get_mut("components").and_then(Value::as_array_mut) {
        for component in components {
            if let Some(obj) = component.as_object_mut() {
                obj.entry("input_schema".to_owned())
                    .or_insert_with(default_object_schema);
                obj.entry("output_schema".to_owned())
                    .or_insert_with(default_object_schema);
                obj.entry("output_artifact_kind".to_owned())
                    .or_insert_with(|| Value::String(COMPONENT_OUTPUT_ARTIFACT_KIND.to_owned()));
                obj.entry("requirements".to_owned())
                    .or_insert_with(|| json!({}));
            }
        }
    }

    if let Some(effects) = flow.get_mut("effects").and_then(Value::as_array_mut) {
        for effect in effects {
            if let Some(obj) = effect.as_object_mut() {
                obj.entry("input_schema".to_owned())
                    .or_insert_with(default_object_schema);
                obj.entry("output_schema".to_owned())
                    .or_insert_with(default_object_schema);
                obj.entry("requirements".to_owned())
                    .or_insert_with(|| json!({}));
                if let Some(profile_val) = obj.get("profile").and_then(Value::as_str) {
                    let expanded = expand_effect_profile_preset(profile_val)?;
                    obj.insert("profile".to_owned(), expanded);
                }
            }
        }
    }

    if let Some(definitions) = flow.get_mut("definitions").and_then(Value::as_array_mut) {
        for definition in definitions {
            if let Some(obj) = definition.as_object_mut() {
                obj.entry("input_schema".to_owned())
                    .or_insert_with(default_object_schema);
                obj.entry("output_schema".to_owned())
                    .or_insert_with(default_object_schema);
                if let Some(body) = obj.get_mut("body") {
                    desugar_region(body)?;
                }
            }
        }
    }

    Ok(())
}

fn desugar_provider(provider: &mut Value) {
    let Some(obj) = provider.as_object_mut() else {
        return;
    };
    if !obj.contains_key("implementation_id")
        && let Some(pid) = obj.get("provider_id").and_then(Value::as_str)
    {
        obj.insert(
            "implementation_id".to_owned(),
            Value::String(pid.to_owned()),
        );
    }
    obj.entry("revision".to_owned())
        .or_insert_with(|| Value::String("1".to_owned()));
    obj.entry("properties".to_owned())
        .or_insert_with(|| json!({}));
}

fn expand_effect_profile_preset(preset: &str) -> ManifestResult<Value> {
    match preset {
        "read_only" => Ok(json!({
            "mutation": "observational",
            "dispatch": "eager",
            "reconciliation": "queryable",
            "keyed_idempotency": true,
            "irreversible": false
        })),
        "on_commit" | "mutating_on_commit" => Ok(json!({
            "mutation": "mutating",
            "dispatch": "on_scope_commit",
            "reconciliation": "queryable",
            "keyed_idempotency": true,
            "irreversible": false
        })),
        "on_commit_irreversible" => Ok(json!({
            "mutation": "mutating",
            "dispatch": "on_scope_commit",
            "reconciliation": "queryable",
            "keyed_idempotency": true,
            "irreversible": true
        })),
        "requires_approval" | "explicit" => Ok(json!({
            "mutation": "mutating",
            "dispatch": "explicit",
            "reconciliation": "queryable",
            "keyed_idempotency": true,
            "irreversible": false
        })),
        other => Err(ManifestError::Validation(format!(
            "unknown effect profile preset {other:?}; expected one of: \
             \"read_only\", \"on_commit\", \"mutating_on_commit\", \
             \"on_commit_irreversible\", \"requires_approval\", \"explicit\""
        ))),
    }
}

fn desugar_region(region: &mut Value) -> ManifestResult<()> {
    let Some(obj) = region.as_object_mut() else {
        return Ok(());
    };
    if let Some(steps) = obj.get_mut("steps").and_then(Value::as_array_mut) {
        desugar_steps(steps)?;
    }
    if let Some(result) = obj.remove("result") {
        obj.insert("result".to_owned(), desugar_expression(result)?);
    }
    Ok(())
}

fn desugar_steps(steps: &mut [Value]) -> ManifestResult<()> {
    for step in steps {
        let Some(obj) = step.as_object_mut() else {
            continue;
        };
        let op = obj
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match op.as_str() {
            "call" | "invoke" | "effect" => {
                if let Some(input) = obj.remove("input") {
                    obj.insert("input".to_owned(), desugar_expression(input)?);
                }
            }
            "scope" => {
                if let Some(body) = obj.get_mut("body") {
                    desugar_region(body)?;
                }
                if let Some(criterion) = obj.get_mut("criterion").and_then(Value::as_object_mut)
                    && criterion.contains_key("steps")
                {
                    if let Some(c_steps) =
                        criterion.get_mut("steps").and_then(Value::as_array_mut)
                    {
                        desugar_steps(c_steps)?;
                    }
                    if let Some(c_result) = criterion.remove("result") {
                        criterion.insert("result".to_owned(), desugar_expression(c_result)?);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn is_valid_binding_shorthand(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn desugar_expression(expr: Value) -> ManifestResult<Value> {
    match expr {
        Value::String(s) => {
            if s == "$input" {
                Ok(json!({ "kind": "input" }))
            } else if let Some(escaped) = s.strip_prefix("$$") {
                Ok(json!({ "kind": "literal", "value": format!("${escaped}") }))
            } else if let Some(name) = s.strip_prefix('$') {
                if !is_valid_binding_shorthand(name) {
                    return Err(ManifestError::Validation(format!(
                        "invalid binding shorthand {s:?}; expected \"$input\", \"$<identifier>\", \
                         or \"$$...\" for a literal leading '$'"
                    )));
                }
                Ok(json!({ "kind": "binding", "name": name }))
            } else {
                Ok(json!({ "kind": "literal", "value": s }))
            }
        }
        Value::Object(mut map) => {
            let canonical_kind = map
                .get("kind")
                .and_then(Value::as_str)
                .filter(|k| matches!(*k, "input" | "binding" | "literal" | "object" | "array"))
                .map(str::to_owned);
            if let Some(kind) = canonical_kind {
                if kind == "object"
                    && let Some(fields) = map.get_mut("fields").and_then(Value::as_object_mut)
                {
                    let keys: Vec<String> = fields.keys().cloned().collect();
                    for key in keys {
                        if let Some(val) = fields.remove(&key) {
                            fields.insert(key, desugar_expression(val)?);
                        }
                    }
                } else if kind == "array"
                    && let Some(items) = map.get_mut("items").and_then(Value::as_array_mut)
                {
                    let mut next = Vec::with_capacity(items.len());
                    for item in items.drain(..) {
                        next.push(desugar_expression(item)?);
                    }
                    *items = next;
                }
                Ok(Value::Object(map))
            } else {
                let mut fields = Map::new();
                for (key, val) in map {
                    fields.insert(key, desugar_expression(val)?);
                }
                Ok(json!({ "kind": "object", "fields": fields }))
            }
        }
        Value::Array(items) => {
            let mut desugared = Vec::with_capacity(items.len());
            for item in items {
                desugared.push(desugar_expression(item)?);
            }
            Ok(json!({ "kind": "array", "items": desugared }))
        }
        scalar => Ok(json!({ "kind": "literal", "value": scalar })),
    }
}
