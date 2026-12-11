//! Zero-boilerplate Layer 3 authoring facade and in-process `LocalApp` runner.
//!
//! All types here compile down to the exact same frozen `telic.ir/1` Plan
//! format and `PlanId` as Layer 1 [`FlowBuilder`](crate::FlowBuilder) and
//! Layer 2 [`TypedFlowBuilder`](crate::TypedFlowBuilder), with zero
//! `serde_json::Value` in public signatures.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use telic_core::{
    COMPONENT_OUTPUT_ARTIFACT_KIND, ConvergenceSpec, DispatchPolicy, EffectProfile, Expression,
    MutationKind, Operation, ReconciliationMode, ReconciliationResolution, Region, ScopeCriterion,
    Step, WaitSpec, WorldOutcome,
};
use telic_runtime::{
    EmbeddedRuntime, EngineFailure, EngineFailureCategory, EnginePhase, EngineResult,
    ExecutionBinding, PLUGIN_VERSION, PluginEffect, PluginExpectedFailure, PluginHost,
    PluginManifest, PluginOperation, PluginRequest, PluginResponse, RuntimeResult,
    decode_plugin_request,
};

use crate::typed::{Binding, ComponentKey, EffectKey, TypedFlowBuilder, TypedPlanCandidate};

const MAX_LOCAL_PLUGIN_BYTES: usize = 8 * 1024 * 1024;

/// Observational, eager effect profile preset for read-only external checks.
#[must_use]
pub const fn effect_read_only() -> EffectProfile {
    EffectProfile {
        mutation: MutationKind::Observational,
        dispatch: DispatchPolicy::Eager,
        reconciliation: ReconciliationMode::Queryable,
        keyed_idempotency: true,
        irreversible: false,
    }
}

/// Mutating, scope-commit-gated effect profile preset with keyed idempotency and queryable reconciliation.
#[must_use]
pub const fn effect_on_commit() -> EffectProfile {
    EffectProfile {
        mutation: MutationKind::Mutating,
        dispatch: DispatchPolicy::OnScopeCommit,
        reconciliation: ReconciliationMode::Queryable,
        keyed_idempotency: true,
        irreversible: false,
    }
}

/// Irreversible mutating, scope-commit-gated effect profile preset.
#[must_use]
pub const fn effect_on_commit_irreversible() -> EffectProfile {
    EffectProfile {
        mutation: MutationKind::Mutating,
        dispatch: DispatchPolicy::OnScopeCommit,
        reconciliation: ReconciliationMode::Queryable,
        keyed_idempotency: true,
        irreversible: true,
    }
}

/// Mutating effect profile preset held after scope commit until an explicit caller release / approval.
#[must_use]
pub const fn effect_requires_approval() -> EffectProfile {
    EffectProfile {
        mutation: MutationKind::Mutating,
        dispatch: DispatchPolicy::Explicit,
        reconciliation: ReconciliationMode::Queryable,
        keyed_idempotency: true,
        irreversible: false,
    }
}

/// Lightweight region builder used inside [`SimpleFlow::verified_scope`].
pub struct SimpleRegionBuilder {
    steps: Vec<Step>,
    components: Vec<String>,
    effects: Vec<(String, EffectProfile)>,
}

