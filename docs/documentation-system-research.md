# Telic 文档体系深度调研与信息架构设计记录

**状态**：`implemented`（研究结论、目标信息架构、源码事实校正与首轮公开文档/网站导航重构已在本工作树落地；文档自动化门禁的长期扩展项明确标注为 `proposed`）。  
**核查基线**：`main` commit `6b659538c6228b01543b4ae17c5416d56fe549f1`（工作区 `versioning/version-domains.json` 共计 341 个精确拒绝版本域）。  
**语言边界说明**：本文档为面向维护者的中文调研与设计记录，保留在仓库 `docs/` 中供体系演进参考，不作为英文官网导航页面发布；所有对外公开文档与网站导航严格遵循 [docs/AGENTS.md](AGENTS.md) 的英文一致性约束。

---

## 1. 现状审计：文档体系与源码事实核查

### 1.1 既有基础与优势

Telic 现有的文档基础设施具备非常扎实的工程底盘：

1. **单源真相（Single Source of Truth）的网站编译管线**：`website/source.config.ts` 与 `website/src/lib/docs-map.ts` 直接从仓库根目录编译 `docs/` 和 `examples/` 中的 Markdown，不向 `website/` 复制第二份正文，并在编译期通过 `remarkRepositoryDoc` 自动把相对链接重写为站内路由或 GitHub blob 链接。
2. **高密度的规范与证据文档**：[`specification.md`](specification.md)（约 124 KB）、[`architecture.md`](architecture.md)、[`conformance.md`](conformance.md)、[`formal-verification.md`](formal-verification.md)、[`testing.md`](testing.md) 和自动生成的 [`version-domains.md`](version-domains.md) 建立了极强的语义与证据严谨度。
3. **内置 Mermaid（ELK 布局）图表渲染**：`website/src/components/mermaid.tsx` 已支持在仓库 Markdown 中直接编写 Mermaid 流程图并在官网高质量渲染。
4. **文档链接与版本表门禁**：`scripts/validate_docs.py` 验证全仓库 Markdown 本地链接并调用 `scripts/version_domains.py check-docs` 检查生成表漂移。

### 1.2 源码核查发现的事实偏差

对照活代码、冻结 JSON Schema 与测试，发现以下必须优先纠正的偏差（依据根 `AGENTS.md` 权威优先级：可执行测试、冻结 Schema 与活代码优先于既有散文）：

