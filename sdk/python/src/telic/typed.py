"""Optional Layer 2 PEP 695 generic authoring, execution, decoding, and dataclass helpers.

All helpers in this module are zero-protocol-change facades over the frozen
``telic.ir/1`` and ``telic.engine/1`` contracts. A ``TypedFlowBuilder`` emits
byte-identical ``PlanCandidate`` JSON and seals to the exact same ``plan_id``
as ``FlowBuilder``.
"""

from __future__ import annotations

import copy
import dataclasses
import math
import types
from collections.abc import Callable
from typing import Literal, Protocol, TypedDict, Union, cast, get_args, get_origin, get_type_hints, overload

from .types import (
    COMPONENT_OUTPUT_ARTIFACT_KIND,
    ArtifactRecord,
    ArtifactRef,
    CancelledRunBoundary,
    ConvergenceSpec,
    CulminationInconclusiveExecution,
    CulminationInconclusiveRunBoundary,
    DurableBoundary,
    EffectNotAppliedRunBoundary,
    EffectProfile,
    EffectReconciliationBoundary,
    EffectReleaseBoundary,
    EffectResolution,
    EffectResolutionReceipt,
    EffectUnavailableRunBoundary,
    EngineFailure,
    EnginePluginTarget,
    ExecutionClaimRequest,
    ExecutionOutcome,
    ExecutionResult,
    Expression,
    FailedRunBoundary,
    Json,
    PlanCandidate,
    ReconciliationRequiredExecution,
    ReconciliationRequiredRunBoundary,
    Region,
    ReleaseRequiredExecution,
    ReleaseRequiredRunBoundary,
    RunCancellationReceipt,
    Schema,
    ScopeCriterion,
    SealedPlan,
    SuspendedExecution,
    SuspendedRunBoundary,
    SuspensionBoundary,
    WaitActivationReceipt,
    WaitSpec,
)

MAX_SAFE_JSON_INTEGER = 9_007_199_254_740_991
MIN_SAFE_JSON_INTEGER = -9_007_199_254_740_991


class TypedCodec[T](Protocol):
    """Bidirectional codec translating one Python type across the strict JSON boundary."""

    def encode(self, value: T) -> Json:
        """Encode ``value`` into a strict JSON value."""
        ...

    def decode(self, value: Json) -> T:
        """Strictly decode a JSON payload into ``T``."""
        ...


class FunctionCodec[T]:
    """``TypedCodec`` backed by explicit ``decode`` and ``encode`` callables."""

    def __init__(
        self,
        decode: Callable[[Json], T],
        encode: Callable[[T], Json],
    ) -> None:
        self._decode = decode
        self._encode = encode

    def encode(self, value: T) -> Json:
        return self._encode(value)

    def decode(self, value: Json) -> T:
        return self._decode(value)


def json_codec[T](
    decode: Callable[[Json], T],
    encode: Callable[[T], Json],
) -> TypedCodec[T]:
    """Construct a ``TypedCodec[T]`` from explicit encode and decode functions."""
    return FunctionCodec(decode=decode, encode=encode)


class Binding[T]:
    """Compile-time typed handle for one local Flow binding name."""

    def __init__(self, name: str) -> None:
        self._name = name

    @property
    def name(self) -> str:
        return self._name

    def expr(self) -> Expression:
        return {"kind": "binding", "name": self._name}


