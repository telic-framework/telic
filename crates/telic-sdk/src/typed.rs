//! Optional Layer 2 compile-time typed authoring, execution, and decoding helpers.
//!
//! All types in this module are zero-protocol-change facades over the frozen
//! `telic.ir/1` and `telic.engine/1` contracts. A [`TypedFlowBuilder`] emits
//! byte-identical [`PlanCandidate`] JSON and seals to the exact same `PlanId`
//! as [`FlowBuilder`].

use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use telic_core::{
    ArtifactRecord, ArtifactRef, ConvergenceSpec, EffectProfile, Expression, PlanCandidate, Region,
    RunFailure, ScopeCriterion, SealedPlan, WaitSpec,
};
use telic_durable::{
    CancellationReceipt, DurableBoundary, EffectResolutionCommand, EffectResolutionReceipt,
};
use telic_durable_protocol::{ExecutionClaimRequest, WaitActivationReceipt};
use telic_runtime::{
    EffectReconciliationBoundary, EffectReleaseBoundary, EngineContractSide, EngineFailure,
    EngineFailureCategory, EnginePhase, EnginePluginTarget, EngineResult, EngineRetryDisposition,
    ExecutionOutcome, ExecutionResult, SuspensionBoundary,
};

use crate::{DurableEngine, Engine, FlowBuilder};

#[cfg(feature = "schemars")]
const MAX_SAFE_JSON_INTEGER: i64 = 9_007_199_254_740_991;
#[cfg(feature = "schemars")]
const MIN_SAFE_JSON_INTEGER: i64 = -9_007_199_254_740_991;

/// Encoder converting one concrete Rust type into strict JSON.
pub trait TypedEncoder<T> {
    /// Encode a concrete value into strict JSON.
    ///
    /// # Errors
    /// Returns a human-readable message if the value cannot be encoded into strict JSON.
    fn encode(&self, value: &T) -> Result<Value, String>;
}

/// Decoder converting strict JSON into one concrete Rust type.
pub trait TypedDecoder<T> {
    /// Decode a strict JSON payload into the concrete target type.
    ///
    /// # Errors
    /// Returns a human-readable message if the payload does not match `T`.
    fn decode(&self, value: &Value) -> Result<T, String>;
}

/// Bidirectional codec converting one concrete Rust type across the strict JSON payload boundary.
pub trait TypedCodec<T>: TypedEncoder<T> + TypedDecoder<T> {}

impl<T, C: TypedEncoder<T> + TypedDecoder<T>> TypedCodec<T> for C {}

/// Default strict-JSON [`TypedCodec`] backed by `serde`.
#[derive(Debug, Default, Clone, Copy)]
pub struct JsonCodec;

impl<T: Serialize> TypedEncoder<T> for JsonCodec {
    fn encode(&self, value: &T) -> Result<Value, String> {
        let encoded = serde_json::to_vec(value).map_err(|error| error.to_string())?;
        telic_core::decode_json(&encoded).map_err(|error| error.to_string())
    }
}

impl<T: DeserializeOwned> TypedDecoder<T> for JsonCodec {
    fn decode(&self, value: &Value) -> Result<T, String> {
        let encoded = serde_json::to_vec(value).map_err(|error| error.to_string())?;
        let strict = telic_core::decode_json(&encoded).map_err(|error| error.to_string())?;
        serde_json::from_value(strict).map_err(|error| error.to_string())
    }
}

/// Compile-time typed handle for one local Flow binding name.
#[derive(Debug)]
pub struct Binding<T> {
    name: String,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Binding<T> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            _marker: PhantomData,
        }
    }
}

impl<T> PartialEq for Binding<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<T> Eq for Binding<T> {}

impl<T> Binding<T> {
    /// Construct a typed binding handle for `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            _marker: PhantomData,
        }
    }

    /// Return the underlying wire binding identifier.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Return a frozen `telic.ir/1` binding [`Expression`] referencing this binding.
    pub fn expr(&self) -> Expression {
        Expression::Binding {
            name: self.name.clone(),
        }
    }
}

/// Compile-time typed handle for one declared abstract component contract.
#[derive(Debug)]
pub struct ComponentKey<In, Out> {
    id: String,
    input_schema: Value,
    output_schema: Value,
    output_artifact_kind: String,
    requirements: BTreeMap<String, String>,
    _marker: PhantomData<fn(In) -> Out>,
}

impl<In, Out> Clone for ComponentKey<In, Out> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            input_schema: self.input_schema.clone(),
            output_schema: self.output_schema.clone(),
            output_artifact_kind: self.output_artifact_kind.clone(),
            requirements: self.requirements.clone(),
            _marker: PhantomData,
        }
    }
}

impl<In, Out> ComponentKey<In, Out> {
    /// Declare a typed component handle with explicit Draft 2020-12 schemas and required output Artifact kind.
    pub fn new(
        id: impl Into<String>,
        input_schema: Value,
        output_schema: Value,
        output_artifact_kind: impl Into<String>,
        requirements: BTreeMap<String, String>,
    ) -> Self {
        Self {
            id: id.into(),
            input_schema,
            output_schema,
            output_artifact_kind: output_artifact_kind.into(),
            requirements,
            _marker: PhantomData,
        }
    }

