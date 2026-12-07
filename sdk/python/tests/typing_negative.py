"""Negative compile-time type tests verified via mypy --strict.

Every marked line below MUST produce the exact mypy error code when typechecked
without ignores; scripts/verify_sdk_typing.py asserts each expected error fires.
"""

from __future__ import annotations

from dataclasses import dataclass

from telic import (
    Binding,
    CliEngine,
    DurableQueryPage,
    DurableRunIndexSummary,
    EnginePluginTarget,
    LiveEvolutionOutcome,
    TypedExecutionOutcome,
    TypedFlowBuilder,
    TypedPlan,
    run_typed,
)


@dataclass(frozen=True)
class ExpectedInput:
    message: str


@dataclass(frozen=True)
class WrongInput:
    count: int


@dataclass(frozen=True)
class OutputA:
    ok: bool


@dataclass(frozen=True)
class OutputB:
    score: int


def negative_wrong_input(
    engine: CliEngine,
    plan: TypedPlan[ExpectedInput, OutputA],
    plugin: EnginePluginTarget,
) -> None:
    run_typed(engine, plan, WrongInput(count=1), plugin, "run:neg")  # EXPECT_ERROR: misc


def negative_wrong_output_assignment(
    engine: CliEngine,
    plan: TypedPlan[ExpectedInput, OutputA],
    plugin: EnginePluginTarget,
) -> None:
    bad: TypedExecutionOutcome[OutputB] = run_typed(
        engine, plan, ExpectedInput(message="ok"), plugin, "run:neg-out"  # EXPECT_ERROR: arg-type
    )
    del bad


def negative_wrong_binding(flow: TypedFlowBuilder[ExpectedInput, OutputA]) -> None:
    wrong_binding = Binding[OutputB]("wrong")
    flow.finish_binding(wrong_binding)  # EXPECT_ERROR: arg-type


def negative_closed_evolution_outcome(outcome: LiveEvolutionOutcome) -> None:
    if outcome["result"] == "gate_applied":
        _ = outcome["transition"]["nonexistent_field"]  # EXPECT_ERROR: typeddict-item


def negative_generic_page_item(page: DurableQueryPage[DurableRunIndexSummary]) -> None:
    if page["items"]:
        _ = page["items"][0]["nonexistent_summary_key"]  # EXPECT_ERROR: typeddict-item