class ComponentRef[In, Out]:
    """Compile-time typed descriptor for one Component contract."""

    def __init__(
        self,
        operation_id: str,
        input_schema: Schema,
        output_schema: Schema,
        input_codec: TypedCodec[In],
        output_codec: TypedCodec[Out],
        output_artifact_kind: str = COMPONENT_OUTPUT_ARTIFACT_KIND,
        requirements: dict[str, str] | None = None,
    ) -> None:
        self.id = operation_id
        self.input_schema: Schema = copy.deepcopy(input_schema)
        self.output_schema: Schema = copy.deepcopy(output_schema)
        self.output_artifact_kind = output_artifact_kind
        self.requirements: dict[str, str] = copy.deepcopy(requirements or {})
        self.input_codec = input_codec
        self.output_codec = output_codec

    @classmethod
    def from_dataclasses(
        cls,
        operation_id: str,
        input_type: type[In],
        output_type: type[Out],
        output_artifact_kind: str = COMPONENT_OUTPUT_ARTIFACT_KIND,
        requirements: dict[str, str] | None = None,
    ) -> ComponentRef[In, Out]:
        """Derive a ``ComponentRef`` from two Python dataclasses with zero runtime dependencies."""
        return cls(
            operation_id=operation_id,
            input_schema=schema_from_dataclass(input_type),
            output_schema=schema_from_dataclass(output_type),
            input_codec=dataclass_codec(input_type),
            output_codec=dataclass_codec(output_type),
            output_artifact_kind=output_artifact_kind,
            requirements=requirements,
        )


class EffectRef[In, Out]:
    """Compile-time typed descriptor for one Effect contract."""

    def __init__(
        self,
        operation_id: str,
        input_schema: Schema,
        output_schema: Schema,
        profile: EffectProfile,
        input_codec: TypedCodec[In],
        output_codec: TypedCodec[Out],
        requirements: dict[str, str] | None = None,
    ) -> None:
        self.id = operation_id
        self.input_schema: Schema = copy.deepcopy(input_schema)
        self.output_schema: Schema = copy.deepcopy(output_schema)
        self.profile: EffectProfile = copy.deepcopy(profile)
        self.requirements: dict[str, str] = copy.deepcopy(requirements or {})
        self.input_codec = input_codec
        self.output_codec = output_codec


class TypedPlanCandidate[In, Out]:
    """Unsealed ``PlanCandidate`` carrying compile-time ``In`` and ``Out`` codecs."""

    def __init__(
        self,
        candidate: PlanCandidate,
        input_codec: TypedCodec[In],
        output_codec: TypedCodec[Out],
    ) -> None:
        self._candidate: PlanCandidate = copy.deepcopy(candidate)
        self.input_codec = input_codec
        self.output_codec = output_codec

    def candidate(self) -> PlanCandidate:
        return copy.deepcopy(self._candidate)


class TypedPlan[In, Out]:
    """``SealedPlan`` carrying compile-time ``In`` and ``Out`` codecs."""

    def __init__(
        self,
        plan: SealedPlan,
        input_codec: TypedCodec[In],
        output_codec: TypedCodec[Out],
    ) -> None:
        self._plan: SealedPlan = copy.deepcopy(plan)
        self.input_codec = input_codec
        self.output_codec = output_codec

    @property
    def plan_id(self) -> str:
        return self._plan["plan_id"]

    def plan(self) -> SealedPlan:
        return copy.deepcopy(self._plan)


class TypedExecutionResult[Out](TypedDict):
    """Completed execution result carrying decoded ``Out`` and raw strict JSON."""

    run_id: str
    plan_id: str
    value: Out
    raw_value: Json
    projection_digest: str
    precondition_token: str
    effects: list[str]


class TypedCompletedExecution[Out](TypedDict):
    status: Literal["completed"]
    result: TypedExecutionResult[Out]


type TypedExecutionOutcome[Out] = (
    TypedCompletedExecution[Out]
    | SuspendedExecution
    | ReleaseRequiredExecution
    | ReconciliationRequiredExecution
    | CulminationInconclusiveExecution
)


class TypedCompletedRunBoundary[Out](TypedDict):
    status: Literal["completed"]
    result: TypedExecutionResult[Out]


type TypedDurableBoundary[Out] = (
    SuspendedRunBoundary
    | ReconciliationRequiredRunBoundary
    | EffectUnavailableRunBoundary
    | EffectNotAppliedRunBoundary
    | ReleaseRequiredRunBoundary
    | TypedCompletedRunBoundary[Out]
    | FailedRunBoundary
    | CancelledRunBoundary
    | CulminationInconclusiveRunBoundary
)