impl Default for SimpleRegionBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl SimpleRegionBuilder {
    /// Start an empty region builder.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            steps: Vec::new(),
            components: Vec::new(),
            effects: Vec::new(),
        }
    }

    /// Add a repeatable component call step.
    #[must_use]
    pub fn call(
        mut self,
        site_id: impl Into<String>,
        component_id: impl Into<String>,
        input: Expression,
        bind: impl Into<String>,
    ) -> Self {
        let comp = component_id.into();
        self.components.push(comp.clone());
        self.steps.push(Step {
            id: site_id.into(),
            operation: Operation::Call {
                component: comp,
                input,
                bind: Some(bind.into()),
            },
        });
        self
    }

    /// Stage an external effect inside this region.
    #[must_use]
    pub fn effect(
        mut self,
        site_id: impl Into<String>,
        effect_id: impl Into<String>,
        profile: EffectProfile,
        input: Expression,
        occurrence: impl Into<String>,
    ) -> Self {
        let eff = effect_id.into();
        self.effects.push((eff.clone(), profile));
        self.steps.push(Step {
            id: site_id.into(),
            operation: Operation::Effect {
                effect: eff,
                input,
                occurrence: occurrence.into(),
                bind: None,
            },
        });
        self
    }

    /// Finalize this region with its result expression.
    #[must_use]
    pub fn result(self, expr: Expression) -> (Region, Vec<String>, Vec<(String, EffectProfile)>) {
        (
            Region {
                steps: self.steps,
                result: expr,
            },
            self.components,
            self.effects,
        )
    }
}

/// Zero-boilerplate Layer 3 Flow builder compiling to byte-identical `telic.ir/1`.
pub struct SimpleFlow<In, Out> {
    builder: Option<TypedFlowBuilder<In, Out>>,
    declared_components: BTreeSet<String>,
    declared_effects: BTreeSet<String>,
}

