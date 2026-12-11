from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path

from telic import (
    COMPONENT_OUTPUT_ARTIFACT_KIND,
    CliEngine,
    EffectProfiles,
    FlowBuilder,
    Json,
    LocalApp,
    LocalEffectOutcome,
    LocalReconcileOutcome,
    define_flow,
)


class SimpleLayer3Test(unittest.TestCase):
    def setUp(self) -> None:
        self.telic_bin = os.environ.get("TELIC_BIN")
        if not self.telic_bin:
            self.skipTest("TELIC_BIN not set")

    def test_simple_flow_seals_to_same_plan_id_as_layer1(self) -> None:
        assert self.telic_bin is not None
        engine = CliEngine(self.telic_bin)
        layer1 = (
            FlowBuilder("checkout", {"type": "object"}, {"type": "object"})
            .component(
                "pricing.quote",
                {"type": "object"},
                {"type": "object"},
                COMPONENT_OUTPUT_ARTIFACT_KIND,
                {},
            )
            .effect_contract(
                "billing.charge",
                {"type": "object"},
                {"type": "object"},
                EffectProfiles.on_commit(),
                {},
            )
            .call("step.quote", "pricing.quote", {"kind": "input"}, "quote")
            .effect(
                "step.charge",
                "billing.charge",
                {"kind": "binding", "name": "quote"},
                "primary",
            )
            .finish({"kind": "binding", "name": "quote"})
        )
        layer3 = (
            define_flow("checkout")
            .call("step.quote", "pricing.quote", {"kind": "input"}, "quote")
            .effect(
                "step.charge",
                "billing.charge",
                EffectProfiles.on_commit(),
                {"kind": "binding", "name": "quote"},
                "primary",
            )
            .finish_binding("quote")
        )
        plan1 = engine.seal(layer1)
        plan3 = engine.seal(layer3.candidate())
        self.assertEqual(plan3["plan_id"], plan1["plan_id"])

    def test_local_app_runs_inline_handlers_and_reconciles_unknown(self) -> None:
        assert self.telic_bin is not None
        flow = (
            define_flow("checkout")
            .call("step.quote", "pricing.quote", {"kind": "input"}, "quote")
            .effect(
                "step.charge",
                "billing.charge",
                EffectProfiles.on_commit(),
                {"kind": "binding", "name": "quote"},
                "primary",
            )
            .finish_binding("quote")
        )
        ledger: dict[str, Json] = {}
        drop_once = True
        reconciliations = 0

        app = LocalApp(executable=self.telic_bin)

        @app.component("pricing.quote")
        def quote(order: Json) -> Json:
            assert isinstance(order, dict)
            return {"item": order["item"], "total_cents": 4900}

        def execute_charge(quote_val: Json, intent_id: str) -> LocalEffectOutcome:
            nonlocal drop_once
            assert isinstance(quote_val, dict)
            if intent_id not in ledger:
                ledger[intent_id] = {
                    "charge_id": "ch_py_1",
                    "total_cents": quote_val["total_cents"],
                }
            if drop_once:
                drop_once = False
                return {"outcome": "unknown"}
            return {"outcome": "applied", "value": ledger[intent_id]}

        def reconcile_charge(_quote_val: Json, intent_id: str) -> LocalReconcileOutcome:
            nonlocal reconciliations
            reconciliations += 1
            if intent_id in ledger:
                return {"resolution": "resolved_applied", "value": ledger[intent_id]}
            return {"resolution": "resolved_not_applied"}

        app.effect("billing.charge", execute=execute_charge, reconcile=reconcile_charge)

        result = app.run(flow, {"item": "pro-plan"}, run_id="run:py-local-app")
        self.assertEqual(result, {"item": "pro-plan", "total_cents": 4900})
        self.assertEqual(len(ledger), 1)
        self.assertEqual(reconciliations, 1)

    def test_local_app_run_durable_persists_to_sqlite(self) -> None:
        assert self.telic_bin is not None
        flow = (
            define_flow("echo")
            .call("step.echo", "demo.echo", {"kind": "input"}, "out")
            .finish_binding("out")
        )
        app = LocalApp(executable=self.telic_bin)
        app.component("demo.echo", lambda value: value)
        with tempfile.TemporaryDirectory(prefix="telic-py-simple-") as tmp:
            boundary = app.run_durable(
                flow,
                {"hello": "durable"},
                store_path=Path(tmp) / "state.sqlite3",
                run_id="run:py-durable-simple",
            )
            self.assertEqual(boundary["status"], "completed")
            self.assertEqual(boundary["result"]["value"], {"hello": "durable"})

    def test_verified_scope_aborts_failed_attempt_with_zero_mutations_and_converges(self) -> None:
        assert self.telic_bin is not None
        flow = (
            define_flow("verified_release")
            .verified_scope(
                "scope.verify",
                max_attempts=3,
                context_bind="attempt_ctx",
                body=lambda s: (
                    s.call(
                        "step.propose",
                        "agent.propose",
                        {"kind": "binding", "name": "attempt_ctx"},
                        "proposal",
                    )
                    .effect(
                        "step.publish",
                        "release.publish",
                        EffectProfiles.on_commit(),
                        {"kind": "binding", "name": "proposal"},
                        "primary",
                    )
                    .result({"kind": "binding", "name": "proposal"})
                ),
                criterion=lambda c: c.call(
                    "step.check",
                    "verifier.check",
                    {"kind": "input"},
                    "verdict",
                ).result({"kind": "binding", "name": "verdict"}),
                bind="verified",
            )
            .finish_binding("verified")
        )
        published = 0
        app = LocalApp(executable=self.telic_bin)

        @app.component("agent.propose")
        def propose(ctx: Json) -> Json:
            assert isinstance(ctx, dict)
            attempt = ctx["attempt"]
            assert isinstance(attempt, int)
            return {"attempt": attempt, "patch": "clean" if attempt >= 2 else "flawed"}

        @app.component("verifier.check")
        def check(envelope: Json) -> Json:
            assert isinstance(envelope, dict)
            proposal = envelope["candidate"]
            assert isinstance(proposal, dict)
            if proposal["patch"] == "clean":
                return {"status": "satisfied", "evidence": {"checked": True}}
            return {
                "status": "violated",
                "fingerprint": {"law": "quality", "checkpoint": "check", "code": "flawed_patch"},
                "counterexample": proposal,
            }

        def publish_effect(proposal: Json, _intent_id: str) -> LocalEffectOutcome:
            nonlocal published
            published += 1
            assert isinstance(proposal, dict)
            return {"outcome": "applied", "value": {"published": published, **proposal}}

        app.effect(
            "release.publish",
            execute=publish_effect,
            reconcile=lambda p, _: {"resolution": "resolved_applied", "value": p},
        )

        result = app.run(flow, {}, run_id="run:py-verified-scope")
        self.assertEqual(result, {"attempt": 2, "patch": "clean"})
        self.assertEqual(published, 1)


if __name__ == "__main__":
    unittest.main()