class _SealerProtocol(Protocol):
    def seal(self, candidate: PlanCandidate) -> SealedPlan: ...


class _RunnerProtocol(Protocol):
    def run(
        self,
        plan: SealedPlan,
        input_value: Json,
        plugin: EnginePluginTarget,
        run_id: str,
    ) -> ExecutionOutcome: ...


class _DurableFacadeProtocol(Protocol):
    def start(
        self,
        run_id: str,
        candidate: PlanCandidate,
        input_value: Json,
        execution: ExecutionClaimRequest,
    ) -> DurableBoundary: ...

    def resume(
        self, run_id: str, execution: ExecutionClaimRequest
    ) -> DurableBoundary: ...

    def takeover(
        self, run_id: str, expected_fence: int, execution: ExecutionClaimRequest
    ) -> DurableBoundary: ...

    def release(
        self, intent_id: str, execution: ExecutionClaimRequest
    ) -> DurableBoundary: ...

    def signal(
        self,
        activation_id: str,
        key: str,
        wait_ids: list[str],
        value: Json,
    ) -> WaitActivationReceipt: ...

    def cancel(
        self, cancellation_id: str, run_id: str, reason: Json
    ) -> RunCancellationReceipt: ...

    def resolve_effect(
        self,
        resolution_id: str,
        run_id: str,
        intent_id: str,
        execution_binding: ArtifactRef,
        occurrence_binding: str,
        claim_owner: str,
        claim_epoch: int,
        resolution: EffectResolution,
        value: Json,
    ) -> EffectResolutionReceipt: ...


