# Telic 四语言 SDK 类型架构专项审查报告

**状态**：`proposed`（正式架构审查与演进建议；本次审查**不修改**核心协议、版本域注册表或任何 SDK/引擎 API 行为）。  
**审查基线**：`main` commit `deb1a970db7fa82d4232816dc1469c5aa28f8f64`（含最新文档体系更新）。  
**审查对象**：Rust SDK（[`crates/telic-sdk`](../crates/telic-sdk/Cargo.toml)）、Go SDK（[`sdk/go`](../sdk/go/go.mod)）、TypeScript SDK（[`sdk/typescript`](../sdk/typescript/package.json)）、Python SDK（[`sdk/python`](../sdk/python/pyproject.toml)）及相关示例（[`examples/hello-world`](../examples/hello-world/src/flow.rs)、[`examples/durable-evaluation-campaign`](../examples/durable-evaluation-campaign/src/evolution.rs)）。

---

## 1. 核心结论（Executive Summary）

**直接回答用户的核心问题：**

1. **Telic SDK 是否存在「过度弱类型」？**
   **是的，存在明显且可修复的过度弱类型，但必须严格区分三个层级——不能一概而论：**
   - **层级 A（协议与严格 JSON 回显边界）**：动态 JSON（`serde_json::Value` / `Json` / `json.RawMessage` / `any`）用于原始请求回显比对、用户自定义任意 JSON 负载及 Draft 2020-12 Schema 文档。这是**完全合理且不可破坏的设计**，源于 Telic「单一 Rust 语义核 + 跨语言相同 `PlanId` + RFC 8785 规范字节 + 严格回显关联」的核心不变量。
   - **层级 B（已冻结的闭集协议 DTO、控制命令、分页摘要与错误枚举）**：**存在大量不必要的弱类型，不符合设计预期，属于应修缺陷。** 严重度排序：**Go（严重）> Python（中高）> TypeScript（轻中）> Rust（轻）**。
   - **层级 C（应用层 Typed `Flow`/`Plan`/`Run`/`Result`/`Component`/`Effect` 与可选 Schema 派生）**：四语言目前**全部缺失**零协议变更的强类型封装层，导致真实业务代码（如 `examples/hello-world` 与 `examples/durable-evaluation-campaign`）出现大量手写 `json!({...})` Schema 重复、魔法字符串绑定名与手动 `from_value`/`json.Unmarshal`。该层适合作为**纯增量（opt-in）的 Layer 2 强类型封装**补齐，同时必须规避「Schema 生成器破坏跨语言 `PlanId` 一致性」的陷阱。

