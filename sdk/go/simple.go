package telic

import (
	"bytes"
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"
)

const (
	localPluginProtocolVersion = "telic.plugin/1"
	localPluginMessageLimit    = 8 * 1024 * 1024
	localPluginClosureLimit    = 64 * 1024 * 1024
	localPluginTimeoutMs       = 60_000
	goLocalBridgeEnvFlag       = "TELIC_GO_LOCAL_BRIDGE"
	goLocalBridgePortEnv       = "TELIC_LOCAL_BRIDGE_PORT"
	goLocalBridgeTokenEnv      = "TELIC_LOCAL_BRIDGE_TOKEN"
)

// EffectProfileReadOnly returns an observational, eager EffectProfile preset.
func EffectProfileReadOnly() EffectProfile {
	return EffectProfile{
		Mutation:         MutationObservational,
		Dispatch:         DispatchEager,
		Reconciliation:   ReconciliationQueryable,
		KeyedIdempotency: true,
		Irreversible:     false,
	}
}

// EffectProfileOnCommit returns a mutating, scope-commit-gated EffectProfile preset.
func EffectProfileOnCommit() EffectProfile {
	return EffectProfile{
		Mutation:         MutationMutating,
		Dispatch:         DispatchOnScopeCommit,
		Reconciliation:   ReconciliationQueryable,
		KeyedIdempotency: true,
		Irreversible:     false,
	}
}

// EffectProfileOnCommitIrreversible returns an irreversible mutating, scope-commit-gated preset.
func EffectProfileOnCommitIrreversible() EffectProfile {
	return EffectProfile{
		Mutation:         MutationMutating,
		Dispatch:         DispatchOnScopeCommit,
		Reconciliation:   ReconciliationQueryable,
		KeyedIdempotency: true,
		Irreversible:     true,
	}
}

// EffectProfileRequiresApproval returns a mutating preset held until explicit caller release.
func EffectProfileRequiresApproval() EffectProfile {
	return EffectProfile{
		Mutation:         MutationMutating,
		Dispatch:         DispatchExplicit,
		Reconciliation:   ReconciliationQueryable,
		KeyedIdempotency: true,
		Irreversible:     false,
	}
}

// DiscoverCliEngine locates a local telic binary from explicitExecutable, TELIC_BIN, local builds, or PATH.
func DiscoverCliEngine(explicitExecutable string) CliEngine {
	if explicitExecutable != "" {
		return CliEngine{Executable: explicitExecutable}
	}
	if envBin := os.Getenv("TELIC_BIN"); envBin != "" {
		return CliEngine{Executable: envBin}
	}
	for _, rel := range []string{"target/debug/telic", "target/release/telic", "target/conformance/telic"} {
		if abs, err := filepath.Abs(rel); err == nil {
			if info, statErr := os.Stat(abs); statErr == nil && !info.IsDir() {
				return CliEngine{Executable: abs}
			}
		}
	}
	return CliEngine{Executable: "telic"}
}

// SimpleFlow is a zero-boilerplate Layer 3 builder compiling to byte-identical telic.ir/1.
type SimpleFlow[In, Out any] struct {
	builder            *TypedFlowBuilder[In, Out]
	declaredComponents map[string]struct{}
	declaredEffects    map[string]struct{}
}

// NewSimpleFlow creates a SimpleFlow with default open object schemas.
func NewSimpleFlow[In, Out any](name string) (*SimpleFlow[In, Out], error) {
	openSchema, err := SchemaFromRaw(json.RawMessage(`{"type":"object"}`))
	if err != nil {
		return nil, err
	}
	return &SimpleFlow[In, Out]{
		builder:            NewTypedFlow[In, Out](name, openSchema, openSchema),
		declaredComponents: map[string]struct{}{},
		declaredEffects:    map[string]struct{}{},
	}, nil
}

// InputExpr returns the Flow input expression.
func (flow *SimpleFlow[In, Out]) InputExpr() Expression {
	return InputExpr()
}

// FinishBinding finishes the Flow returning a typed binding.
func (flow *SimpleFlow[In, Out]) FinishBinding(binding Binding[Out]) TypedPlanCandidate[In, Out] {
	return flow.builder.Finish(binding.Expr())
}

// Finish finishes the Flow returning an arbitrary expression.
func (flow *SimpleFlow[In, Out]) Finish(result Expression) TypedPlanCandidate[In, Out] {
	return flow.builder.Finish(result)
}

