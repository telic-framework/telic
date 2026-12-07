package telic

import (
	"bytes"
	"encoding/json"
	"fmt"
	"maps"
	"reflect"
	"slices"
	"strconv"
)

// JSONValue holds one schema-polymorphic strict JSON payload value on the wire.
// Use MarshalJSONValue / DecodeJSONValue or Layer 2 TypedPlan codecs to convert
// between JSONValue and concrete Go application types.
type JSONValue struct {
	raw json.RawMessage
}

// JSONNull returns a JSONValue representing JSON null.
func JSONNull() JSONValue {
	return JSONValue{raw: json.RawMessage("null")}
}

// JSONBool returns a JSONValue representing a JSON boolean.
func JSONBool(value bool) JSONValue {
	if value {
		return JSONValue{raw: json.RawMessage("true")}
	}
	return JSONValue{raw: json.RawMessage("false")}
}

// JSONString returns a JSONValue representing a strict UTF-8 JSON string.
func JSONString(value string) (JSONValue, error) {
	return MarshalJSONValue(value)
}

// JSONInt returns a JSONValue representing an exact safe JSON integer.
func JSONInt(value int64) (JSONValue, error) {
	return MarshalJSONValue(value)
}

// JSONFromRaw validates strict unique JSON bytes and wraps them in a JSONValue.
func JSONFromRaw(raw json.RawMessage) (JSONValue, error) {
	if len(bytes.TrimSpace(raw)) == 0 {
		return JSONValue{}, fmt.Errorf("JSON value is empty")
	}
	if _, err := decodeUniqueJSON(raw); err != nil {
		return JSONValue{}, err
	}
	return JSONValue{raw: bytes.Clone(raw)}, nil
}

// ParseJSONValue validates strict unique JSON text and wraps it in a JSONValue.
func ParseJSONValue(text string) (JSONValue, error) {
	return JSONFromRaw(json.RawMessage(text))
}

// MustParseJSONValue parses strict unique JSON text or panics if invalid.
func MustParseJSONValue(text string) JSONValue {
	value, err := ParseJSONValue(text)
	if err != nil {
		panic(fmt.Sprintf("invalid strict JSON value: %v", err))
	}
	return value
}

// MarshalJSONValue encodes one Go value into a validated strict JSONValue.
func MarshalJSONValue[T any](value T) (JSONValue, error) {
	encoded, err := marshalStrictJSONValue(value)
	if err != nil {
		return JSONValue{}, err
	}
	return JSONValue{raw: encoded}, nil
}

// MustMarshalJSONValue encodes one Go value into a validated strict JSONValue or panics.
func MustMarshalJSONValue[T any](value T) JSONValue {
	encoded, err := MarshalJSONValue(value)
	if err != nil {
		panic(fmt.Sprintf("value is outside strict JSON: %v", err))
	}
	return encoded
}

// DecodeJSONValue strictly decodes a JSONValue into a concrete Go type T.
func DecodeJSONValue[T any](value JSONValue) (T, error) {
	var zero T
	if value.IsZero() {
		return zero, fmt.Errorf("JSON value is uninitialized")
	}
	var decoded T
	if err := decodeClosedJSON(value.raw, &decoded); err != nil {
		return zero, err
	}
	return decoded, nil
}

// Raw returns a defensive copy of the underlying strict JSON bytes.
func (value JSONValue) Raw() json.RawMessage {
	if len(value.raw) == 0 {
		return nil
	}
	return bytes.Clone(value.raw)
}

// IsZero reports whether the JSONValue has no encoded JSON bytes.
func (value JSONValue) IsZero() bool {
	return len(bytes.TrimSpace(value.raw)) == 0
}

// IsNull reports whether the JSONValue encodes JSON null.
func (value JSONValue) IsNull() bool {
	return bytes.Equal(bytes.TrimSpace(value.raw), []byte("null"))
}

// MarshalJSON emits the exact retained strict JSON bytes.
func (value JSONValue) MarshalJSON() ([]byte, error) {
	if value.IsZero() {
		return nil, fmt.Errorf("JSON value is uninitialized")
	}
	if _, err := decodeUniqueJSON(value.raw); err != nil {
		return nil, err
	}
	return bytes.Clone(value.raw), nil
}

// UnmarshalJSON validates strict unique JSON and retains exact wire bytes.
func (value *JSONValue) UnmarshalJSON(input []byte) error {
	validated, err := JSONFromRaw(json.RawMessage(input))
	if err != nil {
		return err
	}
	*value = validated
	return nil
}

// Schema represents one Draft 2020-12 JSON Schema document (boolean or object).
type Schema struct {
	raw json.RawMessage
}

// BoolSchema returns a Draft 2020-12 boolean JSON Schema (true or false).
func BoolSchema(allowed bool) Schema {
	if allowed {
		return Schema{raw: json.RawMessage("true")}
	}
	return Schema{raw: json.RawMessage("false")}
}

// EmptyObjectSchema returns an unrestricted Draft 2020-12 object schema `{}`.
func EmptyObjectSchema() Schema {
	return Schema{raw: json.RawMessage("{}")}
}

// StringSchema returns `{"type":"string"}`.
func StringSchema() Schema {
	return Schema{raw: json.RawMessage(`{"type":"string"}`)}
}

// IntegerSchema returns `{"type":"integer"}`.
func IntegerSchema() Schema {
	return Schema{raw: json.RawMessage(`{"type":"integer"}`)}
}

// NumberSchema returns `{"type":"number"}`.
func NumberSchema() Schema {
	return Schema{raw: json.RawMessage(`{"type":"number"}`)}
}

// BooleanTypeSchema returns `{"type":"boolean"}`.
func BooleanTypeSchema() Schema {
	return Schema{raw: json.RawMessage(`{"type":"boolean"}`)}
}

// NullSchema returns `{"type":"null"}`.
func NullSchema() Schema {
	return Schema{raw: json.RawMessage(`{"type":"null"}`)}
}

// ArraySchema returns a Draft 2020-12 array schema with the given item schema.
func ArraySchema(items Schema) (Schema, error) {
	if !items.IsValid() {
		return Schema{}, fmt.Errorf("array item schema is invalid")
	}
	encoded, err := json.Marshal(struct {
		Type  string `json:"type"`
		Items Schema `json:"items"`
	}{Type: "array", Items: items})
	if err != nil {
		return Schema{}, err
	}
	return Schema{raw: encoded}, nil
}

// StructSchema constructs a closed Draft 2020-12 object schema with typed property schemas.
func StructSchema(properties map[string]Schema, required ...string) (Schema, error) {
	if properties == nil {
		properties = map[string]Schema{}
	}
	for name, prop := range properties {
		if !prop.IsValid() {
			return Schema{}, fmt.Errorf("property %q schema is invalid", name)
		}
	}
	var req []string
	if len(required) > 0 {
		req = slices.Clone(required)
	}
	encoded, err := json.Marshal(struct {
		Type                 string            `json:"type"`
		Properties           map[string]Schema `json:"properties"`
		Required             []string          `json:"required,omitempty"`
		AdditionalProperties bool              `json:"additionalProperties"`
	}{
		Type:                 "object",
		Properties:           properties,
		Required:             req,
		AdditionalProperties: false,
	})
	if err != nil {
		return Schema{}, err
	}
	return SchemaFromRaw(encoded)
}

// SchemaFromRaw validates strict Draft 2020-12 JSON Schema bytes (boolean or object).
func SchemaFromRaw(raw json.RawMessage) (Schema, error) {
	if len(bytes.TrimSpace(raw)) == 0 {
		return Schema{}, fmt.Errorf("JSON Schema is empty")
	}
	decoded, err := decodeUniqueJSON(raw)
	if err != nil {
		return Schema{}, err
	}
	switch decoded.(type) {
	case bool, map[string]any:
		return Schema{raw: bytes.Clone(raw)}, nil
	default:
		return Schema{}, fmt.Errorf("Draft 2020-12 JSON Schema must be a boolean or object")
	}
}

// ParseSchema validates strict Draft 2020-12 JSON Schema text.
func ParseSchema(text string) (Schema, error) {
	return SchemaFromRaw(json.RawMessage(text))
}