impl<In, Out> SimpleFlow<In, Out> {
    /// Start a new `SimpleFlow` with default open object schemas (`{"type": "object"}`).
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            builder: Some(TypedFlowBuilder::new(
                name,
                json!({ "type": "object" }),
                json!({ "type": "object" }),
            )),
            declared_components: BTreeSet::new(),
            declared_effects: BTreeSet::new(),
        }
    }

    /// Reference the Flow's input expression.
    #[must_use]
    pub fn input(&self) -> Expression {
        Expression::Input
    }

    /// Declare (if not yet declared) and call a repeatable component operation.
    ///
    /// # Panics
    /// Panics if called after the builder has been consumed.
    pub fn call<CIn, COut>(
        &mut self,
        site_id: impl Into<String>,
        component_id: impl Into<String>,
        input: Expression,
        bind: impl Into<String>,
    ) -> Binding<COut> {
        let comp_id = component_id.into();
        let bind_name = bind.into();
        let key = ComponentKey::<CIn, COut>::new(
            comp_id.clone(),
            json!({ "type": "object" }),
            json!({ "type": "object" }),
            COMPONENT_OUTPUT_ARTIFACT_KIND,
            BTreeMap::new(),
        );
        let mut builder = self
            .builder
            .take()
            .expect("SimpleFlow builder must be present before finish");
        if self.declared_components.insert(comp_id) {
            builder = builder.declare_component(&key);
        }
        let (builder, binding) = builder.call_component(site_id, &key, input, bind_name);
        self.builder = Some(builder);
        binding
    }

    /// Declare (if not yet declared) and stage an external effect with an explicit policy or preset.
    ///
    /// # Panics
    /// Panics if called after the builder has been consumed.
    pub fn effect<EIn, EOut>(
        &mut self,
        site_id: impl Into<String>,
        effect_id: impl Into<String>,
        profile: EffectProfile,
        input: Expression,
        occurrence: impl Into<String>,
    ) {
        let eff_id = effect_id.into();
        let key = EffectKey::<EIn, EOut>::new(
            eff_id.clone(),
            json!({ "type": "object" }),
            json!({ "type": "object" }),
            profile,
            BTreeMap::new(),
        );
        let mut builder = self
            .builder
            .take()
            .expect("SimpleFlow builder must be present before finish");
        if self.declared_effects.insert(eff_id) {
            builder = builder.declare_effect(&key);
        }
        let (builder, _) = builder.propose_effect(site_id, &key, input, occurrence, None);
        self.builder = Some(builder);
    }

    /// Suspend durably on a signal, timer, or typed input wait.
    ///
    /// # Panics
    /// Panics if called after the builder has been consumed.
    pub fn wait(&mut self, site_id: impl Into<String>, wait: WaitSpec, bind: Option<String>) {
        let builder = self
            .builder
            .take()
            .expect("SimpleFlow builder must be present before finish");
        self.builder = Some(builder.wait(site_id, wait, bind));
    }

    /// Declare a criterion-guarded, bounded-convergence Scope.
    ///
    /// Mutating `on_scope_commit` effects staged inside `body` are held until `criterion`
    /// returns `Satisfied`; failed attempts abort with 0 released mutations.
    ///
    /// # Panics
    /// Panics if called after the builder has been consumed.
    #[allow(clippy::too_many_arguments)]
    pub fn verified_scope<SOut, FBody, FCrit>(
        &mut self,
        site_id: impl Into<String>,
        max_attempts: Option<u32>,
        context_bind: Option<String>,
        independent_binding: bool,
        body_fn: FBody,
        criterion_fn: FCrit,
        bind: impl Into<String>,
    ) -> Binding<SOut>
    where
        FBody: FnOnce(SimpleRegionBuilder) -> (Region, Vec<String>, Vec<(String, EffectProfile)>),
        FCrit: FnOnce(SimpleRegionBuilder) -> (Region, Vec<String>, Vec<(String, EffectProfile)>),
    {
        let site = site_id.into();
        let bind_name = bind.into();
        let (body_region, body_comps, body_effs) = body_fn(SimpleRegionBuilder::new());
        let (crit_region, crit_comps, crit_effs) = criterion_fn(SimpleRegionBuilder::new());

        let mut builder = self
            .builder
            .take()
            .expect("SimpleFlow builder must be present before finish");

        for comp_id in body_comps.into_iter().chain(crit_comps) {
            if self.declared_components.insert(comp_id.clone()) {
                let key = ComponentKey::<(), ()>::new(
                    comp_id,
                    json!({ "type": "object" }),
                    json!({ "type": "object" }),
                    COMPONENT_OUTPUT_ARTIFACT_KIND,
                    BTreeMap::new(),
                );
                builder = builder.declare_component(&key);
            }
        }
        for (eff_id, profile) in body_effs.into_iter().chain(crit_effs) {
            if self.declared_effects.insert(eff_id.clone()) {
                let key = EffectKey::<(), ()>::new(
                    eff_id,
                    json!({ "type": "object" }),
                    json!({ "type": "object" }),
                    profile,
                    BTreeMap::new(),
                );
                builder = builder.declare_effect(&key);
            }
        }

        let criterion_def_id = format!("{site}.criterion");
        builder = builder.definition(
            criterion_def_id.clone(),
            json!({ "type": "object" }),
            json!({ "type": "object" }),
            crit_region,
        );
        let criterion = ScopeCriterion {
            definition: criterion_def_id,
            independent_binding,
        };
        builder = if let Some(attempts) = max_attempts {
            builder.scope_with_convergence(
                site,
                body_region,
                ConvergenceSpec {
                    max_attempts: attempts,
                    context_bind,
                },
                criterion,
                bind_name.clone(),
            )
        } else {
            builder.scope_with_criterion(site, body_region, criterion, bind_name.clone())
        };
        self.builder = Some(builder);
        Binding::new(bind_name)
    }

    /// Finish the Flow returning a typed binding.
    ///
    /// # Panics
    /// Panics if called after the builder has been consumed.
    #[must_use]
    pub fn finish_binding(mut self, binding: &Binding<Out>) -> TypedPlanCandidate<In, Out> {
        self.builder
            .take()
            .expect("SimpleFlow builder must be present before finish")
            .finish(binding.expr())
    }

    /// Finish the Flow returning an arbitrary expression.
    ///
    /// # Panics
    /// Panics if called after the builder has been consumed.
    #[must_use]
    pub fn finish(mut self, result: Expression) -> TypedPlanCandidate<In, Out> {
        self.builder
            .take()
            .expect("SimpleFlow builder must be present before finish")
            .finish(result)
    }
}

/// Outcome returned by a local Rust effect `execute` handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimpleEffectOutcome<Out> {
    /// The external effect was applied and produced `Out`.
    Applied(Out),
    /// The external effect was confirmed not applied.
    NotApplied,
    /// The external effect outcome is ambiguous and must be reconciled.
    Unknown,
}

