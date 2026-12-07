package telic

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"
)

type memoryEngineTransport struct {
	handler func(req map[string]any, raw json.RawMessage) (map[string]any, error)
	calls   int
}

func (m *memoryEngineTransport) Exchange(snapshot EngineRequestSnapshot) (EngineTransportSuccess, error) {
	m.calls++
	var decoded map[string]any
	if err := json.Unmarshal(snapshot.Request, &decoded); err != nil {
		return EngineTransportSuccess{}, err
	}
	resp, err := m.handler(decoded, snapshot.Request)
	if err != nil {
		return EngineTransportSuccess{}, err
	}
	respBytes, err := json.Marshal(resp)
	if err != nil {
		return EngineTransportSuccess{}, err
	}
	return EngineTransportSuccess{
		Request:  snapshot.Request,
		Response: respBytes,
	}, nil
}

func TestInMemoryEngineTransportAndObserveClockFailure(t *testing.T) {
	// ObserveClock without a configured Clock returns structured EngineFailure (not fmt.Errorf).
	noClock := NewDurableEngineFromTransport(&memoryEngineTransport{}, DirectoryStore("unused"))
	_, err := noClock.ObserveClock("run:missing-clock")
	failure, ok := errors.AsType[EngineFailure](err)
	if !ok {
		t.Fatalf("expected structured EngineFailure, got %T: %v", err, err)
	}
	if failure.Category != FailureCategoryValidation ||
		failure.Phase != EnginePhaseObserveClock ||
		failure.Code != "missing_clock_provider" ||
		failure.RetryDisposition != RetryDispositionCorrectAndRetry {
		t.Fatalf("unexpected ObserveClock missing-clock failure: %#v", failure)
	}

	// Pure in-memory EngineTransport works seamlessly with DurableEngine queries and generic pages.
	waitID := fixedContentID("1")
	effectID := fixedContentID("2")
	occID := fixedContentID("3")
	attemptID := fixedContentID("4")
	rev := fixedContentID("a")
	root := fixedDigest("b")
	transport := &memoryEngineTransport{
		handler: func(req map[string]any, _ json.RawMessage) (map[string]any, error) {
			cmd := req["command"].(map[string]any)
			switch cmd["type"] {
			case "run_wait_page":
				return map[string]any{
					"type": "durable_executed",
					"response": map[string]any{
						"type":   "run_wait_page",
						"run_id": "run:mem",
						"page": map[string]any{
							"observed_revision": rev,
							"source_root":       root,
							"items": []any{
								map[string]any{
									"wait_id": waitID,
									"run_id":  "run:mem",
									"state":   "pending",
									"result":  nil,
								},
							},
							"next_cursor": nil,
						},
					},
				}, nil
			case "run_effect_page":
				return map[string]any{
					"type": "durable_executed",
					"response": map[string]any{
						"type":   "run_effect_page",
						"run_id": "run:mem",
						"page": map[string]any{
							"observed_revision": rev,
							"source_root":       root,
							"items": []any{
								map[string]any{
									"intent_id":              effectID,
									"run_id":                 "run:mem",
									"state":                  "applied",
									"execution_availability": "available",
									"reconciliation":         "not_required",
									"result":                 fixedArtifact("e", "telic.effect-result/1"),
								},
							},
							"next_cursor": nil,
						},
					},
				}, nil
			case "run_occurrence_page":
				return map[string]any{
					"type": "durable_executed",
					"response": map[string]any{
						"type":   "run_occurrence_page",
						"run_id": "run:mem",
						"page": map[string]any{
							"observed_revision": rev,
							"source_root":       root,
							"items": []any{
								map[string]any{
									"occurrence_id": occID,
									"run_id":        "run:mem",
									"state":         "completed",
									"outcome": map[string]any{
										"outcome": "succeeded",
										"output":  fixedArtifact("f", ComponentOutputArtifactKind),
									},
								},
							},
							"next_cursor": nil,
						},
					},
				}, nil
			case "run_attempt_page":
				return map[string]any{
					"type": "durable_executed",
					"response": map[string]any{
						"type":   "run_attempt_page",
						"run_id": "run:mem",
						"page": map[string]any{
							"observed_revision": rev,
							"source_root":       root,
							"items": []any{
								map[string]any{
									"attempt_id":      attemptID,
									"occurrence_id":   occID,
									"run_id":          "run:mem",
									"attempt_ordinal": 1,
									"state":           "completed",
									"outcome": map[string]any{
										"outcome": "succeeded",
										"output":  fixedArtifact("f", ComponentOutputArtifactKind),
									},
								},
							},
							"next_cursor": nil,
						},
					},
				}, nil
			default:
				return nil, EngineFailure{
					Category: FailureCategoryNotFound, Phase: EnginePhaseExecuteDurable,
					Code: "unexpected_test_command", Message: "unexpected command",
				}
			}
		},
	}

	durable := NewDurableEngineFromTransport(transport, DirectoryStore("in-memory"))
	opts := DurablePageQueryOptions{Limit: 10, MaxCanonicalBytes: maxDurableQueryPageBytes}

	waitPage, err := durable.RunWaitPage("run:mem", opts)
	if err != nil || len(waitPage.Items) != 1 || waitPage.Items[0].WaitID != waitID || waitPage.Items[0].State != WaitStatePending {
		t.Fatalf("typed RunWaitPage failed: %#v %v", waitPage, err)
	}
	effectPage, err := durable.RunEffectPage("run:mem", opts)
	if err != nil || len(effectPage.Items) != 1 || effectPage.Items[0].IntentID != effectID || effectPage.Items[0].State != OutboxStateApplied || effectPage.Items[0].Result == nil {
		t.Fatalf("typed RunEffectPage failed: %#v %v", effectPage, err)
	}
	occPage, err := durable.RunOccurrencePage("run:mem", opts)
	if err != nil || len(occPage.Items) != 1 || occPage.Items[0].OccurrenceID != occID || occPage.Items[0].Outcome == nil || occPage.Items[0].Outcome.Outcome != ComponentOutcomeSucceeded {
		t.Fatalf("typed RunOccurrencePage failed: %#v %v", occPage, err)
	}
	attemptPage, err := durable.RunAttemptPage("run:mem", opts)
	if err != nil || len(attemptPage.Items) != 1 || attemptPage.Items[0].AttemptID != attemptID || attemptPage.Items[0].AttemptOrdinal != 1 {
		t.Fatalf("typed RunAttemptPage failed: %#v %v", attemptPage, err)
	}
	if transport.calls != 4 {
		t.Fatalf("expected 4 in-memory transport exchanges, got %d", transport.calls)
	}
}

