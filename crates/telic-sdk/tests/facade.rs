//! Compile-time coverage for the public `telic` facade.

use serde::{Serialize, de::DeserializeOwned};
use telic::{
    ArchivedCommandIndex, ArtifactRecord, CancellationCommand, CancellationReceipt, ClaimedWork,
    ClockObservation, ComponentContract, Continuation, ContinuationStatus, Definition,
    EffectContract, EffectDispatch, EffectResolutionCommand, EffectResolutionReceipt,
    EnginePluginTarget, EngineProcessConfig, FrameState, JournalRecord, LinkedPlan, OutboxState,
    ParkedWork, PatchOperation, PlanEdge, ReplayAvailability, ResourceHandoff,
    ResourceHandoffActivation, SchedulingPolicy, SubflowRevision, VirtualArchiveCommandIndexNode,
    VirtualArchiveCommandIndexProof, VirtualArchiveCommandIndexUpdate, VirtualArchiveCommandProof,
    VirtualArchiveManifest, VirtualArchiveOccurrenceProof, VirtualArchiveWorkIndexNode,
    VirtualArchiveWorkIndexUpdate, VirtualArchiveWorkProof, VirtualArchivedCommand, VirtualCursor,
    VirtualRegion, WaitActivationReceipt, WaitCondition, WaitKind, WaitOwner, WaitState, WorkItem,
    WorkResolutionReceipt, virtual_work_index_empty_root,
};

fn assert_wire<T: Serialize + DeserializeOwned>() {}

#[test]
fn facade_exports_complete_authoring_and_control_wire_types() {
    assert_wire::<ComponentContract>();
    assert_wire::<ArtifactRecord>();
    assert_wire::<Definition>();
    assert_wire::<EffectContract>();
    assert_wire::<ResourceHandoff>();
    assert_wire::<ResourceHandoffActivation>();

    assert_wire::<CancellationCommand>();
    assert_wire::<CancellationReceipt>();
    assert_wire::<EffectResolutionCommand>();
    assert_wire::<EffectResolutionReceipt>();
    assert_wire::<WaitActivationReceipt>();
    assert_wire::<ClockObservation>();
    assert_wire::<Continuation>();
    assert_wire::<ContinuationStatus>();
    assert_wire::<FrameState>();
    assert_wire::<WaitCondition>();
    assert_wire::<WaitKind>();
    assert_wire::<WaitOwner>();
    assert_wire::<WaitState>();
    assert_wire::<EffectDispatch>();
    assert_wire::<OutboxState>();
    assert_wire::<JournalRecord>();

    assert_wire::<PatchOperation>();
    assert_wire::<PlanEdge>();
    assert_wire::<LinkedPlan>();
    assert_wire::<SubflowRevision>();

    assert_wire::<EngineProcessConfig>();
    assert_wire::<EnginePluginTarget>();
}

#[test]
fn facade_exports_virtual_archive_authority() {
    assert_wire::<ArchivedCommandIndex>();
    assert_wire::<VirtualArchivedCommand>();
    assert_wire::<VirtualArchiveCommandIndexProof>();
    assert_wire::<VirtualArchiveCommandIndexNode>();
    assert_wire::<VirtualArchiveCommandIndexUpdate>();
    assert_wire::<VirtualArchiveCommandProof>();
    assert_wire::<VirtualArchiveManifest>();
    assert_wire::<VirtualArchiveOccurrenceProof>();
    assert_wire::<VirtualArchiveWorkProof>();
    assert_wire::<VirtualArchiveWorkIndexNode>();
    assert_wire::<VirtualArchiveWorkIndexUpdate>();
    assert_wire::<ReplayAvailability>();
    assert_wire::<VirtualCursor>();
    assert_wire::<VirtualRegion>();
    assert_wire::<WorkItem>();
    assert_wire::<ClaimedWork>();
    assert_wire::<ParkedWork>();
    assert_wire::<SchedulingPolicy>();
    assert_wire::<WorkResolutionReceipt>();

    let _: fn() -> String = virtual_work_index_empty_root;
}

