//! Deterministic manifest compiler: package import resolution, inline criterion lifting,
//! Plan sealing, and `ExecutionBinding` admission.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use telic_core::{
    ComponentContract, Definition, EffectContract, Expression, IR_VERSION, Operation,
    PlanCandidate, Region, ScopeCriterion, Step, seal_plan,
};
use telic_runtime::{
    ExecutionBinding, ExecutionOperationKind, PLUGIN_VERSION, PluginEffect, PluginManifest,
    PluginOperation, RUNTIME_COMPOSITION_VERSION, RuntimeCompositionGraph, RuntimeImplementation,
    RuntimeProviderDescriptor,
};

use crate::error::{ManifestError, ManifestResult};
use crate::model::{
    COMPILED_MANIFEST_VERSION, CompiledManifest, MANIFEST_VERSION, Manifest, ManifestDefinition,
    ManifestOperation, ManifestProvider, ManifestRegion, ManifestScopeCriterion, ManifestStep,
    PACKAGE_VERSION, PackageManifest, SubprocessProviderSpec,
};
use crate::sugar::desugar_manifest_value;
use crate::yaml::parse_document_file;

const JSON_SCHEMA_DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// Compile a `.telic.yaml` or `.telic.json` manifest into a sealed Plan and admitted `ExecutionBinding`.
///
/// # Errors
///
/// Returns a parse, import, validation, sealing, or binding-admission error when any contract,
/// import, inline criterion, or `independent_binding` constraint fails.
pub fn compile_manifest(path: &Path, package_dirs: &[PathBuf]) -> ManifestResult<CompiledManifest> {
    let raw_value = parse_document_file(path)?;
    let desugared = desugar_manifest_value(raw_value)?;
    let manifest: Manifest = serde_json::from_value(desugared)
        .map_err(|err| ManifestError::Validation(format!("invalid manifest structure: {err}")))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| Some(Path::new(".")));
    compile_manifest_value(manifest, parent, package_dirs)
}