func TestBooleanSchemasAndClosedIRConstructors(t *testing.T) {
	trueSchema := BoolSchema(true)
	falseSchema := BoolSchema(false)
	candidate := NewFlow("bool_schema_plan", trueSchema, falseSchema).
		Component("comp.a", BoolSchema(true), EmptyObjectSchema(), ComponentOutputArtifactKind, map[string]string{}).
		Wait("wait.in", InputWait("corr:1", BoolSchema(true)), "got").
		Finish(BindingExpr("got"))

	encoded, err := json.Marshal(candidate)
	if err != nil {
		t.Fatalf("boolean schema PlanCandidate failed to marshal: %v", err)
	}
	var roundTripped PlanCandidate
	if err := json.Unmarshal(encoded, &roundTripped); err != nil {
		t.Fatalf("boolean schema PlanCandidate failed to unmarshal: %v", err)
	}
	if string(roundTripped.Definitions[0].InputSchema.Raw()) != "true" ||
		string(roundTripped.Definitions[0].OutputSchema.Raw()) != "false" {
		t.Fatalf("boolean schemas did not round-trip: in=%s out=%s",
			roundTripped.Definitions[0].InputSchema.Raw(),
			roundTripped.Definitions[0].OutputSchema.Raw())
	}
	if err := validatePlanCandidateWire(roundTripped); err != nil {
		t.Fatalf("boolean schema PlanCandidate failed wire validation: %v", err)
	}
	if _, err := ParseSchema(`123`); err == nil {
		t.Fatal("numeric JSON was accepted as a Draft 2020-12 Schema")
	}
	if _, err := ParseSchema(`"string"`); err == nil {
		t.Fatal("string JSON was accepted as a Draft 2020-12 Schema")
	}
}