| 偏差项 | 原文档表述 | 活代码 / Schema 权威事实 | 源码依据 |
| --- | --- | --- | --- |
| `telic.manifest/1` 四段名称 | [`culmination-and-manifest.md`](culmination-and-manifest.md)、[`architecture.md`](architecture.md)、[`README.md`](../README.md) 写作 `imports`、`contracts`、`flows`、`bindings` | 实际顶层四段为 **`imports`、`flow`（单数，内含 `entry`/`components`/`effects`/`definitions`/`metadata`）、`bindings`（`providers`）、`policy`**（外加头部 `manifest_version` 与 `name`） | [`schemas/manifest.schema.json`](../schemas/manifest.schema.json)、[`crates/telic-manifest/src/model.rs`](../crates/telic-manifest/src/model.rs) |
| `CriterionVerdict::Inconclusive` 字段 | [`culmination-and-manifest.md`](culmination-and-manifest.md) 写作 `Inconclusive { reason, diagnostics }` | 实际结构体字段为 **`Inconclusive { code, reason }`**；`diagnostics` 仅存在于 `Violated` 中 | [`crates/telic-core/src/model.rs`](../crates/telic-core/src/model.rs) |
| Engine 传输协议代际残余称谓 | [`specification.md`](specification.md)、[`conformance.md`](conformance.md)、[`roadmap.md`](roadmap.md)、[`testing.md`](testing.md)、[`profiles/m4-live-evolution.md`](profiles/m4-live-evolution.md)、[`README.md`](../README.md)、[`crates/telic-sdk/README.md`](../crates/telic-sdk/README.md)、[`sdk/typescript/README.md`](../sdk/typescript/README.md) 多处残留 `Engine v5` / `Engine /5` | 终态 `/1` 切分后唯一冻结协议为 **`telic.engine/1`**，无回退路径 | [`schemas/engine-protocol.schema.json`](../schemas/engine-protocol.schema.json)、[`versioning/version-domains.json`](../versioning/version-domains.json) |
| 官方插件目录遗漏 | [`plugins.md`](plugins.md) 未收录 `telic-oracle` | `plugins/oracle-runner`（crate `telic-oracle`）已完整实现 `OraclePlugin`、三大内置 Driver、`oracle.verify_command`、delta shrinking、校准变异门禁与 stdio `telic.plugin/1` 服务，并有独立测试套件 `rust-oracle-plugin` | [`plugins/oracle-runner/src/lib.rs`](../plugins/oracle-runner/src/lib.rs)、[`tests/harness/suites.toml`](../tests/harness/suites.toml) |
| Quick start 与首页示例 `PlanId` 过时 | `website/content/docs/quick-start.mdx` 与 `website/src/components/flow-stage.tsx` 仍展示 `/1` 切分前旧摘要 `sha256:31efaad3...` | 在当前工作树通过 `./target/debug/telic` 实测 TypeScript 与 Python 封签，实际 `plan_id` 为 `sha256:2b5a9396842f0bc7f06ddebaaa780385ff8d7ccee3fd7e2b48be3ae98fde035e` | 实测 `CliEngine("./target/debug/telic").seal(...)` |

### 1.3 既有信息架构（IA）与用户旅程缺口

改造前 `website/src/lib/docs-map.ts` 仅包含 5 组共 15 页，存在明显断层：

1. **缺少独立概念与术语层（Explanation + Glossary）**：新读者看完 `Overview`（89 行）后，直接面对 124 KB 的规范文本 `specification.md`，缺乏渐进式心智模型（`Flow/Run/Result` -> VEC -> `call/wait/effect/scope` -> `unknown` 与对账 -> 绑定分离 -> 收敛与见证 -> 活体演化）与统一术语表。
2. **SDK 文档完全缺席官网**：Rust、TypeScript、Python、Go 四个 SDK 仅散落在各自目录 README 中，没有统一的跨语言集成指南、没有 `CliEngine` vs `DurableEngine` 任务路径、没有四语言能力对等矩阵（哪些操作四语言共有，哪些仅限 Rust）。
3. **核心差异化能力缺少任务型指南**：Oracle 验证与校准（`SplitMix64`、`min_reach`、`calibration_mutants`、外部子进程 `oracle.calibrate` 门禁、`oracle.verify_command`）以及自定义外部子进程插件开发（`telic.plugin/1`、`telic plugin-serve`、`independent_binding`）没有独立的深度 How-to 文档。
4. **缺少速查型参考手册（Reference）**：没有独立的 CLI 命令与 `telic.manifest/1` 语法速查手册，也没有将版本契约（341 个精确拒绝 `/1` 域 + `telic.package/1` SemVer 导入 + 迁移手册）和测试证据体系暴露到官网导航。
5. **可运行示例未完整接入学习路径**：`examples/oracle-verification`、`examples/verifiable-coding-agent`、`examples/self-hosting-telic`、`examples/live-worktree-self-hosting` 均缺乏 `README.md`，也未纳入官网 `Examples` 栏目。
6. **文档分类混杂**：原 `Reference` 分组混入了概念型解释（`Architecture`、`Research landscape`）、规范文本（`Specification`）、实现状态（`Conformance`）与规划路线（`Roadmap`）；原 `Guides` 分组混入了参考目录（`Official plugins`）。

---

## 2. 成熟项目官方文档体系系统调研与对比