    /// Declare a typed component handle whose Draft 2020-12 schemas are derived via `schemars`.
    ///
    /// # Errors
    /// Returns a validation [`EngineFailure`] if derived schemas contain forbidden external references
    /// or cannot be normalized into strict Draft 2020-12 JSON.
    #[cfg(feature = "schemars")]
    pub fn derived(
        id: impl Into<String>,
        output_artifact_kind: impl Into<String>,
        requirements: BTreeMap<String, String>,
    ) -> EngineResult<Self>
    where
        In: schemars::JsonSchema,
        Out: schemars::JsonSchema,
    {
        Ok(Self::new(
            id,
            schema_for_type::<In>()?,
            schema_for_type::<Out>()?,
            output_artifact_kind,
            requirements,
        ))
    }

    /// Return the component contract identifier.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Return the declared input JSON Schema.
    pub fn input_schema(&self) -> &Value {
        &self.input_schema
    }

    /// Return the declared output JSON Schema.
    pub fn output_schema(&self) -> &Value {
        &self.output_schema
    }

    /// Return the required output Artifact kind.
    pub fn output_artifact_kind(&self) -> &str {
        &self.output_artifact_kind
    }

    /// Return the declared capability requirements.
    pub fn requirements(&self) -> &BTreeMap<String, String> {
        &self.requirements
    }
}

/// Compile-time typed handle for one declared abstract Effect contract.
#[derive(Debug)]
pub struct EffectKey<In, Out> {
    id: String,
    input_schema: Value,
    output_schema: Value,
    profile: EffectProfile,
    requirements: BTreeMap<String, String>,
    _marker: PhantomData<fn(In) -> Out>,
}

impl<In, Out> Clone for EffectKey<In, Out> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            input_schema: self.input_schema.clone(),
            output_schema: self.output_schema.clone(),
            profile: self.profile.clone(),
            requirements: self.requirements.clone(),
            _marker: PhantomData,
        }
    }
}

impl<In, Out> EffectKey<In, Out> {
    /// Declare a typed Effect handle with explicit Draft 2020-12 schemas and [`EffectProfile`].
    pub fn new(
        id: impl Into<String>,
        input_schema: Value,
        output_schema: Value,
        profile: EffectProfile,
        requirements: BTreeMap<String, String>,
    ) -> Self {
        Self {
            id: id.into(),
            input_schema,
            output_schema,
            profile,
            requirements,
            _marker: PhantomData,
        }
    }

    /// Declare a typed Effect handle whose Draft 2020-12 schemas are derived via `schemars`.
    ///
    /// # Errors
    /// Returns a validation [`EngineFailure`] if derived schemas cannot be normalized strictly.
    #[cfg(feature = "schemars")]
    pub fn derived(
        id: impl Into<String>,
        profile: EffectProfile,
        requirements: BTreeMap<String, String>,
    ) -> EngineResult<Self>
    where
        In: schemars::JsonSchema,
        Out: schemars::JsonSchema,
    {
        Ok(Self::new(
            id,
            schema_for_type::<In>()?,
            schema_for_type::<Out>()?,
            profile,
            requirements,
        ))
    }

    /// Return the Effect contract identifier.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Return the declared input JSON Schema.
    pub fn input_schema(&self) -> &Value {
        &self.input_schema
    }

    /// Return the declared output JSON Schema.
    pub fn output_schema(&self) -> &Value {
        &self.output_schema
    }

    /// Return the declared [`EffectProfile`].
    pub fn profile(&self) -> &EffectProfile {
        &self.profile
    }

    /// Return the declared capability requirements.
    pub fn requirements(&self) -> &BTreeMap<String, String> {
        &self.requirements
    }
}

/// Unsealed [`PlanCandidate`] paired with zero-cost compile-time `In` and `Out` types.
#[derive(Debug)]
pub struct TypedPlanCandidate<In, Out> {
    candidate: PlanCandidate,
    _marker: PhantomData<fn(In) -> Out>,
}

impl<In, Out> Clone for TypedPlanCandidate<In, Out> {
    fn clone(&self) -> Self {
        Self {
            candidate: self.candidate.clone(),
            _marker: PhantomData,
        }
    }
}

impl<In, Out> TypedPlanCandidate<In, Out> {
    /// Wrap an existing [`PlanCandidate`] with compile-time `In` and `Out` markers.
    pub fn new(candidate: PlanCandidate) -> Self {
        Self {
            candidate,
            _marker: PhantomData,
        }
    }

    /// Borrow the underlying [`PlanCandidate`].
    pub fn candidate(&self) -> &PlanCandidate {
        &self.candidate
    }

    /// Consume this wrapper and return the underlying [`PlanCandidate`].
    pub fn into_inner(self) -> PlanCandidate {
        self.candidate
    }
}

/// Rust-sealed [`SealedPlan`] paired with zero-cost compile-time `In` and `Out` types.
#[derive(Debug)]
pub struct TypedPlan<In, Out> {
    plan: SealedPlan,
    _marker: PhantomData<fn(In) -> Out>,
}

impl<In, Out> Clone for TypedPlan<In, Out> {
    fn clone(&self) -> Self {
        Self {
            plan: self.plan.clone(),
            _marker: PhantomData,
        }
    }
}

impl<In, Out> TypedPlan<In, Out> {
    /// Wrap an already Rust-sealed [`SealedPlan`] with compile-time `In` and `Out` markers.
    pub fn new(plan: SealedPlan) -> Self {
        Self {
            plan,
            _marker: PhantomData,
        }
    }