func TestTypedFlowEquivalenceAndSchemaDerivation(t *testing.T) {
	type GreetIn struct {
		Message string `json:"message"`
	}
	type GreetOut struct {
		Message string `json:"message"`
	}

	// Verify Layer 2 TypedFlowBuilder produces byte-identical canonical JSON and PlanId to Layer 1 FlowBuilder.
	profile := EffectProfile{
		Mutation: MutationObservational, Dispatch: DispatchEager, Reconciliation: ReconciliationQueryable,
		KeyedIdempotency: true, Irreversible: false,
	}
	layer1 := NewFlow("cross_language_echo", EmptyObjectSchema(), EmptyObjectSchema()).
		Component("test.echo", EmptyObjectSchema(), EmptyObjectSchema(), ComponentOutputArtifactKind, map[string]string{}).
		EffectContract("test.capture", EmptyObjectSchema(), EmptyObjectSchema(), profile, map[string]string{}).
		Definition(Definition{
			ID: "echo_subflow", InputSchema: EmptyObjectSchema(), OutputSchema: EmptyObjectSchema(),
			Body: Region{
				Steps:  []Step{CallStep("call.echo", "test.echo", InputExpr(), "echoed")},
				Result: BindingExpr("echoed"),
			},
		}).
		Invoke("invoke.echo-subflow", "echo_subflow", InputExpr(), "echoed").
		Effect("effect.capture", "test.capture", BindingExpr("echoed"), "primary", "observed").
		Scope("scope.finalize", Region{Steps: []Step{}, Result: NullExpr()}, "scope_result").
		Finish(BindingExpr("echoed"))

	echoComp := NewComponentRef[GreetIn, GreetOut]("test.echo", EmptyObjectSchema(), EmptyObjectSchema(), ComponentOutputArtifactKind, map[string]string{})
	captureEff := NewEffectRef[GreetOut, GreetOut]("test.capture", EmptyObjectSchema(), EmptyObjectSchema(), profile, map[string]string{})
	typedFlow := NewTypedFlow[GreetIn, GreetOut]("cross_language_echo", EmptyObjectSchema(), EmptyObjectSchema())
	DeclareComponent(typedFlow, echoComp)
	DeclareEffect(typedFlow, captureEff)
	typedFlow.Definition(Definition{
		ID: "echo_subflow", InputSchema: EmptyObjectSchema(), OutputSchema: EmptyObjectSchema(),
		Body: Region{
			Steps:  []Step{CallStep("call.echo", echoComp.ID, InputExpr(), "echoed")},
			Result: BindingExpr("echoed"),
		},
	}).
		Invoke("invoke.echo-subflow", "echo_subflow", InputExpr(), "echoed").
		Effect("effect.capture", captureEff.ID, BindingExpr("echoed"), "primary", "observed").
		Scope("scope.finalize", Region{Steps: []Step{}, Result: NullExpr()}, "scope_result")
	layer2 := typedFlow.Finish(BindingExpr("echoed"))

	c1, err := canonicalGoJSON(layer1)
	if err != nil {
		t.Fatal(err)
	}
	c2, err := canonicalGoJSON(layer2.Candidate)
	if err != nil {
		t.Fatal(err)
	}
	if string(c1) != string(c2) {
		t.Fatalf("Layer 2 canonical JSON diverged from Layer 1:\nL1=%s\nL2=%s", c1, c2)
	}

	// Verify SchemaFor[T] deterministic Draft 2020-12 output & rejection of unsupported types.
	type DerivedSample struct {
		Name    string   `json:"name"`
		Count   int64    `json:"count"`
		Note    *string  `json:"note,omitempty"`
		Tags    []string `json:"tags"`
		Ignored string   `json:"-"`
	}
	derived, err := SchemaFor[DerivedSample]()
	if err != nil {
		t.Fatalf("SchemaFor[DerivedSample] failed: %v", err)
	}
	var parsed map[string]any
	if err := json.Unmarshal(derived.Raw(), &parsed); err != nil {
		t.Fatal(err)
	}
	if parsed["type"] != "object" || parsed["additionalProperties"] != false {
		t.Fatalf("derived schema must be closed object: %s", derived.Raw())
	}
	if _, hasSchemaMeta := parsed["$schema"]; hasSchemaMeta {
		t.Fatalf("derived schema must omit $schema metadata: %s", derived.Raw())
	}
	props := parsed["properties"].(map[string]any)
	if _, hasIgnored := props["Ignored"]; hasIgnored {
		t.Fatalf("json:\"-\" field leaked into derived schema: %s", derived.Raw())
	}
	countProp := props["count"].(map[string]any)
	if countProp["maximum"] != float64(9_007_199_254_740_991) {
		t.Fatalf("derived int64 schema exceeded safe JSON integer bound: %#v", countProp)
	}
	if _, err := SchemaFor[chan int](); err == nil {
		t.Fatal("SchemaFor accepted non-JSON chan type")
	}
	type Recursive struct {
		Next *Recursive `json:"next,omitempty"`
	}
	if _, err := SchemaFor[Recursive](); err == nil {
		t.Fatal("SchemaFor accepted recursive struct")
	}

	// Verify DecodeArtifact round-trips and rejects malformed JSON payloads.
	payloadBytes := []byte(`{"message":"typed-artifact"}`)
	record := fixedArtifactRecord(ComponentOutputArtifactKind, payloadBytes)
	decodedArt, err := DecodeArtifact[GreetOut](record)
	if err != nil || decodedArt.Message != "typed-artifact" {
		t.Fatalf("DecodeArtifact failed: %#v %v", decodedArt, err)
	}
	if _, err := DecodeArtifact[int](record); err == nil {
		t.Fatal("DecodeArtifact accepted wrong target type")
	}
}