// MustParseSchema parses strict Draft 2020-12 JSON Schema text or panics if invalid.
func MustParseSchema(text string) Schema {
	schema, err := ParseSchema(text)
	if err != nil {
		panic(fmt.Sprintf("invalid JSON Schema: %v", err))
	}
	return schema
}

// IsValid reports whether the Schema contains a valid strict JSON boolean or object.
func (schema Schema) IsValid() bool {
	if len(bytes.TrimSpace(schema.raw)) == 0 {
		return false
	}
	decoded, err := decodeUniqueJSON(schema.raw)
	if err != nil {
		return false
	}
	switch decoded.(type) {
	case bool, map[string]any:
		return true
	default:
		return false
	}
}

// Raw returns a defensive copy of the underlying strict JSON Schema bytes.
func (schema Schema) Raw() json.RawMessage {
	if len(schema.raw) == 0 {
		return nil
	}
	return bytes.Clone(schema.raw)
}

// MarshalJSON emits the exact retained Draft 2020-12 JSON Schema bytes.
func (schema Schema) MarshalJSON() ([]byte, error) {
	if !schema.IsValid() {
		return nil, fmt.Errorf("Draft 2020-12 JSON Schema must be a boolean or object")
	}
	return bytes.Clone(schema.raw), nil
}

// UnmarshalJSON validates strict unique JSON and requires a boolean or object Schema.
func (schema *Schema) UnmarshalJSON(input []byte) error {
	parsed, err := SchemaFromRaw(json.RawMessage(input))
	if err != nil {
		return err
	}
	*schema = parsed
	return nil
}

// Expression is one closed frozen telic.ir/1 expression.
type Expression struct {
	Kind   ExpressionKind        `json:"kind"`
	Value  JSONValue             `json:"value,omitzero"`
	Name   string                `json:"name,omitempty"`
	Fields map[string]Expression `json:"fields,omitempty"`
	Items  []Expression          `json:"items,omitempty"`
}

// InputExpr references the current definition input.
func InputExpr() Expression {
	return Expression{Kind: ExpressionKindInput}
}

// BindingExpr references a local binding by name.
func BindingExpr(name string) Expression {
	return Expression{Kind: ExpressionKindBinding, Name: name}
}

// LiteralJSONExpr creates a literal expression from a validated JSONValue.
func LiteralJSONExpr(value JSONValue) Expression {
	return Expression{Kind: ExpressionKindLiteral, Value: value}
}

// LiteralExpr encodes a Go value into a strict literal expression.
func LiteralExpr[T any](value T) (Expression, error) {
	encoded, err := MarshalJSONValue(value)
	if err != nil {
		return Expression{}, err
	}
	return LiteralJSONExpr(encoded), nil
}

// NullExpr creates a JSON null literal expression.
func NullExpr() Expression {
	return LiteralJSONExpr(JSONNull())
}

// BoolExpr creates a boolean literal expression.
func BoolExpr(value bool) Expression {
	return LiteralJSONExpr(JSONBool(value))
}

// StringExpr creates a string literal expression.
func StringExpr(value string) (Expression, error) {
	encoded, err := JSONString(value)
	if err != nil {
		return Expression{}, err
	}
	return LiteralJSONExpr(encoded), nil
}

// IntExpr creates an exact integer literal expression.
func IntExpr(value int64) (Expression, error) {
	encoded, err := JSONInt(value)
	if err != nil {
		return Expression{}, err
	}
	return LiteralJSONExpr(encoded), nil
}

// ObjectExpr builds a JSON object expression from named field expressions.
func ObjectExpr(fields map[string]Expression) Expression {
	cloned := make(map[string]Expression, len(fields))
	maps.Copy(cloned, fields)
	return Expression{Kind: ExpressionKindObject, Fields: cloned}
}

// ArrayExpr builds a JSON array expression from ordered item expressions.
func ArrayExpr(items ...Expression) Expression {
	cloned := make([]Expression, len(items))
	copy(cloned, items)
	return Expression{Kind: ExpressionKindArray, Items: cloned}
}

// MarshalJSON emits the exact closed telic.ir/1 expression shape.
func (expr Expression) MarshalJSON() ([]byte, error) {
	switch expr.Kind {
	case ExpressionKindInput:
		if !expr.Value.IsZero() || expr.Name != "" || expr.Fields != nil || expr.Items != nil {
			return nil, fmt.Errorf("input expression carries unexpected fields")
		}
		return json.Marshal(struct {
			Kind ExpressionKind `json:"kind"`
		}{Kind: expr.Kind})
	case ExpressionKindLiteral:
		if expr.Value.IsZero() || expr.Name != "" || expr.Fields != nil || expr.Items != nil {
			return nil, fmt.Errorf("literal expression requires a value and no other variant fields")
		}
		return json.Marshal(struct {
			Kind  ExpressionKind `json:"kind"`
			Value JSONValue      `json:"value"`
		}{Kind: expr.Kind, Value: expr.Value})
	case ExpressionKindBinding:
		if !expr.Value.IsZero() || expr.Fields != nil || expr.Items != nil {
			return nil, fmt.Errorf("binding expression carries unexpected fields")
		}
		return json.Marshal(struct {
			Kind ExpressionKind `json:"kind"`
			Name string         `json:"name"`
		}{Kind: expr.Kind, Name: expr.Name})
	case ExpressionKindObject:
		if !expr.Value.IsZero() || expr.Name != "" || expr.Items != nil {
			return nil, fmt.Errorf("object expression carries unexpected fields")
		}
		fields := expr.Fields
		if fields == nil {
			fields = map[string]Expression{}
		}
		return json.Marshal(struct {
			Kind   ExpressionKind        `json:"kind"`
			Fields map[string]Expression `json:"fields"`
		}{Kind: expr.Kind, Fields: fields})
	case ExpressionKindArray:
		if !expr.Value.IsZero() || expr.Name != "" || expr.Fields != nil {
			return nil, fmt.Errorf("array expression carries unexpected fields")
		}
		items := expr.Items
		if items == nil {
			items = []Expression{}
		}
		return json.Marshal(struct {
			Kind  ExpressionKind `json:"kind"`
			Items []Expression   `json:"items"`
		}{Kind: expr.Kind, Items: items})
	default:
		return nil, fmt.Errorf("expression kind %q is unknown", expr.Kind)
	}
}

// UnmarshalJSON decodes one closed telic.ir/1 expression variant.
func (expr *Expression) UnmarshalJSON(input []byte) error {
	value, err := decodeUniqueJSON(input)
	if err != nil {
		return err
	}
	object, ok := value.(map[string]any)
	if !ok {
		return fmt.Errorf("expression is not an object")
	}
	kind, ok := object["kind"].(string)
	if !ok {
		return fmt.Errorf("expression kind is missing")
	}
	switch ExpressionKind(kind) {
	case ExpressionKindInput:
		if err := requireExactJSONFields(object, []string{"kind"}); err != nil {
			return err
		}
		*expr = InputExpr()
		return nil
	case ExpressionKindLiteral:
		if err := requireExactJSONFields(object, []string{"kind", "value"}); err != nil {
			return err
		}
		var raw struct {
			Kind  ExpressionKind `json:"kind"`
			Value JSONValue      `json:"value"`
		}
		if err := json.Unmarshal(input, &raw); err != nil {
			return err
		}
		*expr = LiteralJSONExpr(raw.Value)
		return nil
	case ExpressionKindBinding:
		if err := requireExactJSONFields(object, []string{"kind", "name"}); err != nil {
			return err
		}
		name, ok := object["name"].(string)
		if !ok {
			return fmt.Errorf("binding expression name is not a string")
		}
		*expr = BindingExpr(name)
		return nil
	case ExpressionKindObject:
		if err := requireExactJSONFields(object, []string{"kind", "fields"}); err != nil {
			return err
		}
		if _, ok := object["fields"].(map[string]any); !ok {
			return fmt.Errorf("object expression fields is not an object")
		}
		var raw struct {
			Kind   ExpressionKind        `json:"kind"`
			Fields map[string]Expression `json:"fields"`
		}
		if err := json.Unmarshal(input, &raw); err != nil {
			return err
		}
		if raw.Fields == nil {
			raw.Fields = map[string]Expression{}
		}
		*expr = Expression{Kind: ExpressionKindObject, Fields: raw.Fields}
		return nil
	case ExpressionKindArray:
		if err := requireExactJSONFields(object, []string{"kind", "items"}); err != nil {
			return err
		}
		if _, ok := object["items"].([]any); !ok {
			return fmt.Errorf("array expression items is not an array")
		}
		var raw struct {
			Kind  ExpressionKind `json:"kind"`
			Items []Expression   `json:"items"`
		}
		if err := json.Unmarshal(input, &raw); err != nil {
			return err
		}
		if raw.Items == nil {
			raw.Items = []Expression{}
		}
		*expr = Expression{Kind: ExpressionKindArray, Items: raw.Items}
		return nil
	default:
		return fmt.Errorf("expression kind %q is unknown", kind)
	}
}

