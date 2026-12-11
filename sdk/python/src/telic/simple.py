"""Zero-boilerplate Layer 3 authoring facade and in-process LocalApp bridge for Telic."""

from __future__ import annotations

import contextlib
import hashlib
import http.server
import json
import os
import secrets
import shutil
import stat
import sys
import tempfile
import threading
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, TypedDict, cast

from .typed import (
    Binding,
    ComponentRef,
    EffectRef,
    TypedCodec,
    TypedDurableBoundary,
    TypedFlowBuilder,
    TypedPlanCandidate,
    json_codec,
    run_typed,
    seal_typed,
    start_typed,
)
from .types import (
    COMPONENT_OUTPUT_ARTIFACT_KIND,
    ConvergenceSpec,
    EffectProfile,
    EnginePluginTarget,
    Expression,
    Json,
    Region,
    Schema,
    ScopeCriterion,
    Step,
    WaitSpec,
)

OPEN_OBJECT_SCHEMA: Schema = {"type": "object"}
DEFAULT_PLUGIN_MESSAGE_LIMIT = 8 * 1024 * 1024
DEFAULT_PLUGIN_CLOSURE_LIMIT = 64 * 1024 * 1024
DEFAULT_PLUGIN_TIMEOUT_MS = 60_000
LOCAL_PLUGIN_VERSION = "telic.plugin/1"


class EffectProfiles:
    """Semantic EffectProfile presets that eliminate 5-field boilerplate."""

    @staticmethod
    def read_only() -> EffectProfile:
        return {
            "mutation": "observational",
            "dispatch": "eager",
            "reconciliation": "queryable",
            "keyed_idempotency": True,
            "irreversible": False,
        }

    @staticmethod
    def on_commit() -> EffectProfile:
        return {
            "mutation": "mutating",
            "dispatch": "on_scope_commit",
            "reconciliation": "queryable",
            "keyed_idempotency": True,
            "irreversible": False,
        }

    @staticmethod
    def on_commit_irreversible() -> EffectProfile:
        return {
            "mutation": "mutating",
            "dispatch": "on_scope_commit",
            "reconciliation": "queryable",
            "keyed_idempotency": True,
            "irreversible": True,
        }

    @staticmethod
    def requires_approval() -> EffectProfile:
        return {
            "mutation": "mutating",
            "dispatch": "explicit",
            "reconciliation": "queryable",
            "keyed_idempotency": True,
            "irreversible": False,
        }


def _passthrough_codec[T: Json]() -> TypedCodec[T]:
    return json_codec(
        decode=lambda value: cast(T, value),
        encode=lambda value: value,
    )


def discover_cli_engine(executable: str | Path | None = None) -> object:
    """Locate a local ``telic`` CLI engine binary and return a ``CliEngine``."""
    from . import CliEngine

    if executable is not None:
        return CliEngine(str(executable))
    env_bin = os.environ.get("TELIC_BIN")
    if env_bin:
        return CliEngine(env_bin)
    for rel in ("target/debug/telic", "target/release/telic", "target/conformance/telic"):
        candidate = Path(rel).resolve()
        if candidate.is_file():
            return CliEngine(str(candidate))
    return CliEngine("telic")


class SimpleRegionBuilder:
    """Lightweight region builder used inside ``SimpleFlow.verified_scope``."""

    def __init__(
        self,
        ensure_component: Callable[[str], None],
        ensure_effect: Callable[[str, EffectProfile], None],
    ) -> None:
        self._steps: list[Step] = []
        self._ensure_component = ensure_component
        self._ensure_effect = ensure_effect

    def call(
        self,
        site_id: str,
        component_id: str,
        input_expr: Expression,
        bind_name: str,
    ) -> SimpleRegionBuilder:
        self._ensure_component(component_id)
        self._steps.append(
            {
                "id": site_id,
                "op": "call",
                "component": component_id,
                "input": input_expr,
                "bind": bind_name,
            }
        )
        return self

    def effect(
        self,
        site_id: str,
        effect_id: str,
        profile: EffectProfile,
        input_expr: Expression,
        occurrence: str,
        bind: str | None = None,
    ) -> SimpleRegionBuilder:
        self._ensure_effect(effect_id, profile)
        step: Step = {
            "id": site_id,
            "op": "effect",
            "effect": effect_id,
            "input": input_expr,
            "occurrence": occurrence,
        }
        if bind is not None:
            step = {
                "id": site_id,
                "op": "effect",
                "effect": effect_id,
                "input": input_expr,
                "occurrence": occurrence,
                "bind": bind,
            }
        self._steps.append(step)
        return self

    def result(self, expr: Expression) -> Region:
        return {"steps": self._steps, "result": expr}


