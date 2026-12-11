import { createHash, randomBytes } from "node:crypto";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http, { type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  CliEngine,
  COMPONENT_OUTPUT_ARTIFACT_KIND,
  DurableEngine,
  type EffectProfile,
  type EnginePluginTarget,
  type Expression,
  type Json,
  processPlugin,
  type Region,
  type Schema,
  type ScopeCriterion,
  sqliteClock,
  sqliteStore,
  type Step,
  type WaitSpec,
} from "./index.js";
import {
  Binding,
  componentRef,
  effectRef,
  jsonCodec,
  runTyped,
  sealTyped,
  startTyped,
  type TypedCodec,
  type TypedDurableBoundary,
  TypedFlowBuilder,
  type TypedPlanCandidate,
} from "./typed.js";

const OPEN_OBJECT_SCHEMA: Schema = { type: "object" };
type JsonMap = { [key: string]: Json };
const DEFAULT_PLUGIN_MESSAGE_LIMIT = 8 * 1024 * 1024;
const DEFAULT_PLUGIN_CLOSURE_LIMIT = 64 * 1024 * 1024;
const DEFAULT_PLUGIN_TIMEOUT_MS = 60_000;
const LOCAL_PLUGIN_VERSION = "telic.plugin/1";

/** Semantic EffectProfile presets that remove 5-field boilerplate for common patterns. */
export const EffectProfiles = {
  /** Read-only external observation that may run eagerly while a scope is open. */
  readOnly(): EffectProfile {
    return {
      mutation: "observational",
      dispatch: "eager",
      reconciliation: "queryable",
      keyed_idempotency: true,
      irreversible: false,
    };
  },
  /** Mutating external action released only when its enclosing scope commits, with keyed idempotency and queryable reconciliation. */
  onCommit(): EffectProfile {
    return {
      mutation: "mutating",
      dispatch: "on_scope_commit",
      reconciliation: "queryable",
      keyed_idempotency: true,
      irreversible: false,
    };
  },
  /** Irreversible mutating external action released only when its enclosing scope commits. */
  onCommitIrreversible(): EffectProfile {
    return {
      mutation: "mutating",
      dispatch: "on_scope_commit",
      reconciliation: "queryable",
      keyed_idempotency: true,
      irreversible: true,
    };
  },
  /** Mutating external action held after scope commit until an explicit caller release / approval. */
  requiresApproval(): EffectProfile {
    return {
      mutation: "mutating",
      dispatch: "explicit",
      reconciliation: "queryable",
      keyed_idempotency: true,
      irreversible: false,
    };
  },
} as const;

/** Locate a local `telic` CLI engine binary using explicit path, `TELIC_BIN`, local target builds, or `PATH`. */
export function discoverCliEngine(explicitExecutable?: string): CliEngine {
  if (explicitExecutable && explicitExecutable.length > 0) {
    return new CliEngine(explicitExecutable);
  }
  const envBin = process.env.TELIC_BIN;
  if (envBin && envBin.length > 0) {
    return new CliEngine(envBin);
  }
  const candidates = [
    path.resolve("target/debug/telic"),
    path.resolve("target/release/telic"),
    path.resolve("target/conformance/telic"),
  ];
  for (const candidate of candidates) {
    if (existsSync(candidate)) {
      return new CliEngine(candidate);
    }
  }
  return new CliEngine("telic");
}

function passthroughJsonCodec<T extends Json>(): TypedCodec<T> {
  return jsonCodec<T>(
    (value) => value as T,
    (value) => value,
  );
}

/** Optional schemas and codecs for {@link defineFlow}. */
export interface SimpleFlowOptions<In extends Json, Out extends Json> {
  readonly inputSchema?: Schema;
  readonly outputSchema?: Schema;
  readonly inputCodec?: TypedCodec<In>;
  readonly outputCodec?: TypedCodec<Out>;
}

