"""Layer 2 PEP 695 typed SDK, dataclass schema/codec, and real-engine E2E tests."""

from __future__ import annotations

import base64
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import struct
import tempfile
import unittest
from typing import Literal

from telic import (
    COMPONENT_OUTPUT_ARTIFACT_KIND,
    ArtifactRecord,
    CliEngine,
    ComponentRef,
    DurableEngine,
    EffectRef,
    EngineError,
    FlowBuilder,
    Json,
    Schema,
    TypedFlowBuilder,
    cancel_typed,
    dataclass_codec,
    decode_artifact_json,
    decode_result,
    json_codec,
    process_plugin,
    run_typed,
    schema_from_dataclass,
    seal_typed,
    signal_typed,
    sqlite_clock,
    sqlite_store,
    start_typed,
)


@dataclass(frozen=True)
class EchoPayload:
    message: str


@dataclass(frozen=True)
class CancelReason:
    code: str


@dataclass(frozen=True)
class NestedOrder:
    order_id: str
    quantity: int
    status: Literal["open", "closed"]
    tags: list[str]
    note: str | None = None


@dataclass
class CyclicNode:
    name: str
    child: CyclicNode | None = None


ECHO_SCHEMA: Schema = {
    "type": "object",
    "properties": {"message": {"type": "string"}},
    "required": ["message"],
    "additionalProperties": False,
}


def _make_artifact_record(kind: str, payload: Json) -> ArtifactRecord:
    raw = json.dumps(payload, separators=(",", ":"), sort_keys=True).encode("utf-8")
    kind_bytes = kind.encode("utf-8")
    digest = hashlib.sha256(
        b"telic.artifact/1"
        + struct.pack(">I", len(kind_bytes))
        + kind_bytes
        + struct.pack(">Q", len(raw))
        + raw
    ).hexdigest()
    return {
        "reference": {
            "identity_version": "telic.artifact/1",
            "artifact_id": f"sha256:{digest}",
            "kind": kind,
        },
        "bytes": base64.b64encode(raw).decode("ascii"),
    }