class TypedFlowBuilder[In, Out]:
    """Compile-time typed Flow builder emitting identical ``PlanCandidate`` JSON to ``FlowBuilder``."""

    def __init__(
        self,
        name: str,
        input_schema: Schema,
        output_schema: Schema,
        input_codec: TypedCodec[In],
        output_codec: TypedCodec[Out],
    ) -> None:
        from . import FlowBuilder

        self._inner = FlowBuilder(name, copy.deepcopy(input_schema), copy.deepcopy(output_schema))
        self._input_codec = input_codec
        self._output_codec = output_codec

    @classmethod
    def from_dataclasses(
        cls,
        name: str,
        input_type: type[In],
        output_type: type[Out],
    ) -> TypedFlowBuilder[In, Out]:
        """Construct a ``TypedFlowBuilder`` deriving Draft 2020-12 schemas and codecs from dataclasses."""
        return cls(
            name=name,
            input_schema=schema_from_dataclass(input_type),
            output_schema=schema_from_dataclass(output_type),
            input_codec=dataclass_codec(input_type),
            output_codec=dataclass_codec(output_type),
        )

    def input_expr(self) -> Expression:
        return {"kind": "input"}

    def component[CIn, COut](self, ref: ComponentRef[CIn, COut]) -> TypedFlowBuilder[In, Out]:
        self._inner.component(
            ref.id,
            ref.input_schema,
            ref.output_schema,
            ref.output_artifact_kind,
            dict(ref.requirements),
        )
        return self

    def effect_contract[EIn, EOut](self, ref: EffectRef[EIn, EOut]) -> TypedFlowBuilder[In, Out]:
        self._inner.effect_contract(
            ref.id,
            ref.input_schema,
            ref.output_schema,
            ref.profile,
            dict(ref.requirements),
        )
        return self

    def call[CIn, COut](
        self,
        site: str,
        ref: ComponentRef[CIn, COut],
        expression: Expression,
        bind: str,
    ) -> Binding[COut]:
        self._inner.call(site, ref.id, expression, bind)
        return Binding[COut](bind)

    @overload
    def effect[EIn, EOut](
        self,
        site: str,
        ref: EffectRef[EIn, EOut],
        expression: Expression,
        occurrence: str,
        bind: str,
    ) -> Binding[EOut]: ...

    @overload
    def effect[EIn, EOut](
        self,
        site: str,
        ref: EffectRef[EIn, EOut],
        expression: Expression,
        occurrence: str,
        bind: None = None,
    ) -> None: ...

    def effect[EIn, EOut](
        self,
        site: str,
        ref: EffectRef[EIn, EOut],
        expression: Expression,
        occurrence: str,
        bind: str | None = None,
    ) -> Binding[EOut] | None:
        self._inner.effect(site, ref.id, expression, occurrence, bind)
        return None if bind is None else Binding[EOut](bind)

    @overload
    def wait[WOut](
        self,
        site: str,
        wait: WaitSpec,
        bind: str,
        *,
        value_type: type[WOut] | None = None,
    ) -> Binding[WOut]: ...

    @overload
    def wait(
        self,
        site: str,
        wait: WaitSpec,
        bind: None = None,
    ) -> None: ...

    def wait[WOut](
        self,
        site: str,
        wait: WaitSpec,
        bind: str | None = None,
        *,
        value_type: type[WOut] | None = None,
    ) -> Binding[WOut] | None:
        del value_type
        self._inner.wait(site, wait, bind)
        return None if bind is None else Binding[WOut](bind)

    def definition(
        self,
        definition_id: str,
        input_schema: Schema,
        output_schema: Schema,
        body: Region,
    ) -> TypedFlowBuilder[In, Out]:
        self._inner.definition(definition_id, input_schema, output_schema, body)
        return self

    def invoke[DOut](
        self,
        site: str,
        definition: str,
        expression: Expression,
        bind: str,
        *,
        output_type: type[DOut] | None = None,
    ) -> Binding[DOut]:
        del output_type
        self._inner.invoke(site, definition, expression, bind)
        return Binding[DOut](bind)

    def scope(
        self,
        site: str,
        body: Region,
        bind: str,
    ) -> Binding[Json]:
        self._inner.scope(site, body, bind)
        return Binding[Json](bind)

    def scope_with_criterion(
        self,
        site: str,
        body: Region,
        criterion: ScopeCriterion,
        bind: str,
    ) -> Binding[Json]:
        self._inner.scope_with_criterion(site, body, criterion, bind)
        return Binding[Json](bind)

    def scope_with_convergence(
        self,
        site: str,
        body: Region,
        convergence: ConvergenceSpec,
        criterion: ScopeCriterion,
        bind: str,
    ) -> Binding[Json]:
        self._inner.scope_with_convergence(site, body, convergence, criterion, bind)
        return Binding[Json](bind)

    def finish(self, result: Expression) -> TypedPlanCandidate[In, Out]:
        return TypedPlanCandidate(
            self._inner.finish(result),
            self._input_codec,
            self._output_codec,
        )

    def finish_binding(self, binding: Binding[Out]) -> TypedPlanCandidate[In, Out]:
        return self.finish(binding.expr())


def decode_result[Out](result: ExecutionResult, codec: TypedCodec[Out]) -> Out:
    """Strictly decode a completed ``ExecutionResult`` value through ``codec``."""
    from . import EngineError

    try:
        return codec.decode(result["value"])
    except Exception as error:
        failure: EngineFailure = {
            "category": "contract_violation",
            "phase": "execute_plan",
            "code": "typed_result_decode_failed",
            "message": f"completed execution result could not be decoded into target type: {error}",
            "contract_side": "output",
            "retry_disposition": "never",
        }
        raise EngineError(failure) from error