    /// Return the Rust-sealed content-addressed Plan identity.
    pub fn plan_id(&self) -> &str {
        &self.plan.plan_id
    }

    /// Borrow the underlying [`SealedPlan`].
    pub fn plan(&self) -> &SealedPlan {
        &self.plan
    }

    /// Consume this wrapper and return the underlying [`SealedPlan`].
    pub fn into_inner(self) -> SealedPlan {
        self.plan
    }
}

/// Thin zero-cost compile-time typed wrapper over [`FlowBuilder`].
#[must_use]
pub struct TypedFlowBuilder<In, Out> {
    builder: FlowBuilder,
    _marker: PhantomData<fn(In) -> Out>,
}

impl<In, Out> TypedFlowBuilder<In, Out> {
    /// Start a typed Flow with explicit Draft 2020-12 input and output schemas.
    pub fn new(name: impl Into<String>, input_schema: Value, output_schema: Value) -> Self {
        Self {
            builder: FlowBuilder::new(name, input_schema, output_schema),
            _marker: PhantomData,
        }
    }

    /// Start a typed Flow whose Draft 2020-12 schemas are derived from `In` and `Out` via `schemars`.
    ///
    /// For cross-language Plans that must share one exact `PlanId` across Rust, Go, TypeScript, and
    /// Python, prefer explicit frozen JSON Schemas via [`TypedFlowBuilder::new`].
    ///
    /// # Errors
    /// Returns a validation [`EngineFailure`] if derived schemas cannot be normalized strictly.
    #[cfg(feature = "schemars")]
    pub fn derived(name: impl Into<String>) -> EngineResult<Self>
    where
        In: schemars::JsonSchema,
        Out: schemars::JsonSchema,
    {
        Ok(Self::new(
            name,
            schema_for_type::<In>()?,
            schema_for_type::<Out>()?,
        ))
    }

    /// Declare an abstract component contract explicitly.
    pub fn component(
        mut self,
        id: impl Into<String>,
        input_schema: Value,
        output_schema: Value,
        output_artifact_kind: impl Into<String>,
        requirements: BTreeMap<String, String>,
    ) -> Self {
        self.builder = self.builder.component(
            id,
            input_schema,
            output_schema,
            output_artifact_kind,
            requirements,
        );
        self
    }

    /// Register a typed [`ComponentKey`] contract on this Flow.
    pub fn declare_component<CIn, COut>(mut self, key: &ComponentKey<CIn, COut>) -> Self {
        self.builder = self.builder.component(
            key.id.clone(),
            key.input_schema.clone(),
            key.output_schema.clone(),
            key.output_artifact_kind.clone(),
            key.requirements.clone(),
        );
        self
    }

    /// Declare an abstract Effect contract explicitly.
    pub fn effect_contract(
        mut self,
        id: impl Into<String>,
        input_schema: Value,
        output_schema: Value,
        profile: EffectProfile,
        requirements: BTreeMap<String, String>,
    ) -> Self {
        self.builder =
            self.builder
                .effect_contract(id, input_schema, output_schema, profile, requirements);
        self
    }

    /// Register a typed [`EffectKey`] contract on this Flow.
    pub fn declare_effect<EIn, EOut>(mut self, key: &EffectKey<EIn, EOut>) -> Self {
        self.builder = self.builder.effect_contract(
            key.id.clone(),
            key.input_schema.clone(),
            key.output_schema.clone(),
            key.profile.clone(),
            key.requirements.clone(),
        );
        self
    }

    /// Add one reusable definition to the same immutable Plan.
    pub fn definition(
        mut self,
        id: impl Into<String>,
        input_schema: Value,
        output_schema: Value,
        body: Region,
    ) -> Self {
        self.builder = self
            .builder
            .definition(id, input_schema, output_schema, body);
        self
    }

    /// Append a component call.
    pub fn call(
        mut self,
        site: impl Into<String>,
        component: impl Into<String>,
        input: Expression,
        bind: impl Into<String>,
    ) -> Self {
        self.builder = self.builder.call(site, component, input, bind);
        self
    }

    /// Append a call to a typed [`ComponentKey`] and return its typed [`Binding`] handle.
    pub fn call_component<CIn, COut>(
        mut self,
        site: impl Into<String>,
        component: &ComponentKey<CIn, COut>,
        input: Expression,
        bind: impl Into<String>,
    ) -> (Self, Binding<COut>) {
        let bind_name = bind.into();
        self.builder = self
            .builder
            .call(site, component.id.clone(), input, bind_name.clone());
        (self, Binding::new(bind_name))
    }

    /// Append one reusable definition invocation.
    pub fn invoke(
        mut self,
        site: impl Into<String>,
        definition: impl Into<String>,
        input: Expression,
        bind: impl Into<String>,
    ) -> Self {
        self.builder = self.builder.invoke(site, definition, input, bind);
        self
    }

    /// Append an external Effect proposal.
    pub fn effect(
        mut self,
        site: impl Into<String>,
        effect: impl Into<String>,
        input: Expression,
        occurrence: impl Into<String>,
        bind: Option<String>,
    ) -> Self {
        self.builder = self.builder.effect(site, effect, input, occurrence, bind);
        self
    }

