package telic

import (
	"encoding/json"
	"fmt"
	"maps"
	"reflect"
	"slices"
	"strings"
)

// Codec encodes and decodes one Go application type across the strict JSONValue boundary.
type Codec[T any] interface {
	Encode(value T) (JSONValue, error)
	Decode(value JSONValue) (T, error)
}

// JSONCodec is the default strict-JSON Codec for any JSON-serializable Go type T.
type JSONCodec[T any] struct{}

// Encode encodes value into a validated strict JSONValue.
func (JSONCodec[T]) Encode(value T) (JSONValue, error) {
	return MarshalJSONValue(value)
}

// Decode strictly decodes a JSONValue into T.
func (JSONCodec[T]) Decode(value JSONValue) (T, error) {
	return DecodeJSONValue[T](value)
}

// Binding is a compile-time typed handle for a local Flow binding name.
type Binding[T any] struct {
	name string
}

// NewBinding creates a typed binding handle for name.
func NewBinding[T any](name string) Binding[T] {
	return Binding[T]{name: name}
}

// Name returns the wire binding identifier.
func (binding Binding[T]) Name() string {
	return binding.name
}

// Expr returns a telic.ir/1 binding expression referencing this binding.
func (binding Binding[T]) Expr() Expression {
	return BindingExpr(binding.name)
}

// ComponentRef is a compile-time typed handle for a declared component contract.
type ComponentRef[In, Out any] struct {
	ID                 string
	InputSchema        Schema
	OutputSchema       Schema
	OutputArtifactKind string
	Requirements       map[string]string
}

// NewComponentRef constructs a ComponentRef with explicit schemas and required output Artifact kind.
func NewComponentRef[In, Out any](
	id string,
	inputSchema, outputSchema Schema,
	outputArtifactKind string,
	requirements map[string]string,
) ComponentRef[In, Out] {
	return ComponentRef[In, Out]{
		ID:                 id,
		InputSchema:        inputSchema,
		OutputSchema:       outputSchema,
		OutputArtifactKind: outputArtifactKind,
		Requirements:       cloneStrings(requirements),
	}
}

// NewComponentRefDerived constructs a ComponentRef whose Draft 2020-12 schemas are derived from In and Out.
func NewComponentRefDerived[In, Out any](
	id string,
	outputArtifactKind string,
	requirements map[string]string,
) (ComponentRef[In, Out], error) {
	inSchema, err := SchemaFor[In]()
	if err != nil {
		return ComponentRef[In, Out]{}, fmt.Errorf("component %q input schema: %w", id, err)
	}
	outSchema, err := SchemaFor[Out]()
	if err != nil {
		return ComponentRef[In, Out]{}, fmt.Errorf("component %q output schema: %w", id, err)
	}
	return NewComponentRef[In, Out](id, inSchema, outSchema, outputArtifactKind, requirements), nil
}

// EffectRef is a compile-time typed handle for a declared abstract Effect contract.
type EffectRef[In, Out any] struct {
	ID           string
	InputSchema  Schema
	OutputSchema Schema
	Profile      EffectProfile
	Requirements map[string]string
}

// NewEffectRef constructs an EffectRef with explicit schemas and EffectProfile.
func NewEffectRef[In, Out any](
	id string,
	inputSchema, outputSchema Schema,
	profile EffectProfile,
	requirements map[string]string,
) EffectRef[In, Out] {
	return EffectRef[In, Out]{
		ID:           id,
		InputSchema:  inputSchema,
		OutputSchema: outputSchema,
		Profile:      profile,
		Requirements: cloneStrings(requirements),
	}
}

// NewEffectRefDerived constructs an EffectRef whose Draft 2020-12 schemas are derived from In and Out.
func NewEffectRefDerived[In, Out any](
	id string,
	profile EffectProfile,
	requirements map[string]string,
) (EffectRef[In, Out], error) {
	inSchema, err := SchemaFor[In]()
	if err != nil {
		return EffectRef[In, Out]{}, fmt.Errorf("effect %q input schema: %w", id, err)
	}
	outSchema, err := SchemaFor[Out]()
	if err != nil {
		return EffectRef[In, Out]{}, fmt.Errorf("effect %q output schema: %w", id, err)
	}
	return NewEffectRef[In, Out](id, inSchema, outSchema, profile, requirements), nil
}