#[test]
fn facade_closes_public_virtual_receipt_field_types() {
    fn receipt(outcome: &telic::VirtualClaimOutcome) -> &telic::VirtualPersistenceReceipt {
        match outcome {
            telic::VirtualClaimOutcome::NoWork { receipt } => receipt,
            telic::VirtualClaimOutcome::Claimed {
                receipt,
                claim,
                plan,
            } => {
                let _: &telic::ClaimedWork = claim;
                let _: &telic::SealedPlan = plan;
                receipt
            }
        }
    }

    assert_wire::<telic::VirtualClaimOutcome>();
    assert_wire::<telic::FrontierLimits>();
    assert_wire::<telic::MaterializedPage>();
    assert_wire::<telic::VirtualActivationCommand>();
    assert_wire::<telic::VirtualActiveRegionCurrent>();
    assert_wire::<telic::VirtualArchiveBinding>();
    assert_wire::<telic::VirtualArchiveMerkleSide>();
    assert_wire::<telic::VirtualArchiveMerkleStep>();
    assert_wire::<telic::VirtualArchiveRetirementCommand>();
    assert_wire::<telic::VirtualArchiveRetirementPersistenceCommand>();
    assert_wire::<telic::VirtualArchiveRetirementReceipt>();
    assert_wire::<telic::VirtualCertificateCurrent>();
    assert_wire::<telic::VirtualCertificateLifecycle>();
    assert_wire::<telic::VirtualClaimPersistenceCommand>();
    assert_wire::<telic::VirtualCompactionPersistenceCommand>();
    assert_wire::<telic::VirtualCompactionPublication>();
    assert_wire::<telic::VirtualEvolutionSelectionLink>();
    assert_wire::<telic::VirtualInitializationCommand>();
    assert_wire::<telic::VirtualLeaseRenewalPersistenceCommand>();
    assert_wire::<telic::VirtualMaterializationCommand>();
    assert_wire::<telic::VirtualMigrationCurrent>();
    assert_wire::<telic::VirtualMigrationPersistenceCommand>();
    assert_wire::<telic::VirtualMutationSet>();
    assert_wire::<telic::VirtualOccurrenceCurrent>();
    assert_wire::<telic::VirtualParkedCurrent>();
    assert_wire::<telic::VirtualParkedIndexPage>();
    assert_wire::<telic::VirtualPersistenceCommand>();
    assert_wire::<telic::VirtualPersistenceEvidence>();
    assert_wire::<telic::VirtualPersistenceOperation>();
    assert_wire::<telic::VirtualPersistenceOutcome>();
    assert_wire::<telic::VirtualPersistenceReceipt>();
    assert_wire::<telic::VirtualRecoveryPersistenceCommand>();
    assert_wire::<telic::VirtualRegionCurrent>();
    assert_wire::<telic::VirtualRegionLifecycle>();
    assert_wire::<telic::VirtualRehydratedOccurrence>();
    assert_wire::<telic::VirtualRehydrationPersistenceCommand>();
    assert_wire::<telic::VirtualResolutionPersistenceCommand>();
    assert_wire::<telic::VirtualRunCurrent>();
    assert_wire::<telic::VirtualRunDefinition>();
    assert_wire::<telic::VirtualRunExecution>();
    assert_wire::<telic::VirtualRunWeightPersistenceCommand>();
    assert_wire::<telic::VirtualStateMutation>();
    assert_wire::<telic::VirtualWorkCurrent>();
    assert_wire::<telic::VirtualWorkPlacement>();
    assert_wire::<telic::EvolutionCurrent>();
    assert_wire::<telic::EvolutionPersistenceCommand>();
    assert_wire::<telic::EvolutionStateFamily>();
    assert_wire::<telic::ResourcePin>();
    assert_wire::<telic::ResourcePinKind>();
    assert_wire::<telic::ResourcePinReceipt>();
    assert_wire::<telic::ResourceReleaseReceipt>();
    assert_wire::<telic::ResourceRetentionFamily>();
    assert_wire::<telic::ResourceRetentionSubject>();

    let _: fn(&telic::VirtualClaimOutcome) -> &telic::VirtualPersistenceReceipt = receipt;
}