    /// Append an Effect proposal for a typed [`EffectKey`] and return its optional typed [`Binding`].
    pub fn propose_effect<EIn, EOut>(
        mut self,
        site: impl Into<String>,
        effect: &EffectKey<EIn, EOut>,
        input: Expression,
        occurrence: impl Into<String>,
        bind: Option<String>,
    ) -> (Self, Option<Binding<EOut>>) {
        let handle = bind.as_ref().map(Binding::new);
        self.builder = self
            .builder
            .effect(site, effect.id.clone(), input, occurrence, bind);
        (self, handle)
    }

    /// Append a durable suspension wait boundary.
    pub fn wait(mut self, site: impl Into<String>, wait: WaitSpec, bind: Option<String>) -> Self {
        self.builder = self.builder.wait(site, wait, bind);
        self
    }

    /// Append a nested auto-commit scope.
    pub fn scope(mut self, site: impl Into<String>, body: Region, bind: impl Into<String>) -> Self {
        self.builder = self.builder.scope(site, body, bind);
        self
    }

    /// Append a criterion-guarded nested scope.
    pub fn scope_with_criterion(
        mut self,
        site: impl Into<String>,
        body: Region,
        criterion: ScopeCriterion,
        bind: impl Into<String>,
    ) -> Self {
        self.builder = self
            .builder
            .scope_with_criterion(site, body, criterion, bind);
        self
    }

    /// Append a bounded-convergence criterion-guarded nested scope.
    pub fn scope_with_convergence(
        mut self,
        site: impl Into<String>,
        body: Region,
        convergence: ConvergenceSpec,
        criterion: ScopeCriterion,
        bind: impl Into<String>,
    ) -> Self {
        self.builder =
            self.builder
                .scope_with_convergence(site, body, convergence, criterion, bind);
        self
    }

    /// Consume the typed builder and return the underlying [`FlowBuilder`].
    pub fn into_inner(self) -> FlowBuilder {
        self.builder
    }

    /// Finish the Flow with one explicit result expression.
    pub fn finish(self, result: Expression) -> TypedPlanCandidate<In, Out> {
        TypedPlanCandidate::new(self.builder.finish(result))
    }
}

/// Completed execution result decoded into `Out`.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedExecutionResult<Out> {
    /// Owning Run identity.
    pub run_id: String,
    /// Sealed Plan identity.
    pub plan_id: String,
    /// Typed decoded output value.
    pub value: Out,
    /// Exact raw JSON value returned by the Engine.
    pub raw_value: Value,
    /// Canonical projection digest.
    pub projection_digest: String,
    /// Closed precondition token.
    pub precondition_token: String,
    /// Strictly ordered Effect intent identities.
    pub effects: Vec<String>,
}

/// Closed Embedded execution outcome with decoded `Out` payload on completion.
#[derive(Debug, Clone, PartialEq)]
pub enum TypedExecutionOutcome<Out> {
    /// Execution completed with a decoded `Out` value.
    Completed(TypedExecutionResult<Out>),
    /// Execution suspended at a durable wait boundary.
    Suspended(SuspensionBoundary),
    /// Explicit Effects require caller release after scope commit.
    ReleaseRequired(EffectReleaseBoundary),
    /// One ambiguous Effect requires reconciliation.
    ReconciliationRequired(EffectReconciliationBoundary),
    /// A criterion-guarded scope ended with an inconclusive verdict.
    CulminationInconclusive {
        /// Scope identity.
        scope_id: String,
        /// Attempt ordinal.
        scope_attempt: u32,
        /// Verdict Artifact reference.
        verdict: ArtifactRef,
        /// Machine-readable verdict code.
        code: String,
        /// Human-readable reason.
        reason: String,
    },
}

impl<Out> TypedExecutionOutcome<Out> {
    /// Extract the completed [`TypedExecutionResult`] or return a contract violation failure.
    ///
    /// # Errors
    /// Returns an [`EngineFailure`] if the outcome is not [`TypedExecutionOutcome::Completed`].
    pub fn into_completed(self) -> EngineResult<TypedExecutionResult<Out>> {
        match self {
            Self::Completed(result) => Ok(result),
            other => {
                let status = match other {
                    Self::Completed(_) => unreachable!(),
                    Self::Suspended(_) => "suspended",
                    Self::ReleaseRequired(_) => "release_required",
                    Self::ReconciliationRequired(_) => "reconciliation_required",
                    Self::CulminationInconclusive { .. } => "culmination_inconclusive",
                };
                let mut failure = EngineFailure::new(
                    EngineFailureCategory::ContractViolation,
                    EnginePhase::ExecutePlan,
                    "unexpected_execution_boundary",
                    format!("expected completed execution outcome, received {status}"),
                );
                failure.retry_disposition = Some(EngineRetryDisposition::Never);
                Err(failure)
            }
        }
    }
}

/// Closed durable Run boundary with decoded `Out` payload on completion.
#[derive(Debug, Clone, PartialEq)]
pub enum TypedDurableBoundary<Out> {
    /// Run suspended at a durable wait.
    Suspended {
        /// Durable wait identity.
        wait_id: String,
    },
    /// Dispatched ambiguous Effect requires reconciliation.
    ReconciliationRequired {
        /// Effect intent identity.
        intent_id: String,
    },
    /// Historical Effect handler is unavailable.
    EffectUnavailable {
        /// Effect intent identity.
        intent_id: String,
    },
    /// Effect resolved as not applied.
    EffectNotApplied {
        /// Effect intent identity.
        intent_id: String,
    },
    /// Explicit Effects require release.
    ReleaseRequired {
        /// Strictly ordered Effect intent identities.
        intent_ids: BTreeSet<String>,
    },
    /// Run completed with decoded output `Out`.
    Completed {
        /// Decoded execution result.
        result: TypedExecutionResult<Out>,
    },
    /// Run failed terminally.
    Failed {
        /// Structured Run failure.
        failure: RunFailure,
    },
    /// Run was cancelled terminally.
    Cancelled {
        /// Cancellation reason Artifact reference.
        reason: ArtifactRef,
    },
    /// Criterion-guarded scope ended inconclusively.
    CulminationInconclusive {
        /// Scope identity.
        scope_id: String,
        /// Attempt ordinal.
        scope_attempt: u32,
        /// Verdict Artifact reference.
        verdict: ArtifactRef,
        /// Verdict code.
        code: String,
        /// Verdict reason.
        reason: String,
    },
}