class SimpleFlow[In: Json, Out: Json]:
    """Zero-boilerplate Layer 3 Flow builder compiling to byte-identical ``telic.ir/1``."""

    def __init__(
        self,
        name: str,
        *,
        input_schema: Schema | None = None,
        output_schema: Schema | None = None,
        input_codec: TypedCodec[In] | None = None,
        output_codec: TypedCodec[Out] | None = None,
    ) -> None:
        self._builder: TypedFlowBuilder[In, Out] = TypedFlowBuilder(
            name,
            input_schema if input_schema is not None else OPEN_OBJECT_SCHEMA,
            output_schema if output_schema is not None else OPEN_OBJECT_SCHEMA,
            input_codec if input_codec is not None else _passthrough_codec(),
            output_codec if output_codec is not None else _passthrough_codec(),
        )
        self._declared_components: set[str] = set()
        self._declared_effects: set[str] = set()

    def input_expr(self) -> Expression:
        return self._builder.input_expr()

    def call(
        self,
        site_id: str,
        component_id: str,
        input_expr: Expression,
        bind_name: str,
        *,
        input_schema: Schema | None = None,
        output_schema: Schema | None = None,
        requirements: Mapping[str, str] | None = None,
    ) -> SimpleFlow[In, Out]:
        codec: TypedCodec[Json] = _passthrough_codec()
        ref = ComponentRef(
            operation_id=component_id,
            input_schema=input_schema if input_schema is not None else OPEN_OBJECT_SCHEMA,
            output_schema=output_schema if output_schema is not None else OPEN_OBJECT_SCHEMA,
            input_codec=codec,
            output_codec=codec,
            output_artifact_kind=COMPONENT_OUTPUT_ARTIFACT_KIND,
            requirements=dict(requirements) if requirements is not None else {},
        )
        if component_id not in self._declared_components:
            self._declared_components.add(component_id)
            self._builder.component(ref)
        self._builder.call(site_id, ref, input_expr, bind_name)
        return self

    def effect(
        self,
        site_id: str,
        effect_id: str,
        profile: EffectProfile,
        input_expr: Expression,
        occurrence: str,
        *,
        input_schema: Schema | None = None,
        output_schema: Schema | None = None,
        requirements: Mapping[str, str] | None = None,
        bind: str | None = None,
    ) -> SimpleFlow[In, Out]:
        codec: TypedCodec[Json] = _passthrough_codec()
        ref = EffectRef(
            operation_id=effect_id,
            input_schema=input_schema if input_schema is not None else OPEN_OBJECT_SCHEMA,
            output_schema=output_schema if output_schema is not None else OPEN_OBJECT_SCHEMA,
            profile=profile,
            input_codec=codec,
            output_codec=codec,
            requirements=dict(requirements) if requirements is not None else {},
        )
        if effect_id not in self._declared_effects:
            self._declared_effects.add(effect_id)
            self._builder.effect_contract(ref)
        self._builder.effect(site_id, ref, input_expr, occurrence, bind)
        return self

    def wait(
        self,
        site_id: str,
        wait_spec: WaitSpec,
        bind: str | None = None,
    ) -> SimpleFlow[In, Out]:
        self._builder.wait(site_id, wait_spec, bind)
        return self

    def verified_scope(
        self,
        site_id: str,
        *,
        body: Callable[[SimpleRegionBuilder], Region],
        criterion: Callable[[SimpleRegionBuilder], Region],
        bind: str,
        max_attempts: int | None = None,
        context_bind: str | None = None,
        independent_binding: bool = False,
    ) -> SimpleFlow[In, Out]:
        """Declare a criterion-guarded, optionally bounded-convergence Scope."""
        codec: TypedCodec[Json] = _passthrough_codec()

        def ensure_component(component_id: str) -> None:
            if component_id not in self._declared_components:
                self._declared_components.add(component_id)
                self._builder.component(
                    ComponentRef(
                        operation_id=component_id,
                        input_schema=OPEN_OBJECT_SCHEMA,
                        output_schema=OPEN_OBJECT_SCHEMA,
                        input_codec=codec,
                        output_codec=codec,
                        output_artifact_kind=COMPONENT_OUTPUT_ARTIFACT_KIND,
                        requirements={},
                    )
                )

        def ensure_effect(effect_id: str, profile: EffectProfile) -> None:
            if effect_id not in self._declared_effects:
                self._declared_effects.add(effect_id)
                self._builder.effect_contract(
                    EffectRef(
                        operation_id=effect_id,
                        input_schema=OPEN_OBJECT_SCHEMA,
                        output_schema=OPEN_OBJECT_SCHEMA,
                        profile=profile,
                        input_codec=codec,
                        output_codec=codec,
                        requirements={},
                    )
                )

        body_region = body(SimpleRegionBuilder(ensure_component, ensure_effect))
        criterion_region = criterion(SimpleRegionBuilder(ensure_component, ensure_effect))
        criterion_def_id = f"{site_id}.criterion"
        self._builder.definition(
            criterion_def_id,
            OPEN_OBJECT_SCHEMA,
            OPEN_OBJECT_SCHEMA,
            criterion_region,
        )
        scope_criterion: ScopeCriterion = {
            "definition": criterion_def_id,
            "independent_binding": independent_binding,
        }
        if max_attempts is not None:
            convergence: ConvergenceSpec = (
                {"max_attempts": max_attempts, "context_bind": context_bind}
                if context_bind is not None
                else {"max_attempts": max_attempts}
            )
            self._builder.scope_with_convergence(
                site_id,
                body_region,
                convergence,
                scope_criterion,
                bind,
            )
        else:
            self._builder.scope_with_criterion(site_id, body_region, scope_criterion, bind)
        return self

    def finish_binding(self, binding_name: str) -> TypedPlanCandidate[In, Out]:
        return self._builder.finish_binding(Binding[Out](binding_name))

    def finish(self, result: Expression) -> TypedPlanCandidate[In, Out]:
        return self._builder.finish(result)