/** Options for {@link SimpleFlow.verifiedScope}. */
export interface VerifiedScopeOptions {
  readonly maxAttempts?: number;
  readonly contextBind?: string;
  readonly independentBinding?: boolean;
  readonly body: (region: SimpleRegionBuilder) => Region;
  readonly criterion: (region: SimpleRegionBuilder) => Region;
  readonly bind: string;
}

/** Lightweight region builder used inside {@link SimpleFlow.verifiedScope} bodies and criteria. */
export class SimpleRegionBuilder {
  private readonly steps: Step[] = [];

  constructor(
    private readonly ensureComponent: (componentId: string) => void,
    private readonly ensureEffect: (effectId: string, profile: EffectProfile) => void,
  ) {}

  /** Call a repeatable component inside this region. */
  call(siteId: string, componentId: string, inputExpr: Expression, bindName: string): this {
    this.ensureComponent(componentId);
    this.steps.push({
      id: siteId,
      op: "call",
      component: componentId,
      input: inputExpr,
      bind: bindName,
    });
    return this;
  }

  /** Stage an external effect inside this region (held until scope commit + criterion satisfaction). */
  effect(
    siteId: string,
    effectId: string,
    profile: EffectProfile,
    inputExpr: Expression,
    occurrence: string,
    bindName?: string,
  ): this {
    this.ensureEffect(effectId, profile);
    this.steps.push({
      id: siteId,
      op: "effect",
      effect: effectId,
      input: inputExpr,
      occurrence,
      ...(bindName === undefined ? {} : { bind: bindName }),
    });
    return this;
  }

  /** Complete this region with its result expression. */
  result(expr: Expression): Region {
    return { steps: this.steps, result: expr };
  }
}

/** Zero-boilerplate Layer 3 builder that compiles to the exact same `telic.ir/1` Plan as Layer 1/2. */
export class SimpleFlow<In extends Json = JsonMap, Out extends Json = JsonMap> {
  private readonly builder: TypedFlowBuilder<In, Out>;
  private readonly declaredComponents = new Set<string>();
  private readonly declaredEffects = new Set<string>();

  constructor(name: string, options: SimpleFlowOptions<In, Out> = {}) {
    const inputSchema = options.inputSchema ?? OPEN_OBJECT_SCHEMA;
    const outputSchema = options.outputSchema ?? OPEN_OBJECT_SCHEMA;
    const inputCodec = options.inputCodec ?? passthroughJsonCodec<In>();
    const outputCodec = options.outputCodec ?? passthroughJsonCodec<Out>();
    this.builder = new TypedFlowBuilder<In, Out>(
      name,
      inputSchema,
      outputSchema,
      inputCodec,
      outputCodec,
    );
  }

  /** Reference the Flow's input expression. */
  input(): Expression {
    return this.builder.inputExpr();
  }

  /** Declare (if needed) and call a repeatable component operation. */
  call<CIn extends Json = Json, COut extends Json = Json>(
    siteId: string,
    componentId: string,
    inputExpr: Expression,
    bindName: string,
    options: {
      readonly inputSchema?: Schema;
      readonly outputSchema?: Schema;
      readonly inputCodec?: TypedCodec<CIn>;
      readonly outputCodec?: TypedCodec<COut>;
      readonly requirements?: Readonly<Record<string, string>>;
    } = {},
  ): this {
    const ref = componentRef<CIn, COut>({
      id: componentId,
      inputSchema: options.inputSchema ?? OPEN_OBJECT_SCHEMA,
      outputSchema: options.outputSchema ?? OPEN_OBJECT_SCHEMA,
      inputCodec: options.inputCodec ?? passthroughJsonCodec<CIn>(),
      outputCodec: options.outputCodec ?? passthroughJsonCodec<COut>(),
      outputArtifactKind: COMPONENT_OUTPUT_ARTIFACT_KIND,
      ...(options.requirements === undefined ? {} : { requirements: options.requirements }),
    });
    if (!this.declaredComponents.has(componentId)) {
      this.declaredComponents.add(componentId);
      this.builder.component(ref);
    }
    this.builder.call(siteId, ref, inputExpr, bindName);
    return this;
  }