impl<Out> TypedDurableBoundary<Out> {
    /// Extract the completed [`TypedExecutionResult`] or return a contract violation failure.
    ///
    /// # Errors
    /// Returns an [`EngineFailure`] if the boundary is not [`TypedDurableBoundary::Completed`].
    pub fn into_completed(self) -> EngineResult<TypedExecutionResult<Out>> {
        if let Self::Completed { result } = self {
            Ok(result)
        } else {
            let mut failure = EngineFailure::new(
                EngineFailureCategory::ContractViolation,
                EnginePhase::ExecuteDurable,
                "unexpected_durable_boundary",
                "expected completed durable boundary",
            );
            failure.retry_disposition = Some(EngineRetryDisposition::Never);
            Err(failure)
        }
    }
}

/// Strictly decode a completed [`ExecutionResult`] value into `T`.
///
/// # Errors
/// Returns a contract-violation [`EngineFailure`] if `result.value` does not decode into `T`.
pub fn decode_result<T: DeserializeOwned>(result: &ExecutionResult) -> EngineResult<T> {
    decode_result_with(result, &JsonCodec)
}

/// Strictly decode a completed [`ExecutionResult`] value using a custom [`TypedDecoder`].
///
/// # Errors
/// Returns a contract-violation [`EngineFailure`] if decoding fails.
pub fn decode_result_with<T, C: TypedDecoder<T>>(
    result: &ExecutionResult,
    codec: &C,
) -> EngineResult<T> {
    codec.decode(&result.value).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::ContractViolation,
            EnginePhase::ExecutePlan,
            "typed_result_decode_failed",
            format!("completed execution result could not be decoded into target type: {error}"),
        );
        failure.contract_side = Some(EngineContractSide::Output);
        failure.retry_disposition = Some(EngineRetryDisposition::Never);
        failure
    })
}

/// Verify an [`ArtifactRecord`]'s content identity and decode its strict JSON bytes into `T`.
///
/// # Errors
/// Returns a contract-violation [`EngineFailure`] if record integrity or JSON decoding fails.
pub fn decode_artifact_json<T: DeserializeOwned>(record: &ArtifactRecord) -> EngineResult<T> {
    record.validate().map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::ContractViolation,
            EnginePhase::ValidateRequest,
            "invalid_artifact_record",
            format!("artifact record integrity verification failed: {error}"),
        );
        failure.retry_disposition = Some(EngineRetryDisposition::Never);
        failure
    })?;
    let value = telic_core::decode_json(&record.bytes).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::ContractViolation,
            EnginePhase::ValidateRequest,
            "invalid_artifact_json",
            format!("artifact payload is outside strict JSON: {error}"),
        );
        failure.retry_disposition = Some(EngineRetryDisposition::Never);
        failure
    })?;
    serde_json::from_value(value).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::ContractViolation,
            EnginePhase::ValidateRequest,
            "typed_artifact_decode_failed",
            format!("artifact payload could not be decoded into target type: {error}"),
        );
        failure.retry_disposition = Some(EngineRetryDisposition::Never);
        failure
    })
}

pub(crate) fn encode_typed_input<In, C: TypedEncoder<In>>(
    input: &In,
    codec: &C,
    phase: EnginePhase,
) -> EngineResult<Value> {
    codec.encode(input).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::Validation,
            phase,
            "invalid_engine_request",
            format!("typed input could not be encoded as strict JSON: {error}"),
        );
        failure.retry_disposition = Some(EngineRetryDisposition::CorrectAndRetry);
        failure
    })
}

pub(crate) fn decode_execution_outcome<Out, C: TypedDecoder<Out>>(
    outcome: ExecutionOutcome,
    codec: &C,
) -> EngineResult<TypedExecutionOutcome<Out>> {
    match outcome {
        ExecutionOutcome::Completed { result } => {
            let value = decode_result_with(&result, codec)?;
            Ok(TypedExecutionOutcome::Completed(TypedExecutionResult {
                run_id: result.run_id,
                plan_id: result.plan_id,
                value,
                raw_value: result.value,
                projection_digest: result.projection_digest,
                precondition_token: result.precondition_token,
                effects: result.effects,
            }))
        }
        ExecutionOutcome::Suspended { suspension } => {
            Ok(TypedExecutionOutcome::Suspended(suspension))
        }
        ExecutionOutcome::ReleaseRequired { release } => {
            Ok(TypedExecutionOutcome::ReleaseRequired(release))
        }
        ExecutionOutcome::ReconciliationRequired { reconciliation } => Ok(
            TypedExecutionOutcome::ReconciliationRequired(reconciliation),
        ),
        ExecutionOutcome::CulminationInconclusive {
            scope_id,
            scope_attempt,
            verdict,
            code,
            reason,
        } => Ok(TypedExecutionOutcome::CulminationInconclusive {
            scope_id,
            scope_attempt,
            verdict,
            code,
            reason,
        }),
    }
}