/// Compile an already-deserialized [`Manifest`] against optional search directories.
///
/// # Errors
///
/// Returns a validation, import, sealing, or composition error on failure.
#[allow(clippy::too_many_lines)]
pub fn compile_manifest_value(
    manifest: Manifest,
    manifest_dir: Option<&Path>,
    package_dirs: &[PathBuf],
) -> ManifestResult<CompiledManifest> {
    if manifest.manifest_version != MANIFEST_VERSION {
        return Err(ManifestError::Validation(format!(
            "unsupported manifest_version {:?}; expected {MANIFEST_VERSION}",
            manifest.manifest_version
        )));
    }

    let resolved_manifest_dir = resolve_manifest_dir(manifest_dir);
    let search_dirs = build_package_search_dirs(resolved_manifest_dir.as_deref(), package_dirs);

    let mut imported_components: BTreeMap<String, ComponentContract> = BTreeMap::new();
    let mut imported_effects: BTreeMap<String, EffectContract> = BTreeMap::new();
    let mut imported_definitions: BTreeMap<String, ManifestDefinition> = BTreeMap::new();
    let mut default_providers: Vec<ManifestProvider> = Vec::new();
    let mut resolved_imports = Vec::new();

    for import_id in &manifest.imports {
        let pkg = load_package(import_id, &search_dirs)?;
        resolved_imports.push(pkg.package_id.clone());

        for comp in pkg.exports.components {
            insert_unique_component(&mut imported_components, comp)?;
        }
        for eff in pkg.exports.effects {
            insert_unique_effect(&mut imported_effects, eff)?;
        }
        for def in pkg.exports.definitions {
            insert_unique_definition(&mut imported_definitions, def)?;
        }
        default_providers.extend(pkg.exports.default_providers);
    }

    let mut local_components: BTreeMap<String, ComponentContract> = BTreeMap::new();
    let mut local_effects: BTreeMap<String, EffectContract> = BTreeMap::new();
    let mut local_definitions: BTreeMap<String, ManifestDefinition> = BTreeMap::new();

    for comp in manifest.flow.components {
        if let Some(existing) = imported_components.get(&comp.id)
            && existing != &comp
        {
            return Err(ManifestError::Validation(format!(
                "conflicting duplicate component contract {:?}",
                comp.id
            )));
        }
        insert_unique_component(&mut local_components, comp)?;
    }
    for eff in manifest.flow.effects {
        if let Some(existing) = imported_effects.get(&eff.id)
            && existing != &eff
        {
            return Err(ManifestError::Validation(format!(
                "conflicting duplicate effect contract {:?}",
                eff.id
            )));
        }
        insert_unique_effect(&mut local_effects, eff)?;
    }
    for def in manifest.flow.definitions {
        if imported_definitions.contains_key(&def.id) {
            return Err(ManifestError::Validation(format!(
                "duplicate definition ID {:?}",
                def.id
            )));
        }
        insert_unique_definition(&mut local_definitions, def)?;
    }

    // Validate that every explicit provider binding only names known (local or imported) contracts,
    // so typos in `bindings.providers` always fail closed.
    for provider in &manifest.bindings.providers {
        for comp_id in &provider.components {
            if !local_components.contains_key(comp_id) && !imported_components.contains_key(comp_id)
            {
                return Err(ManifestError::Validation(format!(
                    "provider {:?} binds unknown component contract {comp_id:?}",
                    provider.provider_id
                )));
            }
        }
        for eff_id in &provider.effects {
            if !local_effects.contains_key(eff_id) && !imported_effects.contains_key(eff_id) {
                return Err(ManifestError::Validation(format!(
                    "provider {:?} binds unknown effect contract {eff_id:?}",
                    provider.provider_id
                )));
            }
        }
    }

    let explicitly_bound_components: BTreeSet<String> = manifest
        .bindings
        .providers
        .iter()
        .flat_map(|p| p.components.iter().cloned())
        .collect();
    let explicitly_bound_effects: BTreeSet<String> = manifest
        .bindings
        .providers
        .iter()
        .flat_map(|p| p.effects.iter().cloned())
        .collect();

    // Collect component, effect, and imported definition names transitively referenced by `flow`.
    let (referenced_components, referenced_effects, reachable_imported_defs) =
        collect_flow_references(
            &manifest.flow.entry,
            &local_definitions,
            &imported_definitions,
        );

    // Retain all locally declared contracts/definitions, plus imported ones that are either
    // referenced in `flow` or explicitly bound in `bindings.providers`.
    let mut components: BTreeMap<String, ComponentContract> = local_components;
    for (id, comp) in imported_components {
        if referenced_components.contains(&id) || explicitly_bound_components.contains(&id) {
            components.entry(id).or_insert(comp);
        }
    }

    let mut effects: BTreeMap<String, EffectContract> = local_effects;
    for (id, eff) in imported_effects {
        if referenced_effects.contains(&id) || explicitly_bound_effects.contains(&id) {
            effects.entry(id).or_insert(eff);
        }
    }

    let mut definitions: BTreeMap<String, ManifestDefinition> = local_definitions;
    for (id, def) in imported_definitions {
        if reachable_imported_defs.contains(&id) {
            definitions.insert(id, def);
        }
    }

    let retained_component_ids: BTreeSet<String> = components.keys().cloned().collect();
    let retained_effect_ids: BTreeSet<String> = effects.keys().cloned().collect();

    // Lower manifest definitions to telic_core::Definition, lifting any inline Scope criteria
    // deterministically to `<scope_site_id>.criterion` while preserving all site_ids 1:1.
    let mut lowered_definitions: Vec<Definition> = Vec::new();
    let mut lifted_ids: BTreeSet<String> = definitions.keys().cloned().collect();
    for def in definitions.into_values() {
        let mut lifted: Vec<Definition> = Vec::new();
        let body = lower_region(def.body, &mut lifted, &mut lifted_ids)?;
        lowered_definitions.push(Definition {
            id: def.id,
            input_schema: ensure_schema_dialect(def.input_schema),
            output_schema: ensure_schema_dialect(def.output_schema),
            body,
        });
        lowered_definitions.extend(lifted);
    }

    let candidate = PlanCandidate {
        ir_version: IR_VERSION.to_owned(),
        name: manifest.name,
        entry: manifest.flow.entry,
        components: components
            .into_values()
            .map(|mut c| {
                c.input_schema = ensure_schema_dialect(c.input_schema);
                c.output_schema = ensure_schema_dialect(c.output_schema);
                c
            })
            .collect(),
        effects: effects
            .into_values()
            .map(|mut e| {
                e.input_schema = ensure_schema_dialect(e.input_schema);
                e.output_schema = ensure_schema_dialect(e.output_schema);
                e
            })
            .collect(),
        definitions: lowered_definitions,
        metadata: manifest.flow.metadata,
    };

    let sealed_plan = seal_plan(candidate)?;

    // Merge explicit providers with imported default providers (only adding defaults whose
    // retained operations are not already bound by an explicit provider).
    let mut providers = manifest.bindings.providers;
    let existing_provider_ids: BTreeSet<String> =
        providers.iter().map(|p| p.provider_id.clone()).collect();

    for mut default_provider in default_providers {
        if existing_provider_ids.contains(&default_provider.provider_id) {
            continue;
        }
        default_provider.components.retain(|c| {
            !explicitly_bound_components.contains(c) && retained_component_ids.contains(c)
        });
        default_provider
            .effects
            .retain(|e| !explicitly_bound_effects.contains(e) && retained_effect_ids.contains(e));
        if !default_provider.components.is_empty() || !default_provider.effects.is_empty() {
            providers.push(default_provider);
        }
    }

    let BuiltProviders {
        binding,
        builtins: provider_builtins,
        execs: provider_execs,
    } = build_execution_binding(&providers, resolved_manifest_dir.as_deref())?;
    binding.admit_plan(&sealed_plan)?;
    let binding_digest = binding.artifact_ref()?.artifact_id;

    Ok(CompiledManifest {
        compiled_version: COMPILED_MANIFEST_VERSION.to_owned(),
        plan_id: sealed_plan.plan_id.clone(),
        sealed_plan,
        binding,
        binding_digest,
        imports: resolved_imports,
        policy: manifest.policy,
        provider_builtins,
        provider_execs,
    })
}

