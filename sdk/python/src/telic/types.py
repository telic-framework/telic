"""Closed protocol, IR, control, query, evolution, and virtual-work types for Telic."""

from __future__ import annotations

from typing import Literal, NotRequired, Protocol, TypedDict

Json = None | bool | int | float | str | list["Json"] | dict[str, "Json"]
Schema = bool | dict[str, Json]

COMPONENT_OUTPUT_ARTIFACT_KIND: Literal["telic.component-output/1"] = (
    "telic.component-output/1"
)
CRITERION_VERDICT_ARTIFACT_KIND: Literal["telic.criterion-verdict/1"] = (
    "telic.criterion-verdict/1"
)
CULMINATION_WITNESS_ARTIFACT_KIND: Literal["telic.culmination-witness/1"] = (
    "telic.culmination-witness/1"
)
MAX_SCOPE_ATTEMPTS = 32
MAX_VERDICT_BYTES = 128 * 1024


class ArtifactRef(TypedDict):
    """One immutable Artifact reference under the closed identity version."""

    identity_version: Literal["telic.artifact/1"]
    artifact_id: str
    kind: str


class ArtifactRecord(TypedDict):
    """One immutable Artifact reference and its exact self-verifying bytes."""

    reference: ArtifactRef
    bytes: str


# ---------------------------------------------------------------------------
# Resources (telic.resource/1)
# ---------------------------------------------------------------------------

ResourceShape = Literal["inline", "object", "collection", "directory", "snapshot"]


class InlineUtf8Data(TypedDict):
    encoding: Literal["utf8"]
    text: str


class InlineBase64Data(TypedDict):
    encoding: Literal["base64"]
    bytes: str


class InlineJsonData(TypedDict):
    encoding: Literal["json"]
    value: Json


InlineData = InlineUtf8Data | InlineBase64Data | InlineJsonData


class InlineResourceIntegrity(TypedDict):
    kind: Literal["inline"]


class ContentDigestResourceIntegrity(TypedDict):
    kind: Literal["content_digest"]
    digest: str


class VersionTokenResourceIntegrity(TypedDict):
    kind: Literal["version_token"]
    token: str


class UnverifiedResourceIntegrity(TypedDict):
    kind: Literal["unverified"]


ResourceIntegrity = (
    InlineResourceIntegrity
    | ContentDigestResourceIntegrity
    | VersionTokenResourceIntegrity
    | UnverifiedResourceIntegrity
)


class UriResourceLocation(TypedDict):
    kind: Literal["uri"]
    uri: str


class ProviderRefResourceLocation(TypedDict):
    kind: Literal["provider_ref"]
    provider: str
    reference: str


ResourceLocation = UriResourceLocation | ProviderRefResourceLocation


class ResourceManifestDescriptor(TypedDict):
    manifest_version: str
    manifest_id: str
    entry_count: int
    total_bytes: int
    digest: str
    page_size: int
    proof_kind: str
    root_digest: str


class ResourceCandidate(TypedDict):
    resource_version: Literal["telic.resource/1"]
    shape: ResourceShape
    media_type: str
    inline: NotRequired[InlineData]
    integrity: ResourceIntegrity
    manifest: NotRequired[ResourceManifestDescriptor]
    annotations: NotRequired[dict[str, str]]


class ResourceHandle(ResourceCandidate):
    resource_id: str


class ResourceProducerProvenance(TypedDict):
    """Exact producer occurrence and result provenance for one transfer."""

    run_id: str
    occurrence_id: str
    result: ArtifactRef


class ResourceHandoff(TypedDict):
    """One external Run-to-Run Resource transfer authority."""

    handoff_version: Literal["telic.resource-handoff/1"]
    transfer_id: str
    producer: ResourceProducerProvenance
    to_run: str
    slot: str
    resource: ArtifactRef


class ResourceHandoffActivation(TypedDict):
    """One external activation of a transfer into an exact target Wait."""

    activation_version: Literal["telic.resource-handoff-activation/1"]
    activation_id: str
    transfer_id: str
    to_run: str
    wait_id: str
    result: ArtifactRef


# ---------------------------------------------------------------------------
# Frozen IR AST (telic.ir/1)
# ---------------------------------------------------------------------------


class InputExpression(TypedDict):
    kind: Literal["input"]


class LiteralExpression(TypedDict):
    kind: Literal["literal"]
    value: Json


class BindingExpression(TypedDict):
    kind: Literal["binding"]
    name: str


class ObjectExpression(TypedDict):
    kind: Literal["object"]
    fields: dict[str, Expression]


class ArrayExpression(TypedDict):
    kind: Literal["array"]
    items: list[Expression]


Expression = (
    InputExpression
    | LiteralExpression
    | BindingExpression
    | ObjectExpression
    | ArrayExpression
)


class SignalWaitSpec(TypedDict):
    kind: Literal["signal"]
    key: str
    consume_once: bool


class TimerWaitSpec(TypedDict):
    kind: Literal["timer"]
    timer_id: str


class InputWaitSpec(TypedDict):
    kind: Literal["input"]
    correlation: str
    schema: Schema


WaitSpec = SignalWaitSpec | TimerWaitSpec | InputWaitSpec


class EffectProfile(TypedDict):
    mutation: Literal["observational", "mutating"]
    dispatch: Literal["eager", "on_scope_commit", "explicit"]
    reconciliation: Literal["queryable", "externally_attested", "human", "impossible"]
    keyed_idempotency: bool
    irreversible: bool


class ConvergenceSpec(TypedDict):
    """Bounded convergence policy for a criterion-guarded Scope."""

    max_attempts: int
    context_bind: NotRequired[str]


class ScopeCriterion(TypedDict):
    """Culmination criterion evaluated before a Scope may commit."""

    definition: str
    independent_binding: NotRequired[bool]


class CallStep(TypedDict):
    id: str
    op: Literal["call"]
    component: str
    input: Expression
    bind: str


class InvokeStep(TypedDict):
    id: str
    op: Literal["invoke"]
    definition: str
    input: Expression
    bind: str


class WaitStep(TypedDict):
    id: str
    op: Literal["wait"]
    wait: WaitSpec
    bind: NotRequired[str]


class EffectStep(TypedDict):
    id: str
    op: Literal["effect"]
    effect: str
    input: Expression
    occurrence: str
    bind: NotRequired[str]


class ScopeStep(TypedDict):
    id: str
    op: Literal["scope"]
    body: Region
    convergence: NotRequired[ConvergenceSpec]
    criterion: NotRequired[ScopeCriterion]
    bind: str


Step = CallStep | InvokeStep | WaitStep | EffectStep | ScopeStep


class Region(TypedDict):
    steps: list[Step]
    result: Expression


class ComponentContract(TypedDict):
    id: str
    input_schema: Schema
    output_schema: Schema
    output_artifact_kind: str
    requirements: dict[str, str]


class EffectContract(TypedDict):
    id: str
    input_schema: Schema
    output_schema: Schema
    profile: EffectProfile
    requirements: dict[str, str]


class Definition(TypedDict):
    id: str
    input_schema: Schema
    output_schema: Schema
    body: Region


