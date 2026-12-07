package telic

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"reflect"
)

// EngineRequestSnapshot retains the exact strict-encoded inner telic.engine/1 request.
type EngineRequestSnapshot struct {
	Request json.RawMessage
}

// EngineTransportSuccess carries the complete echoed inner request and closed response payload.
type EngineTransportSuccess struct {
	Request  json.RawMessage `json:"request"`
	Response json.RawMessage `json:"response"`
}

// EngineTransport is the sole complete exchange seam for custom Engine implementations.
// Implementations receive the strict-encoded inner request and return either the
// complete echoed request plus closed response or a typed EngineFailure.
type EngineTransport interface {
	Exchange(request EngineRequestSnapshot) (EngineTransportSuccess, error)
}

func resolveTransport(transport EngineTransport) EngineTransport {
	if transport == nil {
		return CliEngine{}
	}
	return transport
}

func exchangeEngineRequest(transport EngineTransport, request any, response any) error {
	transport = resolveTransport(transport)
	if err := validateGoJSONStrings(reflect.ValueOf(request)); err != nil {
		return validationFailure("invalid_engine_request", "Engine request contains invalid JSON text")
	}
	sentRequestBytes, err := json.Marshal(request)
	if err != nil {
		return validationFailure("invalid_engine_request", "Engine request could not be encoded")
	}
	envelopeBytes, err := json.Marshal(struct {
		EngineProtocol string          `json:"engine_protocol"`
		Request        json.RawMessage `json:"request"`
	}{EngineProtocolVersion, sentRequestBytes})
	if err != nil {
		return validationFailure("invalid_engine_request", "Engine request could not be encoded")
	}
	if len(envelopeBytes) > maxEngineRequestBytes {
		return validationFailure(
			"engine_request_too_large",
			fmt.Sprintf("complete Engine request exceeds %d UTF-8 bytes", maxEngineRequestBytes),
		)
	}
	envelopeValue, err := decodeUniqueJSON(envelopeBytes)
	if err != nil {
		return validationFailure("invalid_engine_request", "Engine request is outside the strict JSON domain")
	}
	envelopeObject, ok := envelopeValue.(map[string]any)
	if !ok {
		return validationFailure("invalid_engine_request", "Engine request envelope is not an object")
	}
	sentRequest, ok := envelopeObject["request"]
	if !ok {
		return validationFailure("invalid_engine_request", "Engine request envelope omitted its request")
	}

	if cli, isCLI := transport.(CliEngine); isCLI {
		return cli.requestPrepared(request, envelopeBytes, sentRequest, response)
	}

	success, err := transport.Exchange(EngineRequestSnapshot{Request: bytes.Clone(sentRequestBytes)})
	if err != nil {
		if failure, ok := errors.AsType[EngineFailure](err); ok {
			if validateErr := failure.validate(); validateErr != nil {
				return invalidEngineResponseForRequest(sentRequest, validateErr.Error())
			}
			return failure
		}
		return responseLossFailure(sentRequest, "engine_transport_failed")
	}
	return admitEngineTransportSuccess(success, sentRequest, response)
}

func admitEngineTransportSuccess(success EngineTransportSuccess, sentRequest any, response any) error {
	if len(bytes.TrimSpace(success.Request)) == 0 || len(bytes.TrimSpace(success.Response)) == 0 {
		return invalidEngineResponseForRequest(sentRequest, "success response must contain request and response")
	}
	if sentRequest != nil && !rawWireValueEquals(success.Request, sentRequest) {
		return invalidEngineResponseForRequest(sentRequest, "success request echo does not match the sent request")
	}
	responseValue, err := decodeUniqueJSON(success.Response)
	if err != nil {
		return invalidEngineResponseForRequest(sentRequest, err.Error())
	}
	hostResponse, err := projectHostJSONNumbers(responseValue)
	if err != nil {
		return invalidEngineResponseForRequest(sentRequest, err.Error())
	}
	normalizedResponse, err := json.Marshal(hostResponse)
	if err != nil {
		return invalidEngineResponseForRequest(sentRequest, err.Error())
	}
	if len(normalizedResponse) > maxEngineResponsePayloadBytes {
		return responseLossFailure(sentRequest, "engine_response_payload_too_large")
	}
	if err := validateSuccessResponse(success.Response); err != nil {
		return invalidEngineResponseForRequest(sentRequest, err.Error())
	}
	if sentRequest != nil {
		if err := validateSuccessResponseForRequest(sentRequest, success.Response); err != nil {
			return invalidEngineResponseForRequest(sentRequest, err.Error())
		}
	}
	if err := decodeClosedJSON(success.Response, response); err != nil {
		return invalidEngineResponseForRequest(sentRequest, err.Error())
	}
	return nil
}