/// Resolution returned by a local Rust effect `reconcile` handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimpleReconcileOutcome<Out> {
    /// Reconciliation confirmed the original intent was applied with `Out`.
    ResolvedApplied(Out),
    /// Reconciliation confirmed the original intent was not applied.
    ResolvedNotApplied,
    /// Reconciliation could not yet determine the outcome.
    StillUnknown,
}

type BoxedComponentFn =
    Box<dyn FnMut(serde_json::Value) -> Result<serde_json::Value, String> + Send>;
type BoxedEffectDispatchFn = Box<
    dyn FnMut(serde_json::Value, &str) -> Result<(WorldOutcome, Option<serde_json::Value>), String>
        + Send,
>;
type BoxedEffectReconcileFn = Box<
    dyn FnMut(
            serde_json::Value,
            &str,
        ) -> Result<(ReconciliationResolution, Option<serde_json::Value>), String>
        + Send,
>;

struct LocalEffectEntry {
    execute: BoxedEffectDispatchFn,
    reconcile: BoxedEffectReconcileFn,
}

/// In-process Rust handler runner executing flows directly on [`EmbeddedRuntime`] or over stdio `telic.plugin/1`.
pub struct LocalApp {
    implementation_id: String,
    components: BTreeMap<String, BoxedComponentFn>,
    effects: BTreeMap<String, LocalEffectEntry>,
}

impl Default for LocalApp {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalApp {
    /// Create a new `LocalApp` with a default implementation identifier.
    #[must_use]
    pub fn new() -> Self {
        Self {
            implementation_id: "telic-rust-local-app@1".to_owned(),
            components: BTreeMap::new(),
            effects: BTreeMap::new(),
        }
    }

    /// Override the plugin implementation identifier.
    #[must_use]
    pub fn with_implementation_id(mut self, implementation_id: impl Into<String>) -> Self {
        self.implementation_id = implementation_id.into();
        self
    }

    /// Register a typed component handler closure.
    #[must_use]
    pub fn component<CIn, COut, F>(mut self, id: impl Into<String>, mut handler: F) -> Self
    where
        CIn: DeserializeOwned + 'static,
        COut: Serialize + 'static,
        F: FnMut(CIn) -> Result<COut, String> + Send + 'static,
    {
        self.components.insert(
            id.into(),
            Box::new(move |raw| {
                let typed_in: CIn =
                    serde_json::from_value(raw).map_err(|err| format!("input decode: {err}"))?;
                let typed_out = handler(typed_in)?;
                serde_json::to_value(typed_out).map_err(|err| format!("output encode: {err}"))
            }),
        );
        self
    }

    /// Register a typed effect handler with explicit dispatch and reconciliation closures.
    #[must_use]
    pub fn effect<EIn, EOut, FExec, FRec>(
        mut self,
        id: impl Into<String>,
        mut execute: FExec,
        mut reconcile: FRec,
    ) -> Self
    where
        EIn: DeserializeOwned + 'static,
        EOut: Serialize + 'static,
        FExec: FnMut(EIn, &str) -> Result<SimpleEffectOutcome<EOut>, String> + Send + 'static,
        FRec: FnMut(EIn, &str) -> Result<SimpleReconcileOutcome<EOut>, String> + Send + 'static,
    {
        let exec_boxed: BoxedEffectDispatchFn = Box::new(move |raw, intent_id| {
            let typed_in: EIn =
                serde_json::from_value(raw).map_err(|err| format!("input decode: {err}"))?;
            match execute(typed_in, intent_id)? {
                SimpleEffectOutcome::Applied(out) => {
                    let encoded =
                        serde_json::to_value(out).map_err(|err| format!("output encode: {err}"))?;
                    Ok((WorldOutcome::Applied, Some(encoded)))
                }
                SimpleEffectOutcome::NotApplied => Ok((WorldOutcome::NotApplied, None)),
                SimpleEffectOutcome::Unknown => Ok((WorldOutcome::Unknown, None)),
            }
        });
        let rec_boxed: BoxedEffectReconcileFn = Box::new(move |raw, intent_id| {
            let typed_in: EIn =
                serde_json::from_value(raw).map_err(|err| format!("input decode: {err}"))?;
            match reconcile(typed_in, intent_id)? {
                SimpleReconcileOutcome::ResolvedApplied(out) => {
                    let encoded =
                        serde_json::to_value(out).map_err(|err| format!("output encode: {err}"))?;
                    Ok((ReconciliationResolution::ResolvedApplied, Some(encoded)))
                }
                SimpleReconcileOutcome::ResolvedNotApplied => {
                    Ok((ReconciliationResolution::ResolvedNotApplied, None))
                }
                SimpleReconcileOutcome::StillUnknown => {
                    Ok((ReconciliationResolution::StillUnknown, None))
                }
            }
        });
        self.effects.insert(
            id.into(),
            LocalEffectEntry {
                execute: exec_boxed,
                reconcile: rec_boxed,
            },
        );
        self
    }