本节系统调研 9 个在工程规范、运行时系统、多语言 SDK、协议标准与形式化验证领域具有代表性的官方文档体系，并明确对 Telic 的**具体采用项**与**刻意不采用项**。

### 2.1 分项目调研摘要与官方来源

1. **Diátaxis 文档框架**
   - **官方来源**：[Diátaxis Framework](https://diataxis.fr/)、[The Diátaxis Compass](https://diataxis.fr/compass/)、[Tutorials / How-to / Reference / Explanation](https://diataxis.fr/start-here/)
   - **核心设计**：按「行动（Action）vs 认知（Cognition）」和「习得（Acquisition）vs 应用（Application）」两个正交轴，将技术文档严格划分为四象限：**Tutorials（学习导向）**、**How-to Guides（任务导向）**、**Reference（信息速查导向）**、**Explanation（理解导向）**，并用 Compass 避免把教学、背景讨论与字段速查塞进同一页面。
   - **Telic 采用理由**：Telic 同时具备强理论内核与多语言工程落地，四象限切分能彻底解决「读者想运行一个 manifest 却被迫读 124 KB 规范」和「想查 CLI 参数却要在散文里翻找」的问题。

2. **Kubernetes 官方文档（SIG Docs）**
   - **官方来源**：[Page Content Types](https://kubernetes.io/docs/contribute/style/page-content-types/)、[Documentation Content Guide](https://kubernetes.io/docs/contribute/style/content-guide/)、[Style Guide](https://kubernetes.io/docs/contribute/style/style-guide/)、[Feature State Shortcodes](https://kubernetes.io/docs/contribute/style/hugo-shortcodes/#feature-state)
   - **核心设计**：全面采用 Diátaxis 四类页面（Concept / Task / Tutorial / Reference）；严格禁止双源内容（no dual-sourced content）；用结构化 `feature-state` 标记（`alpha`/`beta`/`stable`/`deprecated`）并将成熟度直接绑定到代码 Feature Gate 元数据。
   - **Telic 采用理由**：直接呼应并强化 Telic 的 `docs/` -> `website` 单源编译架构与状态标注纪律（`implemented` / `partial` / `proposed` / `historical` + Conformance Status Ladder），并在每篇新增公开文档顶部统一声明状态与权威边界。
   - **刻意不采用**：不引入复杂多语种本地化流水线与重型 Hugo 短代码模板，保持普通 Markdown 在 GitHub 与 Fumadocs 两端同等可读。

3. **Rust 官方文档生态**
   - **官方来源**：[The Rust Programming Language ("The Book")](https://doc.rust-lang.org/book/)、[The Rust Reference](https://doc.rust-lang.org/reference/)、[The Rustdoc Book — Documentation Tests](https://doc.rust-lang.org/rustdoc/documentation-tests.html)、[The Rust Edition Guide](https://doc.rust-lang.org/edition-guide/)
   - **核心设计**：清晰分离渐进教程（The Book）、形式化语言参考（The Reference）、不安全深水区（Rustonomicon）与跨版本演化指南（Edition Guide）；通过 `rustdoc` 文档测试保证代码示例随 CI 编译运行，杜绝示例腐烂。
   - **Telic 采用理由**：采用「渐进路径（Quick start + Concepts + Examples）与权威参考（Specification + CLI/Manifest Reference + Version Contracts）彻底解耦」的结构，并将所有公开文档中的可执行示例绑定到真实 Cargo 例子、CLI 命令或工作区测试，逐条实测验证。

4. **Temporal 官方文档**
   - **官方来源**：[Evaluate Temporal](https://docs.temporal.io/evaluate)、[Develop](https://docs.temporal.io/develop)、[Temporal Encyclopedia](https://docs.temporal.io/encyclopedia)、[References](https://docs.temporal.io/references)、[Glossary](https://docs.temporal.io/glossary)、[Learn Temporal](https://learn.temporal.io/)
   - **核心设计**：围绕开发者采纳生命周期组织顶层导航（Evaluate -> Develop -> Production Deployment -> References），配合独立 **Glossary**（术语精确定义）与多语言 SDK 统一开发指南，并将 Workflow Versioning（不可破坏确定性重放的演化机制）作为一级专题。
   - **Telic 采用理由**：Telic 同样是面向长时运行与容错恢复的执行语义框架，引入独立 **Glossary**（[`glossary.md`](glossary.md)）、**Core Concepts**（[`concepts.md`](concepts.md)）与跨四语言 **SDKs** 指南（[`sdks.md`](sdks.md)），显著降低首读认知负担。
   - **刻意不采用**：不复制 Temporal 以宿主语言重放为核心的叙事；Telic 强调冻结 `telic.ir/1` 与小型 Rust 语义核。

5. **OpenTelemetry 官方文档**
   - **官方来源**：[OpenTelemetry Specification](https://opentelemetry.io/docs/specs/otel/)、[Document Status](https://opentelemetry.io/docs/specs/otel/document-status/)、[Versioning and Stability](https://opentelemetry.io/docs/specs/otel/versioning-and-stability/)、[Language APIs & SDKs](https://opentelemetry.io/docs/languages/)
   - **核心设计**：将 **Specification（语言无关规范）** 与 **Language Implementations（各语言 SDK 成熟度）** 明确拆离，使用标准化文档生命周期状态（Draft / Experimental / Stable / Deprecated）与跨语言能力矩阵诚实呈现各端实现边界。
   - **Telic 采用理由**：Telic 有「四语言共享表面 vs Rust-only 内核/调度/压缩能力」的严格边界，借鉴 OTel 的 **能力对等矩阵** 在 [`sdks.md`](sdks.md) 与 [`conformance.md`](conformance.md) 中把每种语言的真实能力边界透明呈现，杜绝过度承诺。

6. **OCI（Open Container Initiative）规范体系**
   - **官方来源**：[OCI Specifications](https://opencontainers.org/)、[OCI Image Spec](https://github.com/opencontainers/image-spec)、[OCI Runtime Spec](https://github.com/opencontainers/runtime-spec)、[OCI Distribution Spec](https://github.com/opencontainers/distribution-spec)
   - **核心设计**：严格使用 RFC 2119 规范语言（`MUST`/`SHOULD`/`MAY`），将规范文本、机器可读 JSON Schema、内容寻址描述符（Content Descriptor）与一致性测试套件（Conformance Suite）作为同构交付物协同演进。
   - **Telic 采用理由**：Telic 已采用 RFC 2119、内容寻址 `ArtifactRef`/`ResourceHandle` 与 `schemas/*.schema.json`；我们在 [`version-contracts.md`](version-contracts.md) 与 [`cli-and-manifest-reference.md`](cli-and-manifest-reference.md) 中显式建立「文档段落 -> 冻结 Schema -> 一致性套件」的可追溯映射。

7. **JSON Schema 官方文档**
   - **官方来源**：[JSON Schema Specification](https://json-schema.org/specification)、[Understanding JSON Schema](https://json-schema.org/learn/getting-started-step-by-step)、[Tour of JSON Schema](https://json-schema.org/learn/json-schema-tour)、[JSON Schema Test Suite](https://github.com/json-schema-org/JSON-Schema-Test-Suite)
   - **核心设计**：明确区分硬核标准文本（Core / Validation 规范）与面向使用者的教学读物（*Understanding JSON Schema*），并由语言无关的跨实现测试夹具（Test Suite）验证所有实现的一致性。
   - **Telic 采用理由**：`specification.md` 对应 JSON Schema 的 Core/Validation 规范，本次新增的 `concepts.md`、`culmination-and-manifest.md`（修订）与 `oracle-and-calibration.md` 承担 *Understanding Telic* 的教学桥梁角色。

8. **OpenAPI Initiative（OAS & Overlay）**
   - **官方来源**：[OpenAPI Specification (`spec.openapis.org`)](https://spec.openapis.org/oas/)、[Learn OpenAPI (`learn.openapis.org`)](https://learn.openapis.org/)、[OpenAPI Overlay Specification](https://spec.openapis.org/overlay/latest.html)
   - **核心设计**：在站点与信息架构层面将「合同级规范（`spec.openapis.org`）」与「最佳实践与教程（`learn.openapis.org`）」彻底分流；清晰定义版本规则（`major.minor` 变更特性集，`.patch` 仅澄清文本不改语义）；通过 Overlay 将核心契约与环境/实现附加信息解耦。
   - **Telic 采用理由**：强化 Telic「规范只定义语义契约、Guide 讲最佳实践与集成模式、Bindings/Policy 与 Canonical Plan 解耦」的叙事一致性，并在 [`version-contracts.md`](version-contracts.md) 中清楚区分精确拒绝 `/1` 协议域与 `telic.package/1` 的 SemVer 导入选择器。

9. **形式化验证框架（Lean 4、Quint、TLA+、Kani）**
   - **官方来源**：[Lean 4 Documentation](https://lean-lang.org/documentation/)（*TPiL* / *FPiL* vs *Lean Language Reference*）、[Quint](https://quint-lang.org/)（Executable Spec + Random Simulator + `lang.md`）、[TLA+ Home](https://lamport.azurewebsites.net/tla/tla.html) & [Learn TLA+](https://learntla.com/)、[The Kani Rust Verifier Book](https://model-checking.github.io/kani/)
   - **核心设计**：
     - **Lean 4 / TLA+**：区分理论参考（Language Reference / *Specifying Systems*）与实践入门（*FPiL* / *Learn TLA+*）。
     - **Quint**：强调「可执行规范 + 随机模拟 + 符号检查」的渐进工作流。
     - **Kani**：面向 Rust 开发者，通过「第一个 Proof Harness 教程 -> 反例调试 -> Reference」把形式化验证接入日常工程。
   - **Telic 采用理由**：Telic 同时具备 **Z3 SMT-LIB2 归纳证明 + 负向自校准（`calibration_negative.smt2`）+ 可执行双模拟精化（`formal_refinement.rs`）+ 确定性 Oracle 变异校准（`telic-oracle`）**。我们在文档中将「可执行 Oracle 校准（[`oracle-and-calibration.md`](oracle-and-calibration.md)）」与「机械化 SMT 证明（[`formal-verification.md`](formal-verification.md)）」串联成连续的工程验证阶梯，并在所有示例文档中展示反例（Attempt 1 拒止）到收敛（Attempt 2 见证提交）的闭环。

---

### 2.2 十维度横向对比与 Telic 架构取舍矩阵

| 维度 | 成熟项目代表做法 | Telic 本次设计决策与落地位置 |
| --- | --- | --- |
| **1. 信息架构** | Diátaxis 四象限；K8s 四类页面；Temporal 生命周期分组 | 采用 **6 组混合导航**（`Start here` / `Concepts` / `Guides` / `Examples` / `Reference` / `Decisions & Governance`），兼顾 Diátaxis 清晰性与读者上手路径 |
| **2. 规范/实现分离** | OTel Spec vs SDK；OpenAPI `spec.` vs `learn.`；OCI RFC 2119 | `specification.md` 独占规范权威；`concepts.md` / `guides` 只做解释与任务引导；`conformance.md` 与 `sdks.md` 独占实现状态与能力矩阵，严禁在 Guide 中隐式造新语义 |
| **3. 版本与兼容** | K8s `feature-state`；OTel 稳定性分级；OpenAPI 版本规则；OCI 精确 schema | 单独设立 [`version-contracts.md`](version-contracts.md)，显式区分 341 个精确拒绝 `/1` 域（`versioning/version-domains.json`）、`telic.package/1` SemVer 导入、`source_snapshot_digest` 与运维迁移手册 [`migrations/README.md`](migrations/README.md) |
| **4. 导航组织** | Temporal 角色分流；K8s 扁平分组；Fumadocs 左侧树 | `website/src/lib/docs-map.ts` 重组为 6 组 27 页，**100% 保留原有 `/docs/...` URL** 零断链；同步更新 `SiteHeader`、`SiteFooter` 与 `Overview` 角色导航卡片 |
| **5. 教程与零入门** | Rust Book；Temporal Quickstarts；Restate/DBOS 可观察故障入门 | `Overview` 提供 4 类角色阅读路线；`Quick start` 串起「崩溃恢复与活体演化 -> 丢失响应对账 -> 多语言 SDK 封签 -> `telic apply` 门禁」完整首日体验 |
| **6. 概念与术语** | Temporal Encyclopedia + Glossary；JSON Schema Understanding | 新增 [`concepts.md`](concepts.md)（含 Mermaid 状态/架构图）与源码核查的 [`glossary.md`](glossary.md)，消除 124 KB 规范前的认知悬崖 |
| **7. 参考手册** | Rust Reference；K8s `kubectl` Reference；OCI Schema 映射 | 新增 [`cli-and-manifest-reference.md`](cli-and-manifest-reference.md) 与 [`version-contracts.md`](version-contracts.md)，并把 [`testing.md`](testing.md) 纳入官网 Reference |
| **8. 贡献与维护** | K8s SIG Docs Content/Style Guide；OTel 文档状态规范 | 新增 [`contributing-docs.md`](contributing-docs.md)，明确页面类型、状态标签、单源编译规则、禁改生成文件规则与提审检查清单 |
| **9. 可运行示例** | Rust doctest；Kani proof harness；Quint 可执行仿真 | 为 `oracle-verification`、`verifiable-coding-agent`、`live-worktree-self-hosting` 补齐 `README.md` 并接入官网 `Examples`；所有命令在本地真实构建与执行验证 |
| **10. 文档验收** | Rust `cargo test --doc`；K8s 链接/构建 CI；OCI Conformance 绑定 | 现有门禁：`scripts/validate_docs.py` + `scripts/version_domains.py check-docs` + 官网 `pnpm build` + 示例实跑；中长期扩展提案见第 5 节 |

---

## 3. 目标信息架构（IA）与导航拓扑

### 3.1 官网公开文档 6 组导航清单（全英文，保持单源真相）

| 分组 | Diátaxis 定位 | 页面标题 | 站点路由 | 仓库源文件 | 本次动作 |
| --- | --- | --- | --- | --- | --- |
| **Start here** | Entry / Tutorial | Overview | `/docs` | `website/content/docs/index.mdx` | 重构（增加角色阅读路径与导航卡片） |
| **Start here** | Tutorial | Quick start | `/docs/quick-start` | `website/content/docs/quick-start.mdx` | 增强（补齐多路径下一步与验证提示） |
| **Concepts** | Explanation | Core concepts | `/docs/concepts` | [`docs/concepts.md`](concepts.md) | **新增**（含 Mermaid 架构与状态流转图） |
| **Concepts** | Reference / Explanation | Glossary | `/docs/glossary` | [`docs/glossary.md`](glossary.md) | **新增**（源码核查规范术语表） |
| **Concepts** | Explanation | Architecture | `/docs/architecture` | [`docs/architecture.md`](architecture.md) | 修订（修正 manifest 四段表述） |
| **Concepts** | Explanation | Research landscape | `/docs/research-landscape` | [`docs/research-landscape.md`](research-landscape.md) | 保留并归位至 Concepts |
| **Guides** | How-to | SDKs and multi-language integration | `/docs/sdks` | [`docs/sdks.md`](sdks.md) | **新增**（四语言统一指南与能力矩阵） |
| **Guides** | How-to / Explanation | Culmination and `telic.yaml` | `/docs/culmination-and-manifest` | [`docs/culmination-and-manifest.md`](culmination-and-manifest.md) | 修订增强（修正四段结构、`Inconclusive` 字段、inline criterion） |
| **Guides** | How-to | Oracle verification and calibration | `/docs/oracle-and-calibration` | [`docs/oracle-and-calibration.md`](oracle-and-calibration.md) | **新增**（定律、shrinking、`min_reach`、内外校准门禁、命令门禁） |
| **Guides** | How-to | Building and binding plugins | `/docs/building-plugins` | [`docs/building-plugins.md`](building-plugins.md) | **新增**（`telic.plugin/1` 外部子进程插件实战指南） |
| **Guides** | Reference / Guide | Official plugins | `/docs/plugins` | [`docs/plugins.md`](plugins.md) | 修订（补充 `telic-oracle` / `plugins/oracle-runner`） |
| **Guides** | How-to / Explanation | Formal verification | `/docs/formal-verification` | [`docs/formal-verification.md`](formal-verification.md) | 保留并串联至 Oracle 与 Self-hosting |
| **Guides** | How-to / Explanation | Self-hosting Telic | `/docs/self-hosting` | [`docs/self-hosting.md`](self-hosting.md) | 保留并串联至 live-worktree 示例 |
| **Examples** | Tutorial | Hello World | `/docs/examples/hello-world` | [`examples/hello-world/README.md`](../examples/hello-world/README.md) | 保留 |
| **Examples** | Tutorial | Durable evaluation campaign | `/docs/examples/durable-evaluation-campaign` | [`examples/durable-evaluation-campaign/README.md`](../examples/durable-evaluation-campaign/README.md) | 保留 |
| **Examples** | Tutorial | Oracle verification | `/docs/examples/oracle-verification` | [`examples/oracle-verification/README.md`](../examples/oracle-verification/README.md) | **新增** |
| **Examples** | Tutorial | Verifiable coding agent | `/docs/examples/verifiable-coding-agent` | [`examples/verifiable-coding-agent/README.md`](../examples/verifiable-coding-agent/README.md) | **新增** |
| **Examples** | Tutorial | Live worktree self-hosting | `/docs/examples/live-worktree-self-hosting` | [`examples/live-worktree-self-hosting/README.md`](../examples/live-worktree-self-hosting/README.md) | **新增** |
| **Reference** | Reference (Normative) | Semantic specification | `/docs/specification` | [`docs/specification.md`](specification.md) | 修订（清理残留 `Engine v5` -> `telic.engine/1`） |
| **Reference** | Reference | CLI and manifest reference | `/docs/cli-and-manifest-reference` | [`docs/cli-and-manifest-reference.md`](cli-and-manifest-reference.md) | **新增**（完整 CLI 子命令、`telic.engine/1`、`telic.manifest/1`、`telic.apply-report/1`） |
| **Reference** | Reference | Version contracts and compatibility | `/docs/version-contracts` | [`docs/version-contracts.md`](version-contracts.md) | **新增**（341 域、`telic.package/1` SemVer、迁移手册入口） |
| **Reference** | Reference | Conformance and status | `/docs/conformance` | [`docs/conformance.md`](conformance.md) | 修订（清理残留 `Engine /5` -> `telic.engine/1`） |
| **Reference** | Reference | Roadmap | `/docs/roadmap` | [`docs/roadmap.md`](roadmap.md) | 修订（清理残留 `Engine v5` -> `telic.engine/1`） |
| **Reference** | Reference | Testing and verification | `/docs/testing` | [`docs/testing.md`](testing.md) | 纳入官网导航并修订（清理残留 `Engine v5` -> `telic.engine/1`） |
| **Decisions & Governance** | Explanation | ADR 0001–0004 | `/docs/decisions/0001..0004` | [`docs/decisions/`](decisions/0001-small-rust-kernel.md) | 保留并统一归位 |
| **Decisions & Governance** | Governance | Documentation architecture & contributing | `/docs/contributing-docs` | [`docs/contributing-docs.md`](contributing-docs.md) | **新增**（文档类型、状态标注、单源编译与验收门禁） |

### 3.2 保留在仓库但不纳入英文公开导航的维护者材料

- [`docs/documentation-system-research.md`](documentation-system-research.md)：本中文调研与设计记录。
- [`docs/version-domains.md`](version-domains.md)：由 `scripts/version_domains.py generate-docs` 自动生成的 341 行总表（在官网由 [`version-contracts.md`](version-contracts.md) 摘要说明并直链仓库文件）。
- [`docs/releasing.md`](releasing.md)：内部发布与 OIDC/BOM 运维手册。
- [`docs/migrations/README.md`](migrations/README.md) 及各一次性存储/控制面迁移手册（在 [`version-contracts.md`](version-contracts.md) 中提供清晰入口）。
- [`docs/profiles/`](profiles/m1-durable-single-domain.md) 与各目录 `AGENTS.md`：维护者与实现契约约束文档。

---

## 4. 四类读者的端到端学习与集成路径

```mermaid
flowchart LR
    start["Overview + Quick start"]
    eval["1. 技术评估者<br/>Concepts -> Evaluation campaign -> Conformance -> Research landscape"]
    app["2. 应用与 SDK 开发者<br/>Concepts -> Hello World -> SDKs -> CLI & Manifest Reference"]
    plug["3. Oracle / 插件 / 验证工程师<br/>Culmination -> Oracle & Calibration -> Building Plugins -> Live Worktree Example"]
    maint["4. 内核维护者与形式化审计者<br/>Specification -> Formal Verification -> Version Contracts -> Testing & ADRs"]

    start --> eval
    start --> app
    start --> plug
    start --> maint
```

---

## 5. 文档治理与自动化验收门禁

### 5.1 已实施门禁（`implemented`）

1. **本地 Markdown 链接与生成表一致性**：`python3 scripts/validate_docs.py`（检查全仓库 `.md` 相对链接 + `scripts/version_domains.py check-docs`）。
2. **官网静态与类型编译构建**：`pnpm --dir website install --frozen-lockfile && pnpm --dir website build`（验证 `docs-map.ts` 映射到真实仓库文件、MDX 解析、Mermaid 转换、静态路由生成与 TypeScript 类型检查）。
3. **可运行示例与 CLI 命令验证**：在真实本地工具链下验证 `cargo test`（`telic-example-oracle-verification`、`telic-example-verifiable-coding-agent`、`telic-example-self-hosting-telic`、`telic-example-live-worktree-self-hosting`）、`telic manifest compile`、`telic apply` 与 `python3 scripts/verify-formal.py`。

### 5.2 后续演进建议（`proposed`，不在本次纯文档范围改动引擎/脚本）

- **网站内部 MDX 死链检查**（`proposed`）：在 `scripts/validate_docs.py` 或独立 website CI job 中增加对 `website/content/docs/**/*.mdx` 与 `website/src/lib/docs-map.ts` 站内 `/docs/...` 锚点及路由的校验。
- **文档代码示例自动化抽测**（`proposed`）：效仿 Rust `rustdoc` doctest，对标注了校验元数据的 CLI / YAML / SDK 片段增加定期 CI 冒烟执行。
- **网站构建纳入 `tests/harness/suites.toml`**（`proposed`）：目前 `website/**` 路由仅触发 `docs` 套件（Python 链接检查），建议在 Node/pnpm 可用的 CI lane 中补充 `website-build` 独立校验。
- **合并前刷新 `source_snapshot_digest`**（`implemented` 既有流程）：本次遵循「不修改协议与版本注册表」约束，未改动 `versioning/version-domains.json`；合入 `main` 时需按仓库既有发布/提交规范由 `scripts/version_domains.py source-snapshot` 刷新单行快照摘要以关闭 `version-domain-source` 门禁。
