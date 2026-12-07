import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";

import {
  ArtifactRecord,
  Binding,
  cancelTyped,
  CliEngine,
  codecFromStandard,
  COMPONENT_OUTPUT_ARTIFACT_KIND,
  componentRef,
  decodeArtifactJson,
  decodeResult,
  DurableEngine,
  effectRef,
  EngineError,
  FlowBuilder,
  Json,
  jsonCodec,
  LiveEvolutionOutcome,
  processPlugin,
  runTyped,
  Schema,
  schemaFromStandard,
  sealTyped,
  signalTyped,
  sqliteClock,
  sqliteStore,
  StandardJSONSchemaV1,
  startTyped,
  TypedCodec,
  TypedDurableBoundary,
  TypedExecutionOutcome,
  TypedFlowBuilder,
  TypedPlan,
} from "../src/index.js";

interface EchoPayload {
  message: string;
}

interface CancelReason {
  code: string;
}

const echoSchema: Schema = {
  type: "object",
  properties: { message: { type: "string" } },
  required: ["message"],
  additionalProperties: false,
};

const echoCodec: TypedCodec<EchoPayload> = jsonCodec(
  (value: Json): EchoPayload => {
    if (
      value === null
      || typeof value !== "object"
      || Array.isArray(value)
      || typeof value.message !== "string"
      || Object.keys(value).length !== 1
    ) {
      throw new Error("expected EchoPayload { message: string }");
    }
    return { message: value.message };
  },
  (value: EchoPayload): Json => ({ message: value.message }),
);

const cancelReasonCodec: TypedCodec<CancelReason> = jsonCodec(
  (value: Json): CancelReason => {
    if (
      value === null
      || typeof value !== "object"
      || Array.isArray(value)
      || typeof value.code !== "string"
    ) {
      throw new Error("expected CancelReason { code: string }");
    }
    return { code: value.code };
  },
  (value: CancelReason): Json => ({ code: value.code }),
);

const echoComponent = componentRef<EchoPayload, EchoPayload>({
  id: "test.echo",
  inputSchema: echoSchema,
  outputSchema: echoSchema,
  inputCodec: echoCodec,
  outputCodec: echoCodec,
  outputArtifactKind: COMPONENT_OUTPUT_ARTIFACT_KIND,
  requirements: { capability: "echo" },
});

function makeArtifactRecord(kind: string, payload: Json): ArtifactRecord {
  const bytes = Buffer.from(JSON.stringify(payload), "utf8");
  const kindBytes = Buffer.from(kind, "utf8");
  const kindLen = Buffer.alloc(4);
  kindLen.writeUInt32BE(kindBytes.length);
  const bytesLen = Buffer.alloc(8);
  bytesLen.writeBigUInt64BE(BigInt(bytes.length));
  const digest = createHash("sha256")
    .update(Buffer.from("telic.artifact/1", "ascii"))
    .update(kindLen)
    .update(kindBytes)
    .update(bytesLen)
    .update(bytes)
    .digest("hex");
  return {
    reference: {
      identity_version: "telic.artifact/1",
      artifact_id: `sha256:${digest}`,
      kind,
    },
    bytes: bytes.toString("base64"),
  };
}