fn resolve_manifest_dir(manifest_dir: Option<&Path>) -> Option<PathBuf> {
    let raw = manifest_dir?;
    let non_empty = if raw.as_os_str().is_empty() {
        Path::new(".")
    } else {
        raw
    };
    if let Ok(canon) = std::fs::canonicalize(non_empty) {
        return Some(canon);
    }
    if non_empty.is_absolute() {
        Some(non_empty.to_path_buf())
    } else {
        std::env::current_dir()
            .ok()
            .map(|cwd| cwd.join(non_empty))
            .or_else(|| Some(non_empty.to_path_buf()))
    }
}

fn collect_flow_references(
    entry: &str,
    local_definitions: &BTreeMap<String, ManifestDefinition>,
    imported_definitions: &BTreeMap<String, ManifestDefinition>,
) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut components = BTreeSet::new();
    let mut effects = BTreeSet::new();
    let mut reachable_imported_defs = BTreeSet::new();
    let mut visited_defs = BTreeSet::new();
    let mut worklist: Vec<String> = Vec::new();

    worklist.push(entry.to_owned());
    for id in local_definitions.keys() {
        worklist.push(id.clone());
    }

    while let Some(def_id) = worklist.pop() {
        if !visited_defs.insert(def_id.clone()) {
            continue;
        }
        if let Some(def) = local_definitions.get(&def_id) {
            collect_steps_references(
                &def.body.steps,
                &mut components,
                &mut effects,
                &mut worklist,
            );
        } else if let Some(def) = imported_definitions.get(&def_id) {
            reachable_imported_defs.insert(def_id);
            collect_steps_references(
                &def.body.steps,
                &mut components,
                &mut effects,
                &mut worklist,
            );
        }
    }

    (components, effects, reachable_imported_defs)
}