def define_flow[In: Json, Out: Json](
    name: str,
    *,
    input_schema: Schema | None = None,
    output_schema: Schema | None = None,
    input_codec: TypedCodec[In] | None = None,
    output_codec: TypedCodec[Out] | None = None,
) -> SimpleFlow[In, Out]:
    """Create a zero-boilerplate ``SimpleFlow`` builder."""
    return SimpleFlow(
        name,
        input_schema=input_schema,
        output_schema=output_schema,
        input_codec=input_codec,
        output_codec=output_codec,
    )


class LocalEffectApplied(TypedDict):
    outcome: Literal["applied"]
    value: Json


class LocalEffectOther(TypedDict):
    outcome: Literal["not_applied", "unknown"]


type LocalEffectOutcome = LocalEffectApplied | LocalEffectOther


class LocalReconcileApplied(TypedDict):
    resolution: Literal["resolved_applied"]
    value: Json


class LocalReconcileOther(TypedDict):
    resolution: Literal["resolved_not_applied", "still_unknown"]


type LocalReconcileOutcome = LocalReconcileApplied | LocalReconcileOther


@dataclass(frozen=True)
class _RegisteredComponent:
    revision: str
    handler: Callable[[Json], Json]


@dataclass(frozen=True)
class _RegisteredEffect:
    revision: str
    execute: Callable[[Json, str], LocalEffectOutcome]
    reconcile: Callable[[Json, str], LocalReconcileOutcome] | None