  /** Declare (if needed) and stage an external effect with an explicit policy or preset. */
  effect<EIn extends Json = Json, EOut extends Json = Json>(
    siteId: string,
    effectId: string,
    profile: EffectProfile,
    inputExpr: Expression,
    occurrence: string,
    options: {
      readonly inputSchema?: Schema;
      readonly outputSchema?: Schema;
      readonly inputCodec?: TypedCodec<EIn>;
      readonly outputCodec?: TypedCodec<EOut>;
      readonly requirements?: Readonly<Record<string, string>>;
      readonly bind?: string;
    } = {},
  ): this {
    const ref = effectRef<EIn, EOut>({
      id: effectId,
      inputSchema: options.inputSchema ?? OPEN_OBJECT_SCHEMA,
      outputSchema: options.outputSchema ?? OPEN_OBJECT_SCHEMA,
      profile,
      inputCodec: options.inputCodec ?? passthroughJsonCodec<EIn>(),
      outputCodec: options.outputCodec ?? passthroughJsonCodec<EOut>(),
      ...(options.requirements === undefined ? {} : { requirements: options.requirements }),
    });
    if (!this.declaredEffects.has(effectId)) {
      this.declaredEffects.add(effectId);
      this.builder.effectContract(ref);
    }
    if (options.bind === undefined) {
      this.builder.effect(siteId, ref, inputExpr, occurrence);
    } else {
      this.builder.effect(siteId, ref, inputExpr, occurrence, options.bind);
    }
    return this;
  }

  /** Suspend durably for a signal, timer, or typed input wait. */
  wait(siteId: string, wait: WaitSpec, bind?: string): this {
    if (bind === undefined) {
      this.builder.wait(siteId, wait);
    } else {
      this.builder.wait(siteId, wait, bind);
    }
    return this;
  }

  /**
   * Declare a criterion-guarded, optionally bounded-convergence Scope.
   *
   * Mutating `on_scope_commit` effects staged inside `body` are held until `criterion`
   * returns a `Satisfied` verdict; failed attempts abort with 0 released mutations.
   */
  verifiedScope(siteId: string, options: VerifiedScopeOptions): this {
    const ensureComponent = (componentId: string): void => {
      if (!this.declaredComponents.has(componentId)) {
        this.declaredComponents.add(componentId);
        this.builder.component(
          componentRef<Json, Json>({
            id: componentId,
            inputSchema: OPEN_OBJECT_SCHEMA,
            outputSchema: OPEN_OBJECT_SCHEMA,
            inputCodec: passthroughJsonCodec<Json>(),
            outputCodec: passthroughJsonCodec<Json>(),
            outputArtifactKind: COMPONENT_OUTPUT_ARTIFACT_KIND,
          }),
        );
      }
    };
    const ensureEffect = (effectId: string, profile: EffectProfile): void => {
      if (!this.declaredEffects.has(effectId)) {
        this.declaredEffects.add(effectId);
        this.builder.effectContract(
          effectRef<Json, Json>({
            id: effectId,
            inputSchema: OPEN_OBJECT_SCHEMA,
            outputSchema: OPEN_OBJECT_SCHEMA,
            profile,
            inputCodec: passthroughJsonCodec<Json>(),
            outputCodec: passthroughJsonCodec<Json>(),
          }),
        );
      }
    };

    const bodyRegion = options.body(new SimpleRegionBuilder(ensureComponent, ensureEffect));
    const criterionRegion = options.criterion(
      new SimpleRegionBuilder(ensureComponent, ensureEffect),
    );
    const criterionDefId = `${siteId}.criterion`;
    this.builder.definition(
      criterionDefId,
      OPEN_OBJECT_SCHEMA,
      OPEN_OBJECT_SCHEMA,
      criterionRegion,
    );
    const criterion: ScopeCriterion = {
      definition: criterionDefId,
      independent_binding: options.independentBinding ?? false,
    };
    if (options.maxAttempts !== undefined) {
      this.builder.scopeWithConvergence(
        siteId,
        bodyRegion,
        {
          max_attempts: options.maxAttempts,
          ...(options.contextBind === undefined ? {} : { context_bind: options.contextBind }),
        },
        criterion,
        options.bind,
      );
    } else {
      this.builder.scopeWithCriterion(siteId, bodyRegion, criterion, options.bind);
    }
    return this;
  }