// SimpleCall declares (if needed) and calls a repeatable component operation.
func SimpleCall[In, Out, CIn, COut any](
	flow *SimpleFlow[In, Out],
	siteID, componentID string,
	input Expression,
	bindName string,
) Binding[COut] {
	openSchema, _ := SchemaFromRaw(json.RawMessage(`{"type":"object"}`))
	ref := NewComponentRef[CIn, COut](componentID, openSchema, openSchema, ComponentOutputArtifactKind, map[string]string{})
	if _, ok := flow.declaredComponents[componentID]; !ok {
		flow.declaredComponents[componentID] = struct{}{}
		DeclareComponent(flow.builder, ref)
	}
	return CallComponent(flow.builder, siteID, ref, input, bindName)
}

// SimpleEffect declares (if needed) and stages an external effect with an explicit profile or preset.
func SimpleEffect[In, Out, EIn, EOut any](
	flow *SimpleFlow[In, Out],
	siteID, effectID string,
	profile EffectProfile,
	input Expression,
	occurrence string,
) {
	openSchema, _ := SchemaFromRaw(json.RawMessage(`{"type":"object"}`))
	ref := NewEffectRef[EIn, EOut](effectID, openSchema, openSchema, profile, map[string]string{})
	if _, ok := flow.declaredEffects[effectID]; !ok {
		flow.declaredEffects[effectID] = struct{}{}
		DeclareEffect(flow.builder, ref)
	}
	ProposeEffect(flow.builder, siteID, ref, input, occurrence)
}

// SimpleRegionBuilder constructs a Region for SimpleVerifiedScope bodies and criteria.
type SimpleRegionBuilder struct {
	steps      []Step
	components []string
	effects    []simpleEffectDecl
}

type simpleEffectDecl struct {
	id      string
	profile EffectProfile
}

// NewSimpleRegion creates an empty SimpleRegionBuilder.
func NewSimpleRegion() *SimpleRegionBuilder {
	return &SimpleRegionBuilder{}
}

// Call appends a repeatable component call step to the region.
func (r *SimpleRegionBuilder) Call(siteID, componentID string, input Expression, bindName string) *SimpleRegionBuilder {
	r.components = append(r.components, componentID)
	var bindPtr *string
	if bindName != "" {
		b := bindName
		bindPtr = &b
	}
	r.steps = append(r.steps, Step{
		ID:        siteID,
		Op:        "call",
		Component: componentID,
		Input:     &input,
		Bind:      bindPtr,
	})
	return r
}

// Effect appends an external effect step to the region.
func (r *SimpleRegionBuilder) Effect(
	siteID, effectID string,
	profile EffectProfile,
	input Expression,
	occurrence string,
) *SimpleRegionBuilder {
	r.effects = append(r.effects, simpleEffectDecl{id: effectID, profile: profile})
	r.steps = append(r.steps, Step{
		ID:         siteID,
		Op:         "effect",
		Effect:     effectID,
		Input:      &input,
		Occurrence: occurrence,
	})
	return r
}

// Result finalizes the region with its result expression.
func (r *SimpleRegionBuilder) Result(expr Expression) Region {
	return Region{Steps: r.steps, Result: expr}
}

