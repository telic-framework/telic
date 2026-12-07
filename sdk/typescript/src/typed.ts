import {
  ArtifactRecord,
  ArtifactRef,
  CliEngine,
  COMPONENT_OUTPUT_ARTIFACT_KIND,
  ConvergenceSpec,
  DurableBoundary,
  DurableEngine,
  EffectProfile,
  EffectReconciliationBoundary,
  EffectReleaseBoundary,
  EffectResolution,
  EffectResolutionReceipt,
  EngineError,
  EnginePluginTarget,
  ExecutionClaimRequest,
  ExecutionOutcome,
  ExecutionResult,
  Expression,
  FlowBuilder,
  Json,
  parseArtifactJson,
  PlanCandidate,
  Region,
  RunCancellationReceipt,
  RunFailure,
  Schema,
  ScopeCriterion,
  SealedPlan,
  SuspensionBoundary,
  WaitActivationReceipt,
  WaitSpec,
} from "./index.js";

const MAX_SAFE_JSON_INTEGER = 9_007_199_254_740_991;
const MIN_SAFE_JSON_INTEGER = -9_007_199_254_740_991;

/** Bidirectional codec translating one concrete TypeScript type across the strict JSON boundary. */
export interface TypedCodec<T> {
  encode(value: T): Json;
  decode(value: Json): T;
}

/** Construct a {@link TypedCodec} from a strict decoder and optional encoder. */
export function jsonCodec<T>(
  decode: (value: Json) => T,
  encode: (value: T) => Json = (value) => value as unknown as Json,
): TypedCodec<T> {
  return { encode, decode };
}

/** Compile-time typed handle for one local Flow binding name. */
export class Binding<T> {
  declare readonly _type?: (value: T) => T;

  constructor(readonly name: string) {}

  expr(): Expression {
    return { kind: "binding", name: this.name };
  }
}

/** Compile-time typed descriptor for one Component contract. */
export interface ComponentRef<In, Out> {
  readonly id: string;
  readonly inputSchema: Schema;
  readonly outputSchema: Schema;
  readonly outputArtifactKind: string;
  readonly requirements: Readonly<Record<string, string>>;
  readonly inputCodec: TypedCodec<In>;
  readonly outputCodec: TypedCodec<Out>;
}

/** Construct a {@link ComponentRef} pinning the standard component output artifact kind by default. */
export function componentRef<In, Out>(config: {
  id: string;
  inputSchema: Schema;
  outputSchema: Schema;
  inputCodec: TypedCodec<In>;
  outputCodec: TypedCodec<Out>;
  outputArtifactKind?: string;
  requirements?: Readonly<Record<string, string>>;
}): ComponentRef<In, Out> {
  return {
    id: config.id,
    inputSchema: structuredClone(config.inputSchema),
    outputSchema: structuredClone(config.outputSchema),
    outputArtifactKind: config.outputArtifactKind ?? COMPONENT_OUTPUT_ARTIFACT_KIND,
    requirements: structuredClone(config.requirements ?? {}),
    inputCodec: config.inputCodec,
    outputCodec: config.outputCodec,
  };
}

/** Compile-time typed descriptor for one Effect contract. */
export interface EffectRef<In, Out> {
  readonly id: string;
  readonly inputSchema: Schema;
  readonly outputSchema: Schema;
  readonly profile: EffectProfile;
  readonly requirements: Readonly<Record<string, string>>;
  readonly inputCodec: TypedCodec<In>;
  readonly outputCodec: TypedCodec<Out>;
}

/** Construct an {@link EffectRef}. */
export function effectRef<In, Out>(config: {
  id: string;
  inputSchema: Schema;
  outputSchema: Schema;
  profile: EffectProfile;
  inputCodec: TypedCodec<In>;
  outputCodec: TypedCodec<Out>;
  requirements?: Readonly<Record<string, string>>;
}): EffectRef<In, Out> {
  return {
    id: config.id,
    inputSchema: structuredClone(config.inputSchema),
    outputSchema: structuredClone(config.outputSchema),
    profile: structuredClone(config.profile),
    requirements: structuredClone(config.requirements ?? {}),
    inputCodec: config.inputCodec,
    outputCodec: config.outputCodec,
  };
}