fn collect_steps_references(
    steps: &[ManifestStep],
    components: &mut BTreeSet<String>,
    effects: &mut BTreeSet<String>,
    def_worklist: &mut Vec<String>,
) {
    for step in steps {
        match &step.operation {
            ManifestOperation::Call { component, .. } => {
                components.insert(component.clone());
            }
            ManifestOperation::Invoke { definition, .. } => {
                def_worklist.push(definition.clone());
            }
            ManifestOperation::Wait { .. } => {}
            ManifestOperation::Effect { effect, .. } => {
                effects.insert(effect.clone());
            }
            ManifestOperation::Scope {
                body, criterion, ..
            } => {
                collect_steps_references(&body.steps, components, effects, def_worklist);
                match criterion {
                    Some(ManifestScopeCriterion::Reference { definition, .. }) => {
                        def_worklist.push(definition.clone());
                    }
                    Some(ManifestScopeCriterion::Inline { steps, .. }) => {
                        collect_steps_references(steps, components, effects, def_worklist);
                    }
                    None => {}
                }
            }
        }
    }
}

fn build_package_search_dirs(manifest_dir: Option<&Path>, explicit: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = explicit.to_vec();
    if let Some(dir) = manifest_dir {
        for ancestor in dir.ancestors().take(4) {
            let candidate = ancestor.join("packages");
            if candidate.is_dir() && !dirs.contains(&candidate) {
                dirs.push(candidate);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let candidate = cwd.join("packages");
        if candidate.is_dir() && !dirs.contains(&candidate) {
            dirs.push(candidate);
        }
    }
    dirs
}

/// Parsed semantic version (`MAJOR.MINOR.PATCH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PackageVersion {
    major: u64,
    minor: u64,
    patch: u64,
}

/// Parsed package import selector (`@MAJOR`, `@MAJOR.MINOR`, or `@MAJOR.MINOR.PATCH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageSelector {
    Major(u64),
    Minor(u64, u64),
    Exact(u64, u64, u64),
}

impl PackageSelector {
    fn matches(self, version: PackageVersion) -> bool {
        match self {
            Self::Major(major) => version.major == major,
            Self::Minor(major, minor) => version.major == major && version.minor == minor,
            Self::Exact(major, minor, patch) => {
                version.major == major && version.minor == minor && version.patch == patch
            }
        }
    }
}

fn parse_package_ref(spec: &str) -> ManifestResult<(&str, PackageSelector)> {
    let Some((name, ver_str)) = spec.rsplit_once('@') else {
        return Err(ManifestError::Import(format!(
            "invalid package reference {spec:?}: expected `<name>@<version>`"
        )));
    };
    if name.is_empty() || ver_str.is_empty() {
        return Err(ManifestError::Import(format!(
            "invalid package reference {spec:?}: name and version must be non-empty"
        )));
    }
    let parts: Vec<&str> = ver_str.split('.').collect();
    let parse_num = |s: &str| -> ManifestResult<u64> {
        if s.is_empty() || (s.len() > 1 && s.starts_with('0')) {
            return Err(ManifestError::Import(format!(
                "invalid package version component {s:?} in {spec:?}"
            )));
        }
        s.parse::<u64>().map_err(|_| {
            ManifestError::Import(format!(
                "invalid package version component {s:?} in {spec:?}"
            ))
        })
    };
    let selector = match parts.as_slice() {
        [maj] => {
            let major = parse_num(maj)?;
            if major == 0 {
                return Err(ManifestError::Import(format!(
                    "package major version must be >= 1 in {spec:?}"
                )));
            }
            PackageSelector::Major(major)
        }
        [maj, min] => {
            let major = parse_num(maj)?;
            let minor = parse_num(min)?;
            if major == 0 {
                return Err(ManifestError::Import(format!(
                    "package major version must be >= 1 in {spec:?}"
                )));
            }
            PackageSelector::Minor(major, minor)
        }
        [maj, min, pat] => {
            let major = parse_num(maj)?;
            let minor = parse_num(min)?;
            let patch = parse_num(pat)?;
            if major == 0 {
                return Err(ManifestError::Import(format!(
                    "package major version must be >= 1 in {spec:?}"
                )));
            }
            PackageSelector::Exact(major, minor, patch)
        }
        _ => {
            return Err(ManifestError::Import(format!(
                "invalid package version {ver_str:?} in {spec:?}: expected MAJOR, MAJOR.MINOR, or MAJOR.MINOR.PATCH"
            )));
        }
    };
    Ok((name, selector))
}

