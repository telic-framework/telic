# Version Domains

Status: generated from `versioning/version-domains.json`; do not edit by hand.

| Exact version | Kind | Owner | Compatibility | Schema | Conformance |
| --- | --- | --- | --- | --- | --- |
| `telic.activation-http-spool/1` | persistence | `telic-activation-http` | exact-reject | — | `rust-activation-http` |
| `telic.activation-timer-store/1` | persistence | `telic-activation-timer` | exact-reject | — | `rust-activation-timer` |
| `telic.agent-command-id/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-command-receipt-id/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-command-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-command/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-elicitation-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-host-binding/1` | binding | `telic-profile-protocol` | exact-reject | `plugins/agent-interaction/schemas/agent-protocol.schema.json` | `protocol`, `rust-agent-plugin` |
| `telic.agent-input-completion-key/1` | persistence | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.agent-input-completion-receipt/1` | receipt | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.agent-input-suspension-key/1` | persistence | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.agent-input-suspension-receipt/1` | receipt | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.agent-message-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-message-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-message-order-head/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-occurrence-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-occurrence-transition-id/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin` |
| `telic.agent-open-stream-generation/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-recovery-observation/1` | persistence | `telic-profile-protocol` | exact-reject | `plugins/agent-interaction/schemas/agent-protocol.schema.json` | `protocol`, `rust-agent-plugin`, `rust-profile-protocol` |
| `telic.agent-session-current/1` | persistence | `telic-profile-protocol` | exact-reject | `plugins/agent-interaction/schemas/agent-protocol.schema.json` | `protocol`, `rust-profile-protocol` |
| `telic.agent-stream-chunk-head/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-stream-chunk-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-stream-final-update-id/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin` |
| `telic.agent-stream-finalization-coupling-id/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin` |
| `telic.agent-stream-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-stream-publication-dispatch-id/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin`, `rust-durable`, `rust-profile-protocol` |
| `telic.agent-stream-publication-intent/1` | persistence | `telic-profile-protocol` | exact-reject | `plugins/agent-interaction/schemas/agent-protocol.schema.json` | `protocol`, `rust-agent-plugin`, `rust-profile-protocol` |
| `telic.agent-stream-publication-reservation/1` | persistence | `telic-profile-protocol` | exact-reject | `plugins/agent-interaction/schemas/agent-protocol.schema.json` | `protocol`, `rust-agent-plugin`, `rust-durable`, `rust-profile-protocol` |
| `telic.agent-stream-publication/1` | binding | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin` |
| `telic.agent-target-claim-current/1` | persistence | `telic-profile-protocol` | exact-reject | `plugins/agent-interaction/schemas/agent-protocol.schema.json` | `protocol`, `rust-agent-plugin`, `rust-durable`, `rust-profile-protocol` |
| `telic.agent-target-claim-generation-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-durable`, `rust-profile-protocol` |
| `telic.agent-target-claim-generation-record/1` | persistence | `telic-profile-protocol` | exact-reject | — | `protocol`, `rust-durable`, `rust-profile-protocol` |
| `telic.agent-target-claim-id/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin`, `rust-durable`, `rust-profile-protocol` |
| `telic.agent-target-claim-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin`, `rust-durable`, `rust-profile-protocol` |
| `telic.agent-tool-derived-id/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin`, `rust-profile-protocol` |
| `telic.agent-tool-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-unresolved-occurrence-generation/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-update-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-update-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.agent-workspace-claim-owner-id/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-agent-plugin` |
| `telic.agent/1` | semantic | `telic-agent` | exact-reject | `plugins/agent-interaction/schemas/agent-protocol.schema.json` | `protocol`, `rust-agent-plugin` |
| `telic.application-journal-prefix-replacement-authority/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable` |
| `telic.application-journal-prefix-replacement-receipt/1` | receipt | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable`, `rust-virtual` |
| `telic.application-journal-prefix/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-agent-plugin`, `rust-durable`, `rust-virtual` |
| `telic.apply-report/1` | wire | `telic-manifest` | exact-reject | `schemas/manifest.schema.json` | `rust-manifest` |
| `telic.archived-command-proof/1` | receipt | `telic-core` | exact-reject | — | `rust-core` |
| `telic.artifact-type-contract/1` | semantic | `telic-resource` | exact-reject | `schemas/artifact-type-contract.schema.json` | `protocol`, `rust-resource` |
| `telic.artifact/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json`, `schemas/engine-protocol.schema.json` | `protocol`, `rust-core` |
| `telic.authenticated-collection-preimage/1` | semantic | `telic-authenticated-collections` | exact-reject | — | `rust-authenticated-collections` |
| `telic.authenticated-log-empty/1` | semantic | `telic-authenticated-collections` | exact-reject | — | `rust-authenticated-collections` |
| `telic.authenticated-log-mutation/1` | semantic | `telic-authenticated-collections` | exact-reject | — | `rust-authenticated-collections` |
| `telic.authenticated-log-node/1` | persistence | `telic-authenticated-collections` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-authenticated-collections` |
| `telic.authenticated-map-key/1` | persistence | `telic-authenticated-collections` | exact-reject | — | `rust-authenticated-collections` |
| `telic.authenticated-map-mutation/1` | semantic | `telic-authenticated-collections` | exact-reject | — | `rust-authenticated-collections` |
| `telic.authenticated-map-node/1` | persistence | `telic-authenticated-collections` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-authenticated-collections` |
| `telic.binding-context/1` | binding | `telic-runtime` | exact-reject | — | `protocol` |
| `telic.canary/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.cancellation-reason/1` | semantic | `telic-durable` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-durable` |
| `telic.clock-observation/1` | receipt | `telic-durable-protocol` | exact-reject | `schemas/durable-control.schema.json`, `schemas/durable-storage.schema.json`, `schemas/engine-protocol.schema.json` | `protocol`, `rust-clock-system`, `rust-durable` |
| `telic.clock-system/1` | persistence | `telic-clock-system` | exact-reject | — | `protocol`, `rust-clock-system` |
| `telic.command-admission/1` | receipt | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.command-archive-batches/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-archive-leaf/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-archive-node/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-archive-segment-leaf/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-archive-segment/1` | persistence | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-batch-receipt/1` | receipt | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-batch/1` | persistence | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-index-empty-leaf/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-index-key/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-index-leaf/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-index-node/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable`, `rust-store-plugins` |
| `telic.command-index-proof/1` | persistence | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core`, `rust-durable` |
| `telic.command/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.compiled-manifest/1` | wire | `telic-manifest` | exact-reject | — | `rust-manifest` |
| `telic.component-input/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.component-occurrence/1` | persistence | `telic-durable` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-durable`, `rust-resource` |
| `telic.component-output/1` | semantic | `telic-core` | exact-reject | — | `protocol`, `rust-core`, `rust-durable` |
| `telic.continuation-attempt/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.continuation-execution-claim/1` | binding | `telic-durable-protocol` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-durable` |
| `telic.continuation-state/1` | persistence | `telic-durable-protocol` | exact-reject | `schemas/engine-protocol.schema.json`, `schemas/evolution-control.schema.json` | `protocol`, `rust-durable-protocol` |
| `telic.continuation/1` | semantic | `telic-durable-protocol` | exact-reject | — | `rust-durable` |
| `telic.convergence-context/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.coupled-checkpoint-key/1` | semantic | `telic-durable` | exact-reject | — | `rust-agent-plugin`, `rust-durable` |
| `telic.coupled-checkpoint-receipt/1` | receipt | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-agent-plugin`, `rust-durable` |
| `telic.crates-package-report/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.crates-publish-report/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.crates-release-stage/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.criterion-verdict/1` | semantic | `telic-core` | exact-reject | `schemas/engine-protocol.schema.json` | `rust-core`, `rust-durable`, `sdk-go`, `sdk-python`, `sdk-rust`, `sdk-typescript` |
| `telic.culmination-witness/1` | semantic | `telic-core` | exact-reject | `schemas/engine-protocol.schema.json` | `rust-core`, `rust-durable`, `sdk-go`, `sdk-python`, `sdk-rust`, `sdk-typescript` |
| `telic.declared-failure/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.definition-contract/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.directory-command-batch-index/1` | persistence | `telic-directory-store` | exact-reject | — | `rust-directory-plugin` |
| `telic.directory-store/1` | binding | `telic-directory-store` | exact-reject | — | `protocol`, `rust-directory-plugin` |
| `telic.durable-command-id/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.durable-control/1` | wire | `telic-durable` | exact-reject | `schemas/durable-control.schema.json` | `protocol`, `rust-durable` |
| `telic.durable-gc-receipt/1` | receipt | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-directory-plugin`, `rust-durable`, `rust-store-plugins` |
| `telic.durable-head/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-directory-plugin`, `rust-durable`, `rust-store-plugins` |
| `telic.durable-physical-token/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-directory-plugin`, `rust-durable`, `rust-store-plugins` |
| `telic.durable-revision/1` | persistence | `telic-durable` | exact-reject | — | `protocol`, `rust-directory-plugin`, `rust-durable`, `rust-store-plugins` |
| `telic.durable-state-root/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-directory-plugin`, `rust-durable`, `rust-store-plugins` |
| `telic.durable-state-value/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-directory-plugin`, `rust-durable`, `rust-store-plugins` |
| `telic.durable-state/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable` |
| `telic.effect-args/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable` |
| `telic.effect-intent/1` | semantic | `telic-core` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-agent-plugin`, `rust-core`, `rust-durable` |
| `telic.effect-obligation/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.effect-provider-attempt/1` | receipt | `telic-runtime` | exact-reject | `schemas/plugin-protocol.schema.json` | `protocol`, `rust-durable` |
| `telic.effect-resolution-receipt/1` | receipt | `telic-durable` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-durable` |
| `telic.effect-result/1` | semantic | `telic-durable` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-durable` |
| `telic.effect-schema/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-agent-plugin`, `rust-core`, `rust-durable` |
| `telic.embedded-attempt/1` | semantic | `telic-runtime` | exact-reject | — | `protocol` |
| `telic.embedded-continuation/1` | semantic | `telic-runtime` | exact-reject | — | `protocol` |
| `telic.engine/1` | wire | `telic-runtime` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol` |
| `telic.ephemeral-agent-revision/1` | semantic | `telic-agent` | exact-reject | — | `rust-agent-plugin` |
| `telic.event/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.evolution-command-alias-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/evolution-control.schema.json` | `protocol`, `rust-evolution`, `sdk-rust` |
| `telic.evolution-current-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.evolution-evidence-root/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-link-record/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-mutation-set/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-mutation-value/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-persistence-command/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-profile-protocol`, `sdk-rust` |
| `telic.evolution-persistence-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-profile-protocol`, `sdk-rust` |
| `telic.evolution-plugin/1` | wire | `telic-runtime` | exact-reject | `schemas/evolution-plugin.schema.json` | `protocol` |
| `telic.evolution-receipt-key/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-state-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.evolution-state-leaf/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.execution-binding/1` | binding | `telic-core` | exact-reject | `schemas/execution-binding.schema.json` | `protocol` |
| `telic.execution-clock-scope/1` | semantic | `telic-durable-protocol` | exact-reject | — | `rust-durable` |
| `telic.executor-process/1` | binding | `telic-runtime` | exact-reject | — | `protocol`, `rust-executor-plugin` |
| `telic.framework-resource-handle/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-resource` |
| `telic.framework-resource-handoff/1` | semantic | `telic-resource` | exact-reject | — | `rust-resource` |
| `telic.framework-resource-list-proof/1` | semantic | `telic-resource` | exact-reject | — | `rust-resource` |
| `telic.framework-resource-manifest/1` | semantic | `telic-resource` | exact-reject | — | `rust-resource` |
| `telic.github-release-control-plane-receipt/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.github-release-settings-snapshot/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.history-compaction/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable` |
| `telic.in-memory-parked-wait-view/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.input/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core`, `rust-durable` |
| `telic.invocation-input/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.invocation-result/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.invocation/1` | semantic | `telic-core` | exact-reject | — | `protocol`, `rust-core`, `rust-durable` |
| `telic.ir/1` | semantic | `telic-core` | exact-reject | `schemas/plan-candidate.schema.json` | `protocol`, `rust-core` |
| `telic.jcs/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.jitter-evidence/1` | receipt | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.kernel.refinement/1` | semantic | `telic-oracle` | exact-reject | — | `rust-oracle-plugin` |
| `telic.linked-definition/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.live-evolution-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/live-evolution-control.schema.json` | `protocol`, `rust-evolution`, `sdk-rust` |
| `telic.live-initial-decision/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.live-update-decision/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.machine-artifact-admission-lineage/1` | projection | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-authority-frontier/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.machine-authority-root/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.machine-base-anchor/1` | binding | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core`, `rust-durable` |
| `telic.machine-base/1` | persistence | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-command-batch-admission-lineage/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.machine-delta/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.machine-index-membership-value/1` | persistence | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-material-admission/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-order-entry-value/1` | persistence | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-paged-action/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-paged-processed-lineage/1` | projection | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-paged-transition/1` | semantic | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.machine-plan-admission-lineage/1` | projection | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-prefix/1` | persistence | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-root-delta/1` | projection | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.machine-root-parts/1` | projection | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.machine-run-binding-lineage/1` | binding | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-run-current/1` | persistence | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.machine-run-plan-lineage/1` | projection | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-scope-current/1` | persistence | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.machine-scope-effect-lineage/1` | projection | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-scope-mutating-effect-lineage/1` | projection | `telic-core` | exact-reject | — | `rust-core` |
| `telic.machine-snapshot/1` | persistence | `telic-core` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-core` |
| `telic.manifest.deterministic-clock/1` | semantic | `telic-manifest` | exact-reject | — | `rust-manifest` |
| `telic.manifest/1` | wire | `telic-manifest` | exact-reject | `schemas/manifest.schema.json` | `example`, `rust-manifest` |
| `telic.migration-frame-replacement/1` | receipt | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.migration-safe-point/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.npm-release-caller/1` | wire | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.npm-release-stage/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.occurrence-binding/1` | binding | `telic-runtime` | exact-reject | — | `protocol` |
| `telic.operation-attempt/1` | persistence | `telic-durable` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-durable` |
| `telic.oracle-report/1` | semantic | `telic-oracle` | exact-reject | — | `rust-oracle-plugin` |
| `telic.oracle.patch-safety/1` | semantic | `telic-oracle` | exact-reject | — | `rust-oracle-plugin` |
| `telic.oracle.state-machine/1` | semantic | `telic-oracle` | exact-reject | — | `rust-oracle-plugin` |
| `telic.package/1` | wire | `telic-manifest` | exact-reject | `schemas/manifest.schema.json` | `rust-manifest` |
| `telic.pending-wait-source/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-directory-plugin`, `rust-durable`, `rust-store-plugins` |
| `telic.pinned-machine-sidecar-transition/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.pinned-machine-state-root-stage/1` | persistence | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.pinned-root-mutation/1` | persistence | `telic-core` | exact-reject | — | `rust-core` |
| `telic.plan-edge/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.plan/1` | semantic | `telic-core` | exact-reject | `schemas/sealed-plan.schema.json` | `protocol`, `rust-core` |
| `telic.plugin/1` | wire | `telic-runtime` | exact-reject | `schemas/plugin-protocol.schema.json` | `protocol` |
| `telic.prepared-paged-begin/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.prepared-paged-finalize/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.prepared-paged-step/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.prepared-pinned-read-command/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.prepared-pinned-run-lookup/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.process-execution-binding/1` | binding | `telic-executor-process` | exact-reject | — | `rust-executor-plugin` |
| `telic.process-working-directory/1` | semantic | `telic-executor-process` | exact-reject | — | `rust-executor-plugin` |
| `telic.projection-root-event/1` | projection | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.projection-root-genesis/1` | projection | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.public-mirror-receipt/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.public-source-snapshot/1` | receipt | `release-governance` | exact-reject | — | `protocol` |
| `telic.release-bom/1` | receipt | `release-governance` | exact-reject | `schemas/release-bom.schema.json` | `protocol`, `release-workflows` |
| `telic.release-finalization-stage/1` | receipt | `release-governance` | exact-reject | — | `release-workflows` |
| `telic.relink-compatibility/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.resource-agent-stream-pin/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-archive-pin/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-resource` |
| `telic.resource-archive-release/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-catalog-record/1` | projection | `telic-profile-protocol` | exact-reject | — | `rust-resource` |
| `telic.resource-cleanup-plan/1` | semantic | `telic-resource` | exact-reject | — | `protocol`, `rust-resource`, `rust-resource-plugins` |
| `telic.resource-cleanup-receipt/1` | receipt | `telic-resource` | exact-reject | — | `protocol`, `rust-resource`, `rust-resource-plugins` |
| `telic.resource-command-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-command/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-delete-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-delete-intent/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `rust-resource` |
| `telic.resource-delete-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `rust-resource` |
| `telic.resource-deletion-target/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-fs-child-write/1` | semantic | `telic-resource-fs` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-fs-layout/1` | persistence | `telic-resource-fs` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-fs-manifest-index/1` | persistence | `telic-resource-fs` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-fs-upload/1` | persistence | `telic-resource-fs` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-fs/1` | binding | `telic-resource-fs` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-gc-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `rust-resource` |
| `telic.resource-handoff-activation-index/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-handoff-activation/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/resource.schema.json` | `protocol`, `rust-profile-protocol`, `rust-resource` |
| `telic.resource-handoff-index/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-handoff/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/resource.schema.json` | `protocol`, `rust-profile-protocol`, `rust-resource` |
| `telic.resource-lifecycle-receipt-ref/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-list-cursor/1` | wire | `telic-resource` | exact-reject | `schemas/resource.schema.json` | `protocol`, `rust-resource`, `rust-resource-plugins` |
| `telic.resource-list-progress/1` | semantic | `telic-resource` | exact-reject | — | `rust-resource` |
| `telic.resource-list-proof/1` | semantic | `telic-resource` | exact-reject | `schemas/resource.schema.json` | `protocol`, `rust-resource` |
| `telic.resource-locators/1` | binding | `telic-profile-protocol` | exact-reject | `schemas/resource.schema.json` | `protocol`, `rust-resource`, `sdk-rust` |
| `telic.resource-manifest-cursor/1` | semantic | `telic-resource` | exact-reject | — | `rust-resource` |
| `telic.resource-manifest-empty/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-resource` |
| `telic.resource-manifest-leaf/1` | semantic | `telic-resource` | exact-reject | — | `rust-resource` |
| `telic.resource-manifest-node/1` | semantic | `telic-resource` | exact-reject | — | `rust-resource` |
| `telic.resource-manifest/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/resource.schema.json` | `protocol`, `rust-resource`, `sdk-rust` |
| `telic.resource-object-store-content/1` | persistence | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-object-store-inventory/1` | persistence | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-object-store-layout/1` | persistence | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-object-store-upload-gc/1` | persistence | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-object-store-upload-generation/1` | persistence | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-object-store-upload-node/1` | persistence | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-object-store-upload/1` | persistence | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-object-store/1` | binding | `telic-resource-object-store` | exact-reject | — | `rust-resource-plugins` |
| `telic.resource-pin-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-pin-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `rust-resource`, `sdk-rust` |
| `telic.resource-profile-pin/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-release-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `rust-resource`, `sdk-rust` |
| `telic.resource-retention-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.resource-retention-family/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.resource-retention-key/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-resource` |
| `telic.resource-retention-subject/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.resource/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/resource.schema.json` | `protocol`, `rust-resource`, `sdk-rust` |
| `telic.result/1` | semantic | `telic-runtime` | exact-reject | — | `protocol`, `rust-durable` |
| `telic.retry-clock-scope/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.retry-decision/1` | receipt | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.retry-policy/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.retry-stream/1` | persistence | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.rollout-evaluation/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.rollout-transition/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-evolution` |
| `telic.run-cancellation-receipt/1` | receipt | `telic-durable` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-durable` |
| `telic.run-query-indexes/1` | persistence | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable` |
| `telic.run-quiescence/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-durable`, `rust-evolution` |
| `telic.runtime-composition/1` | projection | `telic-runtime` | exact-reject | — | `protocol` |
| `telic.scope-candidate/1` | semantic | `telic-core` | exact-reject | — | `rust-core`, `rust-durable` |
| `telic.scope-obligation-lineage/1` | projection | `telic-core` | exact-reject | — | `rust-core` |
| `telic.scope-result/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.scope/1` | semantic | `telic-core` | exact-reject | — | `protocol`, `rust-core`, `rust-durable` |
| `telic.semantic/1` | semantic | `telic-core` | exact-reject | — | `rust-core` |
| `telic.shadow-subject/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.snapshot/1` | semantic | `telic-durable` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable` |
| `telic.sqlite-store/1` | persistence | `telic-store-sqlite` | exact-reject | — | `protocol`, `rust-store-plugins` |
| `telic.subflow-revision/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/engine-protocol.schema.json` | `protocol`, `rust-evolution`, `sdk-rust` |
| `telic.transport-request/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.version-domain-registry/1` | persistence | `release-governance` | exact-reject | `schemas/version-domain-registry.schema.json` | `protocol` |
| `telic.virtual-activation-control/1` | wire | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-active-region-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-archive-command-index-empty-leaf/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-archive-command-index-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-archive-command-index-leaf/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-archive-command-index-node-catalog/1` | persistence | `telic-virtual` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-command-index-node/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-archive-command-index-proof/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-archive-command-leaf/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-command-node/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-command-proof/1` | semantic | `telic-virtual` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-manifest/1` | semantic | `telic-profile-protocol` | exact-reject | — | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-archive-occurrence-leaf/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-occurrence-node/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-occurrence-proof/1` | semantic | `telic-virtual` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-publication/1` | binding | `telic-virtual` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-retirement-control/1` | wire | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-archive-work-empty-leaf/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-work-index-node/1` | binding | `telic-virtual` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-work-key/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-work-leaf/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-work-node/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-virtual` |
| `telic.virtual-archive-work-proof/1` | receipt | `telic-profile-protocol` | exact-reject | — | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-archive-write/1` | semantic | `telic-virtual` | exact-reject | — | `rust-virtual` |
| `telic.virtual-certificate-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-claim-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-compaction-certificate/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-compaction-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-profile-protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-current-body/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-current-storage-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-evolution-selection/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-initialization-control/1` | wire | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-lease-renewal-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-materialization-control/1` | wire | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-migration-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-mutation-set/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-occurrence-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-parked-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-parked-index-page/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-persistence-command/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-persistence-receipt/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-receipt-storage-key/1` | receipt | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-recovery-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-region-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-region-migration-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-region-migration/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-rehydration-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-run-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-run-weight-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-scheduler-journal-id/1` | semantic | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-state-root/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-state-storage-key/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol` |
| `telic.virtual-work-control/1` | wire | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.virtual-work-current/1` | persistence | `telic-profile-protocol` | exact-reject | — | `rust-profile-protocol`, `sdk-rust` |
| `telic.virtual-work-occurrence/1` | semantic | `telic-profile-protocol` | exact-reject | `schemas/virtual-control.schema.json` | `protocol`, `rust-virtual`, `sdk-rust` |
| `telic.wait-activation-material/1` | semantic | `telic-durable` | exact-reject | — | `rust-durable` |
| `telic.wait-activation-receipt/1` | receipt | `telic-durable-protocol` | exact-reject | `schemas/durable-storage.schema.json` | `protocol`, `rust-durable`, `rust-virtual` |
| `telic.wait-activation/1` | wire | `telic-durable-protocol` | exact-reject | `schemas/wait-activation.schema.json` | `protocol`, `rust-durable` |
| `telic.wait-result/1` | semantic | `telic-durable-protocol` | exact-reject | — | `rust-durable` |
| `telic.wait/1` | semantic | `telic-durable` | exact-reject | `schemas/engine-protocol.schema.json`, `schemas/wait-condition.schema.json` | `protocol`, `rust-durable` |

The registry also freezes writers, accepted readers, embedding and dependency edges, source anchors, canonical schema digests, migration status, removal gates, and release-generation ownership.