// SimpleVerifiedScope declares a criterion-guarded, bounded-convergence Scope on a SimpleFlow.
func SimpleVerifiedScope[In, Out, SOut any](
	flow *SimpleFlow[In, Out],
	siteID string,
	maxAttempts int,
	contextBind string,
	independentBinding bool,
	buildBody func(*SimpleRegionBuilder) Region,
	buildCriterion func(*SimpleRegionBuilder) Region,
	bindName string,
) Binding[SOut] {
	openSchema, _ := SchemaFromRaw(json.RawMessage(`{"type":"object"}`))
	bodyBuilder := NewSimpleRegion()
	bodyRegion := buildBody(bodyBuilder)
	critBuilder := NewSimpleRegion()
	critRegion := buildCriterion(critBuilder)

	for _, compID := range append(bodyBuilder.components, critBuilder.components...) {
		if _, ok := flow.declaredComponents[compID]; !ok {
			flow.declaredComponents[compID] = struct{}{}
			flow.builder.Component(compID, openSchema, openSchema, ComponentOutputArtifactKind, map[string]string{})
		}
	}
	for _, eff := range append(bodyBuilder.effects, critBuilder.effects...) {
		if _, ok := flow.declaredEffects[eff.id]; !ok {
			flow.declaredEffects[eff.id] = struct{}{}
			flow.builder.EffectContract(eff.id, openSchema, openSchema, eff.profile, map[string]string{})
		}
	}

	critDefID := siteID + ".criterion"
	flow.builder.Definition(Definition{
		ID:           critDefID,
		InputSchema:  openSchema,
		OutputSchema: openSchema,
		Body:         critRegion,
	})
	criterion := ScopeCriterion{
		Definition:         critDefID,
		IndependentBinding: independentBinding,
	}
	if maxAttempts > 0 {
		flow.builder.ScopeWithConvergence(
			siteID,
			bodyRegion,
			ConvergenceSpec{MaxAttempts: uint32(maxAttempts), ContextBind: contextBind},
			criterion,
			bindName,
		)
	} else {
		flow.builder.ScopeWithCriterion(siteID, bodyRegion, criterion, bindName)
	}
	return NewBinding[SOut](bindName)
}

// SimpleEffectStatus represents the world outcome returned by a local Go effect handler.
type SimpleEffectStatus string

const (
	// SimpleEffectApplied indicates the effect succeeded and produced a value.
	SimpleEffectApplied SimpleEffectStatus = "applied"
	// SimpleEffectNotApplied indicates the effect was confirmed not applied.
	SimpleEffectNotApplied SimpleEffectStatus = "not_applied"
	// SimpleEffectUnknown indicates the effect outcome is ambiguous and must be reconciled.
	SimpleEffectUnknown SimpleEffectStatus = "unknown"
)

// SimpleEffectOutcome is returned by a local Go effect execute handler.
type SimpleEffectOutcome[Out any] struct {
	Outcome SimpleEffectStatus
	Value   Out
}

// SimpleReconcileStatus represents the reconciliation outcome returned by a local Go effect handler.
type SimpleReconcileStatus string

const (
	// SimpleReconcileApplied indicates reconciliation confirmed the intent was applied.
	SimpleReconcileApplied SimpleReconcileStatus = "resolved_applied"
	// SimpleReconcileNotApplied indicates reconciliation confirmed the intent was not applied.
	SimpleReconcileNotApplied SimpleReconcileStatus = "resolved_not_applied"
	// SimpleReconcileStillUnknown indicates reconciliation could not yet settle the intent.
	SimpleReconcileStillUnknown SimpleReconcileStatus = "still_unknown"
)

// SimpleReconcileOutcome is returned by a local Go effect reconcile handler.
type SimpleReconcileOutcome[Out any] struct {
	Resolution SimpleReconcileStatus
	Value      Out
}

type rawComponentFn func(raw json.RawMessage) (json.RawMessage, error)
type rawEffectExecFn func(raw json.RawMessage, intentID string) (SimpleEffectStatus, json.RawMessage, error)
type rawEffectReconcileFn func(raw json.RawMessage, intentID string) (SimpleReconcileStatus, json.RawMessage, error)

type registeredGoEffect struct {
	execute   rawEffectExecFn
	reconcile rawEffectReconcileFn
}

// PluginServer hosts typed Go component and effect handlers over telic.plugin/1.
type PluginServer struct {
	implementationID string
	components       map[string]rawComponentFn
	effects          map[string]registeredGoEffect
}

// NewPluginServer creates a PluginServer for serving telic.plugin/1 requests.
func NewPluginServer(implementationID string) *PluginServer {
	if implementationID == "" {
		implementationID = "telic-go-local-app@1"
	}
	return &PluginServer{
		implementationID: implementationID,
		components:       map[string]rawComponentFn{},
		effects:          map[string]registeredGoEffect{},
	}
}

// RegisterComponent registers a strongly typed Go component handler on a PluginServer.
func RegisterComponent[In, Out any](server *PluginServer, id string, handler func(In) (Out, error)) {
	server.components[id] = func(raw json.RawMessage) (json.RawMessage, error) {
		var in In
		if err := json.Unmarshal(raw, &in); err != nil {
			return nil, fmt.Errorf("decode input: %w", err)
		}
		out, err := handler(in)
		if err != nil {
			return nil, err
		}
		encoded, err := json.Marshal(out)
		if err != nil {
			return nil, fmt.Errorf("encode output: %w", err)
		}
		return encoded, nil
	}
}