fn parse_declared_package_id(package_id: &str) -> ManifestResult<(&str, PackageVersion)> {
    let (name, selector) = parse_package_ref(package_id)?;
    let version = match selector {
        PackageSelector::Major(major) => PackageVersion {
            major,
            minor: 0,
            patch: 0,
        },
        PackageSelector::Minor(major, minor) => PackageVersion {
            major,
            minor,
            patch: 0,
        },
        PackageSelector::Exact(major, minor, patch) => PackageVersion {
            major,
            minor,
            patch,
        },
    };
    Ok((name, version))
}

fn load_package(import_id: &str, search_dirs: &[PathBuf]) -> ManifestResult<PackageManifest> {
    let (req_name, req_selector) = parse_package_ref(import_id)?;
    let slug = req_name.strip_prefix("telic/").unwrap_or(req_name);

    let mut best_match: Option<(PackageVersion, PackageManifest)> = None;
    let mut mismatch_detail: Option<String> = None;

    for dir in search_dirs {
        for file_name in ["package.telic.yaml", "package.telic.json"] {
            let candidate = dir.join(slug).join(file_name);
            if candidate.is_file() {
                let raw = parse_document_file(&candidate)?;
                let pkg: PackageManifest = serde_json::from_value(raw).map_err(|err| {
                    ManifestError::Import(format!(
                        "invalid package manifest at {}: {err}",
                        candidate.display()
                    ))
                })?;
                if pkg.package_version != PACKAGE_VERSION {
                    return Err(ManifestError::Import(format!(
                        "unsupported package_version {:?} in {}; expected {PACKAGE_VERSION}",
                        pkg.package_version,
                        candidate.display()
                    )));
                }
                let (pkg_name, pkg_version) = parse_declared_package_id(&pkg.package_id)?;
                if pkg_name != req_name || !req_selector.matches(pkg_version) {
                    mismatch_detail = Some(format!(
                        "package {} declared package_id {:?}, which does not satisfy selector {:?}",
                        candidate.display(),
                        pkg.package_id,
                        import_id
                    ));
                    continue;
                }
                if best_match
                    .as_ref()
                    .is_none_or(|(best_ver, _)| pkg_version > *best_ver)
                {
                    best_match = Some((pkg_version, pkg));
                }
            }
        }
    }

    if let Some((_, pkg)) = best_match {
        return Ok(pkg);
    }

    if let Some(detail) = mismatch_detail {
        return Err(ManifestError::Import(detail));
    }

    Err(ManifestError::Import(format!(
        "could not resolve package import {import_id:?} in search paths: {:?}",
        search_dirs
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
    )))
}

fn insert_unique_component(
    map: &mut BTreeMap<String, ComponentContract>,
    contract: ComponentContract,
) -> ManifestResult<()> {
    if let Some(existing) = map.get(&contract.id) {
        if existing != &contract {
            return Err(ManifestError::Validation(format!(
                "conflicting duplicate component contract {:?}",
                contract.id
            )));
        }
        return Ok(());
    }
    map.insert(contract.id.clone(), contract);
    Ok(())
}

fn insert_unique_effect(
    map: &mut BTreeMap<String, EffectContract>,
    contract: EffectContract,
) -> ManifestResult<()> {
    if let Some(existing) = map.get(&contract.id) {
        if existing != &contract {
            return Err(ManifestError::Validation(format!(
                "conflicting duplicate effect contract {:?}",
                contract.id
            )));
        }
        return Ok(());
    }
    map.insert(contract.id.clone(), contract);
    Ok(())
}

fn insert_unique_definition(
    map: &mut BTreeMap<String, ManifestDefinition>,
    definition: ManifestDefinition,
) -> ManifestResult<()> {
    if map.contains_key(&definition.id) {
        return Err(ManifestError::Validation(format!(
            "duplicate definition ID {:?}",
            definition.id
        )));
    }
    map.insert(definition.id.clone(), definition);
    Ok(())
}

fn lower_region(
    region: ManifestRegion,
    lifted: &mut Vec<Definition>,
    used_def_ids: &mut BTreeSet<String>,
) -> ManifestResult<Region> {
    let mut steps = Vec::with_capacity(region.steps.len());
    for step in region.steps {
        steps.push(lower_step(step, lifted, used_def_ids)?);
    }
    Ok(Region {
        steps,
        result: region.result,
    })
}