/** Unsealed PlanCandidate carrying compile-time `In` and `Out` types and codecs. */
export class TypedPlanCandidate<In, Out> {
  readonly #candidate: PlanCandidate;

  constructor(
    candidate: PlanCandidate,
    readonly inputCodec: TypedCodec<In>,
    readonly outputCodec: TypedCodec<Out>,
  ) {
    this.#candidate = structuredClone(candidate);
  }

  candidate(): PlanCandidate {
    return structuredClone(this.#candidate);
  }
}

/** SealedPlan carrying compile-time `In` and `Out` types and codecs. */
export class TypedPlan<In, Out> {
  readonly #plan: SealedPlan;

  constructor(
    plan: SealedPlan,
    readonly inputCodec: TypedCodec<In>,
    readonly outputCodec: TypedCodec<Out>,
  ) {
    this.#plan = structuredClone(plan);
  }

  get planId(): string {
    return this.#plan.plan_id;
  }

  plan(): SealedPlan {
    return structuredClone(this.#plan);
  }
}

/** Standard Schema v1 validation result shape (zero-dependency structural contract). */
export interface StandardSchemaV1Result<Output> {
  readonly value?: Output;
  readonly issues?: ReadonlyArray<{ readonly message: string }>;
}

/** Standard JSON Schema v1 target options (zero-dependency structural contract). */
export interface StandardJSONSchemaV1Options {
  readonly target: "draft-2020-12" | "draft-07" | "openapi-3.0" | (string & {});
}

/**
 * Zero-dependency structural interface compatible with Standard JSON Schema v1
 * libraries (such as Zod v4, Valibot, and ArkType).
 */
export interface StandardJSONSchemaV1<Input = unknown, Output = Input> {
  readonly "~standard": {
    readonly version: 1;
    readonly vendor: string;
    readonly jsonSchema: {
      readonly input: (options: StandardJSONSchemaV1Options) => unknown;
      readonly output: (options: StandardJSONSchemaV1Options) => unknown;
    };
    readonly validate?: (
      value: unknown,
    ) => StandardSchemaV1Result<Output> | Promise<StandardSchemaV1Result<Output>>;
    readonly types?: {
      readonly input: Input;
      readonly output: Output;
    };
  };
}

/**
 * Extract and normalize a Draft 2020-12 Telic {@link Schema} from a Standard JSON Schema v1 object.
 *
 * Strips top-level `$schema` and `title`, rejects external `$ref`, rejects non-strict JSON values,
 * and clamps integer bounds into Telic's shared 53-bit safe integer range.
 */
export function schemaFromStandard<Input, Output>(
  schema: StandardJSONSchemaV1<Input, Output>,
  direction: "input" | "output" = "input",
): Schema {
  const std = schema["~standard"];
  if (std === undefined || std.version !== 1 || std.jsonSchema === undefined) {
    throw new Error("schema does not implement Standard JSON Schema v1");
  }
  const converter = direction === "input" ? std.jsonSchema.input : std.jsonSchema.output;
  const raw = converter({ target: "draft-2020-12" });
  return normalizeDerivedSchema(raw, true);
}

/**
 * Build a synchronous {@link TypedCodec} backed by a Standard Schema v1 validator.
 *
 * Asynchronous Standard Schema validators are rejected because Telic JSON codecs are synchronous.
 */
export function codecFromStandard<T>(
  schema: StandardJSONSchemaV1<T, T>,
  encode: (value: T) => Json = (value) => value as unknown as Json,
): TypedCodec<T> {
  const std = schema["~standard"];
  if (std === undefined || std.version !== 1 || typeof std.validate !== "function") {
    throw new Error("schema does not provide a Standard Schema v1 validate function");
  }
  const validate = std.validate;
  return {
    encode,
    decode(value: Json): T {
      const result = validate(value);
      if (result instanceof Promise) {
        throw new Error("async Standard Schema validators are not supported by synchronous TypedCodec");
      }
      if (result.issues !== undefined && result.issues.length > 0) {
        const messages = result.issues.map((issue) => issue.message).join("; ");
        throw new Error(`schema validation failed: ${messages}`);
      }
      return result.value as T;
    },
  };
}

/**
 * Compile-time typed Flow builder emitting byte-identical {@link PlanCandidate} JSON to {@link FlowBuilder}.
 */
export class TypedFlowBuilder<In, Out> {
  readonly #inner: FlowBuilder;
  readonly #inputCodec: TypedCodec<In>;
  readonly #outputCodec: TypedCodec<Out>;