// TypedPlanCandidate pairs an unsealed PlanCandidate with compile-time In and Out types.
type TypedPlanCandidate[In, Out any] struct {
	Candidate PlanCandidate
}

// WrapTypedCandidate attaches compile-time In and Out types to an existing PlanCandidate.
func WrapTypedCandidate[In, Out any](candidate PlanCandidate) TypedPlanCandidate[In, Out] {
	return TypedPlanCandidate[In, Out]{Candidate: candidate}
}

// TypedPlan pairs a Rust-sealed Plan with compile-time In and Out types.
type TypedPlan[In, Out any] struct {
	Plan SealedPlan
}

// WrapTypedPlan attaches compile-time In and Out types to an existing SealedPlan.
func WrapTypedPlan[In, Out any](plan SealedPlan) TypedPlan[In, Out] {
	return TypedPlan[In, Out]{Plan: plan}
}

// PlanID returns the Rust-sealed content-addressed Plan identity.
func (plan TypedPlan[In, Out]) PlanID() string {
	return plan.Plan.PlanID
}

// TypedFlowBuilder is a thin compile-time typed facade over FlowBuilder that emits
// byte-identical telic.ir/1 PlanCandidates.
type TypedFlowBuilder[In, Out any] struct {
	builder *FlowBuilder
}

// NewTypedFlow starts a typed FlowBuilder with explicit Draft 2020-12 input and output schemas.
func NewTypedFlow[In, Out any](name string, inputSchema, outputSchema Schema) *TypedFlowBuilder[In, Out] {
	return &TypedFlowBuilder[In, Out]{
		builder: NewFlow(name, inputSchema, outputSchema),
	}
}

// NewTypedFlowDerived starts a typed FlowBuilder whose Draft 2020-12 schemas are derived from In and Out.
// For cross-language Plans that must share an exact PlanId across SDKs, prefer explicit frozen Schemas.
func NewTypedFlowDerived[In, Out any](name string) (*TypedFlowBuilder[In, Out], error) {
	inSchema, err := SchemaFor[In]()
	if err != nil {
		return nil, fmt.Errorf("flow %q input schema: %w", name, err)
	}
	outSchema, err := SchemaFor[Out]()
	if err != nil {
		return nil, fmt.Errorf("flow %q output schema: %w", name, err)
	}
	return NewTypedFlow[In, Out](name, inSchema, outSchema), nil
}

// Inner exposes the underlying FlowBuilder for low-level IR authoring.
func (flow *TypedFlowBuilder[In, Out]) Inner() *FlowBuilder {
	return flow.builder
}

// Component declares an abstract component contract.
func (flow *TypedFlowBuilder[In, Out]) Component(id string, inputSchema, outputSchema Schema, outputArtifactKind string, requirements map[string]string) *TypedFlowBuilder[In, Out] {
	flow.builder.Component(id, inputSchema, outputSchema, outputArtifactKind, requirements)
	return flow
}

// EffectContract declares an abstract world effect contract.
func (flow *TypedFlowBuilder[In, Out]) EffectContract(id string, inputSchema, outputSchema Schema, profile EffectProfile, requirements map[string]string) *TypedFlowBuilder[In, Out] {
	flow.builder.EffectContract(id, inputSchema, outputSchema, profile, requirements)
	return flow
}

// Definition adds one reusable definition to the same immutable Plan.
func (flow *TypedFlowBuilder[In, Out]) Definition(definition Definition) *TypedFlowBuilder[In, Out] {
	flow.builder.Definition(definition)
	return flow
}

// Call appends a component call step.
func (flow *TypedFlowBuilder[In, Out]) Call(site, component string, input Expression, bind string) *TypedFlowBuilder[In, Out] {
	flow.builder.Call(site, component, input, bind)
	return flow
}

// Invoke appends one reusable definition invocation step.
func (flow *TypedFlowBuilder[In, Out]) Invoke(site, definition string, input Expression, bind string) *TypedFlowBuilder[In, Out] {
	flow.builder.Invoke(site, definition, input, bind)
	return flow
}