class PythonTypedSdkTests(unittest.TestCase):
    def test_typed_flow_emits_identical_candidate_to_layer1(self) -> None:
        echo_codec = dataclass_codec(EchoPayload)
        comp = ComponentRef[EchoPayload, EchoPayload](
            operation_id="test.echo",
            input_schema=ECHO_SCHEMA,
            output_schema=ECHO_SCHEMA,
            input_codec=echo_codec,
            output_codec=echo_codec,
            output_artifact_kind=COMPONENT_OUTPUT_ARTIFACT_KIND,
            requirements={"capability": "echo"},
        )

        layer1 = (
            FlowBuilder("cross-language-echo", ECHO_SCHEMA, ECHO_SCHEMA)
            .component(
                "test.echo",
                ECHO_SCHEMA,
                ECHO_SCHEMA,
                COMPONENT_OUTPUT_ARTIFACT_KIND,
                {"capability": "echo"},
            )
            .call("call.echo", "test.echo", {"kind": "input"}, "echoed")
            .finish({"kind": "binding", "name": "echoed"})
        )

        flow = TypedFlowBuilder[EchoPayload, EchoPayload](
            "cross-language-echo",
            ECHO_SCHEMA,
            ECHO_SCHEMA,
            echo_codec,
            echo_codec,
        ).component(comp)
        echoed = flow.call("call.echo", comp, flow.input_expr(), "echoed")
        layer2 = flow.finish_binding(echoed)

        self.assertEqual(layer2.candidate(), layer1)
        self.assertEqual(
            json.dumps(layer2.candidate(), sort_keys=True),
            json.dumps(layer1, sort_keys=True),
        )

    def test_dataclass_schema_and_codec_are_strict_and_zero_dep(self) -> None:
        schema = schema_from_dataclass(NestedOrder)
        assert isinstance(schema, dict)
        self.assertEqual(schema["type"], "object")
        self.assertEqual(schema["additionalProperties"], False)
        self.assertEqual(schema["required"], ["order_id", "quantity", "status", "tags"])
        props = schema["properties"]
        assert isinstance(props, dict)
        self.assertEqual(
            props["quantity"],
            {
                "type": "integer",
                "minimum": -9_007_199_254_740_991,
                "maximum": 9_007_199_254_740_991,
            },
        )
        self.assertEqual(props["status"], {"enum": ["open", "closed"]})

        codec = dataclass_codec(NestedOrder)
        order = NestedOrder(
            order_id="ord-1",
            quantity=3,
            status="open",
            tags=["urgent"],
            note="rush",
        )
        encoded = codec.encode(order)
        self.assertEqual(codec.decode(encoded), order)

        # Reject bool masquerading as int.
        with self.assertRaises(TypeError):
            codec.decode(
                {
                    "order_id": "ord-1",
                    "quantity": True,
                    "status": "open",
                    "tags": [],
                }
            )

        # Reject unknown fields.
        with self.assertRaises(ValueError):
            codec.decode(
                {
                    "order_id": "ord-1",
                    "quantity": 1,
                    "status": "open",
                    "tags": [],
                    "extra": "nope",
                }
            )

        # Reject missing required fields.
        with self.assertRaises(ValueError):
            codec.decode({"order_id": "ord-1", "status": "open", "tags": []})

        # Reject invalid Literal values.
        with self.assertRaises(ValueError):
            codec.decode(
                {
                    "order_id": "ord-1",
                    "quantity": 1,
                    "status": "cancelled",
                    "tags": [],
                }
            )

        # Reject cyclic dataclass schemas.
        with self.assertRaises(ValueError):
            schema_from_dataclass(CyclicNode)

    def test_decode_artifact_json_verifies_integrity_and_rejects_malformed(self) -> None:
        echo_codec = dataclass_codec(EchoPayload)
        cancel_codec = dataclass_codec(CancelReason)

        valid = _make_artifact_record(COMPONENT_OUTPUT_ARTIFACT_KIND, {"message": "verified"})
        self.assertEqual(decode_artifact_json(valid, echo_codec), EchoPayload(message="verified"))

        with self.assertRaises(EngineError) as wrong_ctx:
            decode_artifact_json(valid, cancel_codec)
        self.assertEqual(wrong_ctx.exception.failure["category"], "contract_violation")
        self.assertEqual(wrong_ctx.exception.failure["code"], "typed_artifact_decode_failed")

        tampered: ArtifactRecord = {
            "reference": valid["reference"],
            "bytes": base64.b64encode(b'{"message":"forged"}').decode("ascii"),
        }
        with self.assertRaises(EngineError) as tampered_ctx:
            decode_artifact_json(tampered, echo_codec)
        self.assertEqual(tampered_ctx.exception.failure["category"], "contract_violation")
        self.assertEqual(tampered_ctx.exception.failure["code"], "invalid_artifact_record")

    def test_python_layer2_typed_e2e_against_real_engine(self) -> None:
        engine_bin = os.environ.get("TELIC_BIN")
        plugin_bin = os.environ.get("TELIC_TEST_PLUGIN")
        expected_plan_id = os.environ.get("TELIC_EXPECTED_PLAN_ID")
        if not engine_bin or not plugin_bin or not expected_plan_id:
            self.skipTest("requires TELIC_BIN, TELIC_TEST_PLUGIN, and TELIC_EXPECTED_PLAN_ID")

        engine = CliEngine(engine_bin)
        echo_codec = dataclass_codec(EchoPayload)
        cancel_codec = dataclass_codec(CancelReason)
        identity_json = json_codec(lambda v: v, lambda v: v)

        cross_echo = ComponentRef[EchoPayload, EchoPayload](
            operation_id="test.echo",
            input_schema={},
            output_schema={},
            input_codec=echo_codec,
            output_codec=echo_codec,
            output_artifact_kind=COMPONENT_OUTPUT_ARTIFACT_KIND,
            requirements={},
        )
        cross_capture = EffectRef[EchoPayload, Json](
            operation_id="test.capture",
            input_schema={},
            output_schema={},
            profile={
                "mutation": "observational",
                "dispatch": "eager",
                "reconciliation": "queryable",
                "keyed_idempotency": True,
                "irreversible": False,
            },
            input_codec=echo_codec,
            output_codec=identity_json,
            requirements={},
        )

        flow = (
            TypedFlowBuilder[EchoPayload, EchoPayload](
                "cross_language_echo",
                {},
                {},
                echo_codec,
                echo_codec,
            )
            .component(cross_echo)
            .effect_contract(cross_capture)
            .definition(
                "echo_subflow",
                {},
                {},
                {
                    "steps": [
                        {
                            "id": "call.echo",
                            "op": "call",
                            "component": "test.echo",
                            "input": {"kind": "input"},
                            "bind": "echoed",
                        }
                    ],
                    "result": {"kind": "binding", "name": "echoed"},
                },
            )
        )
        echoed = flow.invoke(
            "invoke.echo-subflow",
            "echo_subflow",
            flow.input_expr(),
            "echoed",
            output_type=EchoPayload,
        )
        flow.effect("effect.capture", cross_capture, echoed.expr(), "primary", "observed")
        flow.scope(
            "scope.finalize",
            {"steps": [], "result": {"kind": "literal", "value": None}},
            "scope_result",
        )
        candidate = flow.finish_binding(echoed)

        sealed_plan = seal_typed(engine, candidate)
        self.assertEqual(sealed_plan.plan_id, expected_plan_id)

        with tempfile.TemporaryDirectory(prefix="telic-py-typed-e2e-") as work_dir:
            plugin = process_plugin(
                {
                    "executable": plugin_bin,
                    "arguments": [],
                    "environment": {
                        "TELIC_TEST_EFFECT_LEDGER_PATH": str(Path(work_dir) / "effect.sqlite3"),
                    },
                    "working_directory": None,
                    "runtime_closure": {
                        "component-runtime": "sha256:" + "a" * 64,
                    },
                    "timeout_ms": 60_000,
                    "message_limit": 8 * 1024 * 1024,
                    "closure_limit": 64 * 1024 * 1024,
                }
            )

            outcome = run_typed(
                engine,
                sealed_plan,
                EchoPayload(message="hello-typed-py"),
                plugin,
                "run:py-typed-direct",
            )
            assert outcome["status"] == "completed"
            self.assertEqual(outcome["result"]["value"], EchoPayload(message="hello-typed-py"))
            self.assertEqual(outcome["result"]["raw_value"], {"message": "hello-typed-py"})

            raw_outcome = engine.run(
                sealed_plan.plan(),
                {"message": "raw-py"},
                plugin,
                "run:py-typed-raw",
            )
            assert raw_outcome["status"] == "completed"
            self.assertEqual(
                decode_result(raw_outcome["result"], echo_codec),
                EchoPayload(message="raw-py"),
            )
            with self.assertRaises(EngineError) as decode_err:
                decode_result(raw_outcome["result"], cancel_codec)
            self.assertEqual(decode_err.exception.failure["category"], "contract_violation")
            self.assertEqual(decode_err.exception.failure["code"], "typed_result_decode_failed")

            store = sqlite_store(Path(work_dir) / "domain.sqlite", "sdk-py-typed")
            clock = sqlite_clock(
                Path(work_dir) / "clock.sqlite",
                "clock:sdk-py-typed",
                "sha256:" + "5" * 64,
            )
            durable = DurableEngine(store, plugin, clock, engine)
            clock_ref = durable.observe_clock("run:py-typed-durable")
            boundary = start_typed(
                durable,
                "run:py-typed-durable",
                candidate,
                EchoPayload(message="durable-typed-py"),
                {"owner": "driver:py-typed", "clock": clock_ref, "ttl": 30},
            )
            assert boundary["status"] == "completed"
            self.assertEqual(boundary["result"]["value"], EchoPayload(message="durable-typed-py"))

            # Derived-from-dataclass wait flow with signal_typed and cancel_typed.
            wait_flow = TypedFlowBuilder.from_dataclasses(
                "py-typed-wait", EchoPayload, EchoPayload
            )
            waited = wait_flow.wait(
                "wait.sig",
                {"kind": "signal", "key": "sig:py-typed", "consume_once": True},
                "sig_val",
                value_type=EchoPayload,
            )
            wait_candidate = wait_flow.finish_binding(waited)
            wait_clock = durable.observe_clock("run:py-typed-wait")
            wait_boundary = start_typed(
                durable,
                "run:py-typed-wait",
                wait_candidate,
                EchoPayload(message="wait"),
                {"owner": "driver:py-typed", "clock": wait_clock, "ttl": 30},
            )
            assert wait_boundary["status"] == "suspended"

            act_receipt = signal_typed(
                durable,
                "act:py-typed",
                "sig:py-typed",
                [wait_boundary["wait_id"]],
                EchoPayload(message="activated"),
                echo_codec,
            )
            self.assertEqual(act_receipt["applied_wait_ids"], [wait_boundary["wait_id"]])

            cancel_receipt = cancel_typed(
                durable,
                "cancel:py-typed",
                "run:py-typed-wait",
                CancelReason(code="done"),
                cancel_codec,
            )
            self.assertEqual(cancel_receipt["command"]["run_id"], "run:py-typed-wait")


if __name__ == "__main__":
    unittest.main()
