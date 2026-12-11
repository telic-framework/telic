import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";

import {
  CliEngine,
  COMPONENT_OUTPUT_ARTIFACT_KIND,
  defineFlow,
  EffectProfiles,
  FlowBuilder,
  LocalApp,
} from "../dist/src/index.js";

const TELIC_BIN = process.env.TELIC_BIN;

test("SimpleFlow seals to the exact same PlanId as Layer 1 FlowBuilder", async (t) => {
  if (!TELIC_BIN) {
    t.skip("TELIC_BIN not set");
    return;
  }
  const engine = new CliEngine(TELIC_BIN);
  const layer1 = new FlowBuilder("checkout", { type: "object" }, { type: "object" })
    .component("pricing.quote", { type: "object" }, { type: "object" }, COMPONENT_OUTPUT_ARTIFACT_KIND, {})
    .effectContract("billing.charge", { type: "object" }, { type: "object" }, EffectProfiles.onCommit(), {})
    .call("step.quote", "pricing.quote", { kind: "input" }, "quote")
    .effect("step.charge", "billing.charge", { kind: "binding", name: "quote" }, "primary")
    .finish({ kind: "binding", name: "quote" });

  const layer3 = defineFlow("checkout")
    .call("step.quote", "pricing.quote", { kind: "input" }, "quote")
    .effect("step.charge", "billing.charge", EffectProfiles.onCommit(), { kind: "binding", name: "quote" }, "primary")
    .finishBinding("quote");

  const plan1 = await engine.seal(layer1);
  const plan3 = await engine.seal(layer3.candidate());
  assert.equal(plan3.plan_id, plan1.plan_id);
});

test("LocalApp executes inline handlers and reconciles an unknown effect without double-charging", async (t) => {
  if (!TELIC_BIN) {
    t.skip("TELIC_BIN not set");
    return;
  }
  const flow = defineFlow("checkout")
    .call("step.quote", "pricing.quote", { kind: "input" }, "quote")
    .effect("step.charge", "billing.charge", EffectProfiles.onCommit(), { kind: "binding", name: "quote" }, "primary")
    .finishBinding("quote");

  const ledger = new Map();
  let lostOnce = true;
  let reconciliations = 0;

  const app = new LocalApp({ executable: TELIC_BIN })
    .component("pricing.quote", (order) => ({
      item: order.item,
      total_cents: 4900,
    }))
    .effect("billing.charge", {
      execute: (quote, ctx) => {
        if (!ledger.has(ctx.intentId)) {
          ledger.set(ctx.intentId, { charge_id: "ch_ts_1", total_cents: quote.total_cents });
        }
        if (lostOnce) {
          lostOnce = false;
          return { outcome: "unknown" };
        }
        return { outcome: "applied", value: ledger.get(ctx.intentId) };
      },
      reconcile: (_quote, ctx) => {
        reconciliations += 1;
        return ledger.has(ctx.intentId)
          ? { resolution: "resolved_applied", value: ledger.get(ctx.intentId) }
          : { resolution: "resolved_not_applied" };
      },
    });

  const result = await app.run(flow, { item: "pro-plan" }, { runId: "run:ts-local-app" });
  assert.deepEqual(result, { item: "pro-plan", total_cents: 4900 });
  assert.equal(ledger.size, 1);
  assert.equal(reconciliations, 1);
});

test("LocalApp.runDurable persists a completed run to local SQLite", async (t) => {
  if (!TELIC_BIN) {
    t.skip("TELIC_BIN not set");
    return;
  }
  const dir = mkdtempSync(path.join(os.tmpdir(), "telic-ts-simple-"));
  try {
    const flow = defineFlow("echo")
      .call("step.echo", "demo.echo", { kind: "input" }, "out")
      .finishBinding("out");
    const app = new LocalApp({ executable: TELIC_BIN }).component("demo.echo", (input) => input);
    const boundary = await app.runDurable(
      flow,
      { hello: "durable" },
      { storePath: path.join(dir, "state.sqlite3"), runId: "run:ts-durable-simple" },
    );
    assert.equal(boundary.status, "completed");
    assert.deepEqual(boundary.result.value, { hello: "durable" });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("SimpleFlow.verifiedScope aborts failed attempt with 0 released mutations and commits on convergence", async (t) => {
  if (!TELIC_BIN) {
    t.skip("TELIC_BIN not set");
    return;
  }
  const flow = defineFlow("verified_release")
    .verifiedScope("scope.verify", {
      maxAttempts: 3,
      contextBind: "attempt_ctx",
      body: (s) =>
        s
          .call("step.propose", "agent.propose", { kind: "binding", name: "attempt_ctx" }, "proposal")
          .effect("step.publish", "release.publish", EffectProfiles.onCommit(), { kind: "binding", name: "proposal" }, "primary")
          .result({ kind: "binding", name: "proposal" }),
      criterion: (c) =>
        c
          .call("step.check", "verifier.check", { kind: "input" }, "verdict")
          .result({ kind: "binding", name: "verdict" }),
      bind: "verified",
    })
    .finishBinding("verified");

  let published = 0;
  const app = new LocalApp({ executable: TELIC_BIN })
    .component("agent.propose", (ctx) => ({
      attempt: ctx.attempt,
      patch: ctx.attempt >= 2 ? "clean" : "flawed",
    }))
    .component("verifier.check", ({ candidate }) =>
      candidate.patch === "clean"
        ? { status: "satisfied", evidence: { checked: true } }
        : {
            status: "violated",
            fingerprint: { law: "quality", checkpoint: "check", code: "flawed_patch" },
            counterexample: candidate,
          },
    )
    .effect("release.publish", {
      execute: (proposal) => {
        published += 1;
        return { outcome: "applied", value: { published, ...proposal } };
      },
      reconcile: (proposal) => ({ resolution: "resolved_applied", value: { published, ...proposal } }),
    });

  const result = await app.run(flow, {}, { runId: "run:ts-verified-scope" });
  assert.deepEqual(result, { attempt: 2, patch: "clean" });
  assert.equal(published, 1);
});