// Effect appends an external effect step.
func (flow *TypedFlowBuilder[In, Out]) Effect(site, effect string, input Expression, occurrence string, bind ...string) *TypedFlowBuilder[In, Out] {
	flow.builder.Effect(site, effect, input, occurrence, bind...)
	return flow
}

// Wait appends a durable suspension boundary step.
func (flow *TypedFlowBuilder[In, Out]) Wait(site string, wait WaitSpec, bind ...string) *TypedFlowBuilder[In, Out] {
	flow.builder.Wait(site, wait, bind...)
	return flow
}

// Scope appends a nested auto-commit scope step.
func (flow *TypedFlowBuilder[In, Out]) Scope(site string, body Region, bind string) *TypedFlowBuilder[In, Out] {
	flow.builder.Scope(site, body, bind)
	return flow
}

// ScopeWithCriterion appends a criterion-guarded nested scope step.
func (flow *TypedFlowBuilder[In, Out]) ScopeWithCriterion(site string, body Region, criterion ScopeCriterion, bind string) *TypedFlowBuilder[In, Out] {
	flow.builder.ScopeWithCriterion(site, body, criterion, bind)
	return flow
}

// ScopeWithConvergence appends a bounded-convergence criterion-guarded nested scope step.
func (flow *TypedFlowBuilder[In, Out]) ScopeWithConvergence(site string, body Region, convergence ConvergenceSpec, criterion ScopeCriterion, bind string) *TypedFlowBuilder[In, Out] {
	flow.builder.ScopeWithConvergence(site, body, convergence, criterion, bind)
	return flow
}

// Finish freezes the candidate and returns a TypedPlanCandidate[In, Out].
func (flow *TypedFlowBuilder[In, Out]) Finish(result Expression) TypedPlanCandidate[In, Out] {
	return TypedPlanCandidate[In, Out]{Candidate: flow.builder.Finish(result)}
}

// DeclareComponent registers a typed ComponentRef on a TypedFlowBuilder.
func DeclareComponent[In, Out, CIn, COut any](
	flow *TypedFlowBuilder[In, Out],
	ref ComponentRef[CIn, COut],
) *TypedFlowBuilder[In, Out] {
	flow.Component(ref.ID, ref.InputSchema, ref.OutputSchema, ref.OutputArtifactKind, ref.Requirements)
	return flow
}

// CallComponent appends a call to a typed ComponentRef and returns its typed Binding handle.
func CallComponent[In, Out, CIn, COut any](
	flow *TypedFlowBuilder[In, Out],
	site string,
	ref ComponentRef[CIn, COut],
	input Expression,
	bind string,
) Binding[COut] {
	flow.Call(site, ref.ID, input, bind)
	return NewBinding[COut](bind)
}

// DeclareEffect registers a typed EffectRef on a TypedFlowBuilder.
func DeclareEffect[In, Out, EIn, EOut any](
	flow *TypedFlowBuilder[In, Out],
	ref EffectRef[EIn, EOut],
) *TypedFlowBuilder[In, Out] {
	flow.EffectContract(ref.ID, ref.InputSchema, ref.OutputSchema, ref.Profile, ref.Requirements)
	return flow
}

// ProposeEffect appends an Effect proposal for a typed EffectRef and returns its optional typed Binding handle.
func ProposeEffect[In, Out, EIn, EOut any](
	flow *TypedFlowBuilder[In, Out],
	site string,
	ref EffectRef[EIn, EOut],
	input Expression,
	occurrence string,
	bind ...string,
) Binding[EOut] {
	flow.Effect(site, ref.ID, input, occurrence, bind...)
	if len(bind) == 0 {
		return Binding[EOut]{}
	}
	return NewBinding[EOut](bind[0])
}

// TypedExecutionResult is a completed execution result decoded into Out.
type TypedExecutionResult[Out any] struct {
	RunID             string
	PlanID            string
	Value             Out
	RawValue          JSONValue
	ProjectionDigest  string
	PreconditionToken string
	Effects           []string
}

// TypedExecutionOutcome is a closed Embedded execution outcome with decoded Out payload.
type TypedExecutionOutcome[Out any] struct {
	Status         ExecutionStatus
	Result         *TypedExecutionResult[Out]
	Suspension     *SuspensionBoundary
	Release        *EffectReleaseBoundary
	Reconciliation *EffectReconciliationBoundary
	ScopeID        string
	ScopeAttempt   uint32
	Verdict        *ArtifactRef
	Code           string
	Reason         string
}