class PlanCandidate(TypedDict):
    ir_version: Literal["telic.ir/1"]
    name: str
    entry: str
    components: list[ComponentContract]
    effects: list[EffectContract]
    definitions: list[Definition]
    metadata: dict[str, str]


class SealedPlan(TypedDict):
    plan_id: str
    candidate: PlanCandidate


# ---------------------------------------------------------------------------
# Culmination & Execution Outcomes
# ---------------------------------------------------------------------------


class VerdictFingerprint(TypedDict):
    """Stable violation fingerprint preserved across counterexample shrinking."""

    law: str
    checkpoint: str
    code: str


class SatisfiedCriterionVerdict(TypedDict):
    status: Literal["satisfied"]
    evidence: NotRequired[Json]


class ViolatedCriterionVerdict(TypedDict):
    status: Literal["violated"]
    fingerprint: VerdictFingerprint
    counterexample: Json
    diagnostics: NotRequired[str]


class InconclusiveCriterionVerdict(TypedDict):
    status: Literal["inconclusive"]
    code: str
    reason: str


CriterionVerdict = (
    SatisfiedCriterionVerdict
    | ViolatedCriterionVerdict
    | InconclusiveCriterionVerdict
)


class CulminationWitness(TypedDict):
    """Content-addressed culmination witness required to commit a criterion-guarded Scope."""

    witness_version: Literal["telic.culmination-witness/1"]
    run_id: str
    plan_id: str
    scope_id: str
    scope_attempt: int
    candidate: ArtifactRef
    verdict: ArtifactRef
    verdict_value: CriterionVerdict
    independent_binding: NotRequired[bool]
    body_providers: NotRequired[list[str]]
    criterion_providers: NotRequired[list[str]]


class ScopeBodyFramePhase(TypedDict):
    phase: Literal["scope_body"]
    scope_id: str
    scope_attempt: int
    prior_verdicts: NotRequired[list[ArtifactRef]]


class ScopeCriterionFramePhase(TypedDict):
    phase: Literal["scope_criterion"]
    scope_id: str
    scope_attempt: int
    candidate: ArtifactRef
    prior_verdicts: NotRequired[list[ArtifactRef]]
    criterion_eval: NotRequired[int]


ScopeFramePhase = ScopeBodyFramePhase | ScopeCriterionFramePhase

RunFailureClass = Literal[
    "declared_failure",
    "runtime_defect",
    "substrate",
    "culmination_unconverged",
]

RunFailure = TypedDict(
    "RunFailure",
    {
        "class": RunFailureClass,
        "code": str,
        "detail": ArtifactRef,
    },
)


class ActiveRunExecutionStatus(TypedDict):
    status: Literal["active"]


class CompletedRunExecutionStatus(TypedDict):
    status: Literal["completed"]


class FailedRunExecutionStatus(TypedDict):
    status: Literal["failed"]
    failure: RunFailure


class CancelledRunExecutionStatus(TypedDict):
    status: Literal["cancelled"]
    reason: ArtifactRef


RunExecutionStatus = (
    ActiveRunExecutionStatus
    | CompletedRunExecutionStatus
    | FailedRunExecutionStatus
    | CancelledRunExecutionStatus
)


class ExecutionResult(TypedDict):
    """Terminal Embedded execution result."""

    run_id: str
    plan_id: str
    value: Json
    projection_digest: str
    precondition_token: str
    effects: list[str]


class SuspensionBoundary(TypedDict):
    """Typed wait boundary without a resumable Embedded continuation."""

    run_id: str
    plan_id: str
    definition_id: str
    invocation_id: str
    site_id: str
    wait: WaitSpec
    result_bind: str | None


class CompletedExecution(TypedDict):
    status: Literal["completed"]
    result: ExecutionResult


class SuspendedExecution(TypedDict):
    status: Literal["suspended"]
    suspension: SuspensionBoundary


class EffectReleaseBoundary(TypedDict):
    """Exact explicit Effect intents requiring caller release."""

    run_id: str
    plan_id: str
    intent_ids: list[str]


class ReleaseRequiredExecution(TypedDict):
    status: Literal["release_required"]
    release: EffectReleaseBoundary


class EffectReconciliationBoundary(TypedDict):
    """Original ambiguous Effect intent requiring reconciliation."""

    run_id: str
    plan_id: str
    intent_id: str


class ReconciliationRequiredExecution(TypedDict):
    status: Literal["reconciliation_required"]
    reconciliation: EffectReconciliationBoundary


class CulminationInconclusiveExecution(TypedDict):
    """A Scope criterion returned inconclusive; the Scope remains uncommitted."""

    status: Literal["culmination_inconclusive"]
    scope_id: str
    scope_attempt: int
    verdict: ArtifactRef
    code: str
    reason: str


ExecutionOutcome = (
    CompletedExecution
    | SuspendedExecution
    | ReleaseRequiredExecution
    | ReconciliationRequiredExecution
    | CulminationInconclusiveExecution
)


# ---------------------------------------------------------------------------
# Engine Targets & Failures (telic.engine/1)
# ---------------------------------------------------------------------------


class EngineStoreTarget(TypedDict):
    provider: str
    location: str
    domain: NotRequired[str]


class EngineProcessConfig(TypedDict):
    executable: str
    arguments: list[str]
    environment: dict[str, str]
    working_directory: str | None
    runtime_closure: dict[str, str]
    timeout_ms: int
    message_limit: int
    closure_limit: int


class EnginePluginTarget(TypedDict):
    provider: Literal["telic.executor-process/1"]
    process: EngineProcessConfig
    revision: NotRequired[str]


class EngineClockTarget(TypedDict):
    provider: Literal["telic.clock-system/1"]
    location: str
    source_id: str
    source_generation: str


class EngineDurableTarget(TypedDict):
    store: EngineStoreTarget
    executor: NotRequired[EnginePluginTarget]
    clock: NotRequired[EngineClockTarget]


class EngineMigrationProviderTarget(TypedDict):
    adapter_id: str
    adapter_revision: str
    process: EnginePluginTarget


class EngineShadowProviderTarget(TypedDict):
    driver_id: str
    driver_revision: str
    process: EnginePluginTarget


class EngineEvolutionTarget(TypedDict):
    store: EngineStoreTarget
    migration_adapter: EngineMigrationProviderTarget | None
    shadow_driver: EngineShadowProviderTarget | None
    target_execution_bindings: dict[str, EnginePluginTarget]


EngineFailureCategory = Literal[
    "transport_failure",
    "validation",
    "contract_violation",
    "admission_denied",
    "conflict",
    "not_found",
    "expected_plugin_failure",
    "plugin_defect",
    "substrate_failure",
    "cancelled",
    "timed_out",
    "unknown_world_outcome",
]

EnginePhase = Literal[
    "transport",
    "decode_request",
    "validate_request",
    "seal_plan",
    "verify_plan",
    "seal_resource",
    "verify_wait_activation",
    "verify_durable_command",
    "observe_clock",
    "verify_evolution_command",
    "verify_live_evolution_command",
    "execute_plan",
    "execute_durable",
    "execute_live_evolution",
    "plugin_describe",
    "plugin_call",
    "effect_prepare",
    "effect_dispatch",
    "effect_reconcile",
    "encode_response",
]