pub(crate) fn decode_durable_boundary<Out, C: TypedDecoder<Out>>(
    boundary: DurableBoundary,
    codec: &C,
) -> EngineResult<TypedDurableBoundary<Out>> {
    match boundary {
        DurableBoundary::Suspended { wait_id } => Ok(TypedDurableBoundary::Suspended { wait_id }),
        DurableBoundary::ReconciliationRequired { intent_id } => {
            Ok(TypedDurableBoundary::ReconciliationRequired { intent_id })
        }
        DurableBoundary::EffectUnavailable { intent_id } => {
            Ok(TypedDurableBoundary::EffectUnavailable { intent_id })
        }
        DurableBoundary::EffectNotApplied { intent_id } => {
            Ok(TypedDurableBoundary::EffectNotApplied { intent_id })
        }
        DurableBoundary::ReleaseRequired { intent_ids } => {
            Ok(TypedDurableBoundary::ReleaseRequired { intent_ids })
        }
        DurableBoundary::Completed { result } => {
            let value = decode_result_with(&result, codec)?;
            Ok(TypedDurableBoundary::Completed {
                result: TypedExecutionResult {
                    run_id: result.run_id,
                    plan_id: result.plan_id,
                    value,
                    raw_value: result.value,
                    projection_digest: result.projection_digest,
                    precondition_token: result.precondition_token,
                    effects: result.effects,
                },
            })
        }
        DurableBoundary::Failed { failure } => Ok(TypedDurableBoundary::Failed { failure }),
        DurableBoundary::Cancelled { reason } => Ok(TypedDurableBoundary::Cancelled { reason }),
        DurableBoundary::CulminationInconclusive {
            scope_id,
            scope_attempt,
            verdict,
            code,
            reason,
        } => Ok(TypedDurableBoundary::CulminationInconclusive {
            scope_id,
            scope_attempt,
            verdict,
            code,
            reason,
        }),
    }
}

/// Seal a [`TypedPlanCandidate`] through any [`Engine`] transport.
///
/// # Errors
/// Propagates any Engine sealing or transport failure.
pub fn seal_typed<E: Engine + ?Sized, In, Out>(
    engine: &E,
    candidate: &TypedPlanCandidate<In, Out>,
) -> EngineResult<TypedPlan<In, Out>> {
    Ok(TypedPlan::new(engine.seal(candidate.candidate())?))
}

/// Execute a [`TypedPlan`] through any [`Engine`] transport with compile-time `In`/`Out` typing.
///
/// Passing an input whose type does not match the [`TypedPlan`]'s `In` type fails to compile:
///
/// ```compile_fail
/// use serde::{Deserialize, Serialize};
/// use telic::{Engine, EnginePluginTarget, TypedPlan, run_typed};
///
/// #[derive(Serialize)]
/// struct ExpectedInput {
///     order_id: String,
/// }
///
/// #[derive(Serialize)]
/// struct WrongInput {
///     count: i64,
/// }
///
/// #[derive(Deserialize)]
/// struct Output {
///     ok: bool,
/// }
///
/// fn check<E: Engine>(engine: &E, plan: &TypedPlan<ExpectedInput, Output>, plugin: &EnginePluginTarget) {
///     let _ = run_typed(engine, plan, &WrongInput { count: 1 }, plugin, "run-1");
/// }
/// ```
///
/// Assigning a [`TypedExecutionOutcome`] to the wrong output type also fails to compile:
///
/// ```compile_fail
/// use serde::{Deserialize, Serialize};
/// use telic::{Engine, EnginePluginTarget, TypedExecutionOutcome, TypedPlan, run_typed};
///
/// #[derive(Serialize)]
/// struct Input {
///     id: String,
/// }
///
/// #[derive(Deserialize)]
/// struct OutputA {
///     ok: bool,
/// }
///
/// #[derive(Deserialize)]
/// struct OutputB {
///     score: i64,
/// }
///
/// fn check<E: Engine>(engine: &E, plan: &TypedPlan<Input, OutputA>, plugin: &EnginePluginTarget) {
///     let _: Result<TypedExecutionOutcome<OutputB>, _> =
///         run_typed(engine, plan, &Input { id: "a".to_owned() }, plugin, "run-1");
/// }
/// ```
///
/// # Errors
/// Returns input-encoding, Engine execution, or output-decoding [`EngineFailure`].
pub fn run_typed<E: Engine + ?Sized, In: Serialize, Out: DeserializeOwned>(
    engine: &E,
    plan: &TypedPlan<In, Out>,
    input: &In,
    plugin: &EnginePluginTarget,
    run_id: &str,
) -> EngineResult<TypedExecutionOutcome<Out>> {
    let encoded_input = encode_typed_input(input, &JsonCodec, EnginePhase::ExecutePlan)?;
    let outcome = engine.run(plan.plan(), &encoded_input, plugin, run_id)?;
    decode_execution_outcome(outcome, &JsonCodec)
}