def decode_artifact_json[T](record: ArtifactRecord, codec: TypedCodec[T]) -> T:
    """Verify an ``ArtifactRecord``'s integrity and decode its strict JSON bytes through ``codec``."""
    from . import EngineError, parse_artifact_json

    payload = parse_artifact_json(record)
    try:
        return codec.decode(payload)
    except Exception as error:
        failure: EngineFailure = {
            "category": "contract_violation",
            "phase": "validate_request",
            "code": "typed_artifact_decode_failed",
            "message": f"artifact payload could not be decoded into target type: {error}",
            "retry_disposition": "never",
        }
        raise EngineError(failure) from error


def seal_typed[In, Out](
    engine: _SealerProtocol,
    candidate: TypedPlanCandidate[In, Out],
) -> TypedPlan[In, Out]:
    """Seal a ``TypedPlanCandidate`` through ``engine``."""
    sealed = engine.seal(candidate.candidate())
    return TypedPlan(sealed, candidate.input_codec, candidate.output_codec)


def run_typed[In, Out](
    engine: _RunnerProtocol,
    plan: TypedPlan[In, Out],
    input_value: In,
    plugin: EnginePluginTarget,
    run_id: str,
) -> TypedExecutionOutcome[Out]:
    """Run a ``TypedPlan`` with compile-time ``In`` encoding and ``Out`` decoding."""
    encoded = _encode_input(input_value, plan.input_codec, "execute_plan")
    outcome = engine.run(plan.plan(), encoded, plugin, run_id)
    return _decode_execution_outcome(outcome, plan.output_codec)


def start_typed[In, Out](
    durable: _DurableFacadeProtocol,
    run_id: str,
    candidate: TypedPlanCandidate[In, Out],
    input_value: In,
    execution: ExecutionClaimRequest,
) -> TypedDurableBoundary[Out]:
    """Start a durable Run with compile-time ``In``/``Out`` checking."""
    encoded = _encode_input(input_value, candidate.input_codec, "execute_durable")
    boundary = durable.start(run_id, candidate.candidate(), encoded, execution)
    return _decode_durable_boundary(boundary, candidate.output_codec)


def resume_typed[Out](
    durable: _DurableFacadeProtocol,
    run_id: str,
    execution: ExecutionClaimRequest,
    output_codec: TypedCodec[Out],
) -> TypedDurableBoundary[Out]:
    """Resume a durable Run and decode any completed output through ``output_codec``."""
    boundary = durable.resume(run_id, execution)
    return _decode_durable_boundary(boundary, output_codec)


def takeover_typed[Out](
    durable: _DurableFacadeProtocol,
    run_id: str,
    expected_fence: int,
    execution: ExecutionClaimRequest,
    output_codec: TypedCodec[Out],
) -> TypedDurableBoundary[Out]:
    """Take over an expired durable Run and decode any completed output."""
    boundary = durable.takeover(run_id, expected_fence, execution)
    return _decode_durable_boundary(boundary, output_codec)


def release_typed[Out](
    durable: _DurableFacadeProtocol,
    intent_id: str,
    execution: ExecutionClaimRequest,
    output_codec: TypedCodec[Out],
) -> TypedDurableBoundary[Out]:
    """Release an explicit Effect and decode any completed output."""
    boundary = durable.release(intent_id, execution)
    return _decode_durable_boundary(boundary, output_codec)


def signal_typed[T](
    durable: _DurableFacadeProtocol,
    activation_id: str,
    key: str,
    wait_ids: list[str],
    value: T,
    codec: TypedCodec[T],
) -> WaitActivationReceipt:
    """Encode a typed signal payload and activate waits via ``durable.signal``."""
    encoded = _encode_input(value, codec, "execute_durable")
    return durable.signal(activation_id, key, wait_ids, encoded)


def cancel_typed[T](
    durable: _DurableFacadeProtocol,
    cancellation_id: str,
    run_id: str,
    reason: T,
    codec: TypedCodec[T],
) -> RunCancellationReceipt:
    """Encode a typed cancellation reason and cancel via ``durable.cancel``."""
    encoded = _encode_input(reason, codec, "execute_durable")
    return durable.cancel(cancellation_id, run_id, encoded)