  constructor(
    name: string,
    inputSchema: Schema,
    outputSchema: Schema,
    inputCodec: TypedCodec<In>,
    outputCodec: TypedCodec<Out>,
  ) {
    this.#inner = new FlowBuilder(name, structuredClone(inputSchema), structuredClone(outputSchema));
    this.#inputCodec = inputCodec;
    this.#outputCodec = outputCodec;
  }

  static fromStandard<In, Out>(
    name: string,
    inputSchema: StandardJSONSchemaV1<In, In>,
    outputSchema: StandardJSONSchemaV1<Out, Out>,
    inputCodec: TypedCodec<In> = codecFromStandard(inputSchema),
    outputCodec: TypedCodec<Out> = codecFromStandard(outputSchema),
  ): TypedFlowBuilder<In, Out> {
    return new TypedFlowBuilder(
      name,
      schemaFromStandard(inputSchema, "input"),
      schemaFromStandard(outputSchema, "output"),
      inputCodec,
      outputCodec,
    );
  }

  inputExpr(): Expression {
    return { kind: "input" };
  }

  component<CIn, COut>(ref: ComponentRef<CIn, COut>): this {
    this.#inner.component(
      ref.id,
      ref.inputSchema,
      ref.outputSchema,
      ref.outputArtifactKind,
      { ...ref.requirements },
    );
    return this;
  }

  effectContract<EIn, EOut>(ref: EffectRef<EIn, EOut>): this {
    this.#inner.effectContract(
      ref.id,
      ref.inputSchema,
      ref.outputSchema,
      ref.profile,
      { ...ref.requirements },
    );
    return this;
  }

  call<CIn, COut>(
    site: string,
    ref: ComponentRef<CIn, COut>,
    input: Expression,
    bindName: string,
  ): Binding<COut> {
    this.#inner.call(site, ref.id, input, bindName);
    return new Binding<COut>(bindName);
  }

  effect<EIn, EOut>(
    site: string,
    ref: EffectRef<EIn, EOut>,
    input: Expression,
    occurrence: string,
    bindName: string,
  ): Binding<EOut>;
  effect<EIn, EOut>(
    site: string,
    ref: EffectRef<EIn, EOut>,
    input: Expression,
    occurrence: string,
  ): undefined;
  effect<EIn, EOut>(
    site: string,
    ref: EffectRef<EIn, EOut>,
    input: Expression,
    occurrence: string,
    bindName?: string,
  ): Binding<EOut> | undefined {
    this.#inner.effect(site, ref.id, input, occurrence, bindName);
    return bindName === undefined ? undefined : new Binding<EOut>(bindName);
  }

  wait<WOut = Json>(site: string, wait: WaitSpec, bindName: string): Binding<WOut>;
  wait(site: string, wait: WaitSpec): undefined;
  wait<WOut = Json>(
    site: string,
    wait: WaitSpec,
    bindName?: string,
  ): Binding<WOut> | undefined {
    this.#inner.wait(site, wait, bindName);
    return bindName === undefined ? undefined : new Binding<WOut>(bindName);
  }

  definition(id: string, inputSchema: Schema, outputSchema: Schema, body: Region): this {
    this.#inner.definition(id, inputSchema, outputSchema, body);
    return this;
  }

  invoke<DOut = Json>(
    site: string,
    definition: string,
    input: Expression,
    bindName: string,
  ): Binding<DOut> {
    this.#inner.invoke(site, definition, input, bindName);
    return new Binding<DOut>(bindName);
  }

  scope<SOut = Json>(site: string, body: Region, bindName: string): Binding<SOut> {
    this.#inner.scope(site, body, bindName);
    return new Binding<SOut>(bindName);
  }