impl<E: Engine> DurableEngine<E> {
    /// Start a durable Run with compile-time `In`/`Out` checking and decoded completion output.
    ///
    /// # Errors
    /// Returns input-encoding, durable start, or output-decoding [`EngineFailure`].
    pub fn start_typed<In: Serialize, Out: DeserializeOwned>(
        &self,
        run_id: impl Into<String>,
        candidate: TypedPlanCandidate<In, Out>,
        input: &In,
        execution: ExecutionClaimRequest,
    ) -> EngineResult<TypedDurableBoundary<Out>> {
        let encoded_input = encode_typed_input(input, &JsonCodec, EnginePhase::ExecuteDurable)?;
        let boundary = self.start(run_id, candidate.into_inner(), encoded_input, execution)?;
        decode_durable_boundary(boundary, &JsonCodec)
    }

    /// Resume a durable Run and decode any completed result into `Out`.
    ///
    /// # Errors
    /// Returns durable resume or output-decoding [`EngineFailure`].
    pub fn resume_typed<Out: DeserializeOwned>(
        &self,
        run_id: impl Into<String>,
        execution: ExecutionClaimRequest,
    ) -> EngineResult<TypedDurableBoundary<Out>> {
        let boundary = self.resume(run_id, execution)?;
        decode_durable_boundary(boundary, &JsonCodec)
    }

    /// Take over an expired durable Run and decode any completed result into `Out`.
    ///
    /// # Errors
    /// Returns durable takeover or output-decoding [`EngineFailure`].
    pub fn takeover_typed<Out: DeserializeOwned>(
        &self,
        run_id: impl Into<String>,
        expected_fence: u64,
        execution: ExecutionClaimRequest,
    ) -> EngineResult<TypedDurableBoundary<Out>> {
        let boundary = self.takeover(run_id, expected_fence, execution)?;
        decode_durable_boundary(boundary, &JsonCodec)
    }

    /// Release an explicit Effect and decode any completed result into `Out`.
    ///
    /// # Errors
    /// Returns durable release or output-decoding [`EngineFailure`].
    pub fn release_typed<Out: DeserializeOwned>(
        &self,
        intent_id: impl Into<String>,
        execution: ExecutionClaimRequest,
    ) -> EngineResult<TypedDurableBoundary<Out>> {
        let boundary = self.release(intent_id, execution)?;
        decode_durable_boundary(boundary, &JsonCodec)
    }

    /// Encode a typed signal payload and deliver it to [`DurableEngine::signal`].
    ///
    /// # Errors
    /// Returns input-encoding or durable signal [`EngineFailure`].
    pub fn signal_typed<T: Serialize>(
        &self,
        activation_id: impl Into<String>,
        key: impl Into<String>,
        wait_ids: impl IntoIterator<Item = String>,
        value: &T,
    ) -> EngineResult<WaitActivationReceipt> {
        let encoded = encode_typed_input(value, &JsonCodec, EnginePhase::ExecuteDurable)?;
        self.signal(activation_id, key, wait_ids, encoded)
    }

    /// Encode a typed cancellation reason and submit it to [`DurableEngine::cancel`].
    ///
    /// # Errors
    /// Returns input-encoding or durable cancel [`EngineFailure`].
    pub fn cancel_typed<T: Serialize>(
        &self,
        cancellation_id: impl Into<String>,
        run_id: impl Into<String>,
        reason: &T,
    ) -> EngineResult<CancellationReceipt> {
        let encoded = encode_typed_input(reason, &JsonCodec, EnginePhase::ExecuteDurable)?;
        self.cancel(cancellation_id, run_id, encoded)
    }

    /// Resolve a claimed Effect using a typed optional payload.
    ///
    /// # Errors
    /// Returns input-encoding or durable Effect-resolution [`EngineFailure`].
    pub fn resolve_effect_typed<T: Serialize>(
        &self,
        mut command: EffectResolutionCommand,
        value: Option<&T>,
    ) -> EngineResult<EffectResolutionReceipt> {
        command.value = match value {
            Some(payload) => Some(encode_typed_input(
                payload,
                &JsonCodec,
                EnginePhase::ExecuteDurable,
            )?),
            None => None,
        };
        self.resolve_effect(command)
    }
}

/// Optional strongly typed error returned by a [`TypedPluginRouter`] handler.
#[derive(Debug, Clone, PartialEq)]
pub enum TypedPluginError {
    /// Expected domain-level component failure.
    ExpectedFailure {
        /// Machine-readable failure code.
        code: String,
        /// Structured JSON detail payload.
        detail: Value,
    },
    /// Unexpected plugin or decoding defect.
    Defect(String),
}

type BoxedPluginHandler = Box<dyn Fn(&Value) -> Result<Value, TypedPluginError> + Send + Sync>;

/// Optional helper for routing dynamic plugin `Value` payloads to strongly typed Rust handlers.
#[derive(Default)]
pub struct TypedPluginRouter {
    handlers: BTreeMap<String, BoxedPluginHandler>,
}

impl TypedPluginRouter {
    /// Create an empty typed plugin router.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register one strongly typed component handler bound to a [`ComponentKey`].
    #[must_use]
    pub fn component<In, Out, F>(mut self, key: &ComponentKey<In, Out>, handler: F) -> Self
    where
        In: DeserializeOwned + 'static,
        Out: Serialize + 'static,
        F: Fn(In) -> Result<Out, TypedPluginError> + Send + Sync + 'static,
    {
        self.handlers.insert(
            key.id().to_owned(),
            Box::new(move |raw_input| {
                let input: In = serde_json::from_value(raw_input.clone()).map_err(|error| {
                    TypedPluginError::Defect(format!("input decode failed: {error}"))
                })?;
                let output = handler(input)?;
                let encoded = serde_json::to_vec(&output).map_err(|error| {
                    TypedPluginError::Defect(format!("output encode failed: {error}"))
                })?;
                telic_core::decode_json(&encoded).map_err(|error| {
                    TypedPluginError::Defect(format!("output outside strict JSON: {error}"))
                })
            }),
        );
        self
    }