// SealPlan validates and content-addresses a PlanCandidate through any EngineTransport.
func SealPlan(transport EngineTransport, candidate PlanCandidate) (SealedPlan, error) {
	var response struct {
		Type string     `json:"type"`
		Plan SealedPlan `json:"plan"`
	}
	err := exchangeEngineRequest(transport, map[string]any{"type": "seal", "candidate": candidate}, &response)
	if err == nil && response.Type != "sealed" {
		err = unexpectedEngineResponse("sealed", response.Type)
	}
	return response.Plan, err
}

// SealResourceWithTransport validates and seals a ResourceCandidate through any EngineTransport.
func SealResourceWithTransport(transport EngineTransport, candidate ResourceCandidate) (ResourceHandle, error) {
	var response struct {
		Type     string         `json:"type"`
		Resource ResourceHandle `json:"resource"`
	}
	err := exchangeEngineRequest(transport, map[string]any{"type": "seal_resource", "candidate": candidate}, &response)
	if err == nil && response.Type != "sealed_resource" {
		err = unexpectedEngineResponse("sealed_resource", response.Type)
	}
	return response.Resource, err
}

// ObserveClockWithTransport issues one retained logical Clock reference through any EngineTransport.
func ObserveClockWithTransport(transport EngineTransport, target EngineClockTarget, runID string) (ClockObservationResult, error) {
	if !validRunIdentity(runID) || validateEngineClockTarget(target) != nil {
		return ClockObservationResult{}, validationFailure(
			"invalid_engine_request", "Clock observation request is invalid",
		)
	}
	var response struct {
		Type   string                 `json:"type"`
		Result ClockObservationResult `json:"result"`
	}
	err := exchangeEngineRequest(transport, map[string]any{
		"type": "observe_clock", "target": target, "run_id": runID,
	}, &response)
	if err == nil && response.Type != "clock_observed" {
		err = unexpectedEngineResponse("clock_observed", response.Type)
	}
	return response.Result, err
}

// ExecuteDurableWithTransport submits one stateful command through any EngineTransport.
func ExecuteDurableWithTransport(transport EngineTransport, target EngineDurableTarget, command DurableCommand) (DurableResponse, error) {
	if err := validateDurableCommandResponse(command); err != nil {
		return DurableResponse{}, validationFailure(
			"invalid_engine_request", "durable command failed local validation",
		)
	}
	if err := validateEngineDurableTarget(target, command); err != nil {
		return DurableResponse{}, validationFailure(
			"invalid_engine_request", "durable target failed local validation",
		)
	}
	expectedStartPlanID := ""
	if command.Type == "start_run" {
		sealed, err := SealPlan(transport, *command.Candidate)
		if err != nil {
			return DurableResponse{}, err
		}
		expectedStartPlanID = sealed.PlanID
	}
	var response struct {
		Type     string          `json:"type"`
		Response DurableResponse `json:"response"`
	}
	request := map[string]any{
		"type": "execute_durable", "target": target, "command": command,
	}
	err := exchangeEngineRequest(transport, request, &response)
	if err == nil && response.Type != "durable_executed" {
		err = unexpectedEngineResponse("durable_executed", response.Type)
	}
	if err == nil {
		err = validateDurableResponseForCommand(command, response.Response, expectedStartPlanID)
		if err != nil {
			err = responseLossFailure(request, "invalid_engine_response")
		}
	}
	return response.Response, err
}