  scopeWithCriterion<SOut = Json>(
    site: string,
    body: Region,
    criterion: ScopeCriterion,
    bindName: string,
  ): Binding<SOut> {
    this.#inner.scopeWithCriterion(site, body, criterion, bindName);
    return new Binding<SOut>(bindName);
  }

  scopeWithConvergence<SOut = Json>(
    site: string,
    body: Region,
    convergence: ConvergenceSpec,
    criterion: ScopeCriterion,
    bindName: string,
  ): Binding<SOut> {
    this.#inner.scopeWithConvergence(site, body, convergence, criterion, bindName);
    return new Binding<SOut>(bindName);
  }

  finish(result: Expression): TypedPlanCandidate<In, Out> {
    return new TypedPlanCandidate(
      this.#inner.finish(result),
      this.#inputCodec,
      this.#outputCodec,
    );
  }

  finishBinding(binding: Binding<Out>): TypedPlanCandidate<In, Out> {
    return this.finish(binding.expr());
  }
}

/** Completed execution result carrying both decoded `Out` and original strict JSON. */
export interface TypedExecutionResult<Out> {
  run_id: string;
  plan_id: string;
  value: Out;
  raw_value: Json;
  projection_digest: string;
  precondition_token: string;
  effects: string[];
}

/** Closed execution outcome carrying decoded `Out` on completion. */
export type TypedExecutionOutcome<Out> =
  | { status: "completed"; result: TypedExecutionResult<Out> }
  | { status: "suspended"; suspension: SuspensionBoundary }
  | { status: "release_required"; release: EffectReleaseBoundary }
  | {
      status: "reconciliation_required";
      reconciliation: EffectReconciliationBoundary;
    }
  | {
      status: "culmination_inconclusive";
      scope_id: string;
      scope_attempt: number;
      verdict: ArtifactRef;
      code: string;
      reason: string;
    };

/** Closed durable Run boundary carrying decoded `Out` on completion. */
export type TypedDurableBoundary<Out> =
  | { status: "suspended"; wait_id: string }
  | { status: "reconciliation_required"; intent_id: string }
  | { status: "effect_unavailable"; intent_id: string }
  | { status: "effect_not_applied"; intent_id: string }
  | { status: "release_required"; intent_ids: string[] }
  | { status: "completed"; result: TypedExecutionResult<Out> }
  | { status: "failed"; failure: RunFailure }
  | { status: "cancelled"; reason: ArtifactRef }
  | {
      status: "culmination_inconclusive";
      scope_id: string;
      scope_attempt: number;
      verdict: ArtifactRef;
      code: string;
      reason: string;
    };

/** Decode a completed {@link ExecutionResult} value through `codec`. */
export function decodeResult<Out>(result: ExecutionResult, codec: TypedCodec<Out>): Out {
  try {
    return codec.decode(result.value);
  } catch (error) {
    throw new EngineError({
      category: "contract_violation",
      phase: "execute_plan",
      code: "typed_result_decode_failed",
      message: `completed execution result could not be decoded into target type: ${formatError(error)}`,
      contract_side: "output",
      retry_disposition: "never",
    });
  }
}

/** Verify an {@link ArtifactRecord}'s content identity and decode its strict JSON bytes through `codec`. */
export function decodeArtifactJson<T>(record: ArtifactRecord, codec: TypedCodec<T>): T {
  const payload = parseArtifactJson(record);
  try {
    return codec.decode(payload);
  } catch (error) {
    throw new EngineError({
      category: "contract_violation",
      phase: "validate_request",
      code: "typed_artifact_decode_failed",
      message: `artifact payload could not be decoded into target type: ${formatError(error)}`,
      retry_disposition: "never",
    });
  }
}

/** Seal a {@link TypedPlanCandidate} via {@link CliEngine} (or compatible sealer). */
export async function sealTyped<In, Out>(
  engine: Pick<CliEngine, "seal">,
  candidate: TypedPlanCandidate<In, Out>,
): Promise<TypedPlan<In, Out>> {
  const sealed = await engine.seal(candidate.candidate());
  return new TypedPlan(sealed, candidate.inputCodec, candidate.outputCodec);
}

