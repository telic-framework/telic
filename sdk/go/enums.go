package telic

// ComponentOutputArtifactKind is the frozen Artifact kind for ordinary JSON component outputs.
const ComponentOutputArtifactKind = "telic.component-output/1"

// EngineFailureCategory classifies a closed Engine semantic or transport failure.
type EngineFailureCategory string

const (
	FailureCategoryTransportFailure      EngineFailureCategory = "transport_failure"
	FailureCategoryValidation            EngineFailureCategory = "validation"
	FailureCategoryContractViolation     EngineFailureCategory = "contract_violation"
	FailureCategoryAdmissionDenied       EngineFailureCategory = "admission_denied"
	FailureCategoryConflict              EngineFailureCategory = "conflict"
	FailureCategoryNotFound              EngineFailureCategory = "not_found"
	FailureCategoryExpectedPluginFailure EngineFailureCategory = "expected_plugin_failure"
	FailureCategoryPluginDefect          EngineFailureCategory = "plugin_defect"
	FailureCategorySubstrateFailure      EngineFailureCategory = "substrate_failure"
	FailureCategoryCancelled             EngineFailureCategory = "cancelled"
	FailureCategoryTimedOut              EngineFailureCategory = "timed_out"
	FailureCategoryUnknownWorldOutcome   EngineFailureCategory = "unknown_world_outcome"
)

// EnginePhase identifies the closed Engine execution phase where a failure occurred.
type EnginePhase string

const (
	EnginePhaseTransport                  EnginePhase = "transport"
	EnginePhaseDecodeRequest              EnginePhase = "decode_request"
	EnginePhaseValidateRequest            EnginePhase = "validate_request"
	EnginePhaseSealPlan                   EnginePhase = "seal_plan"
	EnginePhaseVerifyPlan                 EnginePhase = "verify_plan"
	EnginePhaseSealResource               EnginePhase = "seal_resource"
	EnginePhaseVerifyWaitActivation       EnginePhase = "verify_wait_activation"
	EnginePhaseVerifyDurableCommand       EnginePhase = "verify_durable_command"
	EnginePhaseObserveClock               EnginePhase = "observe_clock"
	EnginePhaseVerifyEvolutionCommand     EnginePhase = "verify_evolution_command"
	EnginePhaseVerifyLiveEvolutionCommand EnginePhase = "verify_live_evolution_command"
	EnginePhaseExecutePlan                EnginePhase = "execute_plan"
	EnginePhaseExecuteDurable             EnginePhase = "execute_durable"
	EnginePhaseExecuteLiveEvolution       EnginePhase = "execute_live_evolution"
	EnginePhasePluginDescribe             EnginePhase = "plugin_describe"
	EnginePhasePluginCall                 EnginePhase = "plugin_call"
	EnginePhaseEffectPrepare              EnginePhase = "effect_prepare"
	EnginePhaseEffectDispatch             EnginePhase = "effect_dispatch"
	EnginePhaseEffectReconcile            EnginePhase = "effect_reconcile"
	EnginePhaseEncodeResponse             EnginePhase = "encode_response"
)

// EngineContractSide identifies which contract boundary failed validation.
type EngineContractSide string

const (
	ContractSideSchema EngineContractSide = "schema"
	ContractSideInput  EngineContractSide = "input"
	ContractSideOutput EngineContractSide = "output"
)

// EngineRetryDisposition states the closed caller recovery disposition.
type EngineRetryDisposition string

const (
	RetryDispositionNever            EngineRetryDisposition = "never"
	RetryDispositionCorrectAndRetry  EngineRetryDisposition = "correct_and_retry"
	RetryDispositionRefreshAndRetry  EngineRetryDisposition = "refresh_and_retry"
	RetryDispositionRetrySameRequest EngineRetryDisposition = "retry_same_request"
	RetryDispositionReconcile        EngineRetryDisposition = "reconcile"
)

// MutationKind classifies whether an abstract Effect can change the external world.
type MutationKind string

const (
	MutationObservational MutationKind = "observational"
	MutationMutating      MutationKind = "mutating"
)

// DispatchPolicy determines when an Effect intent may dispatch.
type DispatchPolicy string

const (
	DispatchEager         DispatchPolicy = "eager"
	DispatchOnScopeCommit DispatchPolicy = "on_scope_commit"
	DispatchExplicit      DispatchPolicy = "explicit"
)

// ReconciliationMode determines how an ambiguous Effect outcome can be reconciled.
type ReconciliationMode string

const (
	ReconciliationQueryable          ReconciliationMode = "queryable"
	ReconciliationExternallyAttested ReconciliationMode = "externally_attested"
	ReconciliationHuman              ReconciliationMode = "human"
	ReconciliationImpossible         ReconciliationMode = "impossible"
)

// ReconciliationResolution is the closed terminal reconciliation outcome for a claimed Effect.
type ReconciliationResolution string

const (
	ResolutionApplied    ReconciliationResolution = "resolved_applied"
	ResolutionNotApplied ReconciliationResolution = "resolved_not_applied"
)