def resolve_effect_typed[T](
    durable: _DurableFacadeProtocol,
    resolution_id: str,
    run_id: str,
    intent_id: str,
    execution_binding: ArtifactRef,
    occurrence_binding: str,
    claim_owner: str,
    claim_epoch: int,
    resolution: EffectResolution,
    value: T,
    codec: TypedCodec[T],
) -> EffectResolutionReceipt:
    """Encode a typed Effect resolution payload and submit via ``durable.resolve_effect``."""
    encoded = _encode_input(value, codec, "execute_durable")
    return durable.resolve_effect(
        resolution_id,
        run_id,
        intent_id,
        execution_binding,
        occurrence_binding,
        claim_owner,
        claim_epoch,
        resolution,
        encoded,
    )


def _encode_input[In](
    value: In,
    codec: TypedCodec[In],
    phase: Literal["execute_plan", "execute_durable"],
) -> Json:
    from . import EngineError

    try:
        return codec.encode(value)
    except Exception as error:
        failure: EngineFailure = {
            "category": "validation",
            "phase": phase,
            "code": "invalid_engine_request",
            "message": f"typed input could not be encoded as strict JSON: {error}",
            "retry_disposition": "correct_and_retry",
        }
        raise EngineError(failure) from error


def _decode_execution_outcome[Out](
    outcome: ExecutionOutcome,
    codec: TypedCodec[Out],
) -> TypedExecutionOutcome[Out]:
    if outcome["status"] != "completed":
        return outcome
    raw = outcome["result"]
    decoded = decode_result(raw, codec)
    return {
        "status": "completed",
        "result": {
            "run_id": raw["run_id"],
            "plan_id": raw["plan_id"],
            "value": decoded,
            "raw_value": raw["value"],
            "projection_digest": raw["projection_digest"],
            "precondition_token": raw["precondition_token"],
            "effects": raw["effects"],
        },
    }


def _decode_durable_boundary[Out](
    boundary: DurableBoundary,
    codec: TypedCodec[Out],
) -> TypedDurableBoundary[Out]:
    if boundary["status"] != "completed":
        return boundary
    raw = boundary["result"]
    decoded = decode_result(raw, codec)
    return {
        "status": "completed",
        "result": {
            "run_id": raw["run_id"],
            "plan_id": raw["plan_id"],
            "value": decoded,
            "raw_value": raw["value"],
            "projection_digest": raw["projection_digest"],
            "precondition_token": raw["precondition_token"],
            "effects": raw["effects"],
        },
    }


# ---------------------------------------------------------------------------
# P3: Zero-dependency dataclass schema derivation & strict codec
# ---------------------------------------------------------------------------


def schema_from_dataclass(cls: type[object]) -> Schema:
    """Derive a deterministic Draft 2020-12 JSON Schema from a Python dataclass.

    Enforces ``additionalProperties: False``, clamps integers to Telic's 53-bit
    safe integer range, and rejects cyclic or unsupported field types.
    """
    if not dataclasses.is_dataclass(cls) or not isinstance(cls, type):
        raise TypeError(f"{cls!r} is not a dataclass type")
    return _schema_for_type(cls, frozenset())


def dataclass_codec[T](cls: type[T]) -> TypedCodec[T]:
    """Build a strict zero-dependency ``TypedCodec[T]`` for a Python dataclass."""
    if not dataclasses.is_dataclass(cls) or not isinstance(cls, type):
        raise TypeError(f"{cls!r} is not a dataclass type")

    def encode(value: T) -> Json:
        if not isinstance(value, cls):
            raise TypeError(f"expected instance of {cls.__name__}, got {type(value).__name__}")
        return _encode_value(value, cls)

    def decode(value: Json) -> T:
        return cast(T, _decode_value(value, cls))

    return FunctionCodec(decode=decode, encode=encode)