/** Run a {@link TypedPlan} with compile-time `In` encoding and `Out` decoding. */
export async function runTyped<In, Out>(
  engine: Pick<CliEngine, "run">,
  plan: TypedPlan<In, Out>,
  input: In,
  plugin: EnginePluginTarget,
  runId: string,
): Promise<TypedExecutionOutcome<Out>> {
  const encodedInput = encodeInput(input, plan.inputCodec, "execute_plan");
  const outcome = await engine.run(plan.plan(), encodedInput, plugin, runId);
  return decodeExecutionOutcome(outcome, plan.outputCodec);
}

/** Start a durable Run with compile-time `In`/`Out` typing. */
export async function startTyped<In, Out>(
  durable: DurableEngine,
  runId: string,
  candidate: TypedPlanCandidate<In, Out>,
  input: In,
  execution: ExecutionClaimRequest,
): Promise<TypedDurableBoundary<Out>> {
  const encodedInput = encodeInput(input, candidate.inputCodec, "execute_durable");
  const boundary = await durable.start(runId, candidate.candidate(), encodedInput, execution);
  return decodeDurableBoundary(boundary, candidate.outputCodec);
}

/** Resume a durable Run and decode any completed output through `outputCodec`. */
export async function resumeTyped<Out>(
  durable: DurableEngine,
  runId: string,
  execution: ExecutionClaimRequest,
  outputCodec: TypedCodec<Out>,
): Promise<TypedDurableBoundary<Out>> {
  const boundary = await durable.resume(runId, execution);
  return decodeDurableBoundary(boundary, outputCodec);
}

/** Take over an expired durable Run and decode any completed output through `outputCodec`. */
export async function takeoverTyped<Out>(
  durable: DurableEngine,
  runId: string,
  expectedFence: number,
  execution: ExecutionClaimRequest,
  outputCodec: TypedCodec<Out>,
): Promise<TypedDurableBoundary<Out>> {
  const boundary = await durable.takeover(runId, expectedFence, execution);
  return decodeDurableBoundary(boundary, outputCodec);
}

/** Release an explicit Effect and decode any completed output through `outputCodec`. */
export async function releaseTyped<Out>(
  durable: DurableEngine,
  intentId: string,
  execution: ExecutionClaimRequest,
  outputCodec: TypedCodec<Out>,
): Promise<TypedDurableBoundary<Out>> {
  const boundary = await durable.release(intentId, execution);
  return decodeDurableBoundary(boundary, outputCodec);
}

/** Encode a typed signal payload and activate waits via {@link DurableEngine.signal}. */
export async function signalTyped<T>(
  durable: DurableEngine,
  activationId: string,
  key: string,
  waitIds: string[],
  value: T,
  codec: TypedCodec<T>,
): Promise<WaitActivationReceipt> {
  const encoded = encodeInput(value, codec, "execute_durable");
  return await durable.signal(activationId, key, waitIds, encoded);
}

/** Encode a typed cancellation reason and cancel a Run via {@link DurableEngine.cancel}. */
export async function cancelTyped<T>(
  durable: DurableEngine,
  cancellationId: string,
  runId: string,
  reason: T,
  codec: TypedCodec<T>,
): Promise<RunCancellationReceipt> {
  const encoded = encodeInput(reason, codec, "execute_durable");
  return await durable.cancel(cancellationId, runId, encoded);
}

/** Encode a typed Effect resolution payload and resolve via {@link DurableEngine.resolveEffect}. */
export async function resolveEffectTyped<T>(
  durable: DurableEngine,
  resolutionId: string,
  runId: string,
  intentId: string,
  executionBinding: ArtifactRef,
  occurrenceBinding: string,
  claimOwner: string,
  claimEpoch: number,
  resolution: EffectResolution,
  value: T,
  codec: TypedCodec<T>,
): Promise<EffectResolutionReceipt> {
  const encoded = encodeInput(value, codec, "execute_durable");
  return await durable.resolveEffect(
    resolutionId,
    runId,
    intentId,
    executionBinding,
    occurrenceBinding,
    claimOwner,
    claimEpoch,
    resolution,
    encoded,
  );
}