fn lower_step(
    step: ManifestStep,
    lifted: &mut Vec<Definition>,
    used_def_ids: &mut BTreeSet<String>,
) -> ManifestResult<Step> {
    let site_id = step.id;
    let operation = match step.operation {
        ManifestOperation::Call {
            component,
            input,
            bind,
        } => Operation::Call {
            component,
            input,
            bind,
        },
        ManifestOperation::Invoke {
            definition,
            input,
            bind,
        } => Operation::Invoke {
            definition,
            input,
            bind,
        },
        ManifestOperation::Wait { wait, bind } => Operation::Wait { wait, bind },
        ManifestOperation::Effect {
            effect,
            input,
            occurrence,
            bind,
        } => Operation::Effect {
            effect,
            input,
            occurrence,
            bind,
        },
        ManifestOperation::Scope {
            body,
            convergence,
            criterion,
            bind,
        } => {
            let lowered_body = lower_region(*body, lifted, used_def_ids)?;
            let lowered_criterion = match criterion {
                None => None,
                Some(ManifestScopeCriterion::Reference {
                    definition,
                    independent_binding,
                }) => Some(ScopeCriterion {
                    definition,
                    independent_binding,
                }),
                Some(ManifestScopeCriterion::Inline {
                    steps,
                    result,
                    independent_binding,
                    input_schema,
                    output_schema,
                }) => {
                    let lifted_id = format!("{site_id}.criterion");
                    if !used_def_ids.insert(lifted_id.clone()) {
                        return Err(ManifestError::Validation(format!(
                            "inline criterion definition ID {lifted_id:?} collides with an existing definition"
                        )));
                    }
                    let crit_region =
                        lower_region(ManifestRegion { steps, result }, lifted, used_def_ids)?;
                    lifted.push(Definition {
                        id: lifted_id.clone(),
                        input_schema: ensure_schema_dialect(
                            input_schema.unwrap_or_else(default_open_object_schema),
                        ),
                        output_schema: ensure_schema_dialect(
                            output_schema.unwrap_or_else(default_open_object_schema),
                        ),
                        body: crit_region,
                    });
                    Some(ScopeCriterion {
                        definition: lifted_id,
                        independent_binding,
                    })
                }
            };
            Operation::Scope {
                body: Box::new(lowered_body),
                convergence,
                criterion: lowered_criterion,
                bind,
            }
        }
    };

    Ok(Step {
        id: site_id,
        operation,
    })
}

fn default_open_object_schema() -> Value {
    json!({
        "$schema": JSON_SCHEMA_DIALECT,
        "type": "object"
    })
}

fn ensure_schema_dialect(mut schema: Value) -> Value {
    if let Value::Object(ref mut obj) = schema {
        obj.entry("$schema".to_owned())
            .or_insert_with(|| Value::String(JSON_SCHEMA_DIALECT.to_owned()));
    }
    schema
}

const DEFAULT_SUBPROCESS_TIMEOUT_MS: u64 = 60_000;
const MANIFEST_DIR_TOKEN: &str = "${MANIFEST_DIR}";

fn expand_manifest_dir_token(
    raw: &str,
    provider_id: &str,
    manifest_dir: Option<&Path>,
) -> ManifestResult<String> {
    if !raw.contains(MANIFEST_DIR_TOKEN) {
        return Ok(raw.to_owned());
    }
    let dir = manifest_dir.ok_or_else(|| {
        ManifestError::Validation(format!(
            "provider {provider_id:?} uses {MANIFEST_DIR_TOKEN}, which requires compiling from a manifest directory"
        ))
    })?;
    let dir_str = dir.to_str().ok_or_else(|| {
        ManifestError::Validation(format!(
            "manifest directory {} is not valid UTF-8 for {MANIFEST_DIR_TOKEN} expansion",
            dir.display()
        ))
    })?;
    Ok(raw.replace(MANIFEST_DIR_TOKEN, dir_str))
}

struct BuiltProviders {
    binding: ExecutionBinding,
    builtins: BTreeMap<String, String>,
    execs: BTreeMap<String, SubprocessProviderSpec>,
}