// RegisterEffect registers a strongly typed Go effect execute/reconcile pair on a PluginServer.
func RegisterEffect[In, Out any](
	server *PluginServer,
	id string,
	execute func(In, string) (SimpleEffectOutcome[Out], error),
	reconcile func(In, string) (SimpleReconcileOutcome[Out], error),
) {
	var recFn rawEffectReconcileFn
	if reconcile != nil {
		recFn = func(raw json.RawMessage, intentID string) (SimpleReconcileStatus, json.RawMessage, error) {
			var in In
			if err := json.Unmarshal(raw, &in); err != nil {
				return "", nil, fmt.Errorf("decode input: %w", err)
			}
			res, err := reconcile(in, intentID)
			if err != nil {
				return "", nil, err
			}
			if res.Resolution == SimpleReconcileApplied {
				encoded, err := json.Marshal(res.Value)
				if err != nil {
					return "", nil, fmt.Errorf("encode output: %w", err)
				}
				return res.Resolution, encoded, nil
			}
			return res.Resolution, json.RawMessage("null"), nil
		}
	}
	server.effects[id] = registeredGoEffect{
		execute: func(raw json.RawMessage, intentID string) (SimpleEffectStatus, json.RawMessage, error) {
			var in In
			if err := json.Unmarshal(raw, &in); err != nil {
				return "", nil, fmt.Errorf("decode input: %w", err)
			}
			res, err := execute(in, intentID)
			if err != nil {
				return "", nil, err
			}
			if res.Outcome == SimpleEffectApplied {
				encoded, err := json.Marshal(res.Value)
				if err != nil {
					return "", nil, fmt.Errorf("encode output: %w", err)
				}
				return res.Outcome, encoded, nil
			}
			return res.Outcome, json.RawMessage("null"), nil
		},
		reconcile: recFn,
	}
}

type pluginWireRequest struct {
	Type      string          `json:"type"`
	Component string          `json:"component"`
	Operation string          `json:"operation"`
	IntentID  string          `json:"intent_id"`
	Attempt   json.RawMessage `json:"attempt"`
	Input     json.RawMessage `json:"input"`
}

func (server *PluginServer) handleBytes(payload []byte) []byte {
	var req pluginWireRequest
	if err := json.Unmarshal(payload, &req); err != nil {
		return marshalDefect("invalid_json", err.Error())
	}
	switch req.Type {
	case "describe":
		comps := map[string]map[string]string{}
		for id := range server.components {
			comps[id] = map[string]string{"implementation_revision": "1"}
		}
		type effMeta struct {
			ImplementationRevision string `json:"implementation_revision"`
			CanReconcile           bool   `json:"can_reconcile"`
		}
		effs := map[string]effMeta{}
		for id, entry := range server.effects {
			effs[id] = effMeta{
				ImplementationRevision: "1",
				CanReconcile:           entry.reconcile != nil,
			}
		}
		resp := map[string]any{
			"type": "manifest",
			"manifest": map[string]any{
				"plugin_version":    localPluginProtocolVersion,
				"implementation_id": server.implementationID,
				"components":        comps,
				"effects":           effs,
			},
		}
		out, _ := json.Marshal(resp)
		return out
	case "call":
		fn, ok := server.components[req.Component]
		if !ok {
			return marshalDefect("unknown_component", "no local handler for component "+req.Component)
		}
		val, err := fn(req.Input)
		if err != nil {
			out, _ := json.Marshal(map[string]any{
				"type": "expected_failure",
				"error": map[string]string{
					"code":    "component_error",
					"message": err.Error(),
				},
			})
			return out
		}
		out, _ := json.Marshal(map[string]any{
			"type":  "call_result",
			"value": json.RawMessage(val),
		})
		return out
	case "prepare_effect":
		if _, ok := server.effects[req.Operation]; !ok {
			return marshalDefect("unknown_effect", "no local handler for effect "+req.Operation)
		}
		return []byte(`{"type":"prepared"}`)
	case "dispatch_effect":
		entry, ok := server.effects[req.Operation]
		if !ok {
			return marshalDefect("unknown_effect", "no local handler for effect "+req.Operation)
		}
		outcome, val, err := entry.execute(req.Input, req.IntentID)
		if err != nil {
			return marshalDefect("effect_handler_error", err.Error())
		}
		out, _ := json.Marshal(map[string]any{
			"type":    "effect_result",
			"attempt": req.Attempt,
			"outcome": outcome,
			"value":   json.RawMessage(val),
		})
		return out
	case "reconcile_effect":
		entry, ok := server.effects[req.Operation]
		if !ok || entry.reconcile == nil {
			return marshalDefect("reconcile_unsupported", "effect cannot reconcile: "+req.Operation)
		}
		res, val, err := entry.reconcile(req.Input, req.IntentID)
		if err != nil {
			return marshalDefect("reconcile_handler_error", err.Error())
		}
		out, _ := json.Marshal(map[string]any{
			"type":       "reconciliation_result",
			"attempt":    req.Attempt,
			"resolution": res,
			"value":      json.RawMessage(val),
		})
		return out
	default:
		return marshalDefect("unsupported_request", "unsupported plugin request type: "+req.Type)
	}
}