    /// Seal and execute a typed Flow directly in-process via [`EmbeddedRuntime`].
    ///
    /// # Errors
    /// Returns [`EngineFailure`] if sealing, execution, or output decoding fails.
    pub fn run<In, Out>(
        mut self,
        flow: &TypedPlanCandidate<In, Out>,
        input: &In,
        run_id: &str,
    ) -> EngineResult<Out>
    where
        In: Serialize,
        Out: DeserializeOwned,
    {
        let manifest = self.describe().map_err(|err| {
            EngineFailure::new(
                EngineFailureCategory::PluginDefect,
                EnginePhase::ExecutePlan,
                "local_app_describe_failed",
                err.to_string(),
            )
        })?;
        let rev = format!(
            "sha256:{}",
            telic_core::sha256_bytes(self.implementation_id.as_bytes())
        );
        let binding = ExecutionBinding::for_local_process(&manifest, rev).map_err(|err| {
            EngineFailure::new(
                EngineFailureCategory::Validation,
                EnginePhase::ExecutePlan,
                "local_app_binding_failed",
                err.to_string(),
            )
        })?;
        let mut runtime = EmbeddedRuntime::new(self, binding).map_err(|err| {
            EngineFailure::new(
                EngineFailureCategory::Validation,
                EnginePhase::ExecutePlan,
                "local_app_runtime_failed",
                err.to_string(),
            )
        })?;
        let sealed = runtime.seal(flow.candidate().clone()).map_err(|err| {
            EngineFailure::new(
                EngineFailureCategory::Validation,
                EnginePhase::SealPlan,
                "local_app_seal_failed",
                err.to_string(),
            )
        })?;
        let encoded_input = serde_json::to_value(input).map_err(|err| {
            EngineFailure::new(
                EngineFailureCategory::Validation,
                EnginePhase::ValidateRequest,
                "local_app_input_encode_failed",
                err.to_string(),
            )
        })?;
        let outcome = runtime
            .execute(sealed, &encoded_input, run_id)
            .map_err(|err| {
                EngineFailure::new(
                    EngineFailureCategory::PluginDefect,
                    EnginePhase::ExecutePlan,
                    "local_app_execute_failed",
                    err.to_string(),
                )
            })?;
        let completed = outcome.into_completed().map_err(|err| {
            EngineFailure::new(
                EngineFailureCategory::PluginDefect,
                EnginePhase::ExecutePlan,
                "local_app_incomplete",
                err.to_string(),
            )
        })?;
        serde_json::from_value(completed.value).map_err(|err| {
            EngineFailure::new(
                EngineFailureCategory::ContractViolation,
                EnginePhase::ExecutePlan,
                "local_app_output_decode_failed",
                err.to_string(),
            )
        })
    }