  /** Finish the Flow returning a named binding. */
  finishBinding(bindingName: string): TypedPlanCandidate<In, Out> {
    return this.builder.finishBinding(new Binding<Out>(bindingName));
  }

  /** Finish the Flow returning an arbitrary expression. */
  finish(result: Expression): TypedPlanCandidate<In, Out> {
    return this.builder.finish(result);
  }
}

/** Create a zero-boilerplate {@link SimpleFlow} builder. */
export function defineFlow<In extends Json = JsonMap, Out extends Json = JsonMap>(
  name: string,
  options: SimpleFlowOptions<In, Out> = {},
): SimpleFlow<In, Out> {
  return new SimpleFlow<In, Out>(name, options);
}

/** Context passed to local effect handlers. */
export interface LocalEffectContext {
  readonly intentId: string;
  readonly attemptId: string;
  readonly claimOwner: string;
  readonly claimEpoch: number;
}

/** Outcome returned by a local effect `execute` handler. */
export type LocalEffectOutcome<Out extends Json> =
  | { readonly outcome: "applied"; readonly value: Out }
  | { readonly outcome: "not_applied" }
  | { readonly outcome: "unknown" };

/** Resolution returned by a local effect `reconcile` handler. */
export type LocalReconcileOutcome<Out extends Json> =
  | { readonly resolution: "resolved_applied"; readonly value: Out }
  | { readonly resolution: "resolved_not_applied" }
  | { readonly resolution: "still_unknown" };

/** Definition of a local effect handler registered on {@link LocalApp}. */
export interface LocalEffectHandler<In extends Json, Out extends Json> {
  readonly execute: (
    input: In,
    ctx: LocalEffectContext,
  ) => LocalEffectOutcome<Out> | Promise<LocalEffectOutcome<Out>>;
  readonly reconcile?: (
    input: In,
    ctx: LocalEffectContext,
  ) => LocalReconcileOutcome<Out> | Promise<LocalReconcileOutcome<Out>>;
}

interface RawEffectAttempt {
  readonly attempt_version: string;
  readonly attempt_id: string;
  readonly claim_owner: string;
  readonly claim_epoch: number;
}

interface RegisteredComponent {
  readonly revision: string;
  readonly handler: (input: Json) => Json | Promise<Json>;
}

interface RegisteredEffect {
  readonly revision: string;
  readonly canReconcile: boolean;
  readonly execute: (
    input: Json,
    ctx: LocalEffectContext,
  ) => LocalEffectOutcome<Json> | Promise<LocalEffectOutcome<Json>>;
  readonly reconcile?: (
    input: Json,
    ctx: LocalEffectContext,
  ) => LocalReconcileOutcome<Json> | Promise<LocalReconcileOutcome<Json>>;
}

/** Options for {@link LocalApp}. */
export interface LocalAppOptions {
  readonly engine?: CliEngine;
  readonly executable?: string;
  readonly implementationId?: string;
}

/** Options for {@link LocalApp.run}. */
export interface LocalRunOptions {
  readonly runId?: string;
}

/** Options for {@link LocalApp.runDurable}. */
export interface LocalDurableRunOptions {
  readonly storePath: string;
  readonly domain?: string;
  readonly runId?: string;
  readonly owner?: string;
  readonly ttlMs?: number;
}

/** In-process handler runner that bridges plain TypeScript functions to the real Rust Telic Engine. */
export class LocalApp {
  private readonly engine: CliEngine;
  private readonly implementationId: string;
  private readonly components = new Map<string, RegisteredComponent>();
  private readonly effects = new Map<string, RegisteredEffect>();