// TypedDurableBoundary is a closed durable Run boundary with decoded Out payload on completion.
type TypedDurableBoundary[Out any] struct {
	Status             DurableBoundaryStatus
	WaitID             string
	IntentID           string
	IntentIDs          []string
	Result             *TypedExecutionResult[Out]
	Failure            *RunFailure
	CancelReason       *ArtifactRef
	ScopeID            string
	ScopeAttempt       uint32
	Verdict            *ArtifactRef
	Code               string
	InconclusiveReason string
}

// SealTyped seals a TypedPlanCandidate through any EngineTransport.
func SealTyped[In, Out any](transport EngineTransport, candidate TypedPlanCandidate[In, Out]) (TypedPlan[In, Out], error) {
	sealed, err := SealPlan(transport, candidate.Candidate)
	if err != nil {
		return TypedPlan[In, Out]{}, err
	}
	return TypedPlan[In, Out]{Plan: sealed}, nil
}

// RunTyped executes a TypedPlan with compile-time In/Out checking using the default strict JSONCodec.
func RunTyped[In, Out any](
	transport EngineTransport,
	plan TypedPlan[In, Out],
	input In,
	plugin EnginePluginTarget,
	runID string,
) (TypedExecutionOutcome[Out], error) {
	return RunTypedWithCodec(transport, plan, input, JSONCodec[In]{}, JSONCodec[Out]{}, plugin, runID)
}

// RunTypedWithCodec executes a TypedPlan using explicit input and output Codecs.
func RunTypedWithCodec[In, Out any](
	transport EngineTransport,
	plan TypedPlan[In, Out],
	input In,
	inCodec Codec[In],
	outCodec Codec[Out],
	plugin EnginePluginTarget,
	runID string,
) (TypedExecutionOutcome[Out], error) {
	encodedInput, err := inCodec.Encode(input)
	if err != nil {
		return TypedExecutionOutcome[Out]{}, validationFailure("invalid_engine_request", fmt.Sprintf("typed input encoding failed: %v", err))
	}
	outcome, err := RunPlan(transport, plan.Plan, encodedInput, plugin, runID)
	if err != nil {
		return TypedExecutionOutcome[Out]{}, err
	}
	return decodeExecutionOutcomeWithCodec(outcome, outCodec)
}

func decodeExecutionOutcomeWithCodec[Out any](outcome ExecutionOutcome, outCodec Codec[Out]) (TypedExecutionOutcome[Out], error) {
	typed := TypedExecutionOutcome[Out]{
		Status:         outcome.Status,
		Suspension:     outcome.Suspension,
		Release:        outcome.Release,
		Reconciliation: outcome.Reconciliation,
		ScopeID:        outcome.ScopeID,
		ScopeAttempt:   outcome.ScopeAttempt,
		Verdict:        outcome.Verdict,
		Code:           outcome.Code,
		Reason:         outcome.Reason,
	}
	if outcome.Status == ExecutionStatusCompleted && outcome.Result != nil {
		decoded, err := decodeExecutionResultWithCodec(*outcome.Result, outCodec)
		if err != nil {
			return TypedExecutionOutcome[Out]{}, err
		}
		typed.Result = new(decoded)
	}
	return typed, nil
}

func decodeExecutionResultWithCodec[Out any](result ExecutionResult, outCodec Codec[Out]) (TypedExecutionResult[Out], error) {
	decodedValue, err := outCodec.Decode(result.Value)
	if err != nil {
		return TypedExecutionResult[Out]{}, EngineFailure{
			Category:         FailureCategoryContractViolation,
			Phase:            EnginePhaseExecutePlan,
			Code:             "typed_result_decode_failed",
			Message:          fmt.Sprintf("completed execution result could not be decoded into target Go type: %v", err),
			ContractSide:     ContractSideOutput,
			RetryDisposition: RetryDispositionNever,
		}
	}
	return TypedExecutionResult[Out]{
		RunID:             result.RunID,
		PlanID:            result.PlanID,
		Value:             decodedValue,
		RawValue:          result.Value,
		ProjectionDigest:  result.ProjectionDigest,
		PreconditionToken: result.PreconditionToken,
		Effects:           slices.Clone(result.Effects),
	}, nil
}