def _is_optional_type(tp: object) -> tuple[bool, object]:
    origin = get_origin(tp)
    if origin in (Union, types.UnionType):
        args = get_args(tp)
        non_none = [arg for arg in args if arg is not type(None)]
        if len(non_none) == 1 and len(args) == 2:
            return True, non_none[0]
    return False, tp


def _schema_for_type(tp: object, visiting: frozenset[type[object]]) -> dict[str, Json]:
    if tp is type(None):
        return {"type": "null"}
    if tp is bool:
        return {"type": "boolean"}
    if tp is int:
        return {
            "type": "integer",
            "minimum": MIN_SAFE_JSON_INTEGER,
            "maximum": MAX_SAFE_JSON_INTEGER,
        }
    if tp is float:
        return {"type": "number"}
    if tp is str:
        return {"type": "string"}

    is_opt, inner = _is_optional_type(tp)
    if is_opt:
        return {"anyOf": [_schema_for_type(inner, visiting), {"type": "null"}]}

    origin = get_origin(tp)
    args = get_args(tp)

    if origin is Literal:
        values: list[Json] = []
        for arg in args:
            if not isinstance(arg, (str, int, bool)) and arg is not None:
                raise TypeError(f"unsupported Literal member {arg!r} in schema derivation")
            if isinstance(arg, int) and not isinstance(arg, bool):
                if arg < MIN_SAFE_JSON_INTEGER or arg > MAX_SAFE_JSON_INTEGER:
                    raise ValueError(f"Literal integer {arg} outside 53-bit safe JSON range")
            values.append(arg)
        return {"enum": values}

    if origin is list:
        if len(args) != 1:
            raise TypeError("list type annotation must specify one element type")
        return {"type": "array", "items": _schema_for_type(args[0], visiting)}

    if origin is dict:
        if len(args) != 2 or args[0] is not str:
            raise TypeError("dict type annotation must have str keys")
        return {
            "type": "object",
            "additionalProperties": _schema_for_type(args[1], visiting),
        }

    if isinstance(tp, type) and dataclasses.is_dataclass(tp):
        if tp in visiting:
            raise ValueError(f"recursive dataclass cycle detected for {tp.__name__}")
        next_visiting = visiting | {tp}
        hints = get_type_hints(tp)
        properties: dict[str, Json] = {}
        required: list[Json] = []
        for field in dataclasses.fields(tp):
            field_type = hints[field.name]
            properties[field.name] = _schema_for_type(field_type, next_visiting)
            has_default = (
                field.default is not dataclasses.MISSING
                or field.default_factory is not dataclasses.MISSING
            )
            if not has_default:
                required.append(field.name)
        schema: dict[str, Json] = {
            "type": "object",
            "properties": properties,
            "additionalProperties": False,
        }
        if required:
            schema["required"] = required
        return schema

    raise TypeError(f"unsupported type {tp!r} for dataclass JSON Schema derivation")