// WaitSpec is one closed frozen telic.ir/1 wait specification.
type WaitSpec struct {
	Kind        WaitSpecKind `json:"kind"`
	Key         string       `json:"key,omitempty"`
	ConsumeOnce bool         `json:"consume_once,omitzero"`
	TimerID     string       `json:"timer_id,omitempty"`
	Correlation string       `json:"correlation,omitempty"`
	Schema      *Schema      `json:"schema,omitempty"`
}

// SignalWait creates a signal wait specification.
func SignalWait(key string, consumeOnce bool) WaitSpec {
	return WaitSpec{Kind: WaitSpecKindSignal, Key: key, ConsumeOnce: consumeOnce}
}

// TimerWait creates a timer wait specification.
func TimerWait(timerID string) WaitSpec {
	return WaitSpec{Kind: WaitSpecKindTimer, TimerID: timerID}
}

// InputWait creates a structured external-input wait specification.
func InputWait(correlation string, schema Schema) WaitSpec {
	return WaitSpec{Kind: WaitSpecKindInput, Correlation: correlation, Schema: new(schema)}
}

// MarshalJSON emits the exact closed telic.ir/1 wait specification.
func (wait WaitSpec) MarshalJSON() ([]byte, error) {
	switch wait.Kind {
	case WaitSpecKindSignal:
		if wait.TimerID != "" || wait.Correlation != "" || wait.Schema != nil {
			return nil, fmt.Errorf("signal wait carries unexpected fields")
		}
		return json.Marshal(struct {
			Kind        WaitSpecKind `json:"kind"`
			Key         string       `json:"key"`
			ConsumeOnce bool         `json:"consume_once"`
		}{Kind: wait.Kind, Key: wait.Key, ConsumeOnce: wait.ConsumeOnce})
	case WaitSpecKindTimer:
		if wait.Key != "" || wait.ConsumeOnce || wait.Correlation != "" || wait.Schema != nil {
			return nil, fmt.Errorf("timer wait carries unexpected fields")
		}
		return json.Marshal(struct {
			Kind    WaitSpecKind `json:"kind"`
			TimerID string       `json:"timer_id"`
		}{Kind: wait.Kind, TimerID: wait.TimerID})
	case WaitSpecKindInput:
		if wait.Key != "" || wait.ConsumeOnce || wait.TimerID != "" || wait.Schema == nil {
			return nil, fmt.Errorf("input wait requires schema and no other variant fields")
		}
		return json.Marshal(struct {
			Kind        WaitSpecKind `json:"kind"`
			Correlation string       `json:"correlation"`
			Schema      Schema       `json:"schema"`
		}{Kind: wait.Kind, Correlation: wait.Correlation, Schema: *wait.Schema})
	default:
		return nil, fmt.Errorf("wait kind %q is unknown", wait.Kind)
	}
}

// UnmarshalJSON decodes one closed telic.ir/1 wait specification variant.
func (wait *WaitSpec) UnmarshalJSON(input []byte) error {
	value, err := decodeUniqueJSON(input)
	if err != nil {
		return err
	}
	object, ok := value.(map[string]any)
	if !ok {
		return fmt.Errorf("wait spec is not an object")
	}
	kind, ok := object["kind"].(string)
	if !ok {
		return fmt.Errorf("wait spec kind is missing")
	}
	switch WaitSpecKind(kind) {
	case WaitSpecKindSignal:
		if err := requireExactJSONFields(object, []string{"kind", "key", "consume_once"}); err != nil {
			return err
		}
		key, ok := object["key"].(string)
		if !ok {
			return fmt.Errorf("signal wait key is not a string")
		}
		consumeOnce, ok := object["consume_once"].(bool)
		if !ok {
			return fmt.Errorf("signal wait consume_once is not a boolean")
		}
		*wait = SignalWait(key, consumeOnce)
		return nil
	case WaitSpecKindTimer:
		if err := requireExactJSONFields(object, []string{"kind", "timer_id"}); err != nil {
			return err
		}
		timerID, ok := object["timer_id"].(string)
		if !ok {
			return fmt.Errorf("timer wait timer_id is not a string")
		}
		*wait = TimerWait(timerID)
		return nil
	case WaitSpecKindInput:
		if err := requireExactJSONFields(object, []string{"kind", "correlation", "schema"}); err != nil {
			return err
		}
		correlation, ok := object["correlation"].(string)
		if !ok {
			return fmt.Errorf("input wait correlation is not a string")
		}
		var raw struct {
			Kind        WaitSpecKind `json:"kind"`
			Correlation string       `json:"correlation"`
			Schema      Schema       `json:"schema"`
		}
		if err := json.Unmarshal(input, &raw); err != nil {
			return err
		}
		*wait = InputWait(correlation, raw.Schema)
		return nil
	default:
		return fmt.Errorf("wait kind %q is unknown", kind)
	}
}

// Step is one closed frozen telic.ir/1 operation site.
type Step struct {
	ID          string           `json:"id"`
	Op          OperationKind    `json:"op"`
	Component   string           `json:"component,omitempty"`
	Definition  string           `json:"definition,omitempty"`
	Effect      string           `json:"effect,omitempty"`
	Input       *Expression      `json:"input,omitempty"`
	Occurrence  string           `json:"occurrence,omitempty"`
	Wait        *WaitSpec        `json:"wait,omitempty"`
	Body        *Region          `json:"body,omitempty"`
	Convergence *ConvergenceSpec `json:"convergence,omitempty"`
	Criterion   *ScopeCriterion  `json:"criterion,omitempty"`
	Bind        *string          `json:"bind,omitempty"`
}

func optionalBindPtr(bind []string) *string {
	if len(bind) == 0 {
		return nil
	}
	return new(bind[0])
}

// CallStep builds a component call step.
func CallStep(site, component string, input Expression, bind ...string) Step {
	return Step{
		ID:        site,
		Op:        OperationKindCall,
		Component: component,
		Input:     new(input),
		Bind:      optionalBindPtr(bind),
	}
}

// InvokeStep builds a reusable definition invocation step.
func InvokeStep(site, definition string, input Expression, bind ...string) Step {
	return Step{
		ID:         site,
		Op:         OperationKindInvoke,
		Definition: definition,
		Input:      new(input),
		Bind:       optionalBindPtr(bind),
	}
}

// EffectStep builds an external effect proposal step.
func EffectStep(site, effect string, input Expression, occurrence string, bind ...string) Step {
	return Step{
		ID:         site,
		Op:         OperationKindEffect,
		Effect:     effect,
		Input:      new(input),
		Occurrence: occurrence,
		Bind:       optionalBindPtr(bind),
	}
}

// WaitStep builds a durable suspension wait step.
func WaitStep(site string, wait WaitSpec, bind ...string) Step {
	return Step{
		ID:   site,
		Op:   OperationKindWait,
		Wait: new(wait),
		Bind: optionalBindPtr(bind),
	}
}

// ScopeStep builds a nested auto-commit scope step.
func ScopeStep(site string, body Region, bind ...string) Step {
	return Step{
		ID:   site,
		Op:   OperationKindScope,
		Body: new(body),
		Bind: optionalBindPtr(bind),
	}
}