  constructor(options: LocalAppOptions = {}) {
    this.engine = options.engine ?? discoverCliEngine(options.executable);
    this.implementationId = options.implementationId ?? "telic-ts-local-app@1";
  }

  /** Register a strongly typed local component function. */
  component<In extends Json = Json, Out extends Json = Json>(
    id: string,
    handler: (input: In) => Out | Promise<Out>,
    options: { readonly revision?: string } = {},
  ): this {
    this.components.set(id, {
      revision: options.revision ?? "1",
      handler: (raw) => handler(raw as In),
    });
    return this;
  }

  /** Register a strongly typed local effect handler with optional reconciliation. */
  effect<In extends Json = Json, Out extends Json = Json>(
    id: string,
    handler: LocalEffectHandler<In, Out>,
    options: { readonly revision?: string } = {},
  ): this {
    const entry: RegisteredEffect = {
      revision: options.revision ?? "1",
      canReconcile: handler.reconcile !== undefined,
      execute: (raw, ctx) => handler.execute(raw as In, ctx),
      ...(handler.reconcile === undefined
        ? {}
        : { reconcile: (raw, ctx) => handler.reconcile!(raw as In, ctx) }),
    };
    this.effects.set(id, entry);
    return this;
  }

  /** Handle one `telic.plugin/1` JSON request against the registered local handlers. */
  async handlePluginRequest(request: Json): Promise<Json> {
    if (request === null || typeof request !== "object" || Array.isArray(request)) {
      return { type: "defect", code: "invalid_request", message: "plugin request must be an object" };
    }
    const req = request as JsonMap;
    const kind = req.type;
    if (kind === "describe") {
      const componentsManifest: JsonMap = {};
      for (const [id, entry] of this.components.entries()) {
        componentsManifest[id] = { implementation_revision: entry.revision };
      }
      const effectsManifest: JsonMap = {};
      for (const [id, entry] of this.effects.entries()) {
        effectsManifest[id] = {
          implementation_revision: entry.revision,
          can_reconcile: entry.canReconcile,
        };
      }
      return {
        type: "manifest",
        manifest: {
          plugin_version: LOCAL_PLUGIN_VERSION,
          implementation_id: this.implementationId,
          components: componentsManifest,
          effects: effectsManifest,
        },
      };
    }

    if (kind === "call" && typeof req.component === "string") {
      const entry = this.components.get(req.component);
      if (!entry) {
        return {
          type: "defect",
          code: "unknown_component",
          message: `no local handler registered for component ${req.component}`,
        };
      }
      try {
        const value = await entry.handler(req.input ?? null);
        return { type: "call_result", value };
      } catch (error) {
        return {
          type: "expected_failure",
          error: {
            code: "component_error",
            message: error instanceof Error ? error.message : String(error),
          },
        };
      }
    }

    if (kind === "prepare_effect" && typeof req.operation === "string") {
      if (!this.effects.has(req.operation)) {
        return {
          type: "defect",
          code: "unknown_effect",
          message: `no local handler registered for effect ${req.operation}`,
        };
      }
      return { type: "prepared" };
    }

    if (
      kind === "dispatch_effect" &&
      typeof req.operation === "string" &&
      typeof req.intent_id === "string" &&
      req.attempt !== null &&
      typeof req.attempt === "object" &&
      !Array.isArray(req.attempt)
    ) {
      const entry = this.effects.get(req.operation);
      if (!entry) {
        return {
          type: "defect",
          code: "unknown_effect",
          message: `no local handler registered for effect ${req.operation}`,
        };
      }
      const attempt = req.attempt as unknown as RawEffectAttempt;
      const ctx: LocalEffectContext = {
        intentId: req.intent_id,
        attemptId: attempt.attempt_id,
        claimOwner: attempt.claim_owner,
        claimEpoch: attempt.claim_epoch,
      };
      const outcome = await entry.execute(req.input ?? null, ctx);
      if (outcome.outcome === "applied") {
        return {
          type: "effect_result",
          attempt: req.attempt,
          outcome: "applied",
          value: outcome.value,
        };
      }
      return {
        type: "effect_result",
        attempt: req.attempt,
        outcome: outcome.outcome,
        value: null,
      };
    }

    if (
      kind === "reconcile_effect" &&
      typeof req.operation === "string" &&
      typeof req.intent_id === "string" &&
      req.attempt !== null &&
      typeof req.attempt === "object" &&
      !Array.isArray(req.attempt)
    ) {
      const entry = this.effects.get(req.operation);
      if (!entry || !entry.reconcile) {
        return {
          type: "defect",
          code: "reconcile_unsupported",
          message: `effect ${req.operation} does not implement reconcile`,
        };
      }
      const attempt = req.attempt as unknown as RawEffectAttempt;
      const ctx: LocalEffectContext = {
        intentId: req.intent_id,
        attemptId: attempt.attempt_id,
        claimOwner: attempt.claim_owner,
        claimEpoch: attempt.claim_epoch,
      };
      const res = await entry.reconcile(req.input ?? null, ctx);
      if (res.resolution === "resolved_applied") {
        return {
          type: "reconciliation_result",
          attempt: req.attempt,
          resolution: "resolved_applied",
          value: res.value,
        };
      }
      return {
        type: "reconciliation_result",
        attempt: req.attempt,
        resolution: res.resolution,
        value: null,
      };
    }

    return {
      type: "defect",
      code: "unsupported_request",
      message: `unsupported plugin request type: ${String(kind)}`,
    };
  }