EngineContractSide = Literal["schema", "input", "output"]

EngineRetryDisposition = Literal[
    "never",
    "correct_and_retry",
    "refresh_and_retry",
    "retry_same_request",
    "reconcile",
]


class EngineIssue(TypedDict, total=False):
    """One machine-readable validation or contract issue."""

    code: str
    message: str
    path: str
    schema_path: str


class EngineFailure(TypedDict):
    """Closed structured failure returned by the Rust Engine."""

    category: EngineFailureCategory
    phase: EnginePhase
    code: str
    message: str
    contract: NotRequired[str]
    contract_side: NotRequired[EngineContractSide]
    path: NotRequired[str]
    issues: NotRequired[list[EngineIssue]]
    retry_disposition: NotRequired[EngineRetryDisposition]


# ---------------------------------------------------------------------------
# Clock, Wait Activation & Durable Control (telic.durable-control/1)
# ---------------------------------------------------------------------------


class ClockObservationRef(TypedDict):
    """Opaque reference to one receipt retained by the selected Clock."""

    clock_version: Literal["telic.clock-observation/1"]
    observation_id: str
    source_id: str
    source_generation: str
    scope: str


class ClockObservationResult(TypedDict):
    """Engine correlation authority for one Run-scoped Clock issuance."""

    run_id: str
    observation: ClockObservationRef


class ClockObservation(ClockObservationRef):
    """Complete receipt retained by a persistence-backed Clock authority."""

    logical_time: int
    observed_unix_ms: int


class ExecutionClaimRequest(TypedDict):
    """Exact authority input for one durable Run driver."""

    owner: str
    clock: ClockObservationRef
    ttl: int


class ContinuationExecutionClaim(TypedDict):
    """Retained single-driver authority for one running Continuation."""

    claim_version: Literal["telic.continuation-execution-claim/1"]
    run_id: str
    continuation_id: str
    owner: str
    continuation_attempt_id: str
    fence: int
    plan_id: str
    execution_binding_ref: ArtifactRef
    clock_observation_ref: ClockObservationRef
    logical_acquired_at: int
    logical_ttl: int
    logical_expires_at: int


class SignalWaitActivationSource(TypedDict):
    kind: Literal["signal"]
    key: str


class TimerWaitActivationSource(TypedDict):
    kind: Literal["timer"]
    timer_id: str


WaitActivationSource = SignalWaitActivationSource | TimerWaitActivationSource


class WaitActivation(TypedDict):
    activation_version: Literal["telic.wait-activation/1"]
    activation_id: str
    source: WaitActivationSource
    wait_ids: list[str]
    result: ArtifactRef


class WaitActivationReceipt(TypedDict):
    receipt_version: Literal["telic.wait-activation-receipt/1"]
    activation: WaitActivation
    applied_wait_ids: list[str]
    ready_run_ids: list[str]


EffectResolution = Literal["resolved_applied", "resolved_not_applied"]


class EffectResolutionCommand(TypedDict):
    resolution_id: str
    run_id: str
    intent_id: str
    execution_binding: ArtifactRef
    occurrence_binding: str
    claim_owner: str
    claim_epoch: int
    resolution: EffectResolution
    value: Json


class EffectResolutionReceipt(TypedDict):
    receipt_version: Literal["telic.effect-resolution-receipt/1"]
    command: EffectResolutionCommand
    actual_resolution: EffectResolution
    actual_value: Json
    result: ArtifactRef | None
    receipt_id: str


class CancellationCommand(TypedDict):
    cancellation_id: str
    run_id: str
    reason: Json


class CancelledRunBoundary(TypedDict):
    status: Literal["cancelled"]
    reason: ArtifactRef


class RunCancellationReceipt(TypedDict):
    receipt_version: Literal["telic.run-cancellation-receipt/1"]
    command: CancellationCommand
    boundary: CancelledRunBoundary
    receipt_id: str


DurableContinuationStatus = Literal[
    "ready", "waiting", "running", "completed", "failed", "cancelled"
]
WorldSettlementStatus = Literal[
    "settled", "pending", "unknown", "governance_required"
]
WaitState = Literal["pending", "completed", "cancelled"]
OutboxState = Literal[
    "pending",
    "claimed",
    "applied",
    "not_applied",
    "unknown",
    "cancelled_before_release",
]
EffectExecutionAvailability = Literal["available", "unavailable"]
ReconciliationState = Literal[
    "not_required", "pending", "resolved", "governance_required"
]
ComponentOccurrenceState = Literal["pending", "completed"]
OperationAttemptState = Literal["running", "completed", "superseded"]


class SucceededComponentOutcome(TypedDict):
    outcome: Literal["succeeded"]
    output: ArtifactRef


class ExpectedFailureComponentOutcome(TypedDict):
    outcome: Literal["expected_failure"]
    code: str
    detail: ArtifactRef


ComponentOutcome = SucceededComponentOutcome | ExpectedFailureComponentOutcome


class MigrationInvocationPathSegment(TypedDict):
    """One exact dynamic invocation edge in a mapped Continuation."""

    site_id: str
    region_path: list[int]
    scope_id: str


class MigrationFrame(TypedDict):
    """One mapped interpreter frame and exact target program counter."""

    definition_id: str
    invocation_id: str
    invocation_path: list[MigrationInvocationPathSegment]
    scope_id: str
    input: ArtifactRef
    region_path: list[int]
    next_step: int
    locals: dict[str, ArtifactRef]


class DurableFrameState(MigrationFrame):
    scope_phase: NotRequired[ScopeFramePhase]


class DurableContinuation(TypedDict):
    continuation_version: Literal["telic.continuation-state/1"]
    run_id: str
    plan_id: str
    binding_context: str
    frames: list[DurableFrameState]
    state: ArtifactRef | None
    wait_set: list[str]
    scope_stack: list[str]
    epoch: int
    execution_fence: int
    execution_claim: ContinuationExecutionClaim | None
    status: DurableContinuationStatus


class MigrationContinuation(TypedDict):
    """Complete source or target interpreter state at a migration boundary."""

    continuation_version: Literal["telic.continuation-state/1"]
    run_id: str
    plan_id: str
    binding_context: str
    frames: list[MigrationFrame]
    state: ArtifactRef | None
    wait_set: list[str]
    scope_stack: list[str]
    epoch: int
    execution_fence: int
    execution_claim: None
    status: Literal["ready"]


class SignalWaitConditionKind(TypedDict):
    kind: Literal["signal"]
    key: str


class TimerWaitConditionKind(TypedDict):
    kind: Literal["timer"]
    timer_id: str


class InputWaitConditionKind(TypedDict):
    kind: Literal["input"]
    correlation: str
    schema: Schema


WaitConditionKind = (
    SignalWaitConditionKind | TimerWaitConditionKind | InputWaitConditionKind
)


class DurableWaitOwner(TypedDict):
    invocation_id: str
    definition_id: str
    site_id: str
    region_path: list[int]
    step_index: int
    bind: str | None