// ScopeWithCriterionStep builds a criterion-guarded nested scope step.
func ScopeWithCriterionStep(site string, body Region, criterion ScopeCriterion, bind ...string) Step {
	return Step{
		ID:        site,
		Op:        OperationKindScope,
		Body:      new(body),
		Criterion: new(criterion),
		Bind:      optionalBindPtr(bind),
	}
}

// ScopeWithConvergenceStep builds a bounded-convergence criterion-guarded nested scope step.
func ScopeWithConvergenceStep(site string, body Region, convergence ConvergenceSpec, criterion ScopeCriterion, bind ...string) Step {
	return Step{
		ID:          site,
		Op:          OperationKindScope,
		Body:        new(body),
		Convergence: new(convergence),
		Criterion:   new(criterion),
		Bind:        optionalBindPtr(bind),
	}
}

// MarshalJSON emits the exact closed telic.ir/1 flattened step shape.
func (step Step) MarshalJSON() ([]byte, error) {
	switch step.Op {
	case OperationKindCall:
		if step.Input == nil || step.Definition != "" || step.Effect != "" || step.Occurrence != "" ||
			step.Wait != nil || step.Body != nil || step.Convergence != nil || step.Criterion != nil {
			return nil, fmt.Errorf("call step carries invalid fields")
		}
		return json.Marshal(struct {
			ID        string        `json:"id"`
			Op        OperationKind `json:"op"`
			Component string        `json:"component"`
			Input     Expression    `json:"input"`
			Bind      *string       `json:"bind,omitempty"`
		}{ID: step.ID, Op: step.Op, Component: step.Component, Input: *step.Input, Bind: step.Bind})
	case OperationKindInvoke:
		if step.Input == nil || step.Component != "" || step.Effect != "" || step.Occurrence != "" ||
			step.Wait != nil || step.Body != nil || step.Convergence != nil || step.Criterion != nil {
			return nil, fmt.Errorf("invoke step carries invalid fields")
		}
		return json.Marshal(struct {
			ID         string        `json:"id"`
			Op         OperationKind `json:"op"`
			Definition string        `json:"definition"`
			Input      Expression    `json:"input"`
			Bind       *string       `json:"bind,omitempty"`
		}{ID: step.ID, Op: step.Op, Definition: step.Definition, Input: *step.Input, Bind: step.Bind})
	case OperationKindEffect:
		if step.Input == nil || step.Component != "" || step.Definition != "" ||
			step.Wait != nil || step.Body != nil || step.Convergence != nil || step.Criterion != nil {
			return nil, fmt.Errorf("effect step carries invalid fields")
		}
		return json.Marshal(struct {
			ID         string        `json:"id"`
			Op         OperationKind `json:"op"`
			Effect     string        `json:"effect"`
			Input      Expression    `json:"input"`
			Occurrence string        `json:"occurrence"`
			Bind       *string       `json:"bind,omitempty"`
		}{ID: step.ID, Op: step.Op, Effect: step.Effect, Input: *step.Input, Occurrence: step.Occurrence, Bind: step.Bind})
	case OperationKindWait:
		if step.Wait == nil || step.Component != "" || step.Definition != "" || step.Effect != "" ||
			step.Input != nil || step.Occurrence != "" || step.Body != nil || step.Convergence != nil || step.Criterion != nil {
			return nil, fmt.Errorf("wait step carries invalid fields")
		}
		return json.Marshal(struct {
			ID   string        `json:"id"`
			Op   OperationKind `json:"op"`
			Wait WaitSpec      `json:"wait"`
			Bind *string       `json:"bind,omitempty"`
		}{ID: step.ID, Op: step.Op, Wait: *step.Wait, Bind: step.Bind})
	case OperationKindScope:
		if step.Body == nil || step.Component != "" || step.Definition != "" || step.Effect != "" ||
			step.Input != nil || step.Occurrence != "" || step.Wait != nil {
			return nil, fmt.Errorf("scope step carries invalid fields")
		}
		return json.Marshal(struct {
			ID          string           `json:"id"`
			Op          OperationKind    `json:"op"`
			Body        Region           `json:"body"`
			Convergence *ConvergenceSpec `json:"convergence,omitempty"`
			Criterion   *ScopeCriterion  `json:"criterion,omitempty"`
			Bind        *string          `json:"bind,omitempty"`
		}{ID: step.ID, Op: step.Op, Body: *step.Body, Convergence: step.Convergence, Criterion: step.Criterion, Bind: step.Bind})
	default:
		return nil, fmt.Errorf("step operation %q is unknown", step.Op)
	}
}

// UnmarshalJSON decodes one closed telic.ir/1 step variant.
func (step *Step) UnmarshalJSON(input []byte) error {
	value, err := decodeUniqueJSON(input)
	if err != nil {
		return err
	}
	object, ok := value.(map[string]any)
	if !ok {
		return fmt.Errorf("step is not an object")
	}
	op, ok := object["op"].(string)
	if !ok {
		return fmt.Errorf("step op is missing")
	}
	id, ok := object["id"].(string)
	if !ok {
		return fmt.Errorf("step id is missing")
	}
	fields := []string{"id", "op"}
	switch OperationKind(op) {
	case OperationKindCall:
		fields = append(fields, "component", "input")
	case OperationKindInvoke:
		fields = append(fields, "definition", "input")
	case OperationKindWait:
		fields = append(fields, "wait")
	case OperationKindEffect:
		fields = append(fields, "effect", "input", "occurrence")
	case OperationKindScope:
		fields = append(fields, "body")
		if _, present := object["convergence"]; present {
			fields = append(fields, "convergence")
		}
		if _, present := object["criterion"]; present {
			fields = append(fields, "criterion")
		}
	default:
		return fmt.Errorf("step op %q is unknown", op)
	}
	var bindPtr *string
	if rawBind, present := object["bind"]; present {
		fields = append(fields, "bind")
		bindStr, ok := rawBind.(string)
		if !ok {
			return fmt.Errorf("step bind is not a string")
		}
		bindPtr = new(bindStr)
	}
	if err := requireExactJSONFields(object, fields); err != nil {
		return err
	}
	var rawFields map[string]json.RawMessage
	if err := json.Unmarshal(input, &rawFields); err != nil {
		return err
	}
	switch OperationKind(op) {
	case OperationKindCall:
		component, ok := object["component"].(string)
		if !ok {
			return fmt.Errorf("call step component is not a string")
		}
		var expr Expression
		if err := json.Unmarshal(rawFields["input"], &expr); err != nil {
			return err
		}
		*step = Step{ID: id, Op: OperationKindCall, Component: component, Input: new(expr), Bind: bindPtr}
		return nil
	case OperationKindInvoke:
		definition, ok := object["definition"].(string)
		if !ok {
			return fmt.Errorf("invoke step definition is not a string")
		}
		var expr Expression
		if err := json.Unmarshal(rawFields["input"], &expr); err != nil {
			return err
		}
		*step = Step{ID: id, Op: OperationKindInvoke, Definition: definition, Input: new(expr), Bind: bindPtr}
		return nil
	case OperationKindEffect:
		effect, ok := object["effect"].(string)
		if !ok {
			return fmt.Errorf("effect step effect is not a string")
		}
		occurrence, ok := object["occurrence"].(string)
		if !ok {
			return fmt.Errorf("effect step occurrence is not a string")
		}
		var expr Expression
		if err := json.Unmarshal(rawFields["input"], &expr); err != nil {
			return err
		}
		*step = Step{ID: id, Op: OperationKindEffect, Effect: effect, Input: new(expr), Occurrence: occurrence, Bind: bindPtr}
		return nil
	case OperationKindWait:
		var wait WaitSpec
		if err := json.Unmarshal(rawFields["wait"], &wait); err != nil {
			return err
		}
		*step = Step{ID: id, Op: OperationKindWait, Wait: new(wait), Bind: bindPtr}
		return nil
	case OperationKindScope:
		var body Region
		if err := json.Unmarshal(rawFields["body"], &body); err != nil {
			return err
		}
		var convergence *ConvergenceSpec
		if rawConv, present := rawFields["convergence"]; present {
			convObj, ok := object["convergence"].(map[string]any)
			if !ok {
				return fmt.Errorf("scope convergence is not an object")
			}
			allowed := []string{"max_attempts"}
			if _, hasBind := convObj["context_bind"]; hasBind {
				allowed = append(allowed, "context_bind")
			}
			if err := requireExactJSONFields(convObj, allowed); err != nil {
				return err
			}
			var conv ConvergenceSpec
			if err := decodeClosedJSON(rawConv, &conv); err != nil {
				return err
			}
			convergence = new(conv)
		}
		var criterion *ScopeCriterion
		if rawCrit, present := rawFields["criterion"]; present {
			critObj, ok := object["criterion"].(map[string]any)
			if !ok {
				return fmt.Errorf("scope criterion is not an object")
			}
			allowed := []string{"definition"}
			if _, hasInd := critObj["independent_binding"]; hasInd {
				allowed = append(allowed, "independent_binding")
			}
			if err := requireExactJSONFields(critObj, allowed); err != nil {
				return err
			}
			var crit ScopeCriterion
			if err := decodeClosedJSON(rawCrit, &crit); err != nil {
				return err
			}
			criterion = new(crit)
		}
		*step = Step{
			ID:          id,
			Op:          OperationKindScope,
			Body:        new(body),
			Convergence: convergence,
			Criterion:   criterion,
			Bind:        bindPtr,
		}
		return nil
	default:
		return fmt.Errorf("step op %q is unknown", op)
	}
}