    /// Dispatch one incoming dynamic JSON payload to its registered typed handler.
    ///
    /// # Errors
    /// Returns [`TypedPluginError::Defect`] if no handler is registered or decoding fails,
    /// or [`TypedPluginError::ExpectedFailure`] if the handler returned an expected failure.
    pub fn dispatch(&self, operation: &str, input: &Value) -> Result<Value, TypedPluginError> {
        let handler = self.handlers.get(operation).ok_or_else(|| {
            TypedPluginError::Defect(format!("no typed handler registered for {operation}"))
        })?;
        handler(input)
    }
}

/// Derive a normalized Draft 2020-12 JSON Schema for `T` using optional `schemars`.
///
/// The returned schema strips non-deterministic top-level metadata (`$schema`, `title`),
/// rejects external `$ref` targets, and clamps integer `minimum`/`maximum` bounds into
/// Telic's cross-language 53-bit safe integer domain (`-9007199254740991..=9007199254740991`).
///
/// # Errors
/// Returns a validation [`EngineFailure`] if the generated schema contains external `$ref`
/// targets or values outside strict JSON.
#[cfg(feature = "schemars")]
pub fn schema_for_type<T: schemars::JsonSchema>() -> EngineResult<Value> {
    let settings = schemars::generate::SchemaSettings::draft2020_12();
    let root = settings.into_generator().into_root_schema_for::<T>();
    let mut value = serde_json::to_value(&root).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::Validation,
            EnginePhase::ValidateRequest,
            "schema_derivation_failed",
            format!("failed to serialize derived JSON Schema: {error}"),
        );
        failure.retry_disposition = Some(EngineRetryDisposition::CorrectAndRetry);
        failure
    })?;
    if let Value::Object(map) = &mut value {
        map.remove("$schema");
        map.remove("title");
    }
    normalize_derived_schema(&mut value).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::Validation,
            EnginePhase::ValidateRequest,
            "invalid_derived_schema",
            error,
        );
        failure.retry_disposition = Some(EngineRetryDisposition::CorrectAndRetry);
        failure
    })?;
    let bytes = serde_json::to_vec(&value).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::Validation,
            EnginePhase::ValidateRequest,
            "schema_derivation_failed",
            error.to_string(),
        );
        failure.retry_disposition = Some(EngineRetryDisposition::CorrectAndRetry);
        failure
    })?;
    telic_core::decode_json(&bytes).map_err(|error| {
        let mut failure = EngineFailure::new(
            EngineFailureCategory::Validation,
            EnginePhase::ValidateRequest,
            "invalid_derived_schema",
            format!("derived schema is outside strict JSON: {error}"),
        );
        failure.retry_disposition = Some(EngineRetryDisposition::CorrectAndRetry);
        failure
    })
}

#[cfg(feature = "schemars")]
fn normalize_derived_schema(node: &mut Value) -> Result<(), String> {
    match node {
        Value::Object(map) => {
            if let Some(reference) = map.get("$ref") {
                let Some(ref_str) = reference.as_str() else {
                    return Err("derived schema $ref must be a string".to_owned());
                };
                if !ref_str.starts_with("#/") {
                    return Err(format!(
                        "derived schema contains forbidden external $ref {ref_str:?}"
                    ));
                }
            }
            let is_integer = map.get("type").and_then(Value::as_str) == Some("integer");
            let format = map.get("format").and_then(Value::as_str).map(str::to_owned);
            if is_integer {
                match format.as_deref() {
                    Some("uint64" | "uint") => {
                        map.entry("minimum".to_owned())
                            .or_insert_with(|| Value::from(0_i64));
                        map.entry("maximum".to_owned())
                            .or_insert_with(|| Value::from(MAX_SAFE_JSON_INTEGER));
                    }
                    Some("int64" | "int") => {
                        map.entry("minimum".to_owned())
                            .or_insert_with(|| Value::from(MIN_SAFE_JSON_INTEGER));
                        map.entry("maximum".to_owned())
                            .or_insert_with(|| Value::from(MAX_SAFE_JSON_INTEGER));
                    }
                    _ => {}
                }
            }
            for bound_key in ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"] {
                if let Some(bound) = map.get_mut(bound_key) {
                    if let Some(u) = bound.as_u64() {
                        if u > MAX_SAFE_JSON_INTEGER as u64 {
                            *bound = Value::from(MAX_SAFE_JSON_INTEGER);
                        }
                    } else if let Some(i) = bound.as_i64() {
                        if i > MAX_SAFE_JSON_INTEGER {
                            *bound = Value::from(MAX_SAFE_JSON_INTEGER);
                        } else if i < MIN_SAFE_JSON_INTEGER {
                            *bound = Value::from(MIN_SAFE_JSON_INTEGER);
                        }
                    }
                }
            }
            for child in map.values_mut() {
                normalize_derived_schema(child)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                normalize_derived_schema(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