class DurableWaitCondition(TypedDict):
    wait_id: str
    run_id: str
    kind: WaitConditionKind
    consume_once: bool
    owner: DurableWaitOwner
    state: WaitState
    result: ArtifactRef | None


class DurableEffectDispatch(TypedDict):
    intent_id: str
    run_id: str
    origin_plan_id: str
    operation: str
    input: ArtifactRef
    execution_binding: ArtifactRef
    occurrence_binding: str
    execution_availability: EffectExecutionAvailability
    state: OutboxState
    reconciliation: ReconciliationState
    claim_epoch: int
    claim_owner: str | None
    result: ArtifactRef | None


class ComponentOccurrence(TypedDict):
    occurrence_version: Literal["telic.component-occurrence/1"]
    occurrence_id: str
    run_id: str
    plan_id: str
    binding_context: str
    invocation_id: str
    invocation_path: list[MigrationInvocationPathSegment]
    definition_id: str
    region_path: list[int]
    site_id: str
    step_index: int
    component: str
    input: ArtifactRef
    outcome: ComponentOutcome | None
    occurrence_binding: str
    implementation_revision: str
    attempt_count: int
    latest_attempt_id: str
    continuation_digest: str | None
    state: ComponentOccurrenceState


class OperationAttempt(TypedDict):
    attempt_version: Literal["telic.operation-attempt/1"]
    attempt_id: str
    occurrence_id: str
    run_id: str
    attempt_ordinal: int
    previous_attempt_id: str | None
    continuation_attempt_id: str
    execution_claim_owner: str
    execution_claim_fence: int
    operation_occurrence_binding: str
    transport_request_id: str
    state: OperationAttemptState
    outcome: ComponentOutcome | None


DurablePageQueryKind = Literal[
    "run_index",
    "run_waits",
    "run_effects",
    "run_occurrences",
    "run_attempts",
]


class DurablePagePosition(TypedDict):
    canonical_key: str
    key_hash: str


class DurablePageCursor(TypedDict):
    query_kind: DurablePageQueryKind
    run_id: str | None
    source_revision: str
    source_root: str
    position: DurablePagePosition


class DurablePageQueryOptions(TypedDict):
    expected_revision: str | None
    cursor: DurablePageCursor | None
    limit: int
    max_canonical_bytes: int


class WaitItemSelector(TypedDict):
    kind: Literal["wait"]
    wait_id: str


class EffectItemSelector(TypedDict):
    kind: Literal["effect"]
    intent_id: str


class OccurrenceItemSelector(TypedDict):
    kind: Literal["occurrence"]
    occurrence_id: str


class AttemptItemSelector(TypedDict):
    kind: Literal["attempt"]
    attempt_id: str


DurableRunItemSelector = (
    WaitItemSelector
    | EffectItemSelector
    | OccurrenceItemSelector
    | AttemptItemSelector
)


class DurableRunItemQuery(TypedDict):
    run_id: str
    expected_revision: str | None
    selector: DurableRunItemSelector
    max_canonical_bytes: int


class DurableRunIndexSummary(TypedDict):
    run_id: str
    continuation_status: DurableContinuationStatus
    execution_status: RunExecutionStatus
    world_settlement: WorldSettlementStatus


class DurableRunCurrent(TypedDict):
    run_id: str
    plan_id: str
    execution_binding: ArtifactRef
    continuation_status: DurableContinuationStatus
    epoch: int
    execution_fence: int
    result: ArtifactRef | None
    execution_status: RunExecutionStatus
    world_settlement: WorldSettlementStatus


class DurableWaitSummary(TypedDict):
    wait_id: str
    run_id: str
    state: WaitState
    result: ArtifactRef | None


class DurableEffectSummary(TypedDict):
    intent_id: str
    run_id: str
    state: OutboxState
    execution_availability: EffectExecutionAvailability
    reconciliation: ReconciliationState
    result: ArtifactRef | None


class DurableOccurrenceSummary(TypedDict):
    occurrence_id: str
    run_id: str
    state: ComponentOccurrenceState
    outcome: ComponentOutcome | None


class DurableAttemptSummary(TypedDict):
    attempt_id: str
    occurrence_id: str
    run_id: str
    attempt_ordinal: int
    state: OperationAttemptState
    outcome: ComponentOutcome | None


class DurableQueryPage[Item](TypedDict):
    observed_revision: str
    source_root: str
    items: list[Item]
    next_cursor: DurablePageCursor | None


class WaitRunItem(TypedDict):
    kind: Literal["wait"]
    wait: DurableWaitCondition


class EffectRunItem(TypedDict):
    kind: Literal["effect"]
    effect: DurableEffectDispatch


class OccurrenceRunItem(TypedDict):
    kind: Literal["occurrence"]
    occurrence: ComponentOccurrence


class AttemptRunItem(TypedDict):
    kind: Literal["attempt"]
    attempt: OperationAttempt


DurableRunItem = WaitRunItem | EffectRunItem | OccurrenceRunItem | AttemptRunItem


class SuspendedRunBoundary(TypedDict):
    status: Literal["suspended"]
    wait_id: str


class ReconciliationRequiredRunBoundary(TypedDict):
    status: Literal["reconciliation_required"]
    intent_id: str


class EffectUnavailableRunBoundary(TypedDict):
    status: Literal["effect_unavailable"]
    intent_id: str


class EffectNotAppliedRunBoundary(TypedDict):
    status: Literal["effect_not_applied"]
    intent_id: str


class ReleaseRequiredRunBoundary(TypedDict):
    status: Literal["release_required"]
    intent_ids: list[str]


class CompletedRunBoundary(TypedDict):
    status: Literal["completed"]
    result: ExecutionResult


class FailedRunBoundary(TypedDict):
    status: Literal["failed"]
    failure: RunFailure


class CulminationInconclusiveRunBoundary(TypedDict):
    status: Literal["culmination_inconclusive"]
    scope_id: str
    scope_attempt: int
    verdict: ArtifactRef
    code: str
    reason: str


DurableBoundary = (
    SuspendedRunBoundary
    | ReconciliationRequiredRunBoundary
    | EffectUnavailableRunBoundary
    | EffectNotAppliedRunBoundary
    | ReleaseRequiredRunBoundary
    | CompletedRunBoundary
    | FailedRunBoundary
    | CancelledRunBoundary
    | CulminationInconclusiveRunBoundary
)