// ExecuteLiveEvolutionWithTransport submits one atomic live-evolution command through any EngineTransport.
func ExecuteLiveEvolutionWithTransport(
	transport EngineTransport,
	target EngineEvolutionTarget,
	evolutionID string,
	command LiveEvolutionCommand,
) (EvolutionCommit, error) {
	if !validWireIdentity(evolutionID) {
		return EvolutionCommit{}, validationFailure(
			"invalid_engine_request", "evolution identity failed local validation",
		)
	}
	if err := validateLiveEvolutionCommandForSubmission(command); err != nil {
		return EvolutionCommit{}, validationFailure(
			"invalid_engine_request", "live-evolution command failed local validation",
		)
	}
	if err := validateEngineEvolutionTarget(target, command); err != nil {
		return EvolutionCommit{}, validationFailure(
			"invalid_engine_request", "live-evolution target failed local validation",
		)
	}
	expectedTargetPlanID := ""
	if command.Operation == "apply" && command.Command != nil &&
		command.Command.Operation == "apply_patch" && command.Command.Patch != nil {
		sealedTarget, err := SealPlan(transport, command.Command.Patch.Target)
		if err != nil {
			return EvolutionCommit{}, err
		}
		expectedTargetPlanID = sealedTarget.PlanID
	}

	var response struct {
		Type   string          `json:"type"`
		Commit EvolutionCommit `json:"commit"`
	}
	request := map[string]any{
		"type": "execute_live_evolution", "target": target,
		"evolution_id": evolutionID, "command": command,
	}
	err := exchangeEngineRequest(transport, request, &response)
	if err == nil && response.Type != "live_evolution_executed" {
		err = unexpectedEngineResponse("live_evolution_executed", response.Type)
	}
	if err == nil && expectedTargetPlanID != "" {
		if response.Commit.Receipt.Outcome.Edge == nil || response.Commit.Receipt.Outcome.Edge.ToPlan != expectedTargetPlanID {
			err = responseLossFailure(request, "invalid_engine_response")
		}
	}
	return response.Commit, err
}

// RunPlan executes a sealed Plan through any EngineTransport with a strict JSONValue input.
func RunPlan(transport EngineTransport, plan SealedPlan, input JSONValue, plugin EnginePluginTarget, runID string) (ExecutionOutcome, error) {
	if !validRunIdentity(runID) {
		return ExecutionOutcome{}, validationFailure(
			"invalid_engine_request", "execution request Run identity is invalid",
		)
	}
	if input.IsZero() {
		return ExecutionOutcome{}, validationFailure(
			"invalid_engine_request", "execution input JSONValue is uninitialized",
		)
	}
	if err := validateEnginePluginTarget(plugin, false, ordinaryPluginMessageBytes); err != nil {
		return ExecutionOutcome{}, validationFailure(
			"invalid_engine_request", "execution plugin target is invalid",
		)
	}
	var response struct {
		Type      string           `json:"type"`
		Execution ExecutionOutcome `json:"execution"`
	}
	err := exchangeEngineRequest(transport, map[string]any{
		"type": "run", "plan": plan, "input": input, "plugin": plugin, "run_id": runID,
	}, &response)
	if err == nil && response.Type != "execution_boundary" {
		err = unexpectedEngineResponse("execution_boundary", response.Type)
	}
	return response.Execution, err
}

// NewDurableEngine constructs a DurableEngine backed by CliEngine and a directory Store.
func NewDurableEngine(executable, store string, executor EnginePluginTarget, clock EngineClockTarget) DurableEngine {
	return DurableEngine{
		Store:     DirectoryStore(store),
		Executor:  new(executor),
		Clock:     new(clock),
		Transport: CliEngine{Executable: executable},
	}
}

// NewDurableEngineFromTransport constructs a DurableEngine backed by any EngineTransport.
func NewDurableEngineFromTransport(transport EngineTransport, store EngineStoreTarget) DurableEngine {
	return DurableEngine{
		Store:     store,
		Transport: transport,
	}
}