// ExpressionKind selects the closed telic.ir/1 expression variant.
type ExpressionKind string

const (
	ExpressionKindInput   ExpressionKind = "input"
	ExpressionKindLiteral ExpressionKind = "literal"
	ExpressionKindBinding ExpressionKind = "binding"
	ExpressionKindObject  ExpressionKind = "object"
	ExpressionKindArray   ExpressionKind = "array"
)

// OperationKind selects the closed telic.ir/1 step operation variant.
type OperationKind string

const (
	OperationKindCall   OperationKind = "call"
	OperationKindInvoke OperationKind = "invoke"
	OperationKindWait   OperationKind = "wait"
	OperationKindEffect OperationKind = "effect"
	OperationKindScope  OperationKind = "scope"
)

// WaitSpecKind selects the closed telic.ir/1 wait specification variant.
type WaitSpecKind string

const (
	WaitSpecKindSignal WaitSpecKind = "signal"
	WaitSpecKindTimer  WaitSpecKind = "timer"
	WaitSpecKindInput  WaitSpecKind = "input"
)

// ExecutionStatus selects the closed Embedded execution boundary variant.
type ExecutionStatus string

const (
	ExecutionStatusCompleted               ExecutionStatus = "completed"
	ExecutionStatusSuspended               ExecutionStatus = "suspended"
	ExecutionStatusReleaseRequired         ExecutionStatus = "release_required"
	ExecutionStatusReconciliationRequired  ExecutionStatus = "reconciliation_required"
	ExecutionStatusCulminationInconclusive ExecutionStatus = "culmination_inconclusive"
)

// CriterionVerdictStatus is the closed tri-state verdict produced by a ScopeCriterion.
type CriterionVerdictStatus string

const (
	CriterionVerdictSatisfied    CriterionVerdictStatus = "satisfied"
	CriterionVerdictUnsatisfied  CriterionVerdictStatus = "unsatisfied"
	CriterionVerdictInconclusive CriterionVerdictStatus = "inconclusive"
)

// RunFailureClass classifies a terminal Run failure.
type RunFailureClass string

const (
	RunFailureClassDeclaredFailure         RunFailureClass = "declared_failure"
	RunFailureClassRuntimeDefect           RunFailureClass = "runtime_defect"
	RunFailureClassSubstrate               RunFailureClass = "substrate"
	RunFailureClassCulminationUnconvergedC RunFailureClass = RunFailureClassCulminationUnconverged
)

// ContinuationStatus is the closed durable Continuation lifecycle state.
type ContinuationStatus string

const (
	ContinuationStatusReady     ContinuationStatus = "ready"
	ContinuationStatusWaiting   ContinuationStatus = "waiting"
	ContinuationStatusRunning   ContinuationStatus = "running"
	ContinuationStatusCompleted ContinuationStatus = "completed"
	ContinuationStatusFailed    ContinuationStatus = "failed"
	ContinuationStatusCancelled ContinuationStatus = "cancelled"
)

// RunExecutionStatusKind selects the closed Run execution axis variant.
type RunExecutionStatusKind string

const (
	RunExecutionStatusActive    RunExecutionStatusKind = "active"
	RunExecutionStatusCompleted RunExecutionStatusKind = "completed"
	RunExecutionStatusFailed    RunExecutionStatusKind = "failed"
	RunExecutionStatusCancelled RunExecutionStatusKind = "cancelled"
)

// WorldSettlementStatus is the closed Run world-settlement aggregate axis.
type WorldSettlementStatus string

const (
	WorldSettlementSettled            WorldSettlementStatus = "settled"
	WorldSettlementPending            WorldSettlementStatus = "pending"
	WorldSettlementUnknown            WorldSettlementStatus = "unknown"
	WorldSettlementGovernanceRequired WorldSettlementStatus = "governance_required"
)

// WaitState is the closed durable wait lifecycle state.
type WaitState string

const (
	WaitStatePending   WaitState = "pending"
	WaitStateCompleted WaitState = "completed"
	WaitStateCancelled WaitState = "cancelled"
)

// OutboxState is the closed durable Effect outbox lifecycle state.
type OutboxState string

const (
	OutboxStatePending                OutboxState = "pending"
	OutboxStateClaimed                OutboxState = "claimed"
	OutboxStateApplied                OutboxState = "applied"
	OutboxStateNotApplied             OutboxState = "not_applied"
	OutboxStateUnknown                OutboxState = "unknown"
	OutboxStateCancelledBeforeRelease OutboxState = "cancelled_before_release"
)

// EffectExecutionAvailability records whether a historical Effect handler remains available.
type EffectExecutionAvailability string

const (
	EffectExecutionAvailable   EffectExecutionAvailability = "available"
	EffectExecutionUnavailable EffectExecutionAvailability = "unavailable"
)

// ReconciliationState is the closed Effect reconciliation progress state.
type ReconciliationState string

