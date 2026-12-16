export * from './contract';
export { resolveMachineApplyTarget, visitProjectMachines } from './machine-apply-target';
export { CLIP_SOUND_OBJECT_TYPES, clipsPatchActionLabel } from './patch-clips';

export {
  assignExplicitScoreObjectId,
  assignScoreObjectId,
  getScoreObjectId,
  recordScoreObjectIdForData,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
  assignClojureLibraryEntrySnapshotId,
  assignExplicitClojureLibraryEntrySnapshotId,
  getClojureLibraryEntrySnapshotId,
  getClojureProjectEntrySnapshotIds,
  setClojureProjectEntrySnapshotIds,
  transferClojureProjectEntrySnapshotIds,
  assignLayerSelectionId,
  getArrangementInstrumentOwnerIdentity,
  getTrackInstrumentOwnerIdentity,
} from './identity';

export {
  createBsbWidgetSnapshotFromWidget,
  createDefaultBsbWidgetSnapshot,
  ensureUniqueName,
  getWidgetResolution,
  getWidgetResolutionDecimal,
  snapWidgetValueToResolution,
} from './bsb-widgets';

export {
  createEmptyProjectPropertiesSnapshot,
  createEmptyClojureProjectSnapshot,
  createEmptyScratchPadSnapshot,
  createEmptyProjectEditorSnapshot,
  resolveTimelineScoreObjects,
  createScoreDocumentSnapshot,
  resolveScoreInsertionLocation,
  createEmptyScoreDocumentSnapshot,
  createBlueLiveEditorTargetSnapshot,
  createScoreObjectPropertiesTarget,
  setCodeText,
  recordExistingScoreObjectIds,
  resolveTimelineTarget,
  resolveTimelineTargetWithSelectionId,
  resolveEditorTarget,
  createNoteProcessorChainSnapshot,
  createScoreObjectEditorDocument,
  createFallbackEditorDocument,
  createProjectEditorSnapshot,
  createScopedProjectEditorSnapshot,
  resolveSnapshotSectionsForChangedTargets,
  type ProjectEditorSnapshotSection,
} from './snapshot-score';

export {
  createEffectEditorSnapshot,
  createEffectEditorViewSnapshot,
  createMixerEffectEntrySnapshot,
  createLibraryEffectSnapshot,
  createEmptyMixerSnapshot,
  createMixerSnapshot,
  createEmptyOrchestraSnapshot,
  createEmptyTempoMapSnapshot,
  createEmptyMeterMapSnapshot,
  createTempoMapSnapshot,
  createMeterMapSnapshot,
  createEmptyToolbarProjectTransportSnapshot,
  createToolbarProjectTransportSnapshot,
  createProjectPropertiesSnapshot,
  createClojureProjectSnapshot,
  createProjectUdoListSnapshot,
  udoToSnapshot,
  createInstrumentSnapshot,
  createTrackInstrumentEditorSnapshot,
  createOrchestraSnapshot,
  createBlueLiveProjectSnapshot,
  createMidiScaleSnapshot,
  createTrackerColumnSnapshot,
  createMidiInputProcessorSnapshot,
  createJMaskEditorPayload,
  createJMaskPayloadSummary,
} from './snapshot-mixer-orchestra';

export { applyScoreTimeStatePatch, isScoreColorPatchAccepted } from './patch-score';

export {
  applyProjectPropertiesPatch,
  applyClojureProjectPatch,
  applyJMaskPatchToPayload,
  findMixerChannelById,
  applyEffectEditablePatchToEffect,
  reconcileMixerSnapshotWithArrangement,
  reconcileMixerWithArrangement,
  createNestedPolyObjectSnapshot,
  mixerPatchActionLabel,
} from './patch-mixer-bluelive';

export {
  orchestraPatchActionLabel,
  bsbInterfaceActionLabel,
  type BsbActionLabelContext,
} from './snapshot-mixer-orchestra';

export {
  applyProjectDocumentPatch,
  isEmptyProjectDocumentPatch,
  isScalarProjectDocumentPatch,
  classifyProjectDocumentPatch,
  validateProjectDocumentPatch,
  KNOWN_PROJECT_DOCUMENT_PATCH_KEYS,
  type KnownProjectDocumentPatchKey,
} from './patch-document';

export {
  collectBsbReplacementKeysFromSnapshotTree,
  collectBsbReplacementKeysFromWidgetTree,
  getBsbReplacementKeysFromSnapshot,
  getBsbReplacementKeysFromWidget,
} from '../bsb-widget-keys';