func marshalDefect(code, message string) []byte {
	out, _ := json.Marshal(map[string]string{
		"type":    "defect",
		"code":    code,
		"message": message,
	})
	return out
}

// ServeStdio reads one telic.plugin/1 request from stdin and writes the JSON response to stdout.
func (server *PluginServer) ServeStdio() error {
	payload, err := io.ReadAll(io.LimitReader(os.Stdin, localPluginMessageLimit+1))
	if err != nil {
		return err
	}
	if len(payload) > localPluginMessageLimit {
		return errors.New("plugin request exceeds 8 MiB limit")
	}
	resp := server.handleBytes(payload)
	_, err = os.Stdout.Write(append(resp, '\n'))
	return err
}

// LocalPluginTarget builds an EnginePluginTarget for a standalone plugin executable with an automatic SHA-256 runtime closure.
func LocalPluginTarget(executable string, args ...string) (EnginePluginTarget, error) {
	data, err := os.ReadFile(executable)
	if err != nil {
		return EnginePluginTarget{}, err
	}
	sum := sha256.Sum256(data)
	return ProcessPlugin(EngineProcessConfig{
		Executable:       executable,
		Arguments:        args,
		Environment:      map[string]string{},
		WorkingDirectory: nil,
		RuntimeClosure:   map[string]string{"telic-go-plugin": "sha256:" + hex.EncodeToString(sum[:])},
		TimeoutMS:        localPluginTimeoutMs,
		MessageLimit:     localPluginMessageLimit,
		ClosureLimit:     localPluginClosureLimit,
	}), nil
}

// MaybeServeLocalBridge handles the child-process side of LocalApp when invoked by the Rust Engine.
// Call this at the top of main() or TestMain() when using LocalApp.
func MaybeServeLocalBridge() bool {
	if os.Getenv(goLocalBridgeEnvFlag) != "1" {
		return false
	}
	port := os.Getenv(goLocalBridgePortEnv)
	token := os.Getenv(goLocalBridgeTokenEnv)
	if port == "" || token == "" {
		fmt.Fprintln(os.Stderr, "missing local bridge environment")
		os.Exit(2)
	}
	payload, err := io.ReadAll(os.Stdin)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(2)
	}
	req, err := http.NewRequest(http.MethodPost, "http://127.0.0.1:"+port+"/rpc", bytes.NewReader(payload))
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(2)
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("X-Telic-Bridge-Token", token)
	client := &http.Client{Timeout: 60 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(2)
	}
	defer resp.Body.Close()
	body, err := io.ReadAll(resp.Body)
	if err != nil || resp.StatusCode != http.StatusOK {
		fmt.Fprintf(os.Stderr, "local bridge error status=%d err=%v\n", resp.StatusCode, err)
		os.Exit(2)
	}
	_, _ = os.Stdout.Write(body)
	return true
}

// LocalApp bridges in-process Go closures to the real Rust Telic Engine.
type LocalApp struct {
	engine CliEngine
	server *PluginServer
}

// NewLocalApp creates a LocalApp backed by the provided CliEngine.
func NewLocalApp(engine CliEngine) *LocalApp {
	return &LocalApp{
		engine: engine,
		server: NewPluginServer("telic-go-local-app@1"),
	}
}

// RegisterLocalComponent registers a strongly typed Go component closure on a LocalApp.
func RegisterLocalComponent[In, Out any](app *LocalApp, id string, handler func(In) (Out, error)) {
	RegisterComponent(app.server, id, handler)
}