function encodeInput<In>(
  input: In,
  codec: TypedCodec<In>,
  phase: "execute_plan" | "execute_durable",
): Json {
  try {
    return codec.encode(input);
  } catch (error) {
    throw new EngineError({
      category: "validation",
      phase,
      code: "invalid_engine_request",
      message: `typed input could not be encoded as strict JSON: ${formatError(error)}`,
      retry_disposition: "correct_and_retry",
    });
  }
}

function decodeExecutionOutcome<Out>(
  outcome: ExecutionOutcome,
  codec: TypedCodec<Out>,
): TypedExecutionOutcome<Out> {
  if (outcome.status !== "completed") {
    return outcome;
  }
  const value = decodeResult(outcome.result, codec);
  return {
    status: "completed",
    result: {
      run_id: outcome.result.run_id,
      plan_id: outcome.result.plan_id,
      value,
      raw_value: outcome.result.value,
      projection_digest: outcome.result.projection_digest,
      precondition_token: outcome.result.precondition_token,
      effects: outcome.result.effects,
    },
  };
}

function decodeDurableBoundary<Out>(
  boundary: DurableBoundary,
  codec: TypedCodec<Out>,
): TypedDurableBoundary<Out> {
  if (boundary.status !== "completed") {
    return boundary;
  }
  const value = decodeResult(boundary.result, codec);
  return {
    status: "completed",
    result: {
      run_id: boundary.result.run_id,
      plan_id: boundary.result.plan_id,
      value,
      raw_value: boundary.result.value,
      projection_digest: boundary.result.projection_digest,
      precondition_token: boundary.result.precondition_token,
      effects: boundary.result.effects,
    },
  };
}

function normalizeDerivedSchema(raw: unknown, isRoot: boolean): Schema {
  if (typeof raw === "boolean") {
    return raw;
  }
  if (raw === null || typeof raw !== "object" || Array.isArray(raw)) {
    throw new Error("Standard JSON Schema output must be a boolean or plain JSON object");
  }
  const normalized = normalizeSchemaJson(raw, isRoot);
  if (normalized === null || typeof normalized !== "object" || Array.isArray(normalized)) {
    throw new Error("normalized schema must be a JSON object");
  }
  return normalized;
}

function normalizeSchemaJson(value: unknown, isRoot: boolean): Json {
  if (value === null || typeof value === "boolean" || typeof value === "string") {
    return value;
  }
  if (typeof value === "number") {
    if (!Number.isFinite(value)) {
      throw new Error("derived JSON Schema contains a non-finite number");
    }
    if (Number.isInteger(value)) {
      if (value > MAX_SAFE_JSON_INTEGER) return MAX_SAFE_JSON_INTEGER;
      if (value < MIN_SAFE_JSON_INTEGER) return MIN_SAFE_JSON_INTEGER;
    }
    return value;
  }
  if (Array.isArray(value)) {
    return value.map((item) => normalizeSchemaJson(item, false));
  }
  if (typeof value !== "object") {
    throw new Error(`derived JSON Schema contains unsupported value type ${typeof value}`);
  }
  const out: { [key: string]: Json } = {};
  for (const [key, child] of Object.entries(value)) {
    if (child === undefined) continue;
    if (isRoot && (key === "$schema" || key === "title")) {
      continue;
    }
    if (key === "$ref" && typeof child === "string" && !child.startsWith("#")) {
      throw new Error(`derived JSON Schema contains external $ref ${child}`);
    }
    if (
      (key === "minimum" || key === "maximum" || key === "exclusiveMinimum" || key === "exclusiveMaximum")
      && typeof child === "number"
      && Number.isFinite(child)
    ) {
      if (child > MAX_SAFE_JSON_INTEGER) {
        out[key] = MAX_SAFE_JSON_INTEGER;
        continue;
      }
      if (child < MIN_SAFE_JSON_INTEGER) {
        out[key] = MIN_SAFE_JSON_INTEGER;
        continue;
      }
    }
    out[key] = normalizeSchemaJson(child, false);
  }
  return out;
}

function formatError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