// Compile-time negative type checks verified by tsc during `pnpm run build`:
function compileTimeTypeChecks(
  engine: CliEngine,
  plan: TypedPlan<EchoPayload, EchoPayload>,
  plugin: ReturnType<typeof processPlugin>,
  outcome: LiveEvolutionOutcome,
): void {
  void engine;
  void plan;
  void plugin;

  // 1. Passing wrong input type to runTyped fails compile-time checking.
  const wrongInput = async () => {
    // @ts-expect-error wrong input shape must not satisfy EchoPayload
    await runTyped(engine, plan, { count: 42 }, plugin, "run:neg");
  };
  void wrongInput;

  // 2. Assigning TypedExecutionOutcome<EchoPayload> to a mismatched output type fails.
  const wrongOutput = async () => {
    // @ts-expect-error TypedExecutionOutcome<EchoPayload> is not assignable to TypedExecutionOutcome<CancelReason>
    const bad: TypedExecutionOutcome<CancelReason> = await runTyped(
      engine,
      plan,
      { message: "ok" },
      plugin,
      "run:neg-out",
    );
    void bad;
  };
  void wrongOutput;

  // 3. Passing mismatched Binding<T> to TypedFlowBuilder.finishBinding fails.
  const wrongBinding = () => {
    const flow = new TypedFlowBuilder<EchoPayload, EchoPayload>(
      "neg",
      echoSchema,
      echoSchema,
      echoCodec,
      echoCodec,
    );
    const badBinding = new Binding<CancelReason>("wrong");
    // @ts-expect-error Binding<CancelReason> is not assignable to Binding<EchoPayload>
    flow.finishBinding(badBinding);
  };
  void wrongBinding;

  // 4. LiveEvolutionOutcome branches are strongly typed (no Record<string, unknown>).
  if (outcome.result === "gate_applied") {
    const _evalId: string = outcome.transition.evaluation.evaluation_id;
    const _evidence: string[] = outcome.transition.evaluation.evidence_ids;
    void _evalId;
    void _evidence;
    // @ts-expect-error nonexistent property must fail on strongly typed RolloutTransition
    void outcome.transition.nonexistent_field;
  }
}
void compileTimeTypeChecks;

test("TypedFlowBuilder emits identical PlanCandidate JSON to Layer 1 FlowBuilder", () => {
  const layer1 = new FlowBuilder("cross-language-echo", echoSchema, echoSchema)
    .component(
      "test.echo",
      echoSchema,
      echoSchema,
      COMPONENT_OUTPUT_ARTIFACT_KIND,
      { capability: "echo" },
    )
    .call("call.echo", "test.echo", { kind: "input" }, "echoed")
    .finish({ kind: "binding", name: "echoed" });

  const flow = new TypedFlowBuilder<EchoPayload, EchoPayload>(
    "cross-language-echo",
    echoSchema,
    echoSchema,
    echoCodec,
    echoCodec,
  ).component(echoComponent);
  const echoed = flow.call("call.echo", echoComponent, flow.inputExpr(), "echoed");
  const layer2 = flow.finishBinding(echoed);

  assert.deepEqual(layer2.candidate(), layer1);
  assert.equal(JSON.stringify(layer2.candidate()), JSON.stringify(layer1));
});

test("Standard JSON Schema v1 adapter normalizes Draft 2020-12 and validates codecs", () => {
  const mockEchoStandard: StandardJSONSchemaV1<EchoPayload, EchoPayload> = {
    "~standard": {
      version: 1,
      vendor: "mock-standard",
      jsonSchema: {
        input: ({ target }) => {
          assert.equal(target, "draft-2020-12");
          return {
            $schema: "https://json-schema.org/draft/2020-12/schema",
            title: "EchoPayload",
            type: "object",
            properties: {
              message: { type: "string" },
            },
            required: ["message"],
            additionalProperties: false,
          };
        },
        output: () => ({
          $schema: "https://json-schema.org/draft/2020-12/schema",
          title: "EchoPayload",
          type: "object",
          properties: {
            message: { type: "string" },
          },
          required: ["message"],
          additionalProperties: false,
        }),
      },
      validate: (value) => {
        try {
          return { value: echoCodec.decode(value as Json) };
        } catch (error) {
          return { issues: [{ message: error instanceof Error ? error.message : String(error) }] };
        }
      },
    },
  };

  const normalized = schemaFromStandard(mockEchoStandard, "input");
  assert.deepEqual(normalized, echoSchema);

  const codec = codecFromStandard(mockEchoStandard);
  assert.deepEqual(codec.decode({ message: "hi" }), { message: "hi" });
  assert.throws(() => codec.decode({ wrong: 1 }), /schema validation failed/);

  // External $ref is rejected.
  const externalRefSchema: StandardJSONSchemaV1<EchoPayload, EchoPayload> = {
    "~standard": {
      version: 1,
      vendor: "mock-bad",
      jsonSchema: {
        input: () => ({ $ref: "https://example.com/echo.json" }),
        output: () => true,
      },
    },
  };
  assert.throws(() => schemaFromStandard(externalRefSchema, "input"), /external \$ref/);

  // Integer bounds beyond 53-bit safe range are clamped.
  const bigIntBoundSchema: StandardJSONSchemaV1<number, number> = {
    "~standard": {
      version: 1,
      vendor: "mock-bounds",
      jsonSchema: {
        input: () => ({
          type: "integer",
          minimum: -1e20,
          maximum: 1e20,
        }),
        output: () => ({ type: "integer" }),
      },
    },
  };
  const clamped = schemaFromStandard(bigIntBoundSchema, "input");
  assert.deepEqual(clamped, {
    type: "integer",
    minimum: -9_007_199_254_740_991,
    maximum: 9_007_199_254_740_991,
  });

  // TypedFlowBuilder.fromStandard produces identical PlanCandidate to explicit schema.
  const stdFlow = TypedFlowBuilder.fromStandard("std-echo", mockEchoStandard, mockEchoStandard)
    .component(echoComponent);
  const b = stdFlow.call("call.echo", echoComponent, stdFlow.inputExpr(), "echoed");
  const candidate = stdFlow.finishBinding(b).candidate();
  assert.deepEqual(candidate.definitions[0]!.input_schema, echoSchema);
  assert.deepEqual(candidate.definitions[0]!.output_schema, echoSchema);
});