// RunFailure is a closed terminal Run failure record.
type RunFailure struct {
	Class  RunFailureClass `json:"class"`
	Code   string          `json:"code"`
	Detail ArtifactRef     `json:"detail"`
}

// RunExecutionStatus is the closed Run execution lifecycle axis.
type RunExecutionStatus struct {
	Status  RunExecutionStatusKind `json:"status"`
	Failure *RunFailure            `json:"failure,omitempty"`
	Reason  *ArtifactRef           `json:"reason,omitempty"`
}

// MarshalJSON emits the exact closed Run execution status variant.
func (status RunExecutionStatus) MarshalJSON() ([]byte, error) {
	switch status.Status {
	case RunExecutionStatusActive, RunExecutionStatusCompleted:
		if status.Failure != nil || status.Reason != nil {
			return nil, fmt.Errorf("Run execution status %q carries unexpected fields", status.Status)
		}
		return json.Marshal(struct {
			Status RunExecutionStatusKind `json:"status"`
		}{Status: status.Status})
	case RunExecutionStatusFailed:
		if status.Failure == nil || status.Reason != nil {
			return nil, fmt.Errorf("failed Run execution status requires failure")
		}
		return json.Marshal(struct {
			Status  RunExecutionStatusKind `json:"status"`
			Failure RunFailure             `json:"failure"`
		}{Status: status.Status, Failure: *status.Failure})
	case RunExecutionStatusCancelled:
		if status.Reason == nil || status.Failure != nil {
			return nil, fmt.Errorf("cancelled Run execution status requires reason")
		}
		return json.Marshal(struct {
			Status RunExecutionStatusKind `json:"status"`
			Reason ArtifactRef            `json:"reason"`
		}{Status: status.Status, Reason: *status.Reason})
	default:
		return nil, fmt.Errorf("Run execution status %q is unknown", status.Status)
	}
}

// UnmarshalJSON decodes one closed Run execution status variant.
func (status *RunExecutionStatus) UnmarshalJSON(input []byte) error {
	if err := validateRunExecutionStatusRaw(json.RawMessage(input)); err != nil {
		return err
	}
	var decoded struct {
		Status  RunExecutionStatusKind `json:"status"`
		Failure *RunFailure            `json:"failure"`
		Reason  *ArtifactRef           `json:"reason"`
	}
	if err := decodeClosedJSON(input, &decoded); err != nil {
		return err
	}
	*status = RunExecutionStatus{Status: decoded.Status, Failure: decoded.Failure, Reason: decoded.Reason}
	return nil
}

// ComponentOutcome is the closed outcome of a component occurrence or provider Attempt.
type ComponentOutcome struct {
	Outcome ComponentOutcomeKind `json:"outcome"`
	Output  *ArtifactRef         `json:"output,omitempty"`
	Code    string               `json:"code,omitempty"`
	Detail  *ArtifactRef         `json:"detail,omitempty"`
}

// MarshalJSON emits the exact closed component outcome variant.
func (outcome ComponentOutcome) MarshalJSON() ([]byte, error) {
	switch outcome.Outcome {
	case ComponentOutcomeSucceeded:
		if outcome.Output == nil || outcome.Code != "" || outcome.Detail != nil {
			return nil, fmt.Errorf("succeeded component outcome carries invalid fields")
		}
		return json.Marshal(struct {
			Outcome ComponentOutcomeKind `json:"outcome"`
			Output  ArtifactRef          `json:"output"`
		}{Outcome: outcome.Outcome, Output: *outcome.Output})
	case ComponentOutcomeExpectedFailure:
		if outcome.Output != nil || outcome.Code == "" || outcome.Detail == nil {
			return nil, fmt.Errorf("expected_failure component outcome carries invalid fields")
		}
		return json.Marshal(struct {
			Outcome ComponentOutcomeKind `json:"outcome"`
			Code    string               `json:"code"`
			Detail  ArtifactRef          `json:"detail"`
		}{Outcome: outcome.Outcome, Code: outcome.Code, Detail: *outcome.Detail})
	default:
		return nil, fmt.Errorf("component outcome %q is unknown", outcome.Outcome)
	}
}

// UnmarshalJSON decodes one closed component outcome variant.
func (outcome *ComponentOutcome) UnmarshalJSON(input []byte) error {
	if err := validateComponentOutcomeRaw(json.RawMessage(input)); err != nil {
		return err
	}
	var decoded struct {
		Outcome ComponentOutcomeKind `json:"outcome"`
		Output  *ArtifactRef         `json:"output"`
		Code    string               `json:"code"`
		Detail  *ArtifactRef         `json:"detail"`
	}
	if err := decodeClosedJSON(input, &decoded); err != nil {
		return err
	}
	*outcome = ComponentOutcome{Outcome: decoded.Outcome, Output: decoded.Output, Code: decoded.Code, Detail: decoded.Detail}
	return nil
}

// DurableQueryPage is one bounded revision/root-pinned strongly typed summary page.
type DurableQueryPage[T any] struct {
	ObservedRevision string             `json:"observed_revision"`
	SourceRoot       string             `json:"source_root"`
	Items            []T                `json:"items"`
	NextCursor       *DurablePageCursor `json:"next_cursor"`
}

// UnmarshalJSON requires a terminal page to retain next_cursor as explicit null.
func (page *DurableQueryPage[T]) UnmarshalJSON(input []byte) error {
	value, err := decodeUniqueJSON(input)
	if err != nil {
		return err
	}
	object, ok := value.(map[string]any)
	if !ok {
		return fmt.Errorf("durable query page is not an object")
	}
	if err := requireExactJSONFields(object, []string{
		"observed_revision", "source_root", "items", "next_cursor",
	}); err != nil {
		return err
	}
	type wire struct {
		ObservedRevision string             `json:"observed_revision"`
		SourceRoot       string             `json:"source_root"`
		Items            []T                `json:"items"`
		NextCursor       *DurablePageCursor `json:"next_cursor"`
	}
	var decoded wire
	if err := decodeClosedValue(value, &decoded); err != nil {
		return err
	}
	if decoded.Items == nil {
		return fmt.Errorf("durable query page items is null")
	}
	*page = DurableQueryPage[T](decoded)
	return nil
}

// DurableRunIndexSummary is one bounded Run-index summary entry.
type DurableRunIndexSummary struct {
	RunID              string                `json:"run_id"`
	ContinuationStatus ContinuationStatus    `json:"continuation_status"`
	ExecutionStatus    RunExecutionStatus    `json:"execution_status"`
	WorldSettlement    WorldSettlementStatus `json:"world_settlement"`
}

// DurableWaitSummary is one bounded Run wait summary entry.
type DurableWaitSummary struct {
	WaitID string       `json:"wait_id"`
	RunID  string       `json:"run_id"`
	State  WaitState    `json:"state"`
	Result *ArtifactRef `json:"result"`
}