const (
	ReconciliationNotRequired        ReconciliationState = "not_required"
	ReconciliationPending            ReconciliationState = "pending"
	ReconciliationResolved           ReconciliationState = "resolved"
	ReconciliationGovernanceRequired ReconciliationState = "governance_required"
)

// ComponentOccurrenceState is the closed durable component occurrence state.
type ComponentOccurrenceState string

const (
	ComponentOccurrencePending   ComponentOccurrenceState = "pending"
	ComponentOccurrenceCompleted ComponentOccurrenceState = "completed"
)

// ComponentOutcomeKind selects the closed component occurrence outcome variant.
type ComponentOutcomeKind string

const (
	ComponentOutcomeSucceeded       ComponentOutcomeKind = "succeeded"
	ComponentOutcomeExpectedFailure ComponentOutcomeKind = "expected_failure"
)

// OperationAttemptState is the closed provider Attempt lifecycle state.
type OperationAttemptState string

const (
	OperationAttemptRunning    OperationAttemptState = "running"
	OperationAttemptCompleted  OperationAttemptState = "completed"
	OperationAttemptSuperseded OperationAttemptState = "superseded"
)

// DurableBoundaryStatus selects the closed durable Run execution boundary variant.
type DurableBoundaryStatus string

const (
	DurableBoundarySuspended               DurableBoundaryStatus = "suspended"
	DurableBoundaryReconciliationRequired  DurableBoundaryStatus = "reconciliation_required"
	DurableBoundaryEffectUnavailable       DurableBoundaryStatus = "effect_unavailable"
	DurableBoundaryEffectNotApplied        DurableBoundaryStatus = "effect_not_applied"
	DurableBoundaryReleaseRequired         DurableBoundaryStatus = "release_required"
	DurableBoundaryCompleted               DurableBoundaryStatus = "completed"
	DurableBoundaryFailed                  DurableBoundaryStatus = "failed"
	DurableBoundaryCancelled               DurableBoundaryStatus = "cancelled"
	DurableBoundaryCulminationInconclusive DurableBoundaryStatus = "culmination_inconclusive"
)

// DurableRunItemKind selects the closed exact Run-owned leaf variant.
type DurableRunItemKind string

const (
	DurableRunItemWait       DurableRunItemKind = "wait"
	DurableRunItemEffect     DurableRunItemKind = "effect"
	DurableRunItemOccurrence DurableRunItemKind = "occurrence"
	DurableRunItemAttempt    DurableRunItemKind = "attempt"
)

// DurableResponseType selects the closed durable control response variant.
type DurableResponseType string

const (
	DurableResponseRunBoundary       DurableResponseType = "run_boundary"
	DurableResponseWaitActivated     DurableResponseType = "wait_activated"
	DurableResponseEffectResolved    DurableResponseType = "effect_resolved"
	DurableResponseRunCancelled      DurableResponseType = "run_cancelled"
	DurableResponseRunIndexPage      DurableResponseType = "run_index_page"
	DurableResponseRunCurrent        DurableResponseType = "run_current"
	DurableResponseRunWaitPage       DurableResponseType = "run_wait_page"
	DurableResponseRunEffectPage     DurableResponseType = "run_effect_page"
	DurableResponseRunOccurrencePage DurableResponseType = "run_occurrence_page"
	DurableResponseRunAttemptPage    DurableResponseType = "run_attempt_page"
	DurableResponseRunItem           DurableResponseType = "run_item"
)

// LiveEvolutionOutcomeResult selects the closed live-evolution outcome variant.
type LiveEvolutionOutcomeResult string

const (
	LiveEvolutionDefinitionPublished LiveEvolutionOutcomeResult = "definition_published"
	LiveEvolutionTemplateRegistered  LiveEvolutionOutcomeResult = "template_registered"
	LiveEvolutionPublicationApplied  LiveEvolutionOutcomeResult = "publication_applied"
	LiveEvolutionPatchApplied        LiveEvolutionOutcomeResult = "patch_applied"
	LiveEvolutionApplied             LiveEvolutionOutcomeResult = "applied"
	LiveEvolutionOccurrenceSelected  LiveEvolutionOutcomeResult = "occurrence_selected"
	LiveEvolutionMigrated            LiveEvolutionOutcomeResult = "migrated"
	LiveEvolutionRestartAuthorized   LiveEvolutionOutcomeResult = "restart_authorized"
	LiveEvolutionShadowRecorded      LiveEvolutionOutcomeResult = "shadow_recorded"
	LiveEvolutionGateApplied         LiveEvolutionOutcomeResult = "gate_applied"
)

// GateOutcome is the closed deterministic rollout gate decision.
type GateOutcome string

const (
	GateOutcomePending  GateOutcome = "pending"
	GateOutcomePromote  GateOutcome = "promote"
	GateOutcomeRollback GateOutcome = "rollback"
)

// PatchOperationKind selects the closed structural Plan patch operation kind.
type PatchOperationKind string

const (
	PatchOperationAdd     PatchOperationKind = "add"
	PatchOperationRemove  PatchOperationKind = "remove"
	PatchOperationReplace PatchOperationKind = "replace"
)