    /// Serve a single `telic.plugin/1` request from stdin and write the JSON response to stdout.
    ///
    /// # Errors
    /// Returns an I/O or protocol decoding error on malformed input.
    pub fn serve_stdio(&mut self) -> Result<(), String> {
        let mut bytes = Vec::new();
        io::stdin()
            .take((MAX_LOCAL_PLUGIN_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|err| err.to_string())?;
        if bytes.len() > MAX_LOCAL_PLUGIN_BYTES {
            return Err("plugin request exceeds 8 MiB limit".to_owned());
        }
        let request = decode_plugin_request(&bytes).map_err(|err| err.to_string())?;
        let response = self.invoke(request).map_err(|err| err.to_string())?;
        let encoded = serde_json::to_string(&response).map_err(|err| err.to_string())?;
        println!("{encoded}");
        Ok(())
    }
}

impl PluginHost for LocalApp {
    #[allow(clippy::too_many_lines)]
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        match request {
            PluginRequest::Describe => Ok(PluginResponse::Manifest {
                manifest: PluginManifest {
                    plugin_version: PLUGIN_VERSION.to_owned(),
                    implementation_id: self.implementation_id.clone(),
                    components: self
                        .components
                        .keys()
                        .map(|id| {
                            (
                                id.clone(),
                                PluginOperation {
                                    implementation_revision: "1".to_owned(),
                                },
                            )
                        })
                        .collect(),
                    effects: self
                        .effects
                        .keys()
                        .map(|id| {
                            (
                                id.clone(),
                                PluginEffect {
                                    implementation_revision: "1".to_owned(),
                                    can_reconcile: true,
                                },
                            )
                        })
                        .collect(),
                },
            }),
            PluginRequest::Call { component, input } => {
                let Some(handler) = self.components.get_mut(&component) else {
                    return Ok(PluginResponse::Defect {
                        code: "unknown_component".to_owned(),
                        message: format!("no local handler registered for component {component}"),
                    });
                };
                match handler(input) {
                    Ok(value) => Ok(PluginResponse::CallResult { value }),
                    Err(message) => Ok(PluginResponse::ExpectedFailure {
                        error: PluginExpectedFailure {
                            code: "component_error".to_owned(),
                            message,
                        },
                    }),
                }
            }
            PluginRequest::PrepareEffect { operation, .. } => {
                if self.effects.contains_key(&operation) {
                    Ok(PluginResponse::Prepared)
                } else {
                    Ok(PluginResponse::Defect {
                        code: "unknown_effect".to_owned(),
                        message: format!("no local handler registered for effect {operation}"),
                    })
                }
            }
            PluginRequest::DispatchEffect {
                operation,
                intent_id,
                attempt,
                input,
            } => {
                let Some(entry) = self.effects.get_mut(&operation) else {
                    return Ok(PluginResponse::Defect {
                        code: "unknown_effect".to_owned(),
                        message: format!("no local handler registered for effect {operation}"),
                    });
                };
                match (entry.execute)(input, &intent_id) {
                    Ok((outcome, value)) => Ok(PluginResponse::EffectResult {
                        attempt,
                        outcome,
                        value,
                    }),
                    Err(message) => Ok(PluginResponse::Defect {
                        code: "effect_handler_error".to_owned(),
                        message,
                    }),
                }
            }
            PluginRequest::ReconcileEffect {
                operation,
                intent_id,
                attempt,
                input,
                ..
            } => {
                let Some(entry) = self.effects.get_mut(&operation) else {
                    return Ok(PluginResponse::Defect {
                        code: "unknown_effect".to_owned(),
                        message: format!("no local handler registered for effect {operation}"),
                    });
                };
                match (entry.reconcile)(input, &intent_id) {
                    Ok((resolution, value)) => Ok(PluginResponse::ReconciliationResult {
                        attempt,
                        resolution,
                        value,
                    }),
                    Err(message) => Ok(PluginResponse::Defect {
                        code: "reconcile_handler_error".to_owned(),
                        message,
                    }),
                }
            }
        }
    }
}