func decodeDurableBoundaryWithCodec[Out any](boundary DurableBoundary, outCodec Codec[Out]) (TypedDurableBoundary[Out], error) {
	typed := TypedDurableBoundary[Out]{
		Status:             boundary.Status,
		WaitID:             boundary.WaitID,
		IntentID:           boundary.IntentID,
		IntentIDs:          slices.Clone(boundary.IntentIDs),
		Failure:            boundary.Failure,
		CancelReason:       boundary.CancelReason,
		ScopeID:            boundary.ScopeID,
		ScopeAttempt:       boundary.ScopeAttempt,
		Verdict:            boundary.Verdict,
		Code:               boundary.Code,
		InconclusiveReason: boundary.InconclusiveReason,
	}
	if boundary.Status == DurableBoundaryCompleted && boundary.Result != nil {
		decoded, err := decodeExecutionResultWithCodec(*boundary.Result, outCodec)
		if err != nil {
			return TypedDurableBoundary[Out]{}, err
		}
		typed.Result = new(decoded)
	}
	return typed, nil
}

// StartTyped starts a durable Run with compile-time In/Out checking using the default strict JSONCodec.
func StartTyped[In, Out any](
	engine DurableEngine,
	runID string,
	candidate TypedPlanCandidate[In, Out],
	input In,
	execution ExecutionClaimRequest,
) (TypedDurableBoundary[Out], error) {
	return StartTypedWithCodec(engine, runID, candidate, input, JSONCodec[In]{}, JSONCodec[Out]{}, execution)
}

// StartTypedWithCodec starts a durable Run using explicit input and output Codecs.
func StartTypedWithCodec[In, Out any](
	engine DurableEngine,
	runID string,
	candidate TypedPlanCandidate[In, Out],
	input In,
	inCodec Codec[In],
	outCodec Codec[Out],
	execution ExecutionClaimRequest,
) (TypedDurableBoundary[Out], error) {
	encodedInput, err := inCodec.Encode(input)
	if err != nil {
		return TypedDurableBoundary[Out]{}, validationFailure("invalid_engine_request", fmt.Sprintf("typed start input encoding failed: %v", err))
	}
	boundary, err := engine.Start(runID, candidate.Candidate, encodedInput, execution)
	if err != nil {
		return TypedDurableBoundary[Out]{}, err
	}
	return decodeDurableBoundaryWithCodec(boundary, outCodec)
}

// ResumeTyped resumes a durable Run and decodes a completed boundary into Out.
func ResumeTyped[Out any](engine DurableEngine, runID string, execution ExecutionClaimRequest) (TypedDurableBoundary[Out], error) {
	boundary, err := engine.Resume(runID, execution)
	if err != nil {
		return TypedDurableBoundary[Out]{}, err
	}
	return decodeDurableBoundaryWithCodec(boundary, JSONCodec[Out]{})
}

// TakeoverTyped takes over an expired durable Run and decodes a completed boundary into Out.
func TakeoverTyped[Out any](engine DurableEngine, runID string, expectedFence uint64, execution ExecutionClaimRequest) (TypedDurableBoundary[Out], error) {
	boundary, err := engine.Takeover(runID, expectedFence, execution)
	if err != nil {
		return TypedDurableBoundary[Out]{}, err
	}
	return decodeDurableBoundaryWithCodec(boundary, JSONCodec[Out]{})
}

// ReleaseTyped releases an explicit Effect and decodes a completed boundary into Out.
func ReleaseTyped[Out any](engine DurableEngine, intentID string, execution ExecutionClaimRequest) (TypedDurableBoundary[Out], error) {
	boundary, err := engine.Release(intentID, execution)
	if err != nil {
		return TypedDurableBoundary[Out]{}, err
	}
	return decodeDurableBoundaryWithCodec(boundary, JSONCodec[Out]{})
}

// SignalTyped encodes a typed Go signal payload and delivers it to DurableEngine.Signal.
func SignalTyped[T any](engine DurableEngine, activationID, key string, waitIDs []string, value T) (WaitActivationReceipt, error) {
	encoded, err := MarshalJSONValue(value)
	if err != nil {
		return WaitActivationReceipt{}, validationFailure("invalid_engine_request", fmt.Sprintf("typed signal encoding failed: %v", err))
	}
	return engine.Signal(activationID, key, waitIDs, encoded)
}