def _encode_value(value: object, tp: object) -> Json:
    if tp is type(None):
        if value is not None:
            raise TypeError("expected None")
        return None
    if tp is bool:
        if not isinstance(value, bool):
            raise TypeError(f"expected bool, got {type(value).__name__}")
        return value
    if tp is int:
        if not isinstance(value, int) or isinstance(value, bool):
            raise TypeError(f"expected int, got {type(value).__name__}")
        if value < MIN_SAFE_JSON_INTEGER or value > MAX_SAFE_JSON_INTEGER:
            raise ValueError(f"integer {value} outside 53-bit safe JSON range")
        return value
    if tp is float:
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise TypeError(f"expected float, got {type(value).__name__}")
        as_float = float(value)
        if not math.isfinite(as_float):
            raise ValueError("non-finite float is outside strict JSON")
        return as_float
    if tp is str:
        if not isinstance(value, str):
            raise TypeError(f"expected str, got {type(value).__name__}")
        return value

    is_opt, inner = _is_optional_type(tp)
    if is_opt:
        return None if value is None else _encode_value(value, inner)

    origin = get_origin(tp)
    args = get_args(tp)
    if origin is Literal:
        if not any(type(value) is type(a) and value == a for a in args):
            raise ValueError(f"value {value!r} not in Literal{args!r}")
        return cast(Json, value)

    if origin is list:
        if not isinstance(value, list):
            raise TypeError(f"expected list, got {type(value).__name__}")
        return [_encode_value(item, args[0]) for item in value]

    if origin is dict:
        if not isinstance(value, dict):
            raise TypeError(f"expected dict, got {type(value).__name__}")
        out: dict[str, Json] = {}
        for k, v in value.items():
            if not isinstance(k, str):
                raise TypeError("dict keys must be str")
            out[k] = _encode_value(v, args[1])
        return out

    if isinstance(tp, type) and dataclasses.is_dataclass(tp):
        if not isinstance(value, tp):
            raise TypeError(f"expected {tp.__name__}, got {type(value).__name__}")
        hints = get_type_hints(tp)
        result: dict[str, Json] = {}
        for field in dataclasses.fields(tp):
            result[field.name] = _encode_value(getattr(value, field.name), hints[field.name])
        return result

    raise TypeError(f"unsupported type {tp!r} in dataclass encoder")


def _decode_value(value: Json, tp: object) -> object:
    if tp is type(None):
        if value is not None:
            raise TypeError(f"expected null, got {type(value).__name__}")
        return None
    if tp is bool:
        if not isinstance(value, bool):
            raise TypeError(f"expected boolean, got {type(value).__name__}")
        return value
    if tp is int:
        if not isinstance(value, int) or isinstance(value, bool):
            raise TypeError(f"expected integer, got {type(value).__name__}")
        if value < MIN_SAFE_JSON_INTEGER or value > MAX_SAFE_JSON_INTEGER:
            raise ValueError(f"integer {value} outside 53-bit safe JSON range")
        return value
    if tp is float:
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise TypeError(f"expected number, got {type(value).__name__}")
        as_float = float(value)
        if not math.isfinite(as_float):
            raise ValueError("non-finite float is outside strict JSON")
        return as_float
    if tp is str:
        if not isinstance(value, str):
            raise TypeError(f"expected string, got {type(value).__name__}")
        return value

    is_opt, inner = _is_optional_type(tp)
    if is_opt:
        return None if value is None else _decode_value(value, inner)

    origin = get_origin(tp)
    args = get_args(tp)
    if origin is Literal:
        if not any(type(value) is type(a) and value == a for a in args):
            raise ValueError(f"value {value!r} not in Literal{args!r}")
        return value

    if origin is list:
        if not isinstance(value, list):
            raise TypeError(f"expected array, got {type(value).__name__}")
        return [_decode_value(item, args[0]) for item in value]

    if origin is dict:
        if not isinstance(value, dict):
            raise TypeError(f"expected object, got {type(value).__name__}")
        return {k: _decode_value(v, args[1]) for k, v in value.items()}

    if isinstance(tp, type) and dataclasses.is_dataclass(tp):
        if not isinstance(value, dict):
            raise TypeError(f"expected object for {tp.__name__}, got {type(value).__name__}")
        hints = get_type_hints(tp)
        field_map = {field.name: field for field in dataclasses.fields(tp)}
        unknown = set(value) - set(field_map)
        if unknown:
            raise ValueError(f"unknown fields for {tp.__name__}: {sorted(unknown)}")
        kwargs: dict[str, object] = {}
        for name, field in field_map.items():
            if name in value:
                kwargs[name] = _decode_value(value[name], hints[name])
            elif (
                field.default is dataclasses.MISSING
                and field.default_factory is dataclasses.MISSING
            ):
                raise ValueError(f"missing required field {name!r} for {tp.__name__}")
        return tp(**kwargs)

    raise TypeError(f"unsupported type {tp!r} in dataclass decoder")