test("decodeArtifactJson verifies integrity and rejects malformed or tampered payloads", () => {
  const validRecord = makeArtifactRecord(COMPONENT_OUTPUT_ARTIFACT_KIND, { message: "verified" });
  const decoded = decodeArtifactJson(validRecord, echoCodec);
  assert.deepEqual(decoded, { message: "verified" });

  // Wrong target shape fails closed with contract_violation.
  assert.throws(
    () => decodeArtifactJson(validRecord, cancelReasonCodec),
    (err: unknown) =>
      err instanceof EngineError
      && err.failure.category === "contract_violation"
      && err.failure.code === "typed_artifact_decode_failed",
  );

  // Tampered bytes fail integrity check before decode.
  const tampered: ArtifactRecord = {
    ...validRecord,
    bytes: Buffer.from(JSON.stringify({ message: "forged" }), "utf8").toString("base64"),
  };
  assert.throws(
    () => decodeArtifactJson(tampered, echoCodec),
    (err: unknown) =>
      err instanceof EngineError
      && err.failure.category === "contract_violation"
      && err.failure.code === "invalid_artifact_record",
  );
});

test("TypeScript Layer 2 typed E2E matches cross-language PlanId and durable boundaries", async (t) => {
  const engineBin = process.env.TELIC_BIN;
  const pluginBin = process.env.TELIC_TEST_PLUGIN;
  const expectedPlanId = process.env.TELIC_EXPECTED_PLAN_ID;
  if (!engineBin || !pluginBin || !expectedPlanId) {
    t.skip("requires TELIC_BIN, TELIC_TEST_PLUGIN, and TELIC_EXPECTED_PLAN_ID");
    return;
  }

  const engine = new CliEngine(engineBin, { timeoutMs: 60_000 });
  const crossEcho = componentRef<EchoPayload, EchoPayload>({
    id: "test.echo",
    inputSchema: {},
    outputSchema: {},
    inputCodec: echoCodec,
    outputCodec: echoCodec,
    outputArtifactKind: COMPONENT_OUTPUT_ARTIFACT_KIND,
    requirements: {},
  });
  const crossCapture = effectRef<EchoPayload, Json>({
    id: "test.capture",
    inputSchema: {},
    outputSchema: {},
    profile: {
      mutation: "observational",
      dispatch: "eager",
      reconciliation: "queryable",
      keyed_idempotency: true,
      irreversible: false,
    },
    inputCodec: echoCodec,
    outputCodec: jsonCodec((value: Json) => value),
    requirements: {},
  });
  const flow = new TypedFlowBuilder<EchoPayload, EchoPayload>(
    "cross_language_echo",
    {},
    {},
    echoCodec,
    echoCodec,
  )
    .component(crossEcho)
    .effectContract(crossCapture)
    .definition("echo_subflow", {}, {}, {
      steps: [{
        id: "call.echo",
        op: "call",
        component: "test.echo",
        input: { kind: "input" },
        bind: "echoed",
      }],
      result: { kind: "binding", name: "echoed" },
    });
  const echoed = flow.invoke<EchoPayload>("invoke.echo-subflow", "echo_subflow", flow.inputExpr(), "echoed");
  flow.effect("effect.capture", crossCapture, echoed.expr(), "primary", "observed");
  flow.scope("scope.finalize", { steps: [], result: { kind: "literal", value: null } }, "scope_result");
  const candidate = flow.finishBinding(echoed);

  const sealedPlan = await sealTyped(engine, candidate);
  assert.equal(sealedPlan.planId, expectedPlanId);

  const workDir = mkdtempSync(join(tmpdir(), "telic-ts-typed-e2e-"));
  try {
    const plugin = processPlugin({
      executable: pluginBin,
      arguments: [],
      environment: {
        TELIC_TEST_EFFECT_LEDGER_PATH: join(workDir, "effect.sqlite3"),
      },
      working_directory: null,
      runtime_closure: {
        "component-runtime": `sha256:${"a".repeat(64)}`,
      },
      timeout_ms: 60_000,
      message_limit: 8 * 1024 * 1024,
      closure_limit: 64 * 1024 * 1024,
    });

    const outcome = await runTyped(
      engine,
      sealedPlan,
      { message: "hello-typed-ts" },
      plugin,
      "run:ts-typed-direct",
    );
    assert.equal(outcome.status, "completed");
    assert.deepEqual(outcome.result.value, { message: "hello-typed-ts" });
    assert.deepEqual(outcome.result.raw_value, { message: "hello-typed-ts" });

    // Verify decodeResult fails closed on wrong target codec.
    const rawOutcome = await engine.run(
      sealedPlan.plan(),
      { message: "raw-ts" },
      plugin,
      "run:ts-typed-raw",
    );
    assert.equal(rawOutcome.status, "completed");
    assert.deepEqual(decodeResult(rawOutcome.result, echoCodec), { message: "raw-ts" });
    assert.throws(
      () => decodeResult(rawOutcome.result, cancelReasonCodec),
      (err: unknown) =>
        err instanceof EngineError
        && err.failure.category === "contract_violation"
        && err.failure.code === "typed_result_decode_failed",
    );

    // Durable startTyped + narrowed DurableEngine control responses.
    const store = sqliteStore(join(workDir, "domain.sqlite"), "sdk-ts-typed");
    const clock = sqliteClock(
      join(workDir, "clock.sqlite"),
      "clock:sdk-ts-typed",
      `sha256:${"4".repeat(64)}`,
    );
    const durable = new DurableEngine(store, plugin, clock, engine);
    const clockRef = await durable.observeClock("run:ts-typed-durable");

    const boundary: TypedDurableBoundary<EchoPayload> = await startTyped(
      durable,
      "run:ts-typed-durable",
      candidate,
      { message: "durable-typed-ts" },
      { owner: "driver:ts-typed", clock: clockRef, ttl: 30 },
    );
    assert.equal(boundary.status, "completed");
    assert.deepEqual(boundary.result.value, { message: "durable-typed-ts" });

    // Signal + cancel typed durable flow.
    const waitFlow = new TypedFlowBuilder<EchoPayload, EchoPayload>(
      "ts-typed-wait",
      echoSchema,
      echoSchema,
      echoCodec,
      echoCodec,
    );
    const waited = waitFlow.wait<EchoPayload>(
      "wait.sig",
      { kind: "signal", key: "sig:ts-typed", consume_once: true },
      "sig_val",
    );
    const waitCandidate = waitFlow.finishBinding(waited);
    const waitClock = await durable.observeClock("run:ts-typed-wait");
    const waitBoundary = await startTyped(
      durable,
      "run:ts-typed-wait",
      waitCandidate,
      { message: "wait" },
      { owner: "driver:ts-typed", clock: waitClock, ttl: 30 },
    );
    assert.equal(waitBoundary.status, "suspended");

    const actReceipt = await signalTyped(
      durable,
      "act:ts-typed",
      "sig:ts-typed",
      [waitBoundary.wait_id],
      { message: "activated" },
      echoCodec,
    );
    assert.deepEqual(actReceipt.applied_wait_ids, [waitBoundary.wait_id]);

    const cancelReceipt = await cancelTyped(
      durable,
      "cancel:ts-typed",
      "run:ts-typed-wait",
      { code: "done" },
      cancelReasonCodec,
    );
    assert.equal(cancelReceipt.command.run_id, "run:ts-typed-wait");
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
});