// DurableEffectSummary is one bounded Run Effect summary entry.
type DurableEffectSummary struct {
	IntentID              string                      `json:"intent_id"`
	RunID                 string                      `json:"run_id"`
	State                 OutboxState                 `json:"state"`
	ExecutionAvailability EffectExecutionAvailability `json:"execution_availability"`
	Reconciliation        ReconciliationState         `json:"reconciliation"`
	Result                *ArtifactRef                `json:"result"`
}

// DurableOccurrenceSummary is one bounded Run component occurrence summary entry.
type DurableOccurrenceSummary struct {
	OccurrenceID string                   `json:"occurrence_id"`
	RunID        string                   `json:"run_id"`
	State        ComponentOccurrenceState `json:"state"`
	Outcome      *ComponentOutcome        `json:"outcome"`
}

// DurableAttemptSummary is one bounded Run provider Attempt summary entry.
type DurableAttemptSummary struct {
	AttemptID      string                `json:"attempt_id"`
	OccurrenceID   string                `json:"occurrence_id"`
	RunID          string                `json:"run_id"`
	AttemptOrdinal uint64                `json:"attempt_ordinal"`
	State          OperationAttemptState `json:"state"`
	Outcome        *ComponentOutcome     `json:"outcome"`
}

// DurableRunCurrent is one bounded Run semantic current projection.
type DurableRunCurrent struct {
	RunID              string                `json:"run_id"`
	PlanID             string                `json:"plan_id"`
	ExecutionBinding   ArtifactRef           `json:"execution_binding"`
	ContinuationStatus ContinuationStatus    `json:"continuation_status"`
	Epoch              uint64                `json:"epoch"`
	ExecutionFence     uint64                `json:"execution_fence"`
	Result             *ArtifactRef          `json:"result"`
	ExecutionStatus    RunExecutionStatus    `json:"execution_status"`
	WorldSettlement    WorldSettlementStatus `json:"world_settlement"`
}

// DurableRunCurrentRead is the typed result of DurableEngine.RunCurrent.
type DurableRunCurrentRead struct {
	ObservedRevision string             `json:"observed_revision"`
	SourceRoot       string             `json:"source_root"`
	Current          *DurableRunCurrent `json:"current"`
}

// DurableWaitKind is the closed wait kind retained inside a durable WaitCondition.
type DurableWaitKind struct {
	Kind        WaitSpecKind `json:"kind"`
	Key         string       `json:"key,omitempty"`
	TimerID     string       `json:"timer_id,omitempty"`
	Correlation string       `json:"correlation,omitempty"`
	Schema      *Schema      `json:"schema,omitempty"`
}

// MarshalJSON emits the exact closed durable wait kind variant.
func (kind DurableWaitKind) MarshalJSON() ([]byte, error) {
	switch kind.Kind {
	case WaitSpecKindSignal:
		if kind.TimerID != "" || kind.Correlation != "" || kind.Schema != nil {
			return nil, fmt.Errorf("signal wait kind carries unexpected fields")
		}
		return json.Marshal(struct {
			Kind WaitSpecKind `json:"kind"`
			Key  string       `json:"key"`
		}{Kind: kind.Kind, Key: kind.Key})
	case WaitSpecKindTimer:
		if kind.Key != "" || kind.Correlation != "" || kind.Schema != nil {
			return nil, fmt.Errorf("timer wait kind carries unexpected fields")
		}
		return json.Marshal(struct {
			Kind    WaitSpecKind `json:"kind"`
			TimerID string       `json:"timer_id"`
		}{Kind: kind.Kind, TimerID: kind.TimerID})
	case WaitSpecKindInput:
		if kind.Key != "" || kind.TimerID != "" || kind.Schema == nil {
			return nil, fmt.Errorf("input wait kind requires schema")
		}
		return json.Marshal(struct {
			Kind        WaitSpecKind `json:"kind"`
			Correlation string       `json:"correlation"`
			Schema      Schema       `json:"schema"`
		}{Kind: kind.Kind, Correlation: kind.Correlation, Schema: *kind.Schema})
	default:
		return nil, fmt.Errorf("durable wait kind %q is unknown", kind.Kind)
	}
}

// UnmarshalJSON decodes one closed durable wait kind variant.
func (kind *DurableWaitKind) UnmarshalJSON(input []byte) error {
	if err := validateDurableWaitKindRaw(json.RawMessage(input)); err != nil {
		return err
	}
	var decoded struct {
		Kind        WaitSpecKind `json:"kind"`
		Key         string       `json:"key"`
		TimerID     string       `json:"timer_id"`
		Correlation string       `json:"correlation"`
		Schema      *Schema      `json:"schema"`
	}
	if err := decodeClosedJSON(input, &decoded); err != nil {
		return err
	}
	*kind = DurableWaitKind{
		Kind:        decoded.Kind,
		Key:         decoded.Key,
		TimerID:     decoded.TimerID,
		Correlation: decoded.Correlation,
		Schema:      decoded.Schema,
	}
	return nil
}

// WaitOwner identifies the exact Plan position owning a durable wait.
type WaitOwner struct {
	InvocationID string   `json:"invocation_id"`
	DefinitionID string   `json:"definition_id"`
	SiteID       string   `json:"site_id"`
	RegionPath   []uint64 `json:"region_path"`
	StepIndex    uint64   `json:"step_index"`
	Bind         *string  `json:"bind"`
}

// WaitCondition is one complete retained durable wait leaf.
type WaitCondition struct {
	WaitID      string          `json:"wait_id"`
	RunID       string          `json:"run_id"`
	Kind        DurableWaitKind `json:"kind"`
	ConsumeOnce bool            `json:"consume_once"`
	Owner       WaitOwner       `json:"owner"`
	State       WaitState       `json:"state"`
	Result      *ArtifactRef    `json:"result"`
}

// EffectDispatch is one complete retained durable Effect outbox leaf.
type EffectDispatch struct {
	IntentID              string                      `json:"intent_id"`
	RunID                 string                      `json:"run_id"`
	OriginPlanID          string                      `json:"origin_plan_id"`
	Operation             string                      `json:"operation"`
	Input                 ArtifactRef                 `json:"input"`
	ExecutionBinding      ArtifactRef                 `json:"execution_binding"`
	OccurrenceBinding     string                      `json:"occurrence_binding"`
	ExecutionAvailability EffectExecutionAvailability `json:"execution_availability"`
	Reconciliation        ReconciliationState         `json:"reconciliation"`
	State                 OutboxState                 `json:"state"`
	ClaimEpoch            uint64                      `json:"claim_epoch"`
	ClaimOwner            *string                     `json:"claim_owner"`
	Result                *ArtifactRef                `json:"result"`
}

// ComponentOccurrence is one complete retained component occurrence leaf.
type ComponentOccurrence struct {
	OccurrenceVersion      string                           `json:"occurrence_version"`
	OccurrenceID           string                           `json:"occurrence_id"`
	RunID                  string                           `json:"run_id"`
	PlanID                 string                           `json:"plan_id"`
	BindingContext         string                           `json:"binding_context"`
	InvocationID           string                           `json:"invocation_id"`
	InvocationPath         []MigrationInvocationPathSegment `json:"invocation_path"`
	DefinitionID           string                           `json:"definition_id"`
	RegionPath             []uint64                         `json:"region_path"`
	SiteID                 string                           `json:"site_id"`
	StepIndex              uint64                           `json:"step_index"`
	Component              string                           `json:"component"`
	Input                  ArtifactRef                      `json:"input"`
	Outcome                *ComponentOutcome                `json:"outcome"`
	OccurrenceBinding      string                           `json:"occurrence_binding"`
	ImplementationRevision string                           `json:"implementation_revision"`
	AttemptCount           uint64                           `json:"attempt_count"`
	LatestAttemptID        string                           `json:"latest_attempt_id"`
	ContinuationDigest     *string                          `json:"continuation_digest"`
	State                  ComponentOccurrenceState         `json:"state"`
}