  /** Seal and execute a Flow end-to-end against the real Rust Engine using in-process handlers. */
  async run<In extends Json, Out extends Json>(
    flow: TypedPlanCandidate<In, Out>,
    input: In,
    options: LocalRunOptions = {},
  ): Promise<Out> {
    const plan = await sealTyped(this.engine, flow);
    const runId = options.runId ?? `run:${randomBytes(8).toString("hex")}`;
    return this.withLocalBridge(async (pluginTarget) => {
      const outcome = await runTyped(this.engine, plan, input, pluginTarget, runId);
      if (outcome.status !== "completed") {
        throw new Error(`run ${runId} did not complete (status=${outcome.status})`);
      }
      return outcome.result.value;
    });
  }

  /** Seal and start a durable SQLite-backed Run using in-process handlers and a local SQLite Clock. */
  async runDurable<In extends Json, Out extends Json>(
    flow: TypedPlanCandidate<In, Out>,
    input: In,
    options: LocalDurableRunOptions,
  ): Promise<TypedDurableBoundary<Out>> {
    const runId = options.runId ?? `run:${randomBytes(8).toString("hex")}`;
    const domain = options.domain ?? "default";
    const owner = options.owner ?? "local-app";
    const ttlMs = options.ttlMs ?? 30_000;
    const storePath = path.resolve(options.storePath);
    const clockPath = `${storePath}.clock.sqlite3`;
    const clockGeneration = `sha256:${createHash("sha256").update(`telic-local-clock:${clockPath}`).digest("hex")}`;
    const store = sqliteStore(storePath, domain);
    const clock = sqliteClock(clockPath, "clock:telic-local", clockGeneration);
    return this.withLocalBridge(async (pluginTarget) => {
      const durable = new DurableEngine(store, pluginTarget, clock, this.engine);
      const clockObs = await durable.observeClock(runId);
      return startTyped(durable, runId, flow, input, {
        owner,
        clock: clockObs,
        ttl: ttlMs,
      });
    });
  }