// CancelTyped encodes a typed Go cancellation reason and submits it to DurableEngine.Cancel.
func CancelTyped[T any](engine DurableEngine, cancellationID, runID string, reason T) (RunCancellationReceipt, error) {
	encoded, err := MarshalJSONValue(reason)
	if err != nil {
		return RunCancellationReceipt{}, validationFailure("invalid_engine_request", fmt.Sprintf("typed cancellation reason encoding failed: %v", err))
	}
	return engine.Cancel(cancellationID, runID, encoded)
}

// ResolveEffectTyped encodes a typed Go resolution payload and submits it to DurableEngine.ResolveEffect.
func ResolveEffectTyped[T any](
	engine DurableEngine,
	resolutionID, runID, intentID string,
	executionBinding ArtifactRef,
	occurrenceBinding, claimOwner string,
	claimEpoch uint64,
	resolution ReconciliationResolution,
	value T,
) (EffectResolutionReceipt, error) {
	encoded, err := MarshalJSONValue(value)
	if err != nil {
		return EffectResolutionReceipt{}, validationFailure("invalid_engine_request", fmt.Sprintf("typed effect resolution encoding failed: %v", err))
	}
	return engine.ResolveEffect(
		resolutionID, runID, intentID, executionBinding, occurrenceBinding,
		claimOwner, claimEpoch, resolution, encoded,
	)
}

// JSONResourceTyped encodes a Go value into an inline structured ResourceCandidate.
func JSONResourceTyped[T any](value T, annotations map[string]string) (ResourceCandidate, error) {
	encoded, err := MarshalJSONValue(value)
	if err != nil {
		return ResourceCandidate{}, err
	}
	return JSONResource(encoded, annotations), nil
}

// DecodeResult strictly decodes a completed ExecutionResult payload into T.
func DecodeResult[T any](result ExecutionResult) (T, error) {
	return DecodeJSONValue[T](result.Value)
}

// DecodeArtifact strictly verifies an ArtifactRecord's content identity and decodes its JSON payload into T.
func DecodeArtifact[T any](record ArtifactRecord) (T, error) {
	var zero T
	if err := validateArtifactRecord(record); err != nil {
		return zero, err
	}
	raw, err := JSONFromRaw(json.RawMessage(record.Bytes))
	if err != nil {
		return zero, fmt.Errorf("artifact payload is outside strict JSON: %w", err)
	}
	return DecodeJSONValue[T](raw)
}

// SchemaFor derives a deterministic Draft 2020-12 JSON Schema for Go type T using
// the Go standard library reflect package (zero external dependencies).
//
// Discipline note: derived schemas omit non-deterministic metadata ($schema,
// title, file paths) and forbid external $ref and unsafe integer bounds. When
// sharing a single PlanId across multiple SDK languages, freeze an explicit JSON
// Schema rather than deriving independently per language.
func SchemaFor[T any]() (Schema, error) {
	t := reflect.TypeFor[T]()
	if t == nil {
		return Schema{}, fmt.Errorf("cannot derive Draft 2020-12 schema for untyped interface")
	}
	raw, err := deriveGoSchema(t, map[reflect.Type]bool{})
	if err != nil {
		return Schema{}, err
	}
	encoded, err := json.Marshal(raw)
	if err != nil {
		return Schema{}, err
	}
	return SchemaFromRaw(encoded)
}