2. **Go SDK 泛型支持不足是否符合设计预期？**
   **不符合。** 核查 [`sdk/go/go.mod`](../sdk/go/go.mod) 与工具链事实：
   - `sdk/go/go.mod` 明确声明 `go 1.26.0`（[`CONTRIBUTING.md`](../CONTRIBUTING.md) 要求 Go 1.26+），当前本地工具链为 `go1.27.0`。
   - 尽管 Go 1.18 起已稳定支持泛型类型与泛型函数、Go 1.24 支持泛型类型别名、Go 1.26 放开自引用泛型约束，[`sdk/go/telic.go`](../sdk/go/telic.go) 全文 **9,793 行、121 个导出类型、120 个导出函数/方法中，导出泛型数量为 `0`**。
   - 典型反模式是 `DurableQueryPage.Items []json.RawMessage`（`sdk/go/telic.go:1472`）——Go SDK 明明在内部对 5 种分页摘要逐字段做了严格校验（`L3590–3734`），却既不导出摘要结构体，也不用 `DurableQueryPage[T any]` 返回强类型切片，明显落后于同仓 TypeScript 的 `DurableQueryPage<Item>`（`sdk/typescript/src/index.ts:669`）与 Rust 的强类型分页结构体。
   - **关于 Go 泛型方法的关键版本事实**：在 `go.mod` 声明的 `go 1.26.0` 下 Go **不支持泛型方法**；Go 1.27（2026 年 8 月发布，[`go.dev/doc/go1.27`](https://go.dev/doc/go1.27)）虽正式引入具体接收者上的泛型方法，但**仍明确禁止接口方法声明类型参数，且泛型方法不能实现接口方法**。因此 Go SDK 既不需要也不应把泛型强行挂在 `EngineTransport` 接口上；**泛型容器/句柄类型（`DurableQueryPage[T]`、`TypedPlan[In, Out]`）+ 包级泛型函数（`RunTyped[In, Out]`、`StartTyped[In, Out]`、`DecodeResult[T]`）**才是同时兼容 Go 1.26/1.27 且契合多态 `EngineTransport` 接口的惯用设计。

---

## 2. 源码量化审计总览（基线 `deb1a97`）

### 2.1 四语言工具链与类型面量化统计

| SDK | 源码文件（行数） | 声明版本 / 编译器配置 | 导出泛型数 | 闭集协议弱类型热点 | 总体类型成熟度 |
| --- | --- | --- | --- | --- | --- |
| **Rust** | [`crates/telic-sdk/src/{lib,builder,client}.rs`](../crates/telic-sdk/src/lib.rs)（6,137 行） | `rustc 1.97.1`（[`rust-toolchain.toml`](../rust-toolchain.toml)） | `1`（`DurableEngine<E = CliEngine>`，`client.rs:1871`） | 协议 DTO 全强类型；仅 `DurableEngine` 变更方法返回宽 `DurableResponse`；应用负载与 Schema 全为 `serde_json::Value`（62 处 `Value`） | **协议层 A / 应用层 C** |
| **TypeScript** | [`sdk/typescript/src/index.ts`](../sdk/typescript/src/index.ts)（7,151 行） | `typescript 7.0.2`，`strict` + `noUncheckedIndexedAccess` + `exactOptionalPropertyTypes`（[`tsconfig.json`](../sdk/typescript/tsconfig.json)） | `1`（`DurableQueryPage<Item>`，`index.ts:669`） | **0 处 `: any`**；`LiveEvolutionOutcome` 7/8 分支为 `Record<string, unknown>`（`L848–857`）；`DurableEngine` 变更方法返回宽 `DurableResponse`；应用层无泛型句柄 | **协议层 A- / 应用层 C** |
| **Python** | [`sdk/python/src/telic/__init__.py`](../sdk/python/src/telic/__init__.py)（8,111 行） | `requires-python >= 3.12`，零运行时依赖（[`pyproject.toml`](../sdk/python/pyproject.toml)） | `0`（虽 117 个 `TypedDict`/`class`，未用 PEP 695 泛型） | `92` 处 `dict[str, Any]`；`DurableCommand`/`EvolutionCommand`/`LiveEvolutionCommand`/`LiveEvolutionOutcome`/`WorkResolution` 直接别名为 `dict[str, Any]`（`L72–76`）；缺失 `PlanCandidate`/`SealedPlan`/全部 Summary `TypedDict`；`DurableQueryPage.items: list[dict[str, Any]]`（`L189`） | **协议层 C / 应用层 C-** |
| **Go** | [`sdk/go/telic.go`](../sdk/go/telic.go)（9,793 行） | `go 1.26.0`（[`sdk/go/go.mod`](../sdk/go/go.mod)），本地 `go1.27.0` | **`0`** | `127` 处 `map[string]any`、`146` 处导出 `any`；`Expression`/`Step`/`Wait` 为 `map[string]any`；`DurableQueryPage.Items` 与 `DurableResponse` / `LiveEvolutionOutcome` 大量 `json.RawMessage`；缺失全部 Summary/Boundary/Item 结构体与 `EngineTransport` 接口；错误/Profile 枚举全裸 `string` | **协议层 D+ / 应用层 D** |

---

## 3. 逐项源码证据审查：合理动态边界 vs. 不必要弱类型

### 3.1 合理且应保留的动态 JSON 边界（DO NOT 强行泛型化）

以下位置使用动态 JSON / 原始字节是 Telic 语义与安全模型所**必需**的，不应为了「消除一切 `Value`/`Json`/`any`」而破坏：

1. **Engine 严格请求回显与自定义传输层（`telic.engine/1`）**
   - 源码证据：Rust `EngineRequestSnapshot` / `EngineTransportSuccess`（[`crates/telic-sdk/src/client.rs:96-129`](../crates/telic-sdk/src/client.rs#L96-L129)）、TypeScript `EngineTransport` / `EngineTransportSuccess`（[`sdk/typescript/src/index.ts:2438-2450`](../sdk/typescript/src/index.ts#L2438-L2450)）、Python `EngineTransport(Protocol)`（[`sdk/python/src/telic/__init__.py:428-440`](../sdk/python/src/telic/__init__.py#L428-L440)）。
   - 合理理由：依据 [`sdk/AGENTS.md`](../sdk/AGENTS.md#L17-L29)，SDK 必须把实际序列化发出的精确 JSON 树（保留 omitted vs explicit `null`、数组顺序与十进制小数证据）与 Engine 成功信封回显的 `request` 逐节点比对。过早反序列化到带默认值的强类型结构体反而会抹掉字段存在性差异，破坏回显安全契约。
2. **协议层的任意用户负载字段**
   - 包括 `PlanCandidate` 运行输入、`ExecutionResult.value`（Rust `Value`、TS `Json`、Py `Json`、Go `any`/`json.RawMessage`）、`InlineData.Value`（`sdk/go/telic.go:274`）、`CriterionVerdict.evidence` / `counterexample`（`sdk/go/telic.go:727-729`）、`WaitActivation` 信号值、`CancellationCommand.reason`、`ArtifactRecord.bytes`（不透明字节）。
   - 合理理由：同一 `DurableEngine` 实例可以驱动多个不同 Schema 的 `SealedPlan`，底层 wire 必须保持 schema-polymorphic；强类型化应通过 **Layer 2 泛型句柄/编解码器**包装，而不是把 `CliEngine` 或 `DurableEngine` 单态化为只能跑一种 `In`/`Out` 类型。
3. **Draft 2020-12 JSON Schema 底层字段**
   - 合理理由：JSON Schema Draft 2020-12 允许任意对象 Schema 与布尔 Schema（`true`/`false`），底层 `PlanCandidate` 必须接受任意合法 JSON Schema 值（Rust `Value`、TS `Schema = boolean | { [key: string]: Json }`、Py `Json`）。**但 Go 使用 `map[string]any`（`sdk/go/telic.go:5300,5309,5327,6337`）连合法的布尔 Schema 都无法表达，这是一个真实缺陷。**
4. **不在 SDK 内做第二套语义归约器或本地身份哈希**
   - 合理理由：[`sdk/AGENTS.md`](../sdk/AGENTS.md#L52) 明确规定 SDK 不得计算权威 `PlanId`/`EventId` 或实现第二套 Reducer。强类型封装只能做编译期约束与边界编解码，绝不能替代 Rust 核的 `seal_plan` 与 Draft 2020-12 校验。

---

### 3.2 各 SDK 不必要弱类型的逐项源码证据

#### A. Go SDK（[`sdk/go/telic.go`](../sdk/go/telic.go)）— 问题最集中

| # | 位置 | 现状代码 | 问题定性与跨 SDK 落差 |
| --- | --- | --- | --- |
| G1 | `L268`, `L5316`, `L6409` | `type Expression map[string]any`<br>`type Step map[string]any`<br>`func (b *FlowBuilder) Wait(site string, wait map[string]any, bind ...string)` | **严重（Boundary 2）**：`Expression`（5 变体）、`Step`（5 变体）、`WaitSpec`（3 变体）是完全闭合的 `telic.ir/1` AST，Rust 是 `enum`、TS 是 discriminated union，唯独 Go 退化为 `map[string]any`，无任何构造函数，拼错 `"kind"`/`"binding"` 编译期零提示。 |
| G2 | `L1469-1474`, `L3590-3734`, `L7597-7652` | `type DurableQueryPage struct { ... Items []json.RawMessage ... }`<br>5 个 `Run*Page` 方法全返回 `DurableQueryPage` | **严重（Boundary 2）**：Go 内部已手写 5 个 `validateDurable*SummaryRaw`（`L3590-3734`）逐字段校验，却不导出 `DurableRunIndexSummary`/`DurableWaitSummary`/`DurableEffectSummary`/`DurableOccurrenceSummary`/`DurableAttemptSummary`，也不使用 Go 1.18+ `DurableQueryPage[T]`；调用方每次翻页都得手写结构体并二次 `json.Unmarshal`。 |
| G3 | `L1692-1702`, `L7588-7740` | `type DurableResponse struct { Type string; Boundary json.RawMessage; Receipt json.RawMessage; Current json.RawMessage; Item json.RawMessage; ... }`<br>`Start`/`RunCurrent`/`RunItem`/`Resume`/`Takeover`/`Signal`/`Release`/`ResolveEffect`/`Cancel` 全部返回 `(DurableResponse, error)` | **严重（Boundary 2）**：每个方法的返回变体在协议中 100% 静态确定（例如 `Signal` 必然返回 `WaitActivationReceipt`、`Cancel` 必然返回 `RunCancellationReceipt`、`RunCurrent` 必然返回 `DurableRunCurrentRead`），Go 却退回一个含 4 个 `json.RawMessage` 的巨型结构体，丢失所有编译期类型信息。 |
| G4 | `L2012-2021` | `type LiveEvolutionOutcome struct { Result string; Revision json.RawMessage; Linked json.RawMessage; Receipt json.RawMessage; Edge json.RawMessage; Pin *OccurrencePin; Comparison json.RawMessage; Transition json.RawMessage }` | **中高（Boundary 2）**：8 个闭集结果分支里 7 个退化为 `json.RawMessage`（只有 `Pin` 给了结构体）。 |
| G5 | `L75-85`, `L5289-5295`, `L725-733`, `L5893-5904` | `EngineFailure.Category/Phase/ContractSide/RetryDisposition string`<br>`EffectProfile.Mutation/Dispatch/Reconciliation string`<br>`CriterionVerdict.Status string`、`ExecutionOutcome.Status string` | **中高（Boundary 2）**：全套闭集枚举全部为裸 `string` 且零常量定义。更严重的是 `DurableEngine.ObserveClock`（`L7570`）在缺少 Clock 时返回裸 `fmt.Errorf("durable Clock target is missing")` 而非 `EngineFailure`，与 Rust（`client.rs:1986`）、TS（`index.ts:2822`）、Python（`__init__.py:3019`）不一致。 |
| G6 | `L7556-7565` & `telic_test.go:465` | `type DurableEngine struct { ... Transport CliEngine ... }`（全文件 0 个 `interface` 定义） | **严重（架构一致性）**：Go 是四语言中唯一缺失 `EngineTransport` 接口的 SDK，连自身单测（`telic_test.go:465`）都要在临时目录生成 shell 脚本假装 CLI 进程来测试自定义响应，直接违背 [`AGENTS.md`](../AGENTS.md) 的公共自定义传输契约。 |
| G7 | `L5300-5301`, `L5309-5310`, `L5327-5328`, `L6337` | `InputSchema map[string]any`, `OutputSchema map[string]any` | **中（协议表达力缺口）**：Draft 2020-12 合法布尔 Schema（`true`/`false`）无法用 `map[string]any` 表示（TS 有 `Schema = boolean \| { [key: string]: Json }`，Rust 有 `Value`）。 |
| G8 | `L5858-5865`, `L6921`, `L7588`, `L7784` | `ExecutionResult.Value any`、`CliEngine.Run(..., input any, ...)`、`DurableEngine.Start(..., input any, ...)`，零泛型封装 | **中（Boundary 3）**：无 `TypedPlan[In, Out]`、`RunTyped[In, Out]`、`StartTyped[In, Out]`、`DecodeResult[T]`、`DecodeArtifact[T]`，业务代码只能手动传递 `any` + 手动反序列化。 |

#### B. Python SDK（[`sdk/python/src/telic/__init__.py`](../sdk/python/src/telic/__init__.py)）

| # | 位置 | 现状代码 | 问题定性 |
| --- | --- | --- | --- |
| P1 | `L72-76` | `WorkResolution = dict[str, Any]`<br>`EvolutionCommand = dict[str, Any]`<br>`LiveEvolutionCommand = dict[str, Any]`<br>`LiveEvolutionOutcome = dict[str, Any]`<br>`DurableCommand = dict[str, Any]` | **中高（Boundary 2）**：五大核心闭集命令/结果联合体直接放弃静态类型，mypy/pyright 无法检查任何字段拼写或变体穷尽。 |
| P2 | `L186-198`, `L3047-3110` | `class DurableQueryPage(TypedDict): items: list[dict[str, Any]]`<br>`DurableRunCurrentResponse.current: dict[str, Any] \| None`<br>`run_item(...) -> dict[str, Any]` | **中高（Boundary 2）**：`pyproject.toml` 已要求 Python `>=3.12`，官方 [`typing.python.org`](https://typing.python.org/en/latest/spec/typeddict.html) 与 PEP 695 完整支持泛型 `TypedDict`（`class DurableQueryPage[T](TypedDict, total=True)`），却未定义 6 个 Summary/Current `TypedDict`，导致全部查询返回 `dict[str, Any]`。 |
| P3 | `L1098-1245`, `L2481`, `L2654`, `L3004-3176` | `FlowBuilder` 接收裸 `dict[str, Json]`/`dict[str, Any]`，`.finish()` / `CliEngine.seal()` / `DurableEngine.start/resume/takeover/signal/release/resolve_effect/cancel` 全返回 `dict[str, Any]` | **中高（Boundary 2）**：完全缺失 `PlanCandidate`、`SealedPlan`、`Expression`、`WaitSpec`、`Step`、`EffectProfile`、`DurableBoundary`、`DurableResponse` `TypedDict` 定义。 |
| P4 | 全文件 | 零 PEP 695 泛型封装、零 `dataclass` 编解码/Schema 辅助 | **中（Boundary 3）**：应用层输入输出全部落回 `Json` / `dict[str, Any]`。 |

#### C. TypeScript SDK（[`sdk/typescript/src/index.ts`](../sdk/typescript/src/index.ts)）

| # | 位置 | 现状代码 | 问题定性 |
| --- | --- | --- | --- |
| T1 | `L847-857` | `LiveEvolutionOutcome` 中 7/8 分支使用 `Record<string, unknown>`（`revision`/`linked`/`receipt`/`edge`/`comparison`/`transition`） | **中（Boundary 2）**：与同文件其他 150+ 个严格 discriminated union 形成明显断层。 |
| T2 | `L2809-3010` | `start`/`resume`/`takeover`/`signal`/`release`/`resolveEffect`/`cancel` 均返回宽联合 `Promise<DurableResponse>` | **轻中（Boundary 2）**：同类的 `runIndexPage`（`L2857`）与 `runCurrent`（`L2870`）已收窄返回类型，变更方法却未收窄，迫使调用方反复写 `if (res.type !== "wait_activated") throw ...`。 |
| T3 | `L1239`, `L1244`, `L1292`, `L2611` | `FlowBuilder`、`SealedPlan`、`ExecutionResult.value: Json`、`CliEngine.run(..., input: Json, ...)` 无可选泛型参数与 Standard Schema 适配 | **中（Boundary 3）**：TypeScript 生态强项是类型推导，但当前无法把输入/输出类型从 Flow 声明贯穿到 `run`/`start` 结果，也未对接零依赖的 Standard Schema / Standard JSON Schema 接口。 |

#### D. Rust SDK（[`crates/telic-sdk`](../crates/telic-sdk/src/lib.rs)）

| # | 位置 | 现状代码 | 问题定性 |
| --- | --- | --- | --- |
| R1 | [`client.rs:2014-2041`](../crates/telic-sdk/src/client.rs#L2014-L2041), `L2223-2344` | `DurableEngine::start/resume/takeover/signal/release/resolve_effect/cancel` 均返回 `EngineResult<DurableResponse>` | **轻中（Boundary 2）**：`start()` 在 `L2035` 内部已经匹配校验了 `DurableResponse::RunBoundary { boundary }`，随后又返回宽泛的 `DurableResponse`，迫使调用方再次 `match` 同一枚举；`signal`/`cancel`/`resolve_effect` 同理。 |
| R2 | [`builder.rs:23-214`](../crates/telic-sdk/src/builder.rs#L23-L214), [`client.rs:315-321`](../crates/telic-sdk/src/client.rs#L315-L321), [`examples/hello-world/src/flow.rs:13-68`](../examples/hello-world/src/flow.rs#L13-L68), [`examples/durable-evaluation-campaign/src/evolution.rs:18-112`](../examples/durable-evaluation-campaign/src/evolution.rs#L18-L112) | 全部输入/输出/Schema 为裸 `serde_json::Value`，绑定名/组件 ID 为裸字符串；示例手写近百行 `json!({...})` Schema 与 `model.rs` 中的 `#[derive(Serialize, Deserialize)]` 结构体完全脱节 | **中（Boundary 3）**：Rust 本具零成本幻影类型（`PhantomData`）与 `serde` + 可选 `schemars` 优势，目前完全未暴露可选的 `TypedPlan<In, Out>`、`Binding<T>`、`run_typed<In, Out>`、`decode_artifact<T>` 或 `feature = "schemars"`。 |
| R3 | [`examples/hello-world/src/plugin.rs:77-86`](../examples/hello-world/src/plugin.rs#L77-L86) | `PluginHost::invoke` 内手写 `input.get("name").and_then(Value::as_str)` | **轻（Boundary 3）**：缺少可选的强类型组件/效应路由辅助（`TypedPluginRouter`），但底层 `PluginHost` 保持 `Value` 是完全正确的。 |

---

## 4. 官方语言规范与成熟框架 SDK 对照研究

### 4.1 四语言官方能力核查

1. **Go 语言（[`go.dev/ref/spec`](https://go.dev/ref/spec)、[`go.dev/doc/go1.24`](https://go.dev/doc/go1.24)、[`go.dev/doc/go1.26`](https://go.dev/doc/go1.26)、[`go.dev/doc/go1.27`](https://go.dev/doc/go1.27)）**
   - **Go 1.18–1.26**（`sdk/go/go.mod` 当前锁定 **`go 1.26.0`**）：完整支持泛型类型（`type DurableQueryPage[T any] struct`）、泛型函数（`func RunTyped[In, Out any](engine EngineTransport, ...)`）、泛型类型别名（Go 1.24）、自引用类型约束（Go 1.26）；**不支持泛型方法**。
   - **Go 1.27**（2026 年 8 月发布）：正式支持**具体类型上的泛型方法**（如 `func (r *Rand) N[Int intType](n Int) Int`），但官方发布说明明确指出：**接口方法不得声明类型参数，且泛型方法不能实现接口方法**（*"methods of interfaces may not declare type parameters nor can interface methods be implemented by generic methods"*）。
   - **对 Telic Go SDK 的决定性启示**：
     - 即使未来将 `go.mod` 升级到 `1.27`，`type EngineTransport interface` 仍不能拥有泛型方法。
     - 因此 **「泛型容器/句柄结构体 + 包级泛型函数」** 不仅兼容当前 `go 1.26.0`，而且在 Go 1.27+ 下也是唯一能同时工作在 `CliEngine` 和自定义 `EngineTransport` 上的惯用模式！

2. **Rust（[`doc.rust-lang.org/nomicon/phantom-data.html`](https://doc.rust-lang.org/nomicon/phantom-data.html)、[`serde.rs`](https://serde.rs/)、[`docs.rs/schemars`](https://docs.rs/schemars/)）**
   - 通过 `PhantomData<fn(In) -> Out>` 构造零运行时开销的 `TypedPlan<In, Out>` / `ComponentKey<In, Out>` / `Binding<T>`；通过 `Serialize` + `DeserializeOwned` 实现边界编解码；通过**可选 Cargo feature**（`schemars` 默认关闭，`SchemaSettings::draft2020_12()`）支持按需派生 Draft 2020-12 Schema，不污染 `telic-core` 依赖图。

3. **TypeScript（[`typescriptlang.org/docs/handbook/2/generics.html`](https://www.typescriptlang.org/docs/handbook/2/generics.html)、[`standardschema.dev`](https://standardschema.dev/)）**
   - `sdk/typescript` 已开启 `strict` + `exactOptionalPropertyTypes` + `noUncheckedIndexedAccess` + TypeScript 7。最契合的生态标准是 **Standard Schema / Standard JSON Schema**（`~standard` 结构协议，**零运行时依赖**）：用户传入 Zod、Valibot 或 ArkType Schema 时，SDK 自动同时获得静态 `In`/`Out` 类型推导与 Draft 2020-12 JSON Schema，同时不绑定任何特定校验库。

4. **Python（[`peps.python.org/pep-0695/`](https://peps.python.org/pep-0695/)、[`peps.python.org/pep-0655/`](https://peps.python.org/pep-0655/)、[`typing.python.org/en/latest/spec/typeddict.html`](https://typing.python.org/en/latest/spec/typeddict.html)）**
   - `sdk/python` 要求 Python `>=3.12` 且坚持零运行时依赖。PEP 695 完整支持泛型类、泛型函数与**泛型 `TypedDict`**（`class DurableQueryPage[T](TypedDict, total=True)`，已在本地实测通过），配合 PEP 655（`Required`/`NotRequired`）可消除大量 `_Required`/`total=False` 样板，并可为标准库 `dataclass` 提供零依赖编解码辅助。

### 4.2 成熟框架 SDK 类型设计对照

| 成熟框架 | 官方参考 | 关键设计模式 | 对 Telic 的直接借鉴与边界取舍 |
| --- | --- | --- | --- |
| **Temporal SDKs** (Go / TS / Python) | [Temporal Go SDK (`pkg.go.dev`)](https://pkg.go.dev/go.temporal.io/sdk)、[Temporal TypeScript SDK](https://docs.temporal.io/develop/typescript)、[Temporal Python SDK](https://docs.temporal.io/develop/python)、[Data Converters](https://docs.temporal.io/dataconversion) | 底层 wire 为语言无关 `Payload` 字节；用户层用强类型函数句柄（TS `proxyActivities<typeof activities>()`、Python `execute_workflow(MyWorkflow.run, arg)`、Go `WorkflowRun.Get(ctx, &out)`）+ 可插拔 `DataConverter` 隔离编解码。 | **采用**：把 wire 负载与用户类型解耦，提供 `TypedPlan`/`DecodeResult`；**不采用**：不以宿主语言函数体作为重放语义（Telic 的规范权威是 `telic.ir/1`）。 |
| **Kubernetes `client-go` & `apimachinery`** | [`k8s.io/client-go`](https://pkg.go.dev/k8s.io/client-go)、[`unstructured`](https://pkg.go.dev/k8s.io/apimachinery/pkg/apis/meta/v1/unstructured)、[`runtime.RawExtension`](https://pkg.go.dev/k8s.io/apimachinery/pkg/runtime#RawExtension) | **显式双层分离**：闭集已知 API 对象一律强类型结构体（`v1.Pod`、`Clientset`）；真正动态/扩展点才用 `unstructured.Unstructured` 与 `runtime.RawExtension`。 | **直接对标 Telic**：Telic Go SDK 错把本该像 `v1.Pod` 一样的闭集对象（`Expression`/`Step`/`DurableWaitSummary`/`DurableBoundary`）写成了 `unstructured`（`map[string]any` / `json.RawMessage`）！应当严格收敛 `json.RawMessage` 只留在 `RawExtension` 等价的动态负载位。 |
| **OpenTelemetry Go API** | [`go.opentelemetry.io/otel/attribute`](https://pkg.go.dev/go.opentelemetry.io/otel/attribute) | 拒绝把有界结构退化为 `map[string]any`，改用带显式 `Type` 枚举标签与类型安全构造函数（`attribute.String(...)`、`attribute.Int64(...)`）的封闭值联合体，兼顾类型安全、零误拼与低分配。 | **直接对标 Telic Go**：用封闭构造器替换 Go 的 `Expression` / `Step` / `WaitSpec` / `Schema` 裸 `map[string]any`（如 `InputExpr()`、`BindingExpr("msg")`、`CallStep(...)`、`SignalWait(...)`），彻底消除手写 JSON 键名。 |

---

## 5. 真实 API 前后对比示例（现状 vs. 建议）

### 5.1 Go SDK：消除闭集弱类型 + 引入惯用泛型（100% 兼容 `go 1.26.0`）

**现状（`sdk/go/telic.go` + `sdk/go/README.md`）**：

```go
// 1. 手写 map[string]any 表达闭集 IR、Schema 与 Wait；无法表达布尔 Schema
candidate := telic.NewFlow("hello", map[string]any{}, map[string]any{}).
    Component("example.echo", map[string]any{}, map[string]any{}, "telic.component-output/1", map[string]string{"capability": "echo"}).
    Call("call.echo", "example.echo", telic.Expression{"kind": "input"}, "message").
    Wait("wait.ack", map[string]any{"kind": "signal", "key": "ack", "consume_once": true}).
    Finish(telic.Expression{"kind": "binding", "name": "message"})

// 2. 分页查询返回 []json.RawMessage，调用方被迫重复定义结构体并二次 Unmarshal
page, err := durable.RunWaitPage("run:1", opts)
for _, raw := range page.Items {
    var w map[string]any // 无官方 DurableWaitSummary 类型
    _ = json.Unmarshal(raw, &w)
}

// 3. 启动/执行返回宽泛 DurableResponse / any，无法注入自定义 EngineTransport
resp, err := durable.Start("run:1", candidate, map[string]any{"text": "hi"}, claim)
if resp.Type == "run_boundary" { /* 手动解码 resp.Boundary (json.RawMessage) */ }
```

**建议（Boundary 2 强类型 + Layer 2 泛型类型与包级泛型函数）**：

```go
type EchoInput struct { Text string `json:"text"` }
type EchoOutput struct { Message string `json:"message"` }

// 1. 封闭构造器 + 支持布尔/对象的 Schema + 可选类型化引用
echoComp := telic.ComponentRef[EchoInput, EchoOutput]{
    ID: "example.echo", OutputArtifactKind: telic.ComponentOutputArtifactKind,
}
candidate := telic.NewFlow("hello", telic.ObjectSchema(nil), telic.ObjectSchema(nil)).
    Component(echoComp.ID, telic.ObjectSchema(nil), telic.ObjectSchema(nil), echoComp.OutputArtifactKind, map[string]string{"capability": "echo"}).
    Call("call.echo", echoComp.ID, telic.InputExpr(), "message").
    Wait("wait.ack", telic.SignalWait("ack", true)).
    Finish(telic.BindingExpr("message"))

// 2. 分页查询直接返回强类型泛型页 DurableQueryPage[DurableWaitSummary]
waitPage, err := durable.RunWaitPage("run:1", opts)
for _, w := range waitPage.Items {
    fmt.Println(w.WaitID, w.State) // 编译期字段检查，零二次 Unmarshal
}

// 3. 包级泛型函数 + TypedPlan[In, Out] + 多态 EngineTransport 接口（兼容 Go 1.26 与 Go 1.27）
plan, err := telic.SealTyped[EchoInput, EchoOutput](transport, candidate)
outcome, err := telic.RunTyped(transport, plan, EchoInput{Text: "hi"}, plugin, "run:1")
if outcome.Status == telic.ExecutionStatusCompleted {
    fmt.Println(outcome.Result.Value.Message) // 强类型 EchoOutput！
}

// 4. 结构化错误类型枚举（配合 errors.As）
var failure telic.EngineFailure
if errors.As(err, &failure) && failure.Category == telic.FailureCategoryUnknownWorldOutcome &&
    failure.RetryDisposition == telic.RetryDispositionReconcile {
    // 进入对账逻辑，无魔法字符串
}
```

### 5.2 Rust SDK：零成本幻影句柄 + 收窄返回 + 可选 `schemars`

**现状（`examples/hello-world/src/flow.rs` + `crates/telic-sdk/src/client.rs`）**：

```rust
// 手写 json!({...}) Schema，字符串绑定名，run() 传 &Value，start() 返回宽泛 DurableResponse
let outcome = engine.run(&plan, &json!({"name": "Ada"}), &plugin, "run:1")?;
let msg = outcome.into_completed()?.value["message"].as_str(); // 运行期取值
let resp: DurableResponse = durable.start("run:1", candidate, json!({"name": "Ada"}), claim)?;
let DurableResponse::RunBoundary { boundary } = resp else { unreachable!() };
```

**建议（纯增量 Layer 2 + 窄返回方法）**：

```rust
#[derive(Serialize, Deserialize)] // 若启用 feature = "schemars"，可加 #[derive(JsonSchema)]
struct GreetIn { name: String }
#[derive(Serialize, Deserialize)]
struct GreetOut { message: String }

// 1. 强类型组件/绑定句柄与 TypedPlan<In, Out>
let greet = ComponentKey::<GreetIn, GreetOut>::new("example.greet", COMPONENT_OUTPUT_ARTIFACT_KIND);
let plan: TypedPlan<GreetIn, GreetOut> = engine.seal_typed(candidate)?;

// 2. 编译期校验入参类型并自动解码出参（复用底层严格 JSON 通道，零协议变动）
let outcome: TypedExecutionOutcome<GreetOut> =
    engine.run_typed(&plan, &GreetIn { name: "Ada".into() }, &plugin, "run:1")?;
let out: GreetOut = outcome.into_completed()?.value;

// 3. 窄返回 DurableBoundary（不再把已知变体重新装箱进 DurableResponse）
let boundary: DurableBoundary = durable.start_run("run:1", candidate, input, claim)?;
```

### 5.3 TypeScript SDK：补齐 `LiveEvolutionOutcome` + 窄返回 + 零依赖 Standard Schema

**现状（`sdk/typescript/src/index.ts`）**：

```ts
const res: DurableResponse = await durable.signal(actId, "k", ["w1"], { ok: true });
if (res.type !== "wait_activated") throw new Error("unreachable");
const receipt = res.receipt;

const commit = await durable.evolve(cmd);
if (commit.receipt.outcome.result === "patch_applied") {
  const edge = commit.receipt.outcome.edge; // Record<string, unknown>！
}
```

**建议**：

```ts
// 1. 变更方法直接返回已校验的窄类型
const receipt: WaitActivationReceipt = await durable.signal(actId, "k", ["w1"], { ok: true });

// 2. LiveEvolutionOutcome 全部分支强类型化（零 Record<string, unknown>）
if (commit.receipt.outcome.result === "patch_applied") {
  const edge: PlanEdge = commit.receipt.outcome.edge; // 完整类型提示
}

// 3. 可选泛型 TypedPlan<In, Out> + Standard JSON Schema 零依赖适配（Zod / Valibot / ArkType 通用）
const plan: TypedPlan<GreetIn, GreetOut> = await engine.sealTyped<GreetIn, GreetOut>(candidate);
const outcome: TypedExecutionOutcome<GreetOut> = await engine.runTyped(plan, { name: "Ada" }, plugin, "run:1");
```

### 5.4 Python SDK：PEP 695 泛型 `TypedDict` + 消除 92 处 `dict[str, Any]`

**现状（`sdk/python/src/telic/__init__.py`）**：

```python
page: DurableQueryPage = durable.run_wait_page("run:1", opts)
# page["items"] 类型为 list[dict[str, Any]]，毫无字段补全
cmd: DurableCommand = DurableControlBuilder.cancel_run("c1", "run:1", {"why": "stop"})
# DurableCommand = dict[str, Any]
```

**建议（基于 Python 3.12+ PEP 695 & PEP 655，保持零运行时依赖）**：

```python
class DurableQueryPage[T](TypedDict, total=True):
    observed_revision: str
    source_root: str
    items: list[T]
    next_cursor: DurablePageCursor | None

# 精确返回类型：DurableQueryPage[DurableWaitSummary]
page = durable.run_wait_page("run:1", opts)
first_wait: DurableWaitSummary = page["items"][0]

# 可选强类型 Plan 包装与 dataclass 编解码辅助（零第三方依赖）
plan: TypedPlan[GreetIn, GreetOut] = engine.seal_typed(candidate, GreetIn, GreetOut)
outcome: TypedExecutionOutcome[GreetOut] = engine.run_typed(plan, GreetIn(name="Ada"), plugin, "run:1")
```

---

## 6. Schema 生成的风险边界与设计纪律

自动化 Schema 生成（Rust `schemars`、Go `invopop/jsonschema`、TypeScript Zod/Valibot/Standard JSON Schema、Python `pydantic`/dataclass）能显著减少像 [`examples/durable-evaluation-campaign/src/evolution.rs`](../examples/durable-evaluation-campaign/src/evolution.rs#L18-L112) 那样 100 行手写 `json!({...})` 的样板，但在 Telic 中存在**一条不可妥协的架构红线**：

> **在 Telic 中，`PlanId = sha256(RFC8785(PlanCandidate))`，而每个定义/组件/效应的 JSON Schema 原样参与 `PlanId` 哈希。**

因此自动 Schema 生成必须受以下四条纪律约束：

1. **绝不进入核心或强制依赖**：Rust 通过 `feature = "schemars"` 可选开启；TS 通过零依赖 Standard Schema 接口接入；Python 保持核心零依赖（可选标准库 `dataclass` 辅助或独立适配包）；Go 不引入第三方反射库进核心 `sdk/go/go.mod`。
2. **明确区分「单语言应用」与「跨语言共享 Plan」**：
   - 跨语言共享同一 `PlanId` 时，**禁止**分别由四套语言的 Schema 生成器各自生成 Schema（不同生成器输出的 `$schema`、`title`、`$defs`、数字范围几乎必然不同，导致 `PlanId` 分裂）；权威源应是统一冻结的 JSON Schema 文件或 `telic.manifest/1`。
   - 单语言内部使用时，必须配套类似 `examples/hello-world/src/flow.rs:76` 的黄金快照测试固定 `PlanId`，防止升级 Schema 生成库意外触发 Plan 版本漂移。
3. **强制 Draft 2020-12 规范化与严格性**：生成的 Schema 必须剥离非确定性元数据（如绝对文件路径、非必要 `title`/`$schema`），并拒绝外部 `$ref` 与超出 53-bit 安全整数边界的约束，确保通过 `telic-core` 密封器。
4. **保持手动 `Schema` 入口为一等公民**：Layer 1 始终允许直接传入显式 Draft 2020-12 Schema（含布尔 Schema `true`/`false`）。

---

## 7. 跨 SDK 一致性、向后兼容与版本域影响评估

### 7.1 跨 SDK 一致性矩阵（目标态）

| 能力面 | Rust | TypeScript | Python | Go（目标态） |
| --- | --- | --- | --- | --- |
| 自定义 `EngineTransport` 完整回显接缝 | `trait Engine` | `interface EngineTransport` | `Protocol EngineTransport` | **补齐** `interface EngineTransport` |
| 闭集 IR AST（`Expression`/`Step`/`WaitSpec`/`EffectProfile`） | `enum`/`struct` | Discriminated union | **补齐** `TypedDict` + `Literal` union | **补齐** 封闭构造器 + 强类型枚举常量 |
| 布尔 + 对象 Draft 2020-12 `Schema` | `serde_json::Value` | `Schema` (`bool \| obj`) | `Json` (`bool \| dict`) | **补齐** `Schema` 封装类型 |
| 强类型分页摘要（5 类 `Run*Page`） | `DurableRun*Page` | `DurableQueryPage<Item>` | **补齐** `DurableQueryPage[T]` | **补齐** `DurableQueryPage[T]` + 5 个 Summary 结构体 |
| 变更操作窄返回（`Start`/`Signal`/`Cancel`/`ResolveEffect`） | **补齐** 窄返回 | **补齐** 窄返回 | **补齐** 窄返回 `TypedDict` | **补齐** 窄返回结构体 |
| `LiveEvolutionOutcome` 全分支强类型 | 已有 `enum` | **补齐** 替换 `Record<string, unknown>` | **补齐** `TypedDict` union | **补齐** 强类型字段替换 `json.RawMessage` |
| `EngineFailure` 闭集枚举 + 全路径一致返回 | 已有 `enum` | 已有 string literal union | 已有 `Literal` | **补齐** 枚举常量 + 修复 `ObserveClock` `fmt.Errorf` |
| 可选 Layer 2 `TypedPlan`/`RunTyped`/`DecodeResult` | **新增** 零成本幻影类型 | **新增** 泛型 + Standard Schema | **新增** PEP 695 泛型 | **新增** 泛型句柄 + 包级泛型函数（兼容 Go 1.26） |

### 7.2 向后兼容与版本域（`versioning/version-domains.json`）影响

- **协议与版本域影响：零（0 处协议/Schema 变更）**。
  - `telic.ir/1`、`telic.engine/1`、`telic.plugin/1`、`telic.durable-control/1`、`telic.live-evolution-control/1` 及全部 341 个注册版本域的线上 JSON 字节、字段存在性、严格回显规则与错误码**完全不变**。
  - 仅在最终实施合并阶段按仓库常规刷新 `versioning/version-domains.json` 的 `source_snapshot_digest`。
- **源码级兼容性窗口分析**：
  - 当前仓库处于 `0.1.0` **unreleased source candidate** 阶段（尚未发布 `/1` 公开包，参见 [`docs/conformance.md`](conformance.md)）。
  - 这意味着 **P0/P1 的 Boundary-2 破坏性类型清理（尤其是 Go SDK 的 `DurableQueryPage[T]`、`EngineTransport`、窄返回与 `Expression`/`Step`/`WaitSpec` 构造器）应当在首次发布前一次到位**，避免发版后被历史弱类型签名永久锁死。
  - **P2 的 Layer 2 泛型封装与可选 Schema 派生为 100% 纯增量 API**，不影响任何现有调用方。

---

## 8. 分阶段实施优先级与可执行验收指标

### 阶段规划（不修改引擎语义与任何线协议）

| 优先级 | 范围 | 具体改动项 | 实施风险与兼容性 |
| --- | --- | --- | --- |
| **P0（发版前必做 — 消除 Go 结构性缺口与错误不一致）** | [`sdk/go/telic.go`](../sdk/go/telic.go) | 1. 导出 `EngineTransport` 接口，`DurableEngine.Transport` 改为 `EngineTransport`（默认 `CliEngine`）；<br>2. 导出 5 个 Summary 结构体 + `DurableRunCurrent` + `DurableBoundary` + `DurableRunItem`，`DurableQueryPage[T any]` 泛型化；<br>3. 修复 `ObserveClock` 返回结构化 `EngineFailure`，并为 `EngineFailure`/`EffectProfile`/`CriterionVerdict`/`ExecutionOutcome` 补充强类型字符串枚举常量；<br>4. 为 `Expression`/`Step`/`WaitSpec`/`Schema` 提供封闭构造器（支持布尔 Schema）。 | 破坏 Go 未发布源码签名；零协议变更；风险低（现有 214 KB `telic_test.go` 完整护航）。 |
| **P1（发版前强烈建议 — 闭集协议四语言对齐）** | `sdk/go`、`sdk/python`、`sdk/typescript`、`crates/telic-sdk` | 1. 补齐 Go/TS/Python 的 `LiveEvolutionOutcome` 全分支强类型定义；<br>2. Python 消除 `L72–76` 的 `dict[str, Any]` 别名，补齐 `PlanCandidate`/`SealedPlan`/全部 Summary `TypedDict` 并引入 PEP 695 `DurableQueryPage[T]`；<br>3. 四语言统一收窄 `DurableEngine` 变更方法返回类型（`start`/`resume`/`takeover`/`release` -> `DurableBoundary`，`signal` -> `WaitActivationReceipt`，`resolve_effect` -> `EffectResolutionReceipt`，`cancel` -> `RunCancellationReceipt`；保留 `execute_durable` 返回完整 `DurableResponse`）。 | 收窄返回值属于未发布期 API 整理；显著降低调用方样板与运行期断言。 |
| **P2（增量能力 — Layer 2 应用域泛型层）** | 四语言 SDK + 新增文档/示例 | 1. Go：`TypedPlan[In, Out]`、`ComponentRef[In, Out]`、`EffectRef[In, Out]` + 包级 `SealTyped`/`RunTyped`/`StartTyped`/`DecodeResult`/`DecodeArtifact`（兼容 `go 1.26.0`）；<br>2. Rust：`TypedPlan<In, Out>`、`ComponentKey<In, Out>`、`Binding<T>`、`run_typed`/`start_typed`/`decode_artifact_json`；<br>3. TS：`TypedPlan<In, Out>`、`TypedExecutionOutcome<Out>`、`sealTyped`/`runTyped`/`startTyped`；<br>4. Python：PEP 695 `TypedPlan[In, Out]`、`seal_typed`/`run_typed`/`decode_result`。 | 100% 纯增量，零破坏；严格保持底层 wire 字节与回显一致。 |
| **P3（按需生态增强 — 可选 Schema 集成）** | Rust optional feature / TS Standard Schema / Py dataclass helper | 1. Rust 增加默认关闭的 `features = ["schemars"]`（Draft 2020-12 导出 + 黄金快照警示）；<br>2. TS 支持零依赖 Standard JSON Schema（`~standard`）入参；<br>3. Python 提供零依赖 `dataclass` 编解码与基础 Schema 辅助；<br>4. 新增「强类型 Flow 端到端」四语言示例与文档章节。 | 零核心依赖污染；需附带跨语言 `PlanId` 稳定性说明与测试。 |

### 可执行验收指标（实施阶段的硬门禁）

若批准按 P0 -> P3 实施，每一阶段必须通过以下客观可量化的验收标准：

1. **量化静态类型指标**：
   - Go：导出 `DurableQueryPage[T]`、5 个 Summary 结构体、`EngineTransport` 接口、`Schema` 类型及枚举常量；闭集协议结构体中 `map[string]any` 与非负载 `json.RawMessage` 归零；`go vet ./...` 与 `go test ./...` 在 `go 1.26` 目标版本下 100% 通过。
   - Python：`sdk/python/src/telic/__init__.py` 中 `L72–76` 等闭集协议别名的 `dict[str, Any]` 归零；引入 `pyright` / `mypy --strict` 对 SDK 与类型测试文件零报错。
   - TypeScript：`LiveEvolutionOutcome` 中 `Record<string, unknown>` 归零；`pnpm --dir sdk/typescript run build`（`strict` + `exactOptionalPropertyTypes` + `noUncheckedIndexedAccess`）与 `pnpm test` 零错误。
   - Rust：`cargo clippy --all-targets -- -D warnings` 与 `cargo test -p telic` 全绿；若启用 P3 `schemars`，分别验证 `--no-default-features` 与 `--features schemars` 双矩阵编译通过。
2. **协议与跨语言一致性不变量（零退化）**：
   - `./scripts/verify-protocol.sh` 与 `./scripts/verify-sdk.sh` 全量通过（四语言对同一候选生成字节级相同 `PlanId`、严格回显比对、负向畸形响应拒绝、精确 53-bit 整数与 omitted-vs-null 校验全部通过）。
   - Go 新增纯内存 `EngineTransport` 单元测试，证明不再需要依赖临时 shell 脚本模拟自定义传输。
   - 新增「Layer 2 强类型封装与 Layer 1 原始调用产生完全一致 `PlanId` 与规范字节」的跨语言等价回归测试。
3. **版本域与文档闭环**：
   - `python3 scripts/validate_docs.py` 与 `uv run --project sdk/python --frozen python scripts/version_domains.py verify-source-closure`（合并前刷新 `source_snapshot_digest`）通过，且 341 个版本域定义零破坏性变动。

---

## 9. 参考官方来源

- **Go 官方规范与版本发布说明**：
  - [The Go Programming Language Specification](https://go.dev/ref/spec)
  - [Go 1.24 Release Notes — Generic Type Aliases](https://go.dev/doc/go1.24)
  - [Go 1.26 Release Notes — Self-referential Type Constraints](https://go.dev/doc/go1.26)
  - [Go 1.27 Release Notes — Generic Methods & Interface Restrictions](https://go.dev/doc/go1.27)
- **Rust 官方文档与生态**：
  - [The Rustonomicon — `PhantomData`](https://doc.rust-lang.org/nomicon/phantom-data.html)
  - [Serde Official Documentation](https://serde.rs/)
  - [`schemars` — JSON Schema Draft 2020-12 for Rust](https://docs.rs/schemars/)
- **TypeScript 与 Standard Schema**：
  - [TypeScript Handbook — Generics & Narrowing](https://www.typescriptlang.org/docs/handbook/2/generics.html)
  - [Standard Schema Specification](https://standardschema.dev/)
- **Python 官方类型规范**：
  - [PEP 695 — Type Parameter Syntax](https://peps.python.org/pep-0695/)
  - [PEP 655 — Marking Individual `TypedDict` Items as Required or Not-Required](https://peps.python.org/pep-0655/)
  - [Python Typing Specification — Generic `TypedDict`](https://typing.python.org/en/latest/spec/typeddict.html)
- **成熟框架 SDK 参考**：
  - [Temporal Go SDK (`pkg.go.dev/go.temporal.io/sdk`)](https://pkg.go.dev/go.temporal.io/sdk) · [Temporal TypeScript SDK](https://docs.temporal.io/develop/typescript) · [Temporal Python SDK](https://docs.temporal.io/develop/python) · [Temporal Data Conversion](https://docs.temporal.io/dataconversion)
  - [Kubernetes `client-go`](https://pkg.go.dev/k8s.io/client-go) · [`k8s.io/apimachinery/pkg/apis/meta/v1/unstructured`](https://pkg.go.dev/k8s.io/apimachinery/pkg/apis/meta/v1/unstructured) · [`k8s.io/apimachinery/pkg/runtime#RawExtension`](https://pkg.go.dev/k8s.io/apimachinery/pkg/runtime#RawExtension)
  - [OpenTelemetry Go `attribute` Package](https://pkg.go.dev/go.opentelemetry.io/otel/attribute)