#[allow(clippy::too_many_lines)]
fn build_execution_binding(
    providers: &[ManifestProvider],
    manifest_dir: Option<&Path>,
) -> ManifestResult<BuiltProviders> {
    if providers.is_empty() {
        return Err(ManifestError::Validation(
            "manifest must declare or import at least one provider binding".to_owned(),
        ));
    }

    let empty_digest = format!("sha256:{}", telic_core::sha256_bytes(b"{}"));
    let mut descriptors = Vec::with_capacity(providers.len());
    let mut manifests = BTreeMap::new();
    let mut builtins = BTreeMap::new();
    let mut execs = BTreeMap::new();

    for provider in providers {
        if provider.builtin.is_some() && !provider.command.is_empty() {
            return Err(ManifestError::Validation(format!(
                "provider {:?} cannot specify both `builtin` and `command`",
                provider.provider_id
            )));
        }
        if provider.command.iter().any(String::is_empty) {
            return Err(ManifestError::Validation(format!(
                "provider {:?} `command` entries must be non-empty",
                provider.provider_id
            )));
        }
        if let Some(timeout_ms) = provider.timeout_ms
            && timeout_ms == 0
        {
            return Err(ManifestError::Validation(format!(
                "provider {:?} `timeout_ms` must be >= 1",
                provider.provider_id
            )));
        }
        let mut provided_services = Vec::new();
        let mut comp_map = BTreeMap::new();
        for comp_id in &provider.components {
            provided_services.push(ExecutionOperationKind::Component.service_key(comp_id));
            comp_map.insert(
                comp_id.clone(),
                PluginOperation {
                    implementation_revision: provider.revision.clone(),
                },
            );
        }
        let mut eff_map = BTreeMap::new();
        for eff_id in &provider.effects {
            provided_services.push(ExecutionOperationKind::Effect.service_key(eff_id));
            eff_map.insert(
                eff_id.clone(),
                PluginEffect {
                    implementation_revision: provider.revision.clone(),
                    can_reconcile: provider.can_reconcile,
                },
            );
        }

        descriptors.push(RuntimeProviderDescriptor {
            version: RUNTIME_COMPOSITION_VERSION.to_owned(),
            provider_id: provider.provider_id.clone(),
            implementation: RuntimeImplementation {
                implementation_id: provider.implementation_id.clone(),
                revision: provider.revision.clone(),
            },
            provides: provided_services,
            requires: Vec::new(),
            properties: provider.properties.clone(),
            configuration_schema_digest: empty_digest.clone(),
            configuration_fingerprint: empty_digest.clone(),
        });

        manifests.insert(
            provider.provider_id.clone(),
            PluginManifest {
                plugin_version: PLUGIN_VERSION.to_owned(),
                implementation_id: provider.implementation_id.clone(),
                components: comp_map,
                effects: eff_map,
            },
        );

        if let Some(builtin) = &provider.builtin {
            builtins.insert(provider.provider_id.clone(), builtin.clone());
        } else if !provider.command.is_empty() {
            let mut expanded_command = Vec::with_capacity(provider.command.len());
            for arg in &provider.command {
                expanded_command.push(expand_manifest_dir_token(
                    arg,
                    &provider.provider_id,
                    manifest_dir,
                )?);
            }
            let resolved_cwd = match &provider.cwd {
                Some(raw_cwd) => {
                    let expanded =
                        expand_manifest_dir_token(raw_cwd, &provider.provider_id, manifest_dir)?;
                    let p = Path::new(&expanded);
                    if p.is_absolute() {
                        Some(expanded)
                    } else if let Some(dir) = manifest_dir {
                        Some(dir.join(p).display().to_string())
                    } else {
                        Some(expanded)
                    }
                }
                None => None,
            };
            let mut expanded_env = BTreeMap::new();
            for (key, val) in &provider.env {
                expanded_env.insert(
                    key.clone(),
                    expand_manifest_dir_token(val, &provider.provider_id, manifest_dir)?,
                );
            }
            execs.insert(
                provider.provider_id.clone(),
                SubprocessProviderSpec {
                    command: expanded_command,
                    cwd: resolved_cwd,
                    env: expanded_env,
                    timeout_ms: provider.timeout_ms.unwrap_or(DEFAULT_SUBPROCESS_TIMEOUT_MS),
                },
            );
        }
    }

    let graph = RuntimeCompositionGraph::build(descriptors)?;
    let binding = ExecutionBinding::admit(&graph, &manifests)?;
    Ok(BuiltProviders {
        binding,
        builtins,
        execs,
    })
}