  private async withLocalBridge<T>(
    fn: (pluginTarget: EnginePluginTarget) => Promise<T>,
  ): Promise<T> {
    const token = randomBytes(32).toString("hex");
    const bridgePath = resolveBridgeScriptPath();
    const closureDigest = computeBridgeClosureDigest(
      bridgePath,
      this.implementationId,
      Array.from(this.components.keys()).sort(),
      Array.from(this.effects.keys()).sort(),
    );

    const server = http.createServer((req: IncomingMessage, res: ServerResponse) => {
      if (req.method !== "POST" || req.url !== "/rpc") {
        res.statusCode = 404;
        res.end("not found");
        return;
      }
      if (req.headers["x-telic-bridge-token"] !== token) {
        res.statusCode = 403;
        res.end("forbidden");
        return;
      }
      const chunks: Buffer[] = [];
      req.on("data", (chunk: Buffer | string) => {
        chunks.push(typeof chunk === "string" ? Buffer.from(chunk, "utf8") : chunk);
      });
      req.on("end", () => {
        const rawText = Buffer.concat(chunks).toString("utf8");
        let parsed: Json;
        try {
          parsed = JSON.parse(rawText) as Json;
        } catch (error) {
          res.statusCode = 200;
          res.setHeader("content-type", "application/json");
          res.end(
            JSON.stringify({
              type: "defect",
              code: "invalid_json",
              message: error instanceof Error ? error.message : String(error),
            }),
          );
          return;
        }
        this.handlePluginRequest(parsed)
          .then((responseObj) => {
            res.statusCode = 200;
            res.setHeader("content-type", "application/json");
            res.end(JSON.stringify(responseObj));
          })
          .catch((error: unknown) => {
            res.statusCode = 200;
            res.setHeader("content-type", "application/json");
            res.end(
              JSON.stringify({
                type: "defect",
                code: "handler_exception",
                message: error instanceof Error ? error.message : String(error),
              }),
            );
          });
      });
    });

    await new Promise<void>((resolve, reject) => {
      server.once("error", reject);
      server.listen(0, "127.0.0.1", () => resolve());
    });

    const address = server.address() as AddressInfo;
    const wrapperDir = mkdtempSync(path.join(os.tmpdir(), "telic-ts-bridge-"));
    const wrapperPath = path.join(wrapperDir, "bridge.sh");
    const quotedNode = process.execPath.replaceAll("'", "'\\''");
    const quotedBridge = bridgePath.replaceAll("'", "'\\''");
    writeFileSync(wrapperPath, `#!/bin/sh\nexec '${quotedNode}' '${quotedBridge}' "$@"\n`, {
      encoding: "utf8",
      mode: 0o755,
    });
    chmodSync(wrapperPath, 0o755);

    const pluginTarget = processPlugin({
      executable: wrapperPath,
      arguments: [],
      environment: {
        TELIC_LOCAL_BRIDGE_PORT: String(address.port),
        TELIC_LOCAL_BRIDGE_TOKEN: token,
      },
      working_directory: null,
      runtime_closure: {
        "telic-ts-local-bridge": closureDigest,
      },
      timeout_ms: DEFAULT_PLUGIN_TIMEOUT_MS,
      message_limit: DEFAULT_PLUGIN_MESSAGE_LIMIT,
      closure_limit: DEFAULT_PLUGIN_CLOSURE_LIMIT,
    });

    try {
      return await fn(pluginTarget);
    } finally {
      await new Promise<void>((resolve) => {
        server.close(() => resolve());
      });
      rmSync(wrapperDir, { recursive: true, force: true });
    }
  }
}

function resolveBridgeScriptPath(): string {
  const currentDir = path.dirname(fileURLToPath(import.meta.url));
  return path.join(currentDir, "local_bridge.js");
}

function computeBridgeClosureDigest(
  bridgePath: string,
  implementationId: string,
  componentIds: readonly string[],
  effectIds: readonly string[],
): string {
  const hash = createHash("sha256");
  hash.update(implementationId);
  hash.update("\0");
  hash.update(componentIds.join(","));
  hash.update("\0");
  hash.update(effectIds.join(","));
  hash.update("\0");
  if (existsSync(bridgePath)) {
    hash.update(readFileSync(bridgePath));
  }
  return `sha256:${hash.digest("hex")}`;
}