class StartRunCommand(TypedDict):
    type: Literal["start_run"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    candidate: PlanCandidate
    input: Json
    execution: ExecutionClaimRequest


class ResumeRunCommand(TypedDict):
    type: Literal["resume_run"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    execution: ExecutionClaimRequest


class TakeoverRunCommand(TypedDict):
    type: Literal["takeover_run"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    expected_fence: int
    execution: ExecutionClaimRequest


class ActivateWaitCommand(TypedDict):
    type: Literal["activate_wait"]
    control_version: Literal["telic.durable-control/1"]
    activation_id: str
    source: WaitActivationSource
    wait_ids: list[str]
    value: Json


class ReleaseEffectCommand(TypedDict):
    type: Literal["release_effect"]
    control_version: Literal["telic.durable-control/1"]
    intent_id: str
    execution: ExecutionClaimRequest


class ResolveEffectDurableCommand(TypedDict):
    type: Literal["resolve_effect"]
    control_version: Literal["telic.durable-control/1"]
    resolution_id: str
    run_id: str
    intent_id: str
    execution_binding: ArtifactRef
    occurrence_binding: str
    claim_owner: str
    claim_epoch: int
    resolution: EffectResolution
    value: Json


class CancelRunCommand(TypedDict):
    type: Literal["cancel_run"]
    control_version: Literal["telic.durable-control/1"]
    cancellation_id: str
    run_id: str
    reason: Json


class RunIndexPageCommand(TypedDict):
    type: Literal["run_index_page"]
    control_version: Literal["telic.durable-control/1"]
    expected_revision: str | None
    cursor: DurablePageCursor | None
    limit: int
    max_canonical_bytes: int


class RunCurrentCommand(TypedDict):
    type: Literal["run_current"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    expected_revision: str | None


class RunWaitPageCommand(TypedDict):
    type: Literal["run_wait_page"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    expected_revision: str | None
    cursor: DurablePageCursor | None
    limit: int
    max_canonical_bytes: int


class RunEffectPageCommand(TypedDict):
    type: Literal["run_effect_page"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    expected_revision: str | None
    cursor: DurablePageCursor | None
    limit: int
    max_canonical_bytes: int


class RunOccurrencePageCommand(TypedDict):
    type: Literal["run_occurrence_page"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    expected_revision: str | None
    cursor: DurablePageCursor | None
    limit: int
    max_canonical_bytes: int


class RunAttemptPageCommand(TypedDict):
    type: Literal["run_attempt_page"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    expected_revision: str | None
    cursor: DurablePageCursor | None
    limit: int
    max_canonical_bytes: int


class RunItemCommand(TypedDict):
    type: Literal["run_item"]
    control_version: Literal["telic.durable-control/1"]
    run_id: str
    expected_revision: str | None
    selector: DurableRunItemSelector
    max_canonical_bytes: int


DurableCommand = (
    StartRunCommand
    | ResumeRunCommand
    | TakeoverRunCommand
    | ActivateWaitCommand
    | ReleaseEffectCommand
    | ResolveEffectDurableCommand
    | CancelRunCommand
    | RunIndexPageCommand
    | RunCurrentCommand
    | RunWaitPageCommand
    | RunEffectPageCommand
    | RunOccurrencePageCommand
    | RunAttemptPageCommand
    | RunItemCommand
)


class RunBoundaryResponse(TypedDict):
    type: Literal["run_boundary"]
    boundary: DurableBoundary


class WaitActivatedResponse(TypedDict):
    type: Literal["wait_activated"]
    receipt: WaitActivationReceipt


class EffectResolvedResponse(TypedDict):
    type: Literal["effect_resolved"]
    receipt: EffectResolutionReceipt


class RunCancelledResponse(TypedDict):
    type: Literal["run_cancelled"]
    receipt: RunCancellationReceipt


class RunIndexPageResponse(TypedDict):
    type: Literal["run_index_page"]
    page: DurableQueryPage[DurableRunIndexSummary]


class DurableRunCurrentResponse(TypedDict):
    type: Literal["run_current"]
    observed_revision: str
    source_root: str
    current: DurableRunCurrent | None


class RunWaitPageResponse(TypedDict):
    type: Literal["run_wait_page"]
    run_id: str
    page: DurableQueryPage[DurableWaitSummary]


class RunEffectPageResponse(TypedDict):
    type: Literal["run_effect_page"]
    run_id: str
    page: DurableQueryPage[DurableEffectSummary]


class RunOccurrencePageResponse(TypedDict):
    type: Literal["run_occurrence_page"]
    run_id: str
    page: DurableQueryPage[DurableOccurrenceSummary]


class RunAttemptPageResponse(TypedDict):
    type: Literal["run_attempt_page"]
    run_id: str
    page: DurableQueryPage[DurableAttemptSummary]


class DurableRunItemResponse(TypedDict):
    type: Literal["run_item"]
    run_id: str
    observed_revision: str
    source_root: str
    item: DurableRunItem | None


DurableResponse = (
    RunBoundaryResponse
    | WaitActivatedResponse
    | EffectResolvedResponse
    | RunCancelledResponse
    | RunIndexPageResponse
    | DurableRunCurrentResponse
    | RunWaitPageResponse
    | RunEffectPageResponse
    | RunOccurrencePageResponse
    | RunAttemptPageResponse
    | DurableRunItemResponse
)


# ---------------------------------------------------------------------------
# Evolution & Live Evolution (M4)
# ---------------------------------------------------------------------------


class FixedRolloutMode(TypedDict):
    mode: Literal["fixed"]


class CanaryRolloutMode(TypedDict):
    mode: Literal["canary"]
    basis_points: int
    salt: str


class ShadowRolloutMode(TypedDict):
    mode: Literal["shadow"]
    comparison_policy: str


RolloutMode = FixedRolloutMode | CanaryRolloutMode | ShadowRolloutMode


class RolloutDecision(TypedDict):
    """One immutable future-selection decision."""

    decision_id: str
    fallback_plan: str
    target_plan: str
    mode: RolloutMode


class OccurrencePin(TypedDict):
    """Complete immutable rollout and execution lineage for one occurrence."""

    occurrence_id: str
    template_id: str
    decision_id: str
    plan_id: str
    execution_binding: ArtifactRef
    selection_id: str


ObservationOutcome = Literal["succeeded", "failed", "cancelled"]


class RolloutObservation(TypedDict):
    """One terminal observation for a pinned rollout occurrence."""

    observation_id: str
    decision_id: str
    occurrence_id: str
    plan_id: str
    outcome: ObservationOutcome
    evidence: ArtifactRef


class RolloutGate(TypedDict):
    """Deterministic promotion and rollback thresholds."""

    gate_id: str
    decision_id: str
    min_target_observations: int
    max_target_failures: int
    min_equivalent_shadows: int
    max_inequivalent_shadows: int


class MigrationRequest(TypedDict):
    """Semantic migration intent for one exact source epoch and adapter."""

    migration_id: str
    run_id: str
    from_plan: str
    to_plan: str
    plan_edge_id: str
    compatibility_id: str
    expected_source_epoch: int
    adapter_id: str
    adapter_revision: str


class RestartRequest(TypedDict):
    """Authorize a replacement Run under one exact new Plan."""

    restart_id: str
    replacement_run: str
    run_id: str
    from_plan: str
    expected_source_epoch: int
    to_plan: str
    input: ArtifactRef
    evidence: ArtifactRef


class ShadowRequest(TypedDict):
    """Isolated, non-authoritative shadow execution request."""

    comparison_id: str
    decision_id: str
    subject: str
    primary_plan: str
    shadow_plan: str
    driver_id: str
    driver_revision: str
    input: ArtifactRef
    comparison_policy: str


PatchOperationKind = Literal["add", "remove", "replace"]


class PatchOperation(TypedDict):
    kind: PatchOperationKind
    target: str
    before: str | None
    after: str | None


class PlanPatch(TypedDict):
    from_plan: str
    target: PlanCandidate
    operations: list[PatchOperation]
    evidence: ArtifactRef


class LatestCompatibleReferenceStrategy(TypedDict):
    strategy: Literal["latest_compatible"]


class PinnedReferenceStrategy(TypedDict):
    strategy: Literal["pinned"]
    revision_id: str


ReferenceStrategy = LatestCompatibleReferenceStrategy | PinnedReferenceStrategy


class SubflowReference(TypedDict):
    logical_ref: str
    local_definition: str
    input_schema: Schema
    output_schema: Schema
    strategy: ReferenceStrategy


class PlanTemplate(TypedDict):
    template_id: str
    base: PlanCandidate
    references: list[SubflowReference]


class LivePublicationCommand(TypedDict):
    logical_ref: str
    definition: Definition
    references: list[SubflowReference]
    evidence: ArtifactRecord


class ApplyPatchEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["apply_patch"]
    patch: PlanPatch


class SetRolloutEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["set_rollout"]
    decision: RolloutDecision


class SelectOccurrenceEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["select_occurrence"]
    occurrence_id: str
    selection_id: str
    execution_binding: ArtifactRef


class MigrateEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["migrate"]
    request: MigrationRequest


class RestartUnderNewPlanEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["restart_under_new_plan"]
    request: RestartRequest


class ShadowEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["shadow"]
    request: ShadowRequest


class ObserveEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["observe"]
    observation: RolloutObservation


class ApplyGateEvolutionCommand(TypedDict):
    control_version: Literal["telic.evolution-control/1"]
    command_id: str
    operation: Literal["apply_gate"]
    gate: RolloutGate
    next_decision_id: str


EvolutionCommand = (
    ApplyPatchEvolutionCommand
    | SetRolloutEvolutionCommand
    | SelectOccurrenceEvolutionCommand
    | MigrateEvolutionCommand
    | RestartUnderNewPlanEvolutionCommand
    | ShadowEvolutionCommand
    | ObserveEvolutionCommand
    | ApplyGateEvolutionCommand
)


class PublishDefinitionLiveCommand(TypedDict):
    control_version: Literal["telic.live-evolution-control/1"]
    command_id: str
    operation: Literal["publish_definition"]
    logical_ref: str
    definition: Definition
    references: list[SubflowReference]


class RegisterTemplateLiveCommand(TypedDict):
    control_version: Literal["telic.live-evolution-control/1"]
    command_id: str
    operation: Literal["register_template"]
    template: PlanTemplate


class PublishAndRelinkLiveCommand(TypedDict):
    control_version: Literal["telic.live-evolution-control/1"]
    command_id: str
    operation: Literal["publish_and_relink"]
    publication: LivePublicationCommand


class ApplyLiveCommand(TypedDict):
    control_version: Literal["telic.live-evolution-control/1"]
    command_id: str
    operation: Literal["apply"]
    template_id: str
    command: EvolutionCommand


LiveEvolutionCommand = (
    PublishDefinitionLiveCommand
    | RegisterTemplateLiveCommand
    | PublishAndRelinkLiveCommand
    | ApplyLiveCommand
)

GateOutcome = Literal["pending", "promote", "rollback"]


class SubflowRevision(TypedDict):
    revision_version: Literal["telic.subflow-revision/1"]
    revision_id: str
    logical_ref: str
    sequence: int
    definition: Definition
    references: list[SubflowReference]


class LinkedPlan(TypedDict):
    template_id: str
    plan: SealedPlan
    resolved_revisions: dict[str, str]


class LiveTemplateUpdate(TypedDict):
    template_id: str
    previous_plan_id: str
    current_plan_id: str
    decision_id: str | None
    advanced: bool


class LivePublicationReceipt(TypedDict):
    revision: SubflowRevision
    updates: list[LiveTemplateUpdate]


class PlanEdge(TypedDict):
    edge_id: str
    from_plan: str
    to_plan: str
    operations: list[PatchOperation]


class MigrationReceipt(TypedDict):
    request: MigrationRequest
    source_witness_id: str
    source_binding: ArtifactRef
    target_binding: ArtifactRef
    source_execution_fence: int
    target_epoch: int
    adapter_id: str
    adapter_revision: str
    from_schema: str
    to_schema: str
    output_state: ArtifactRef
    target_continuation: MigrationContinuation
    evidence: ArtifactRef


class RestartReceipt(TypedDict):
    request: RestartRequest
    source_witness_id: str
    target_plan: SealedPlan


class ShadowComparison(TypedDict):
    comparison_id: str
    subject: str
    decision_id: str
    primary_plan: str
    shadow_plan: str
    driver_id: str
    driver_revision: str
    comparison_policy: str
    primary_digest: str
    shadow_digest: str
    equivalent: bool
    evidence: ArtifactRef


class RolloutEvaluation(TypedDict):
    evaluation_id: str
    gate: RolloutGate
    target_observations: int
    target_failures: int
    equivalent_shadows: int
    inequivalent_shadows: int
    outcome: GateOutcome
    evidence_ids: list[str]


class RolloutTransition(TypedDict):
    transition_id: str
    from_decision: str
    to_decision: str
    evaluation: RolloutEvaluation


class DefinitionPublishedOutcome(TypedDict):
    result: Literal["definition_published"]
    revision: SubflowRevision


class TemplateRegisteredOutcome(TypedDict):
    result: Literal["template_registered"]
    linked: LinkedPlan


class PublicationAppliedOutcome(TypedDict):
    result: Literal["publication_applied"]
    receipt: LivePublicationReceipt


class PatchAppliedOutcome(TypedDict):
    result: Literal["patch_applied"]
    edge: PlanEdge


class AppliedOutcome(TypedDict):
    result: Literal["applied"]


class OccurrenceSelectedOutcome(TypedDict):
    result: Literal["occurrence_selected"]
    pin: OccurrencePin


class MigratedOutcome(TypedDict):
    result: Literal["migrated"]
    receipt: MigrationReceipt


class RestartAuthorizedOutcome(TypedDict):
    result: Literal["restart_authorized"]
    receipt: RestartReceipt


class ShadowRecordedOutcome(TypedDict):
    result: Literal["shadow_recorded"]
    comparison: ShadowComparison


class GateAppliedOutcome(TypedDict):
    result: Literal["gate_applied"]
    transition: RolloutTransition


LiveEvolutionOutcome = (
    DefinitionPublishedOutcome
    | TemplateRegisteredOutcome
    | PublicationAppliedOutcome
    | PatchAppliedOutcome
    | AppliedOutcome
    | OccurrenceSelectedOutcome
    | MigratedOutcome
    | RestartAuthorizedOutcome
    | ShadowRecordedOutcome
    | GateAppliedOutcome
)

EvolutionStateFamily = Literal[
    "definition_current",
    "definition_compatibility_current",
    "definition_record",
    "dependency_current",
    "template_current",
    "link_record",
    "plan_record",
    "edge_record",
    "rollout_current",
    "rollout_evidence_current",
    "rollout_decision",
    "occurrence_current",
    "selection_current",
    "migration_record",
    "restart_record",
    "shadow_record",
    "shadow_subject_current",
    "observation_record",
    "observation_occurrence_current",
    "evidence_current",
    "decision_transition_current",
    "transition_record",
]


class EvolutionMutationWrite(TypedDict):
    family: EvolutionStateFamily
    storage_key: str
    value_id: str


class EvolutionPersistenceCommand(TypedDict):
    persistence_version: Literal["telic.evolution-persistence-command/1"]
    persistence_id: str
    evolution_id: str
    command: LiveEvolutionCommand


class EvolutionPersistenceReceipt(TypedDict):
    receipt_version: Literal["telic.evolution-persistence-receipt/1"]
    receipt_id: str
    command: EvolutionPersistenceCommand
    parent_current_id: str | None
    source_witness_id: str | None
    outcome: LiveEvolutionOutcome
    mutations: list[EvolutionMutationWrite]
    mutation_id: str


class EvolutionCommit(TypedDict):
    observed_revision: str
    committed_revision: str | None
    receipt: EvolutionPersistenceReceipt


# ---------------------------------------------------------------------------
# Virtual Work (M3)
# ---------------------------------------------------------------------------


class WaitParkReason(TypedDict):
    kind: Literal["wait"]
    key: str


class DependencyParkReason(TypedDict):
    kind: Literal["dependency"]
    work_id: str


class BudgetParkReason(TypedDict):
    kind: Literal["budget"]
    account: str


class CapabilityParkReason(TypedDict):
    kind: Literal["capability"]
    capability: str


class BackpressureParkReason(TypedDict):
    kind: Literal["backpressure"]
    domain: str


ParkReason = (
    WaitParkReason
    | DependencyParkReason
    | BudgetParkReason
    | CapabilityParkReason
    | BackpressureParkReason
)


class SucceededWorkResolution(TypedDict):
    resolution: Literal["succeeded"]
    result: ArtifactRef


class RetryWorkResolution(TypedDict):
    resolution: Literal["retry"]
    error: ArtifactRef
    next_reason: ParkReason | None


class ParkedWorkResolution(TypedDict):
    resolution: Literal["parked"]
    reason: ParkReason


class FailedWorkResolution(TypedDict):
    resolution: Literal["failed"]
    error: ArtifactRef


class CancelledWorkResolution(TypedDict):
    resolution: Literal["cancelled"]
    reason: ArtifactRef


WorkResolution = (
    SucceededWorkResolution
    | RetryWorkResolution
    | ParkedWorkResolution
    | FailedWorkResolution
    | CancelledWorkResolution
)

RecoveryWorkResolution = (
    RetryWorkResolution | FailedWorkResolution | CancelledWorkResolution
)

WorkOccurrenceState = Literal[
    "claimed", "succeeded", "retried", "parked", "failed", "cancelled"
]


class WorkItem(TypedDict):
    """One materialized provider-neutral virtual work item."""

    work_id: str
    region_id: str
    run_id: str
    payload: ArtifactRef
    capability: str | None
    priority: int
    cost: int


class VirtualClaimLease(TypedDict):
    """Fenced worker capacity-slot lease."""

    resource: str
    owner: str
    epoch: int
    expires_at: int


class ClaimedWork(TypedDict):
    """One active work occurrence and its current capacity-slot lease."""

    item: WorkItem
    owner: str
    epoch: int
    occurrence_id: str
    plan_id: str
    execution_binding: ArtifactRef
    lease: VirtualClaimLease


class WorkOccurrence(TypedDict):
    """Binding-pinned M3 work attempt returned by a control transport."""

    occurrence_version: str
    occurrence_id: str
    work_id: str
    region_id: str
    run_id: str
    owner: str
    epoch: int
    lease_epoch: int
    plan_id: str
    execution_binding: ArtifactRef
    state: WorkOccurrenceState
    result: ArtifactRef | None
    error: ArtifactRef | None
    next_reason: ParkReason | None


class WorkResolutionCommand(TypedDict):
    """Idempotent owner/epoch-fenced M3 resolution command."""

    control_version: str
    command_id: str
    work_id: str
    owner: str
    epoch: int
    expected_lease_epoch: int
    clock: ClockObservationRef
    resolution: WorkResolution


class VirtualCursor(TypedDict):
    """Opaque provider-owned region cursor."""

    version: str
    position: str
    exhausted: bool


class RegionSourceBinding(TypedDict):
    """Exact operation, adapter binding, and implementation revision."""

    operation: str
    binding: str
    revision: str


class RegionSourceCheckpoint(TypedDict):
    """Exact source generation and cursor observed by a migration."""

    source: RegionSourceBinding
    cursor: VirtualCursor


class VirtualRegion(TypedDict):
    """One active or retired virtual source region."""

    region_id: str
    run_id: str
    source: RegionSourceBinding
    source_artifact: ArtifactRef
    cursor: VirtualCursor
    estimated_total: int | None


RegionMigrationKind = Literal["split", "merge"]


class RegionMigrationRequest(TypedDict):
    """Caller request for an opaque-cursor split or merge plan."""

    migration_id: str
    kind: RegionMigrationKind
    source_region_ids: list[str]
    target_count: int
    migration_binding: str
    migration_revision: str


class RegionMigrationPlan(TypedDict):
    """Adapter-produced split/merge plan with coverage evidence."""

    migration_version: str
    migration_id: str
    kind: RegionMigrationKind
    expected_sources: dict[str, RegionSourceCheckpoint]
    targets: list[VirtualRegion]
    migration_binding: str
    migration_revision: str
    coverage_evidence: ArtifactRef


class RegionMigrationCommand(TypedDict):
    """Idempotent region migration control command."""

    control_version: str
    command_id: str
    plan: RegionMigrationPlan


class RegionMigrationReceipt(TypedDict):
    """Durable source retirement and target activation receipt."""

    plan: RegionMigrationPlan
    retired_regions: list[str]
    active_targets: list[str]


class ExactReplayAvailability(TypedDict):
    mode: Literal["exact"]


class RehydratableReplayAvailability(TypedDict):
    mode: Literal["rehydratable"]
    manifest_id: str


class SummaryOnlyReplayAvailability(TypedDict):
    mode: Literal["summary_only"]


ReplayAvailability = (
    ExactReplayAvailability
    | RehydratableReplayAvailability
    | SummaryOnlyReplayAvailability
)


class VirtualCompletionSummary(TypedDict):
    """Bounded projection of one completed virtual region."""

    region_id: str
    run_id: str
    occurrence_count: int
    work_count: int
    succeeded_count: int
    failed_count: int
    cancelled_count: int
    output_digest: str
    evidence_digest: str
    retained_debug_index_digest: str


class VirtualArchiveBinding(TypedDict):
    """One immutable Rust archive provider generation."""

    binding: str
    revision: str


class VirtualCompactionCertificate(TypedDict):
    """Verified witness retaining exact archived-history interpretation data."""

    certificate_version: str
    certificate_id: str
    source_causal_cut: list[str]
    summary: VirtualCompletionSummary
    summary_state_digest: str
    occurrence_root_digest: str
    parent_work_index_root_digest: str
    work_index_updates_digest: str
    work_index_root_digest: str
    command_root_digest: str | None
    command_count: int
    unresolved_obligations: list[str]
    retained_execution_bindings: list[ArtifactRef]
    replay_availability: ReplayAvailability
    rehydration_manifest: ResourceHandle
    archive: VirtualArchiveBinding


class VirtualCompactionCommand(TypedDict):
    """Idempotent completed-region compaction request."""

    control_version: str
    command_id: str
    region_id: str
    source_causal_cut: list[str]
    work_ids: list[str]
    occurrence_ids: list[str]
    archived_command_ids: list[str]
    archive: VirtualArchiveBinding


class VirtualRehydrationCommand(TypedDict):
    """Idempotent exact occurrence-selection request."""

    control_version: str
    command_id: str
    certificate_id: str
    occurrence_ids: list[str]


class VirtualRehydrationReceipt(TypedDict):
    """Exact occurrence identities restored into the hot projection."""

    command: VirtualRehydrationCommand
    restored_occurrence_ids: list[str]


class VirtualClaimCommand(TypedDict):
    """Idempotent worker capacity-slot claim request."""

    control_version: str
    command_id: str
    owner: str
    slot_id: str
    execution_binding: ArtifactRef
    capabilities: list[str]
    clock: ClockObservationRef
    lease_ttl: int


class VirtualLeaseRenewalCommand(TypedDict):
    """Idempotent active-claim lease renewal request."""

    control_version: str
    command_id: str
    work_id: str
    owner: str
    epoch: int
    expected_lease_epoch: int
    clock: ClockObservationRef
    lease_ttl: int


class VirtualLeaseRenewalReceipt(TypedDict):
    """New lease fence committed for one active claim."""

    command: VirtualLeaseRenewalCommand
    clock_observation: ClockObservation
    lease: VirtualClaimLease


class VirtualRecoveryCommand(TypedDict):
    """Explicit retry, fail, or cancel decision for an expired claim."""

    control_version: str
    command_id: str
    work_id: str
    expected_owner: str
    expected_epoch: int
    expected_lease_epoch: int
    clock: ClockObservationRef
    resolution: RecoveryWorkResolution


class VirtualRecoveryReceipt(TypedDict):
    """Expired occurrence after its admitted recovery disposition."""

    command: VirtualRecoveryCommand
    clock_observation: ClockObservation
    occurrence: WorkOccurrence


class VirtualRunWeightCommand(TypedDict):
    """Idempotent future Run scheduling-share update."""

    control_version: str
    command_id: str
    run_id: str
    weight: int


class VirtualRunWeightReceipt(TypedDict):
    """Previous and current Run scheduling weights."""

    command: VirtualRunWeightCommand
    previous_weight: int
    current_weight: int


# ---------------------------------------------------------------------------
# Engine RPC Protocol Envelopes (telic.engine/1)
# ---------------------------------------------------------------------------


class SealEngineRequest(TypedDict):
    type: Literal["seal"]
    candidate: PlanCandidate


class SealResourceEngineRequest(TypedDict):
    type: Literal["seal_resource"]
    candidate: ResourceCandidate


class VerifyWaitActivationEngineRequest(TypedDict):
    type: Literal["verify_wait_activation"]
    activation: WaitActivation


class VerifyDurableCommandEngineRequest(TypedDict):
    type: Literal["verify_durable_command"]
    command: DurableCommand


class ObserveClockEngineRequest(TypedDict):
    type: Literal["observe_clock"]
    target: EngineClockTarget
    run_id: str


class VerifyEvolutionCommandEngineRequest(TypedDict):
    type: Literal["verify_evolution_command"]
    command: EvolutionCommand


class VerifyLiveEvolutionCommandEngineRequest(TypedDict):
    type: Literal["verify_live_evolution_command"]
    command: LiveEvolutionCommand


class ExecuteDurableEngineRequest(TypedDict):
    type: Literal["execute_durable"]
    target: EngineDurableTarget
    command: DurableCommand


class ExecuteLiveEvolutionEngineRequest(TypedDict):
    type: Literal["execute_live_evolution"]
    target: EngineEvolutionTarget
    evolution_id: str
    command: LiveEvolutionCommand


class RunEngineRequest(TypedDict):
    type: Literal["run"]
    plan: SealedPlan
    input: Json
    plugin: EnginePluginTarget
    run_id: str


EngineRequest = (
    SealEngineRequest
    | SealResourceEngineRequest
    | VerifyWaitActivationEngineRequest
    | VerifyDurableCommandEngineRequest
    | ObserveClockEngineRequest
    | VerifyEvolutionCommandEngineRequest
    | VerifyLiveEvolutionCommandEngineRequest
    | ExecuteDurableEngineRequest
    | ExecuteLiveEvolutionEngineRequest
    | RunEngineRequest
)


class SealedEngineResponse(TypedDict):
    type: Literal["sealed"]
    plan: SealedPlan


class SealedResourceEngineResponse(TypedDict):
    type: Literal["sealed_resource"]
    resource: ResourceHandle


class VerifiedWaitActivationEngineResponse(TypedDict):
    type: Literal["verified_wait_activation"]
    activation: WaitActivation


class VerifiedDurableCommandEngineResponse(TypedDict):
    type: Literal["verified_durable_command"]
    command: DurableCommand


class ClockObservedEngineResponse(TypedDict):
    type: Literal["clock_observed"]
    result: ClockObservationResult


class VerifiedEvolutionCommandEngineResponse(TypedDict):
    type: Literal["verified_evolution_command"]
    command: EvolutionCommand


class VerifiedLiveEvolutionCommandEngineResponse(TypedDict):
    type: Literal["verified_live_evolution_command"]
    command: LiveEvolutionCommand


class DurableExecutedEngineResponse(TypedDict):
    type: Literal["durable_executed"]
    response: DurableResponse


class LiveEvolutionExecutedEngineResponse(TypedDict):
    type: Literal["live_evolution_executed"]
    commit: EvolutionCommit


class ExecutionBoundaryEngineResponse(TypedDict):
    type: Literal["execution_boundary"]
    execution: ExecutionOutcome


EngineResponse = (
    SealedEngineResponse
    | SealedResourceEngineResponse
    | VerifiedWaitActivationEngineResponse
    | VerifiedDurableCommandEngineResponse
    | ClockObservedEngineResponse
    | VerifiedEvolutionCommandEngineResponse
    | VerifiedLiveEvolutionCommandEngineResponse
    | DurableExecutedEngineResponse
    | LiveEvolutionExecutedEngineResponse
    | ExecutionBoundaryEngineResponse
)


class EngineTransportSuccess(TypedDict):
    """Complete accepted request echo and closed Engine response."""

    request: EngineRequest
    response: EngineResponse


class EngineTransport(Protocol):
    """Single custom transport seam shared by all Engine operations."""

    def exchange(self, request: EngineRequest) -> EngineTransportSuccess:
        """Exchange one complete strict request snapshot."""
        ...