// RegisterLocalEffect registers a strongly typed Go effect closure pair on a LocalApp.
func RegisterLocalEffect[In, Out any](
	app *LocalApp,
	id string,
	execute func(In, string) (SimpleEffectOutcome[Out], error),
	reconcile func(In, string) (SimpleReconcileOutcome[Out], error),
) {
	RegisterEffect(app.server, id, execute, reconcile)
}

// RunLocal seals and executes a typed Flow against the real Rust Engine using LocalApp's Go handlers.
func RunLocal[In, Out any](
	app *LocalApp,
	flow TypedPlanCandidate[In, Out],
	input In,
	runID string,
) (Out, error) {
	var zero Out
	plan, err := SealTyped(app.engine, flow)
	if err != nil {
		return zero, err
	}
	if runID == "" {
		var rnd [8]byte
		_, _ = rand.Read(rnd[:])
		runID = "run:" + hex.EncodeToString(rnd[:])
	}

	var tokenBytes [32]byte
	if _, err := rand.Read(tokenBytes[:]); err != nil {
		return zero, err
	}
	token := hex.EncodeToString(tokenBytes[:])

	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		return zero, err
	}
	defer listener.Close()

	mux := http.NewServeMux()
	mux.HandleFunc("/rpc", func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			w.WriteHeader(http.StatusNotFound)
			return
		}
		if r.Header.Get("X-Telic-Bridge-Token") != token {
			w.WriteHeader(http.StatusForbidden)
			return
		}
		body, readErr := io.ReadAll(r.Body)
		if readErr != nil {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write(marshalDefect("read_error", readErr.Error()))
			return
		}
		resp := app.server.handleBytes(body)
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write(resp)
	})
	httpServer := &http.Server{Handler: mux}
	go func() {
		_ = httpServer.Serve(listener)
	}()
	defer func() {
		ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
		defer cancel()
		_ = httpServer.Shutdown(ctx)
	}()

	exePath, err := os.Executable()
	if err != nil {
		return zero, err
	}
	wrapperDir, err := os.MkdirTemp("", "telic-go-bridge-*")
	if err != nil {
		return zero, err
	}
	defer os.RemoveAll(wrapperDir)

	wrapperPath := filepath.Join(wrapperDir, "bridge.sh")
	quotedExe := strings.ReplaceAll(exePath, "'", "'\\''")
	script := fmt.Sprintf("#!/bin/sh\nexec '%s' \"$@\"\n", quotedExe)
	if err := os.WriteFile(wrapperPath, []byte(script), 0o755); err != nil {
		return zero, err
	}

	compKeys := make([]string, 0, len(app.server.components))
	for k := range app.server.components {
		compKeys = append(compKeys, k)
	}
	slices.Sort(compKeys)
	effKeys := make([]string, 0, len(app.server.effects))
	for k := range app.server.effects {
		effKeys = append(effKeys, k)
	}
	slices.Sort(effKeys)
	h := sha256.New()
	_, _ = h.Write([]byte(app.server.implementationID + "\x00" + strings.Join(compKeys, ",") + "\x00" + strings.Join(effKeys, ",")))
	closureDigest := "sha256:" + hex.EncodeToString(h.Sum(nil))

	tcpAddr := listener.Addr().(*net.TCPAddr)
	pluginTarget := ProcessPlugin(EngineProcessConfig{
		Executable: wrapperPath,
		Arguments:  []string{},
		Environment: map[string]string{
			goLocalBridgeEnvFlag:  "1",
			goLocalBridgePortEnv:  fmt.Sprintf("%d", tcpAddr.Port),
			goLocalBridgeTokenEnv: token,
		},
		WorkingDirectory: nil,
		RuntimeClosure:   map[string]string{"telic-go-local-bridge": closureDigest},
		TimeoutMS:        localPluginTimeoutMs,
		MessageLimit:     localPluginMessageLimit,
		ClosureLimit:     localPluginClosureLimit,
	})

	outcome, err := RunTyped(app.engine, plan, input, pluginTarget, runID)
	if err != nil {
		return zero, err
	}
	if outcome.Status != ExecutionStatusCompleted || outcome.Result == nil {
		return zero, fmt.Errorf("run %s did not complete (status=%s)", runID, outcome.Status)
	}
	return outcome.Result.Value, nil
}