// OperationAttempt is one complete retained provider Attempt leaf.
type OperationAttempt struct {
	AttemptVersion        string                `json:"attempt_version"`
	AttemptID             string                `json:"attempt_id"`
	OccurrenceID          string                `json:"occurrence_id"`
	RunID                 string                `json:"run_id"`
	AttemptOrdinal        uint64                `json:"attempt_ordinal"`
	PreviousAttemptID     *string               `json:"previous_attempt_id"`
	ContinuationAttemptID string                `json:"continuation_attempt_id"`
	ExecutionClaimOwner   string                `json:"execution_claim_owner"`
	ExecutionClaimFence   uint64                `json:"execution_claim_fence"`
	OccurrenceBinding     string                `json:"operation_occurrence_binding"`
	TransportRequestID    string                `json:"transport_request_id"`
	State                 OperationAttemptState `json:"state"`
	Outcome               *ComponentOutcome     `json:"outcome"`
}

// DurableRunItem is the closed tagged union for exact Run-owned durable leaves.
type DurableRunItem struct {
	Kind       DurableRunItemKind   `json:"kind"`
	Wait       *WaitCondition       `json:"wait,omitempty"`
	Effect     *EffectDispatch      `json:"effect,omitempty"`
	Occurrence *ComponentOccurrence `json:"occurrence,omitempty"`
	Attempt    *OperationAttempt    `json:"attempt,omitempty"`
}

// MarshalJSON emits the exact closed durable Run item variant.
func (item DurableRunItem) MarshalJSON() ([]byte, error) {
	switch item.Kind {
	case DurableRunItemWait:
		if item.Wait == nil || item.Effect != nil || item.Occurrence != nil || item.Attempt != nil {
			return nil, fmt.Errorf("wait Run item carries invalid fields")
		}
		return json.Marshal(struct {
			Kind DurableRunItemKind `json:"kind"`
			Wait WaitCondition      `json:"wait"`
		}{Kind: item.Kind, Wait: *item.Wait})
	case DurableRunItemEffect:
		if item.Effect == nil || item.Wait != nil || item.Occurrence != nil || item.Attempt != nil {
			return nil, fmt.Errorf("effect Run item carries invalid fields")
		}
		return json.Marshal(struct {
			Kind   DurableRunItemKind `json:"kind"`
			Effect EffectDispatch     `json:"effect"`
		}{Kind: item.Kind, Effect: *item.Effect})
	case DurableRunItemOccurrence:
		if item.Occurrence == nil || item.Wait != nil || item.Effect != nil || item.Attempt != nil {
			return nil, fmt.Errorf("occurrence Run item carries invalid fields")
		}
		return json.Marshal(struct {
			Kind       DurableRunItemKind  `json:"kind"`
			Occurrence ComponentOccurrence `json:"occurrence"`
		}{Kind: item.Kind, Occurrence: *item.Occurrence})
	case DurableRunItemAttempt:
		if item.Attempt == nil || item.Wait != nil || item.Effect != nil || item.Occurrence != nil {
			return nil, fmt.Errorf("attempt Run item carries invalid fields")
		}
		return json.Marshal(struct {
			Kind    DurableRunItemKind `json:"kind"`
			Attempt OperationAttempt   `json:"attempt"`
		}{Kind: item.Kind, Attempt: *item.Attempt})
	default:
		return nil, fmt.Errorf("durable Run item kind %q is unknown", item.Kind)
	}
}

// UnmarshalJSON decodes one closed exact durable Run item variant.
func (item *DurableRunItem) UnmarshalJSON(input []byte) error {
	if _, err := validateDurableRunItemRaw(json.RawMessage(input)); err != nil {
		return err
	}
	var decoded struct {
		Kind       DurableRunItemKind   `json:"kind"`
		Wait       *WaitCondition       `json:"wait"`
		Effect     *EffectDispatch      `json:"effect"`
		Occurrence *ComponentOccurrence `json:"occurrence"`
		Attempt    *OperationAttempt    `json:"attempt"`
	}
	if err := decodeClosedJSON(input, &decoded); err != nil {
		return err
	}
	*item = DurableRunItem{
		Kind:       decoded.Kind,
		Wait:       decoded.Wait,
		Effect:     decoded.Effect,
		Occurrence: decoded.Occurrence,
		Attempt:    decoded.Attempt,
	}
	return nil
}

// DurableRunItemRead is the typed result of DurableEngine.RunItem.
type DurableRunItemRead struct {
	RunID            string          `json:"run_id"`
	ObservedRevision string          `json:"observed_revision"`
	SourceRoot       string          `json:"source_root"`
	Item             *DurableRunItem `json:"item"`
}

// DurableBoundary is the closed boundary returned by durable Run execution mutations.
type DurableBoundary struct {
	Status             DurableBoundaryStatus `json:"status"`
	WaitID             string                `json:"wait_id,omitempty"`
	IntentID           string                `json:"intent_id,omitempty"`
	IntentIDs          []string              `json:"intent_ids,omitempty"`
	Result             *ExecutionResult      `json:"result,omitempty"`
	Failure            *RunFailure           `json:"failure,omitempty"`
	CancelReason       *ArtifactRef          `json:"-"`
	ScopeID            string                `json:"scope_id,omitempty"`
	ScopeAttempt       uint32                `json:"scope_attempt,omitzero"`
	Verdict            *ArtifactRef          `json:"verdict,omitempty"`
	Code               string                `json:"code,omitempty"`
	InconclusiveReason string                `json:"-"`
}

// MarshalJSON emits the exact closed durable boundary wire variant.
func (boundary DurableBoundary) MarshalJSON() ([]byte, error) {
	switch boundary.Status {
	case DurableBoundarySuspended:
		return json.Marshal(struct {
			Status DurableBoundaryStatus `json:"status"`
			WaitID string                `json:"wait_id"`
		}{Status: boundary.Status, WaitID: boundary.WaitID})
	case DurableBoundaryReconciliationRequired, DurableBoundaryEffectUnavailable, DurableBoundaryEffectNotApplied:
		return json.Marshal(struct {
			Status   DurableBoundaryStatus `json:"status"`
			IntentID string                `json:"intent_id"`
		}{Status: boundary.Status, IntentID: boundary.IntentID})
	case DurableBoundaryReleaseRequired:
		return json.Marshal(struct {
			Status    DurableBoundaryStatus `json:"status"`
			IntentIDs []string              `json:"intent_ids"`
		}{Status: boundary.Status, IntentIDs: boundary.IntentIDs})
	case DurableBoundaryCompleted:
		if boundary.Result == nil {
			return nil, fmt.Errorf("completed durable boundary requires result")
		}
		return json.Marshal(struct {
			Status DurableBoundaryStatus `json:"status"`
			Result ExecutionResult       `json:"result"`
		}{Status: boundary.Status, Result: *boundary.Result})
	case DurableBoundaryFailed:
		if boundary.Failure == nil {
			return nil, fmt.Errorf("failed durable boundary requires failure")
		}
		return json.Marshal(struct {
			Status  DurableBoundaryStatus `json:"status"`
			Failure RunFailure            `json:"failure"`
		}{Status: boundary.Status, Failure: *boundary.Failure})
	case DurableBoundaryCancelled:
		if boundary.CancelReason == nil {
			return nil, fmt.Errorf("cancelled durable boundary requires reason")
		}
		return json.Marshal(struct {
			Status DurableBoundaryStatus `json:"status"`
			Reason ArtifactRef           `json:"reason"`
		}{Status: boundary.Status, Reason: *boundary.CancelReason})
	case DurableBoundaryCulminationInconclusive:
		if boundary.Verdict == nil {
			return nil, fmt.Errorf("culmination_inconclusive durable boundary requires verdict")
		}
		return json.Marshal(struct {
			Status       DurableBoundaryStatus `json:"status"`
			ScopeID      string                `json:"scope_id"`
			ScopeAttempt uint32                `json:"scope_attempt"`
			Verdict      ArtifactRef           `json:"verdict"`
			Code         string                `json:"code"`
			Reason       string                `json:"reason"`
		}{
			Status:       boundary.Status,
			ScopeID:      boundary.ScopeID,
			ScopeAttempt: boundary.ScopeAttempt,
			Verdict:      *boundary.Verdict,
			Code:         boundary.Code,
			Reason:       boundary.InconclusiveReason,
		})
	default:
		return nil, fmt.Errorf("durable boundary status %q is unknown", boundary.Status)
	}
}

