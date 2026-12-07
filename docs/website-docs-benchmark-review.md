# Telic 官网与文档体系对标研究与升级记录

**状态**：`implemented`（对比调研、现网缺陷定位、新增 4 篇英文公开指南、Mermaid 可视化升级、三支柱 `tabMode="top"` 导航、静态搜索修复与首页增强均已在当前提交落地）。  
**核查基线**：Telic `main@dd26d09`（现网 `https://telic-seven.vercel.app`）对照参考站点 `https://local-agent-protocol.vercel.app`（本地只读源码 `~/FunProjects/local-agent-protocol/website`）。  
**语言与边界声明**：本文档为维护者中文对比设计记录，留在仓库 `docs/` 中，不发布到英文官网导航；所有对外公开文档与网站页面保持全英文一致性，严格区分 `implemented` / `partial` / `proposed`，不将 [`docs/sdk-typing-architecture-review.md`](sdk-typing-architecture-review.md) 中的 `proposed` 建议作为已实现能力宣传。

---

## 1. 现网实测与源码对标发现

对两座基于 Next.js 15 + Fumadocs 15 的公开官网进行了真实 HTTP/路由探针与源码级架构对照：

| 对比维度 | 参考官网 (`local-agent-protocol.vercel.app`) | Telic 升级前 (`telic-seven.vercel.app@dd26d09`) | 根因与 Telic 升级决策 |
| --- | --- | --- | --- |
| **搜索功能 (`/api/search`)** | 正常返回 `200` JSON，含面包屑与高亮摘要 | **生产环境返回 `500 Internal Server Error`** | Telic `website/src/app/api/search/route.ts` 使用动态 `GET`，配合 `outputFileTracingRoot: '..'` 在 Vercel Serverless 运行时出现外部路径打包异常。改用 Fumadocs **Static Orama Search**（`revalidate = false` + `staticGET` + `RootProvider search={{ options: { type: 'static' } }}`），编译期生成静态索引，零冷启动、零 500。 |
| **文档顶层导航 (`tabMode`)** | 3 支柱 `tabMode="top"`（`Documentation` / `Specification` / `Extensions`），每栏 6–15 页，扫读清晰 | 单一平面侧栏堆叠 6 组共 29 页，用户指南、插件验证与 124 KB 规范混在一条长列表中 | 保持 Telic 单源编译机制（`docs-map.ts` -> `source.ts`），在 `pageTree` 构造 **3 个 `root: true` 顶层支柱**并开启 `tabMode="top"`：**Documentation** / **Verification & Plugins** / **Specification & Reference**，同时 100% 保留全部既有 `/docs/...` URL。 |
| **内容旅程完整度** | 覆盖入门、安装、架构、设计模式、安全、集成、工作流、CLI、SDK、配置、分章规范与扩展 | 缺少 4 条关键工程旅程：**耐久执行与故障恢复深讲**、**活体演化与安全升级指南**、**单域部署与运维配置**、**结构化故障排查手册** | 在仓库 `docs/` 新增 4 篇源码核查的英文指南（`durable-execution.md`、`live-evolution.md`、`operations-and-deployment.md`、`troubleshooting.md`），直编译接入网站，覆盖完整用户生命周期。 |
| **交互与多语言表达** | `Quickstart` 使用 `<Steps>`，`SDKs` 使用 `<Tabs>` 切换语言，`Callout`/`Cards` 层次清晰 | `mdx-components.tsx` 已注册 `Steps`/`Tabs`/`Accordion`/`Mermaid`，但 `quick-start.mdx` 未使用 `<Steps>` 或四语言 `<Tabs>` | 升级 `website/content/docs/quick-start.mdx` 为 `<Steps>` + 四语言 `<Tabs items={['TypeScript', 'Python', 'Rust', 'Go']}>`（命令与 `PlanId` 全部本地实测）；在核心 `docs/*.md` 中系统补充 **Mermaid（ELK 布局）架构、状态与时序图**，避免依赖非标准 MDX 语法以保证 GitHub 端同等可读。 |
| **状态透明与元信息** | 扩展矩阵明确标注 `Experimental`/`Beta`/`Stable`；页面提供目录与面包屑 | 仅在仓库页顶部一行展示源文件链接，缺少页级状态徽章；无 `sitemap.xml` / `robots.txt` | 在 `docs-map.ts` 为每页声明结构化 `status`（`implemented` / `partial` / `normative` / `example` / `governance`），在 `DocsPage` 顶部渲染克制的单色状态徽章与 GitHub 源码链接；新增 `sitemap.ts` 与 `robots.ts`。 |
| **首页入口与原创表达** | Hero + 终端舞台 + 安装栏 + 能力矩阵 + 使用模式 + 生态卡片 | 已有 Telic 原创单色设计、4 语言 `FlowFrame` 舞台、状态带、场景输出窗与边界声明，但缺少**形式化安全/验证证据带**与**三支柱文档入口** | 保留 Telic 原创视觉与克制技术叙事，绝不机械照搬参考站；新增「Machine-checked safety & version authority」证据带（7 条 Z3 定理 + 负向自校准 + 341 版本域）与「Explore the three pillars」三支柱文档导航区。 |

---

## 2. 升级后的三支柱信息架构（33 页，零双源复制）

1. **Documentation**（16 页）：
   - `Start here`：Overview、Quick start（`<Steps>` + 四语言 `<Tabs>`）
   - `Core concepts`：Core concepts、Glossary、Architecture（新增系统分层 Mermaid 图）、Research landscape
   - `Core guides`：**Durable execution & recovery**（新增）、**Live evolution & safe upgrades**（新增）、SDKs and multi-language integration（新增传输边界 Mermaid 图）
   - `Examples`：Hello World、Durable evaluation campaign、Oracle verification、Verifiable coding agent、Live worktree self-hosting
   - `Operations & troubleshooting`：**Operations and single-domain setup**（新增）、**Troubleshooting and diagnostics**（新增）
2. **Verification & Plugins**（6 页）：
   - `Culmination & manifests`：Culmination and `telic.yaml`、Oracle verification and calibration
   - `Formal proofs & self-hosting`：Formal verification（Mermaid 双层证明图）、Self-hosting Telic（Mermaid 闭环图）
   - `Plugins & adapters`：Building and binding plugins（Mermaid `telic.plugin/1` 交互图）、Official plugins
3. **Specification & Reference**（11 页）：
   - `Normative & API reference`：Semantic specification、CLI and manifest reference、Version contracts and compatibility
   - `Status & verification`：Conformance and status、Testing and verification、Roadmap
   - `Architecture decisions & governance`：ADR 0001–0004、Documentation architecture & contributing

---

## 3. 严格事实与边界守则

- **不夸大未发布状态**：所有新增指南、首页卡片与状态徽章继续如实披露当前为 `unreleased source candidate`（无发布 tag、无包仓库制品、无生产部署，完整冻结树终验待完成）。
- **不把 `proposed` 提案当实现宣传**：[`docs/sdk-typing-architecture-review.md`](sdk-typing-architecture-review.md) 中的强类型改进仅留在仓库评审文档，不在公开文档或官网中宣称已实现。
- **不修改任何引擎、协议、Schema 或 SDK 代码**：仅变更 `docs/`、`README.md`、`website/` 及用于闭合 `version-domain-source` 门禁的 `versioning/version-domains.json` 单行 `source_snapshot_digest`。