func TestTypedLayerEndToEndAgainstRustEngine(t *testing.T) {
	enginePath := os.Getenv("TELIC_BIN")
	pluginPath := os.Getenv("TELIC_TEST_PLUGIN")
	expectedPlanID := os.Getenv("TELIC_EXPECTED_PLAN_ID")
	if enginePath == "" || pluginPath == "" || expectedPlanID == "" {
		t.Skip("cross-language binaries are not configured")
	}
	type EchoPayload struct {
		Message string `json:"message"`
	}
	type CancelReason struct {
		Code string `json:"code"`
	}

	profile := EffectProfile{
		Mutation: MutationObservational, Dispatch: DispatchEager, Reconciliation: ReconciliationQueryable,
		KeyedIdempotency: true, Irreversible: false,
	}
	flow := NewTypedFlow[EchoPayload, EchoPayload]("cross_language_echo", EmptyObjectSchema(), EmptyObjectSchema()).
		Component("test.echo", EmptyObjectSchema(), EmptyObjectSchema(), ComponentOutputArtifactKind, map[string]string{}).
		EffectContract("test.capture", EmptyObjectSchema(), EmptyObjectSchema(), profile, map[string]string{}).
		Definition(Definition{
			ID: "echo_subflow", InputSchema: EmptyObjectSchema(), OutputSchema: EmptyObjectSchema(),
			Body: Region{
				Steps:  []Step{CallStep("call.echo", "test.echo", InputExpr(), "echoed")},
				Result: BindingExpr("echoed"),
			},
		}).
		Invoke("invoke.echo-subflow", "echo_subflow", InputExpr(), "echoed").
		Effect("effect.capture", "test.capture", BindingExpr("echoed"), "primary", "observed").
		Scope("scope.finalize", Region{Steps: []Step{}, Result: NullExpr()}, "scope_result")
	candidate := flow.Finish(BindingExpr("echoed"))

	cli := CliEngine{Executable: enginePath}
	plan, err := SealTyped(cli, candidate)
	if err != nil {
		t.Fatalf("SealTyped failed: %v", err)
	}
	if plan.PlanID() != expectedPlanID {
		t.Fatalf("SealTyped plan ID %q != expected %q", plan.PlanID(), expectedPlanID)
	}
	want := EchoPayload{Message: "typed Go E2E"}
	outcome, err := RunTyped(cli, plan, want, testProcessPlugin(t, pluginPath), "run:go-typed-e2e")
	if err != nil {
		t.Fatalf("RunTyped failed: %v", err)
	}
	if outcome.Status != ExecutionStatusCompleted || outcome.Result == nil || !reflect.DeepEqual(outcome.Result.Value, want) {
		t.Fatalf("RunTyped returned unexpected outcome: %#v", outcome)
	}

	// Verify typed output decode failure fails closed as ContractViolation.
	wrongPlan := WrapTypedPlan[EchoPayload, int](plan.Plan)
	_, err = RunTyped(cli, wrongPlan, want, testProcessPlugin(t, pluginPath), "run:go-typed-bad-decode")
	requireFailure(t, err, "contract_violation", "typed_result_decode_failed", "never")

	// Verify StartTyped + derived schemas + RunIndexPage / RunCurrent / SignalTyped / CancelTyped.
	derivedFlow, err := NewTypedFlowDerived[EchoPayload, EchoPayload]("go_derived_typed")
	if err != nil {
		t.Fatalf("NewTypedFlowDerived failed: %v", err)
	}
	echoRef, err := NewComponentRefDerived[EchoPayload, EchoPayload]("test.echo", ComponentOutputArtifactKind, map[string]string{})
	if err != nil {
		t.Fatalf("NewComponentRefDerived failed: %v", err)
	}
	DeclareComponent(derivedFlow, echoRef)
	echoed := CallComponent(derivedFlow, "call.echo", echoRef, InputExpr(), "echoed")
	derivedCandidate := derivedFlow.Finish(echoed.Expr())

	store := SQLiteStore(filepath.Join(t.TempDir(), "typed.sqlite"), "sdk-go-typed")
	clock := SQLiteClock(filepath.Join(t.TempDir(), "typed-clock.sqlite"), "clock:sdk-go-typed", "sha256:"+strings.Repeat("4", 64))
	executor := testProcessPlugin(t, pluginPath)
	durable := DurableEngine{
		Store: store, Executor: &executor, Clock: &clock, Transport: cli,
	}
	clockRef, err := durable.ObserveClock("run:go-typed-durable")
	if err != nil {
		t.Fatalf("ObserveClock failed: %v", err)
	}
	boundary, err := StartTyped(durable, "run:go-typed-durable", derivedCandidate, want, ExecutionClaimRequest{
		Owner: "driver:sdk-go-typed", Clock: clockRef, TTL: 30,
	})
	if err != nil || boundary.Status != DurableBoundaryCompleted || boundary.Result == nil || boundary.Result.Value != want {
		t.Fatalf("StartTyped failed: %#v %v", boundary, err)
	}
	indexPage, err := durable.RunIndexPage(DurablePageQueryOptions{Limit: 10, MaxCanonicalBytes: maxDurableQueryPageBytes})
	if err != nil || len(indexPage.Items) != 1 || indexPage.Items[0].RunID != "run:go-typed-durable" ||
		indexPage.Items[0].WorldSettlement != WorldSettlementSettled {
		t.Fatalf("typed RunIndexPage failed: %#v %v", indexPage, err)
	}
	current, err := durable.RunCurrent("run:go-typed-durable", nil)
	if err != nil || current.Current == nil || current.Current.RunID != "run:go-typed-durable" ||
		current.Current.ExecutionStatus.Status != RunExecutionStatusCompleted {
		t.Fatalf("typed RunCurrent failed: %#v %v", current, err)
	}

	// Test SignalTyped + CancelTyped
	waitClock, err := durable.ObserveClock("run:go-typed-wait")
	if err != nil {
		t.Fatal(err)
	}
	waitCand := NewTypedFlow[EchoPayload, EchoPayload]("go_typed_wait", EmptyObjectSchema(), EmptyObjectSchema()).
		Wait("wait.sig", SignalWait("sig:go-typed", true), "sig").
		Finish(BindingExpr("sig"))
	waitBoundary, err := StartTyped(durable, "run:go-typed-wait", waitCand, want, ExecutionClaimRequest{
		Owner: "driver:sdk-go-typed-wait", Clock: waitClock, TTL: 30,
	})
	if err != nil || waitBoundary.Status != DurableBoundarySuspended || waitBoundary.WaitID == "" {
		t.Fatalf("StartTyped wait did not suspend: %#v %v", waitBoundary, err)
	}
	actReceipt, err := SignalTyped(durable, "act:go-typed", "sig:go-typed", []string{waitBoundary.WaitID}, want)
	if err != nil || !slices.Equal(actReceipt.AppliedWaitIDs, []string{waitBoundary.WaitID}) {
		t.Fatalf("SignalTyped failed: %#v %v", actReceipt, err)
	}
	cancelReceipt, err := CancelTyped(durable, "cancel:go-typed", "run:go-typed-wait", CancelReason{Code: "done"})
	if err != nil || cancelReceipt.Command.RunID != "run:go-typed-wait" {
		t.Fatalf("CancelTyped failed: %#v %v", cancelReceipt, err)
	}
}