// UnmarshalJSON decodes one closed durable boundary variant.
func (boundary *DurableBoundary) UnmarshalJSON(input []byte) error {
	if err := validateDurableBoundary(json.RawMessage(input)); err != nil {
		return err
	}
	var tag struct {
		Status DurableBoundaryStatus `json:"status"`
	}
	if err := json.Unmarshal(input, &tag); err != nil {
		return err
	}
	switch tag.Status {
	case DurableBoundarySuspended:
		var raw struct {
			Status DurableBoundaryStatus `json:"status"`
			WaitID string                `json:"wait_id"`
		}
		if err := decodeClosedJSON(input, &raw); err != nil {
			return err
		}
		*boundary = DurableBoundary{Status: raw.Status, WaitID: raw.WaitID}
	case DurableBoundaryReconciliationRequired, DurableBoundaryEffectUnavailable, DurableBoundaryEffectNotApplied:
		var raw struct {
			Status   DurableBoundaryStatus `json:"status"`
			IntentID string                `json:"intent_id"`
		}
		if err := decodeClosedJSON(input, &raw); err != nil {
			return err
		}
		*boundary = DurableBoundary{Status: raw.Status, IntentID: raw.IntentID}
	case DurableBoundaryReleaseRequired:
		var raw struct {
			Status    DurableBoundaryStatus `json:"status"`
			IntentIDs []string              `json:"intent_ids"`
		}
		if err := decodeClosedJSON(input, &raw); err != nil {
			return err
		}
		*boundary = DurableBoundary{Status: raw.Status, IntentIDs: raw.IntentIDs}
	case DurableBoundaryCompleted:
		var raw struct {
			Status DurableBoundaryStatus `json:"status"`
			Result ExecutionResult       `json:"result"`
		}
		if err := decodeClosedJSON(input, &raw); err != nil {
			return err
		}
		*boundary = DurableBoundary{Status: raw.Status, Result: new(raw.Result)}
	case DurableBoundaryFailed:
		var raw struct {
			Status  DurableBoundaryStatus `json:"status"`
			Failure RunFailure            `json:"failure"`
		}
		if err := decodeClosedJSON(input, &raw); err != nil {
			return err
		}
		*boundary = DurableBoundary{Status: raw.Status, Failure: new(raw.Failure)}
	case DurableBoundaryCancelled:
		var raw struct {
			Status DurableBoundaryStatus `json:"status"`
			Reason ArtifactRef           `json:"reason"`
		}
		if err := decodeClosedJSON(input, &raw); err != nil {
			return err
		}
		*boundary = DurableBoundary{Status: raw.Status, CancelReason: new(raw.Reason)}
	case DurableBoundaryCulminationInconclusive:
		var raw struct {
			Status       DurableBoundaryStatus `json:"status"`
			ScopeID      string                `json:"scope_id"`
			ScopeAttempt uint32                `json:"scope_attempt"`
			Verdict      ArtifactRef           `json:"verdict"`
			Code         string                `json:"code"`
			Reason       string                `json:"reason"`
		}
		if err := decodeClosedJSON(input, &raw); err != nil {
			return err
		}
		*boundary = DurableBoundary{
			Status:             raw.Status,
			ScopeID:            raw.ScopeID,
			ScopeAttempt:       raw.ScopeAttempt,
			Verdict:            new(raw.Verdict),
			Code:               raw.Code,
			InconclusiveReason: raw.Reason,
		}
	default:
		return fmt.Errorf("durable boundary status %q is unknown", tag.Status)
	}
	return nil
}

// SubflowRevision is one published immutable reusable definition revision.
type SubflowRevision struct {
	RevisionVersion string             `json:"revision_version"`
	RevisionID      string             `json:"revision_id"`
	LogicalRef      string             `json:"logical_ref"`
	Sequence        uint64             `json:"sequence"`
	Definition      Definition         `json:"definition"`
	References      []SubflowReference `json:"references"`
}

// LinkedPlan is one immutable parent Plan produced by exact reference resolution.
type LinkedPlan struct {
	TemplateID        string            `json:"template_id"`
	Plan              SealedPlan        `json:"plan"`
	ResolvedRevisions map[string]string `json:"resolved_revisions"`
}

// LiveTemplateUpdate records one template affected by a reusable-definition publication.
type LiveTemplateUpdate struct {
	TemplateID     string  `json:"template_id"`
	PreviousPlanID string  `json:"previous_plan_id"`
	CurrentPlanID  string  `json:"current_plan_id"`
	DecisionID     *string `json:"decision_id"`
	Advanced       bool    `json:"advanced"`
}

// LivePublicationReceipt is the result of one atomic reusable-definition publication and relink.
type LivePublicationReceipt struct {
	Revision SubflowRevision      `json:"revision"`
	Updates  []LiveTemplateUpdate `json:"updates"`
}

// PlanEdge is one immutable structural transition edge in the Plan DAG.
type PlanEdge struct {
	EdgeID     string           `json:"edge_id"`
	FromPlan   string           `json:"from_plan"`
	ToPlan     string           `json:"to_plan"`
	Operations []PatchOperation `json:"operations"`
}

// MigrationReceipt is the complete receipt of one safe-point Run migration.
type MigrationReceipt struct {
	Request              MigrationRequest      `json:"request"`
	SourceWitnessID      string                `json:"source_witness_id"`
	SourceBinding        ArtifactRef           `json:"source_binding"`
	TargetBinding        ArtifactRef           `json:"target_binding"`
	SourceExecutionFence uint64                `json:"source_execution_fence"`
	TargetEpoch          uint64                `json:"target_epoch"`
	AdapterID            string                `json:"adapter_id"`
	AdapterRevision      string                `json:"adapter_revision"`
	FromSchema           string                `json:"from_schema"`
	ToSchema             string                `json:"to_schema"`
	OutputState          ArtifactRef           `json:"output_state"`
	TargetContinuation   MigrationContinuation `json:"target_continuation"`
	Evidence             ArtifactRef           `json:"evidence"`
}

// RestartReceipt is the authorization receipt for starting a replacement Run.
type RestartReceipt struct {
	Request         RestartRequest `json:"request"`
	SourceWitnessID string         `json:"source_witness_id"`
	TargetPlan      SealedPlan     `json:"target_plan"`
}

// ShadowComparison records one shadow-vs-primary comparison evidence item.
type ShadowComparison struct {
	ComparisonID     string      `json:"comparison_id"`
	Subject          string      `json:"subject"`
	DecisionID       string      `json:"decision_id"`
	PrimaryPlan      string      `json:"primary_plan"`
	ShadowPlan       string      `json:"shadow_plan"`
	DriverID         string      `json:"driver_id"`
	DriverRevision   string      `json:"driver_revision"`
	ComparisonPolicy string      `json:"comparison_policy"`
	PrimaryDigest    string      `json:"primary_digest"`
	ShadowDigest     string      `json:"shadow_digest"`
	Equivalent       bool        `json:"equivalent"`
	Evidence         ArtifactRef `json:"evidence"`
}

// RolloutEvaluation is one reproducible rollout gate evaluation with exact evidence counts.
type RolloutEvaluation struct {
	EvaluationID        string      `json:"evaluation_id"`
	Gate                RolloutGate `json:"gate"`
	TargetObservations  uint64      `json:"target_observations"`
	TargetFailures      uint64      `json:"target_failures"`
	EquivalentShadows   uint64      `json:"equivalent_shadows"`
	InequivalentShadows uint64      `json:"inequivalent_shadows"`
	Outcome             GateOutcome `json:"outcome"`
	EvidenceIDs         []string    `json:"evidence_ids"`
}

// RolloutTransition is one auditable promotion or rollback transition for future selection.
type RolloutTransition struct {
	TransitionID string            `json:"transition_id"`
	FromDecision string            `json:"from_decision"`
	ToDecision   string            `json:"to_decision"`
	Evaluation   RolloutEvaluation `json:"evaluation"`
}

// helper used by SchemaFor in P3 and strict validation
func reflectSafeIntegerRange(kind reflect.Kind) bool {
	switch kind {
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64,
		reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64:
		return true
	default:
		return false
	}
}

func formatUint64Key(value uint64) string {
	return strconv.FormatUint(value, 10)
}