func deriveGoSchema(t reflect.Type, visiting map[reflect.Type]bool) (map[string]any, error) {
	if t == jsonValueType {
		return map[string]any{}, nil
	}
	if t.Kind() == reflect.Pointer {
		inner, err := deriveGoSchema(t.Elem(), visiting)
		if err != nil {
			return nil, err
		}
		return map[string]any{
			"anyOf": []any{
				inner,
				map[string]any{"type": "null"},
			},
		}, nil
	}
	switch t.Kind() {
	case reflect.Bool:
		return map[string]any{"type": "boolean"}, nil
	case reflect.String:
		return map[string]any{"type": "string"}, nil
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		minVal := max(int64(-9_007_199_254_740_991), intKindMin(t.Kind()))
		maxVal := min(int64(9_007_199_254_740_991), intKindMax(t.Kind()))
		return map[string]any{
			"type":    "integer",
			"minimum": minVal,
			"maximum": maxVal,
		}, nil
	case reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64:
		maxVal := min(uint64(9_007_199_254_740_991), uintKindMax(t.Kind()))
		return map[string]any{
			"type":    "integer",
			"minimum": 0,
			"maximum": maxVal,
		}, nil
	case reflect.Float32, reflect.Float64:
		return map[string]any{"type": "number"}, nil
	case reflect.Slice, reflect.Array:
		if t.Elem().Kind() == reflect.Uint8 {
			return map[string]any{"type": "string"}, nil
		}
		itemSchema, err := deriveGoSchema(t.Elem(), visiting)
		if err != nil {
			return nil, err
		}
		schema := map[string]any{
			"type":  "array",
			"items": itemSchema,
		}
		if t.Kind() == reflect.Array {
			schema["minItems"] = t.Len()
			schema["maxItems"] = t.Len()
		}
		return schema, nil
	case reflect.Map:
		if t.Key().Kind() != reflect.String {
			return nil, fmt.Errorf("map key type %s must be string for JSON Schema", t.Key())
		}
		valueSchema, err := deriveGoSchema(t.Elem(), visiting)
		if err != nil {
			return nil, err
		}
		return map[string]any{
			"type":                 "object",
			"additionalProperties": valueSchema,
		}, nil
	case reflect.Struct:
		if visiting[t] {
			return nil, fmt.Errorf("recursive struct type %s is not supported by deterministic inline schema derivation", t)
		}
		visiting[t] = true
		defer delete(visiting, t)

		properties := map[string]any{}
		required := make([]string, 0)
		for index := range t.NumField() {
			field := t.Field(index)
			if !field.IsExported() {
				continue
			}
			tag := field.Tag.Get("json")
			if tag == "-" {
				continue
			}
			name, options, _ := strings.Cut(tag, ",")
			if name == "" {
				name = field.Name
			}
			optional := false
			for option := range strings.SplitSeq(options, ",") {
				if option == "omitempty" || option == "omitzero" {
					optional = true
				}
			}
			if field.Anonymous && tag == "" && field.Type.Kind() == reflect.Struct {
				embedded, err := deriveGoSchema(field.Type, visiting)
				if err != nil {
					return nil, err
				}
				if embeddedProps, ok := embedded["properties"].(map[string]any); ok {
					maps.Copy(properties, embeddedProps)
				}
				if embeddedReq, ok := embedded["required"].([]string); ok {
					for _, reqName := range embeddedReq {
						if !slices.Contains(required, reqName) {
							required = append(required, reqName)
						}
					}
				}
				continue
			}
			fieldSchema, err := deriveGoSchema(field.Type, visiting)
			if err != nil {
				return nil, fmt.Errorf("field %s.%s: %w", t.Name(), field.Name, err)
			}
			properties[name] = fieldSchema
			if !optional {
				required = append(required, name)
			}
		}
		slices.Sort(required)
		schema := map[string]any{
			"type":                 "object",
			"properties":           properties,
			"additionalProperties": false,
		}
		if len(required) > 0 {
			schema["required"] = required
		}
		return schema, nil
	default:
		return nil, fmt.Errorf("unsupported Go type %s (%s) for Draft 2020-12 JSON Schema", t, t.Kind())
	}
}

func intKindMin(kind reflect.Kind) int64 {
	switch kind {
	case reflect.Int8:
		return -128
	case reflect.Int16:
		return -32768
	case reflect.Int32:
		return -2147483648
	default:
		return -9_007_199_254_740_991
	}
}

func intKindMax(kind reflect.Kind) int64 {
	switch kind {
	case reflect.Int8:
		return 127
	case reflect.Int16:
		return 32767
	case reflect.Int32:
		return 2147483647
	default:
		return 9_007_199_254_740_991
	}
}

func uintKindMax(kind reflect.Kind) uint64 {
	switch kind {
	case reflect.Uint8:
		return 255
	case reflect.Uint16:
		return 65535
	case reflect.Uint32:
		return 4294967295
	default:
		return 9_007_199_254_740_991
	}
}