class LocalApp:
    """In-process Python handler runner bridged to the real Rust Telic Engine."""

    def __init__(
        self,
        *,
        executable: str | Path | None = None,
        implementation_id: str = "telic-py-local-app@1",
    ) -> None:
        self._executable = executable
        self._implementation_id = implementation_id
        self._components: dict[str, _RegisteredComponent] = {}
        self._effects: dict[str, _RegisteredEffect] = {}

    def component(
        self,
        operation_id: str,
        handler: Callable[[Json], Json] | None = None,
        *,
        revision: str = "1",
    ) -> Callable[[Callable[[Json], Json]], Callable[[Json], Json]]:
        """Register a local component handler directly or as a ``@app.component(...)`` decorator."""

        def register(fn: Callable[[Json], Json]) -> Callable[[Json], Json]:
            self._components[operation_id] = _RegisteredComponent(revision=revision, handler=fn)
            return fn

        if handler is not None:
            register(handler)
        return register

    def effect(
        self,
        operation_id: str,
        *,
        execute: Callable[[Json, str], LocalEffectOutcome],
        reconcile: Callable[[Json, str], LocalReconcileOutcome] | None = None,
        revision: str = "1",
    ) -> LocalApp:
        """Register a local effect handler with optional reconciliation."""
        self._effects[operation_id] = _RegisteredEffect(
            revision=revision,
            execute=execute,
            reconcile=reconcile,
        )
        return self

    def handle_plugin_request(self, request: Json) -> Json:
        """Dispatch one strict ``telic.plugin/1`` request against registered handlers."""
        if not isinstance(request, dict):
            return {
                "type": "defect",
                "code": "invalid_request",
                "message": "plugin request must be an object",
            }
        kind = request.get("type")
        if kind == "describe":
            components_manifest: dict[str, Json] = {
                op_id: {"implementation_revision": entry.revision}
                for op_id, entry in self._components.items()
            }
            effects_manifest: dict[str, Json] = {
                op_id: {
                    "implementation_revision": entry.revision,
                    "can_reconcile": entry.reconcile is not None,
                }
                for op_id, entry in self._effects.items()
            }
            return {
                "type": "manifest",
                "manifest": {
                    "plugin_version": LOCAL_PLUGIN_VERSION,
                    "implementation_id": self._implementation_id,
                    "components": components_manifest,
                    "effects": effects_manifest,
                },
            }

        if kind == "call":
            comp_id = request.get("component")
            if not isinstance(comp_id, str) or comp_id not in self._components:
                return {
                    "type": "defect",
                    "code": "unknown_component",
                    "message": f"no local handler registered for component {comp_id!r}",
                }
            try:
                value = self._components[comp_id].handler(request.get("input"))
                return {"type": "call_result", "value": value}
            except Exception as exc:
                return {
                    "type": "expected_failure",
                    "error": {"code": "component_error", "message": str(exc)},
                }

        if kind == "prepare_effect":
            op_id = request.get("operation")
            if not isinstance(op_id, str) or op_id not in self._effects:
                return {
                    "type": "defect",
                    "code": "unknown_effect",
                    "message": f"no local handler registered for effect {op_id!r}",
                }
            return {"type": "prepared"}

        if kind == "dispatch_effect":
            op_id = request.get("operation")
            intent_id = request.get("intent_id")
            attempt = request.get("attempt")
            if (
                not isinstance(op_id, str)
                or not isinstance(intent_id, str)
                or not isinstance(attempt, dict)
                or op_id not in self._effects
            ):
                return {
                    "type": "defect",
                    "code": "unknown_effect",
                    "message": f"no local handler registered for effect {op_id!r}",
                }
            outcome = self._effects[op_id].execute(request.get("input"), intent_id)
            if outcome["outcome"] == "applied":
                return {
                    "type": "effect_result",
                    "attempt": attempt,
                    "outcome": "applied",
                    "value": outcome["value"],
                }
            return {
                "type": "effect_result",
                "attempt": attempt,
                "outcome": outcome["outcome"],
                "value": None,
            }

        if kind == "reconcile_effect":
            op_id = request.get("operation")
            intent_id = request.get("intent_id")
            attempt = request.get("attempt")
            if (
                not isinstance(op_id, str)
                or not isinstance(intent_id, str)
                or not isinstance(attempt, dict)
                or op_id not in self._effects
            ):
                return {
                    "type": "defect",
                    "code": "unknown_effect",
                    "message": f"no local handler registered for effect {op_id!r}",
                }
            reconcile_fn = self._effects[op_id].reconcile
            if reconcile_fn is None:
                return {
                    "type": "defect",
                    "code": "reconcile_unsupported",
                    "message": f"effect {op_id} does not implement reconcile",
                }
            res = reconcile_fn(request.get("input"), intent_id)
            if res["resolution"] == "resolved_applied":
                return {
                    "type": "reconciliation_result",
                    "attempt": attempt,
                    "resolution": "resolved_applied",
                    "value": res["value"],
                }
            return {
                "type": "reconciliation_result",
                "attempt": attempt,
                "resolution": res["resolution"],
                "value": None,
            }

        return {
            "type": "defect",
            "code": "unsupported_request",
            "message": f"unsupported plugin request type: {kind!r}",
        }

    def run[In: Json, Out: Json](
        self,
        flow: TypedPlanCandidate[In, Out],
        input_value: In,
        *,
        run_id: str | None = None,
    ) -> Out:
        """Seal and execute a Flow end-to-end against the real Rust Engine."""
        from . import CliEngine

        engine = cast(CliEngine, discover_cli_engine(self._executable))
        plan = seal_typed(engine, flow)
        resolved_run_id = run_id if run_id is not None else f"run:{secrets.token_hex(8)}"
        with self._local_bridge() as plugin_target:
            outcome = run_typed(engine, plan, input_value, plugin_target, resolved_run_id)
            if outcome["status"] != "completed":
                raise RuntimeError(
                    f"run {resolved_run_id} did not complete (status={outcome['status']})"
                )
            return outcome["result"]["value"]

    def run_durable[In: Json, Out: Json](
        self,
        flow: TypedPlanCandidate[In, Out],
        input_value: In,
        *,
        store_path: str | Path,
        domain: str = "default",
        run_id: str | None = None,
        owner: str = "local-app",
        ttl_ms: int = 30_000,
    ) -> TypedDurableBoundary[Out]:
        """Seal and start a durable SQLite-backed Run with a local SQLite Clock."""
        from . import CliEngine, DurableEngine, sqlite_clock, sqlite_store

        engine = cast(CliEngine, discover_cli_engine(self._executable))
        resolved_run_id = run_id if run_id is not None else f"run:{secrets.token_hex(8)}"
        resolved_store = str(Path(store_path).resolve())
        clock_path = f"{resolved_store}.clock.sqlite3"
        clock_gen = (
            "sha256:"
            + hashlib.sha256(f"telic-local-clock:{clock_path}".encode("utf-8")).hexdigest()
        )
        store = sqlite_store(resolved_store, domain)
        clock = sqlite_clock(clock_path, "clock:telic-local", clock_gen)
        with self._local_bridge() as plugin_target:
            durable = DurableEngine(store, plugin_target, clock, engine)
            clock_ref = durable.observe_clock(resolved_run_id)
            return start_typed(
                durable,
                resolved_run_id,
                flow,
                input_value,
                {"owner": owner, "clock": clock_ref, "ttl": ttl_ms},
            )

    @contextlib.contextmanager
    def _local_bridge(self) -> Iterator[EnginePluginTarget]:
        from . import process_plugin

        token = secrets.token_hex(32)
        app = self

        class _Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                if self.path != "/rpc":
                    self.send_response(404)
                    self.end_headers()
                    return
                if self.headers.get("X-Telic-Bridge-Token") != token:
                    self.send_response(403)
                    self.end_headers()
                    return
                length_raw = self.headers.get("Content-Length", "0")
                length = int(length_raw)
                body = self.rfile.read(length)
                try:
                    parsed: Json = json.loads(body.decode("utf-8"))
                    response_obj = app.handle_plugin_request(parsed)
                except Exception as exc:
                    response_obj = {
                        "type": "defect",
                        "code": "handler_exception",
                        "message": str(exc),
                    }
                encoded = json.dumps(response_obj).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(encoded)))
                self.end_headers()
                self.wfile.write(encoded)

            def log_message(self, format: str, *args: object) -> None:
                _ = (format, args)

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), _Handler)
        port = server.server_address[1]
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()

        wrapper_dir = Path(tempfile.mkdtemp(prefix="telic-py-bridge-"))
        wrapper_path = wrapper_dir / "bridge.sh"
        py_exec = sys.executable.replace("'", "'\\''")
        pkg_root = str(Path(__file__).resolve().parent.parent).replace("'", "'\\''")
        wrapper_path.write_text(
            f"#!/bin/sh\nPYTHONPATH='{pkg_root}':\"${{PYTHONPATH:-}}\" exec '{py_exec}' -m telic._local_bridge \"$@\"\n",
            encoding="utf-8",
        )
        wrapper_path.chmod(stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)

        h = hashlib.sha256()
        h.update(self._implementation_id.encode("utf-8"))
        h.update(b"\0")
        h.update(",".join(sorted(self._components.keys())).encode("utf-8"))
        h.update(b"\0")
        h.update(",".join(sorted(self._effects.keys())).encode("utf-8"))
        closure_digest = f"sha256:{h.hexdigest()}"

        plugin_target = process_plugin(
            {
                "executable": str(wrapper_path),
                "arguments": [],
                "environment": {
                    "TELIC_LOCAL_BRIDGE_PORT": str(port),
                    "TELIC_LOCAL_BRIDGE_TOKEN": token,
                },
                "working_directory": None,
                "runtime_closure": {"telic-py-local-bridge": closure_digest},
                "timeout_ms": DEFAULT_PLUGIN_TIMEOUT_MS,
                "message_limit": DEFAULT_PLUGIN_MESSAGE_LIMIT,
                "closure_limit": DEFAULT_PLUGIN_CLOSURE_LIMIT,
            }
        )
        try:
            yield plugin_target
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=5)
            shutil.rmtree(wrapper_dir, ignore_errors=True)