/// Statically lint a parsed [`Manifest`] for `Scope.criterion` payload footguns.
///
/// Inside a `Scope.criterion`, `$input` (`Expression::Input`) is already the scope
/// envelope `{ input, candidate, attempt }`. Passing `candidate: $input` therefore
/// double-nests `candidate.candidate`. This linter detects that pattern across both
/// inline and referenced criterion definitions and returns actionable warning messages
/// recommending `scope_envelope: $input` (or passing `$input` directly).
#[must_use]
pub fn lint_manifest_criteria(manifest: &Manifest) -> Vec<String> {
    let defs: BTreeMap<&str, &ManifestDefinition> = manifest
        .flow
        .definitions
        .iter()
        .map(|d| (d.id.as_str(), d))
        .collect();
    let mut warnings = Vec::new();
    for def in &manifest.flow.definitions {
        lint_steps_for_criteria(&def.body.steps, &defs, &mut warnings);
    }
    warnings
}

/// Parse, desugar, and lint a manifest file for `Scope.criterion` diagnostics.
///
/// # Errors
///
/// Returns a parse or validation error if the manifest file cannot be read or decoded.
pub fn lint_manifest_file(path: &Path) -> ManifestResult<Vec<String>> {
    let raw_value = parse_document_file(path)?;
    let desugared = desugar_manifest_value(raw_value)?;
    let manifest: Manifest = serde_json::from_value(desugared)
        .map_err(|err| ManifestError::Validation(format!("invalid manifest structure: {err}")))?;
    Ok(lint_manifest_criteria(&manifest))
}

fn lint_steps_for_criteria(
    steps: &[ManifestStep],
    defs: &BTreeMap<&str, &ManifestDefinition>,
    warnings: &mut Vec<String>,
) {
    for step in steps {
        if let ManifestOperation::Scope {
            body, criterion, ..
        } = &step.operation
        {
            lint_steps_for_criteria(&body.steps, defs, warnings);
            match criterion {
                Some(ManifestScopeCriterion::Inline { steps: c_steps, .. }) => {
                    lint_criterion_steps(&step.id, c_steps, warnings);
                }
                Some(ManifestScopeCriterion::Reference { definition, .. }) => {
                    if let Some(def) = defs.get(definition.as_str()) {
                        lint_criterion_steps(&step.id, &def.body.steps, warnings);
                    }
                }
                None => {}
            }
        }
    }
}

fn lint_criterion_steps(scope_site: &str, steps: &[ManifestStep], warnings: &mut Vec<String>) {
    for step in steps {
        let input_expr = match &step.operation {
            ManifestOperation::Call { input, .. }
            | ManifestOperation::Invoke { input, .. }
            | ManifestOperation::Effect { input, .. } => Some(input),
            ManifestOperation::Scope { body, .. } => {
                lint_criterion_steps(scope_site, &body.steps, warnings);
                None
            }
            ManifestOperation::Wait { .. } => None,
        };
        if let Some(expr) = input_expr
            && has_double_nested_candidate_input(expr)
        {
            warnings.push(format!(
                "warning: scope {:?} criterion step {:?} passes `candidate: $input`, which \
                 double-nests `candidate.candidate` because `$input` inside a Scope.criterion is \
                 already `{{ input, candidate, attempt }}`; use `scope_envelope: $input` (or pass \
                 `$input` directly) instead",
                scope_site, step.id
            ));
        }
    }
}

fn has_double_nested_candidate_input(expr: &Expression) -> bool {
    match expr {
        Expression::Object { fields } => {
            if matches!(fields.get("candidate"), Some(Expression::Input)) {
                return true;
            }
            fields.values().any(has_double_nested_candidate_input)
        }
        Expression::Array { items } => items.iter().any(has_double_nested_candidate_input),
        Expression::Input | Expression::Binding { .. } | Expression::Literal { .. } => false,
    }
}
