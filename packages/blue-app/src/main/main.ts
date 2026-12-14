import { recoverMacRenderScratch } from './macos-render-scratch';
import { AudioFileAccess } from './audio-file-access';
import { AudioClipMediaEdits } from './audio-clip-media-edits';
import { clipboardSaveRefs } from '../shared/project-editor/sound-object-clipboard';
import {
  clipMediaBasePath,
  prepareProjectForSave,
  relocateClipMediaPath,
  visitClipItemMedia,
} from './clip-media-paths';
import { AUDIO_FILE_PLAYER_EXTENSIONS } from '../shared/audio-player-formats';
/**
 * Electron main process — manages app window, file dialogs, and engine lifecycle.
 */
import {
  app,
  BrowserWindow,
  clipboard,
  ipcMain as electronIpcMain,
  dialog,
  Menu,
  nativeImage,
  safeStorage,
  shell,
} from 'electron';
import * as path from 'path';
import { pathToFileURL } from 'node:url';
import { configureWorkbenchPopouts } from './workbench-popout';
import { tmpdir } from 'node:os';
import * as fs from 'fs';
import { readArrangementInstrumentImport } from './ipc/arrangement-instrument-import';
import { randomUUID } from 'node:crypto';

import {
  AudioClip,
  BlueData,
  type XmlDiagnostic,
  XmlLoadError,
  TrackLayerGroup,
  type BlueX7Voice,
  setExternalCommandExecutor,
  convertCSDtoBlue,
  convertOrcScoToBlue,
  CSDImportMode,
  buildMidiImportProject,
  buildMixerRouteGraph,
  resolveMixerGateIntent,
  prepareRuntimeScore,
  type RuntimeScorePreparation,
  type LiveMixerCompileOptions,
  Send,
} from '@blue/data';
import { buildBatchedEngineOutputPayload, type EngineOutputChunk } from '../shared/io-provider';
import { buildMeterBindingMapPayload } from './meter-binding';
import {
  openSettingsWindow,
  requestSettingsWindowCloseForQuit,
  resolveSettingsWindowClose,
  sendProjectAudioStatusToSettings,
} from './settings-window';
import { closeAboutWindow, openAboutWindow, syncAboutWindowZoom } from './about-window';
import { resolveAppMetadata } from './app-metadata';
import {
  loadProgramSettings,
  saveProgramSettings,
  resetPanel,
  syncLegacyRendererSettings,
  updatePlaybackPreferences,
} from './program-settings-store';
import {
  loadWindowLayoutSettings,
  resetWindowLayout,
  setCurrentSessionWindowResetHandler,
  updateWindowLayout,
} from './window-layout-store';
import {
  attachWindowStateHandlers,
  getAvailableDisplayWorkAreas,
  resetTrackedWindowsToDefaultBounds,
  restoreWindowState,
} from './window-state-manager';
import { applyProgramSettingsToNewProject } from './program-settings-application';
import {
  buildRealtimeEngineOptions as buildRealtimeEngineOptionsFromSettings,
  buildUsageMatrix,
  getSharedOutputSettingsIdentity,
} from './program-settings-usage';
import {
  commitAudioFileDrop,
  AudioClipDropGrants,
  importAudioClip,
  getFileManagerRoots,
  validateFileManagerDirectory,
} from './file-manager-service';
import {
  NATIVE_CONFIRMATION_CHANNEL,
  type NativeConfirmationResult,
} from '../shared/confirmation-dialog';
import { showNativeConfirmation } from './native-confirmation';
import { BLUE_X7_IMPORT_SYSEX_CHANNEL, selectBlueX7SysexFile } from './blue-x7-sysex-import';
import {
  COMMIT_AUDIO_FILE_DROP_CHANNEL,
  AUDIO_CLIP_DROP_CHANNEL,
  IMPORT_AUDIO_CLIP_CHANNEL,
  FILE_MANAGER_GET_ROOTS_CHANNEL,
  FILE_MANAGER_LIST_DIRECTORY_CHANNEL,
  FILE_MANAGER_VALIDATE_DIRECTORY_CHANNEL,
} from '../shared/file-manager';
import type { ProgramSettingsSnapshot } from '../shared/program-settings';
import {
  createDefaultPlaybackSettings,
  normalizeDefaultLayerGroupType,
} from '../shared/program-settings';
import { createCsoundManualService } from './csound-manual-service';
import {
  isEffectEditorPatchRequest,
  isEffectEditorRequest,
  isTrackInstrumentEditorPatchRequest,
  isTrackInstrumentEditorRequest,
  TRACK_INSTRUMENT_RUNTIME_STATUS_QUERY_CHANNEL,
  TRACK_INSTRUMENT_RUNTIME_STATUS_SUBSCRIBE_CHANNEL,
  TRACK_INSTRUMENT_RUNTIME_STATUS_UNSUBSCRIBE_CHANNEL,
} from '../shared/track-instrument-editor-contract';
import type { EngineProbeRequest, EngineProbeResult } from '../shared/engine-runtime';
import type { CsoundIoQueryRequest, CsoundIoQueryResult } from '../shared/csound-runtime';
import { initializeJavaScriptRuntime, JavaScriptSession } from '@blue/data';
import type { AudioLayoutManifest } from '@blue/data';
import { EngineBridge } from './engine-bridge';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { ClipPlaybackController, prepareProjectClips } from './clip-playback';
import { SharedProjectPlayback } from './shared-project-playback';
import {
  CLIP_ELIGIBILITY_CANCEL,
  CLIP_ELIGIBILITY_READ,
  CLIP_PLAYBACK_READ,
  CLIP_PLAYBACK_REQUEST,
  CLIP_PLAYBACK_STATUS,
  SHARED_PLAYBACK_READ,
  SHARED_PLAYBACK_INTENT,
  SHARED_PLAYBACK_STATUS,
  isClipPlaybackRequest,
  isSharedPlaybackActive,
  codeEvaluationTarget,
  SHARED_EVALUATION_GUIDANCE,
  isSharedPlaybackIntent,
  type ClipPlaybackResult,
} from '../shared/clip-playback';
import { RuntimeScoreFixedChannels, makeRuntimeScoreCandidate } from './runtime-score-candidate';
import {
  RuntimeScoreMixerGates,
  RuntimeScorePublisher,
  createRuntimeScoreSubmissionController,
  formatRuntimeScoreIneligibleReason,
  runtimeScoreProfileReason,
} from './runtime-score-publication';
import {
  RUNTIME_SCORE_CONTROL_CHANNEL,
  isRuntimeScoreControlRequest,
  type RuntimeScoreControlResult,
} from '../shared/runtime-score-playback';
import {
  clearActiveBlueX7Bindings,
  createBlueX7RuntimeEnvironment,
  getActiveBlueX7Binding,
  invalidateActiveBlueX7Binding,
  setActiveBlueX7Bindings,
  syncBlueX7InstrumentPatchToRuntime,
  type BlueX7EngineSyncDeps,
} from './blue-x7-engine-sync';
import { requestBlueX7EffectiveValues } from './blue-x7-runtime-sync';
import {
  isBlueX7EffectiveValuesRequest,
  type BlueX7PerformanceKind,
  type BlueX7EffectiveValuesRequest,
} from '../shared/project-editor/contract';
import {
  getKnownMixerEntrySnapshotId,
  getMixerChannelSnapshotId,
  getLiveOrchestraTrackKey,
  getRuntimeScoreSourceIdentity,
  transferProjectEditorIdentities,
} from '../shared/project-editor/identity';
import { BlueLiveEngineSession, type BlueLiveStatusSnapshot } from './blue-live-engine';
import {
  BlueLiveTriggerController,
  stopBlueLiveForProjectReplacement,
  type BlueLiveTriggerControllerAccessors,
} from './blue-live-trigger-controller';
import { EngineRuntimeService } from './engine-runtime';
import { buildApplicationMenuTemplate } from './application-menu';
import type { NativeMenuCommand } from '../shared/workbench-menu';
import {
  resolveExampleLibraryPickerSelection,
  resolveExampleProjectPath,
} from './example-project-path';
import { isSameProjectPathIdentity } from './project-path';
import {
  createExampleLibraryService,
  type ExampleLibraryInspection,
} from './example-library/service';
import { createFactoryManifestProvider } from './example-library/manifest';
import {
  formatExampleConflictDetail,
  runOpenExampleProjectFlow,
  type UpdateOfferChoice,
} from './open-example-project-flow';
import {
  prepareProjectXml,
  formatProjectXmlDiagnostics,
  resolveProjectSaveDecision,
  runProjectFileReplacement,
  runTransactionalSaveAs,
  type ReplacementSaveChoice,
} from './project-replacement-flow';
import {
  runCsdImportReplacement,
  runMidiImportReplacement,
  runNonInteractiveProjectLoad,
  runOrcScoImportReplacement,
} from './project-replacement-entry-points';
import { createAppZoomController } from './app-zoom-controller';
import { sweepStaleBlueEngineProcesses } from './engine-process-registry';
import {
  classifyEngineFailure,
  EngineRecoveryCoordinator,
  EngineRecoveryError,
} from './engine-recovery';
import { MixerGainPreviewAdapter } from './mixer-gain-preview';
import { showEngineRecoveryFailureDialog } from './engine-recovery-dialog';
import type { EngineRecoverySessionKind } from '../shared/engine-recovery';
import {
  closeEffectEditorWindowsForOwner,
  broadcastProjectDocumentUpdateToEffectWindows,
  focusEffectEditorWindowMode,
  hasOpenProjectEffectWindows,
  openEffectEditorWindow,
  openEffectInterfaceWindow,
} from './effect-editor-window-manager';
import {
  broadcastProjectDocumentUpdateToTrackInstrumentWindows,
  broadcastTrackOrchestraStatus,
  trackOrchestraBinding,
  closeTrackInstrumentEditorWindows,
  focusTrackInstrumentEditorWindow,
  getOpenTrackInstrumentTargets,
  isTrackInstrumentEditorWebContents,
  openTrackInstrumentEditorWindow,
} from './track-instrument-editor-window-manager';
import {
  createTrackEditorRuntimeStatusCoordinator,
  type TrackEditorRuntimeStatusCoordinator,
} from './track-editor-runtime-status';
import { cleanupTempCsdSnapshots } from './render-command';
import { saveGeneratedCsdToDisk } from './csd-export';
import { normalizeWorkDirectory, resolveWorkDirectoryDefaultPath } from './work-directory';
import { registerBlueAudioScheme, registerBlueAudioProtocolHandler } from './audio-stream-protocol';
import { createMainExternalExecutor } from './external-executor';
import { inspectSoundFont } from './soundfont-viewer';
import { writeProjectXml } from './project-file-writer';
import {
  buildAutomationRuntimeTimingContext,
  collectAffectedProjectScoreAutomationParameterIds,
  syncScoreAutomationParametersToEngine,
} from './score-automation-runtime-sync';
import type { JavaRuntimeClient } from './java-runtime/java-runtime-client';
import { JavaRuntimeSessionManager } from './java-runtime/java-runtime-session';
import { createReplConsoleCoordinator } from './repl-console-coordinator';
import { testScoreObject } from './score-object-test';
import { runScoreObjectTestRequest as runFencedScoreObjectTestRequest } from './score-object-test-request';
import {
  testPythonInstrument,
  type PythonInstrumentTestRequest,
  type PythonInstrumentTestResult,
} from './python-instrument-test';
import { auditionSelectedScoreObjects } from './audition-score-objects';
import { createLibraryScorePreview } from './library-score-preview';
import {
  buildRuntimeBindingRegistry,
  syncCompiledRuntimeParameterNames,
} from './runtime-parameter-sync';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import {
  compileLiveMixer,
  ensureMixerEditorIdentities,
  findMixerEffect,
  liveMixerStartup,
} from './live-mixer-project';
import type { LiveMixerIssue } from './live-mixer-reconciliation';
import {
  ProjectRuntimeReconciliation,
  applyRuntimeChannelValuesBatch,
  type AcknowledgedRuntimeClient,
  type RuntimeMixerGatesOperation,
  type RuntimeOperationAck,
  type RuntimeWorkOperation,
  extractPatchRuntimeWork,
} from './project-runtime-reconciliation';
import { MixerGatePublisher, type MixerGateEngineIO } from './mixer-mute-solo-runtime';
import {
  collectBsbInstrumentRuntimeChannels,
  syncBsbInstrumentRuntimeChannels,
  syncBsbRealtimeControlUpdate,
} from './bsb-instrument-runtime-sync';
import {
  broadcastToWorkbenchWindows,
  disposeWorkbenchWindowHost,
  hasFloatingWorkbenchWindows,
  initWorkbenchWindowHost,
  registerFloatingWindow,
  getWorkbenchWindowManager,
  registerMainWindow,
  routeFocusPanel,
  sendToFocusedWorkbenchWindow,
  sendToMainWindow,
} from './workbench-window-host';
import { getWindowTitle } from '../shared/window-title';
import { PROJECT_DOCUMENT_UPDATED_CHANNEL } from '../shared/workbench-window-contract';
import {
  REPL_CONSOLE_CLOSE_CHANNEL,
  REPL_CONSOLE_EVALUATE_CHANNEL,
  REPL_CONSOLE_OPEN_CHANNEL,
  REPL_CONSOLE_REINITIALIZE_CHANNEL,
  isReplConsoleLanguage,
  type ReplConsoleCloseRequest,
  type ReplConsoleCloseResult,
  type ReplConsoleEvaluateRequest,
  type ReplConsoleEvaluateResult,
  type ReplConsoleOpenRequest,
  type ReplConsoleOpenResult,
  type ReplConsoleReinitializeRequest,
  type ReplConsoleReinitializeResult,
} from '../shared/repl-console';
import {
  SOUND_FONT_FILE_SELECT_CHANNEL,
  SOUND_FONT_INSPECT_CHANNEL,
} from '../shared/soundfont-viewer';
import { WINDOW_LAYOUT_DISPLAY_WORK_AREAS_CHANNEL } from '../shared/window-layout-settings';
import {
  JAVASCRIPT_RUNTIME_REINITIALIZE_CHANNEL,
  type ScriptRuntimeReinitializeResult,
} from '../shared/script-runtime';
import { ABOUT_WINDOW_CLOSE_CHANNEL, APP_METADATA_GET_CHANNEL } from '../shared/app-metadata';
import { MidiInputCoordinator } from './midi-input-coordinator';
import { parseMidiImportBytes } from './midi-import-parser';
import { MidiImportService } from './midi-import-service';
import type { MidiImportCommitResult, MidiImportStartResult } from '../shared/midi-import';
import { decideMidiPermission, isSameApplicationLocation } from './midi-permission';
import { OscControlService } from './osc-control-service';
import {
  McpBridge,
  McpConsoleTailBuffer,
  buildMcpEngineStatusSnapshot,
  type McpAuthContext,
  type McpDocumentReceipt,
  type McpResult,
} from './mcp-bridge';
import { buildMcpClientConfig } from './mcp-client-config';
import { createFileCredentialInterlock, McpCredentialManager } from './mcp-credential';
import { captureAuthorizedRenderRoot } from './mcp-render';
import {
  createGuardedMcpPlaybackController,
  runGuardedPlaybackSequence,
  type McpPlaybackConfirmationOutcome,
  type McpPlaybackFence,
} from './mcp-playback';
import { createBlueMcpServer } from './mcp-tools';
import { McpServerService } from './mcp-server-service';
import {
  MCP_SERVER_COPY_CLIENT_CONFIG_CHANNEL,
  MCP_SERVER_COPY_CREDENTIAL_CHANNEL,
  MCP_SERVER_GET_STATUS_CHANNEL,
  MCP_SERVER_ROTATE_CREDENTIAL_CHANNEL,
  MCP_SERVER_STATUS_CHANGED_CHANNEL,
  createInitialMcpServerStatus,
  isMcpClientConfigTarget,
  type McpCopyResult,
  type McpRotateResult,
  type McpServerStatus,
} from '../shared/mcp-server';
import {
  SETTINGS_CLOSE_RESPONSE_CHANNEL,
  SETTINGS_CONFIRM_CLOSE_CHANNEL,
  type SettingsClosePromptResponse,
  type SettingsCloseResolution,
} from '../shared/settings-window';
import {
  OSC_CONTROL_COMMAND_CHANNEL,
  OSC_CONTROL_GET_SNAPSHOT_CHANNEL,
  OSC_CONTROL_SNAPSHOT_CHANGED_CHANNEL,
  createInitialOscServerRuntimeSnapshot,
  type OscCommandEvent,
  type OscServerRuntimeSnapshot,
} from '../shared/osc-control';
import {
  createProjectEditorSnapshot,
  createScopedProjectEditorSnapshot,
  createScoreObjectEditorDocument,
  createNestedPolyObjectSnapshot,
  resolveTimelineScoreObjects,
  createNoteProcessorChainSnapshot,
  isEmptyProjectDocumentPatch,
  isBsbRealtimeControlUpdate,
  createScoreObjectPropertiesTarget,
  resolveEditorTarget,
  type EffectEditorPatchRequest,
  type EffectEditorRequest,
  type TrackInstrumentEditorPatchRequest,
  type TrackInstrumentEditorRequest,
  type TrackInstrumentEditorPatchResult,
  type BlueLiveNoteTriggerRequest,
  type BlueLiveNoteTriggerResult,
  type LegacyBlueLiveTriggerRequest,
  type LegacyBlueLiveTriggerResult,
  type BsbRealtimeControlUpdate,
  type ProjectDocumentCommitReceipt,
  type ProjectDocumentPatch,
  type ProjectLoadedPayload,
  type ClojureProjectSnapshot,
  type NoteProcessorChainSnapshot,
  type ScoreObjectEditorRequest,
  type ScoreObjectEditorDocumentSnapshot,
  type ScoreObjectTestResult,
  type ScoreObjectLocationRef,
  type ScoreObjectEditorTargetSnapshot,
  type PolyObjectLayerGroupSnapshot,
  type AudioFileSelectionResult,
  type FrozenSoundObjectSaveCopyResult,
} from '../shared/project-editor';
import {
  inspectAudioFileMetadata,
  inspectFrozenArtifact,
  selectScoreObjectAudioFile,
  saveFrozenSoundObjectCopy,
} from './score-object-file-operations';
import {
  prepareScoreObjectImport,
  validateScoreObjectExport,
  type ScoreObjectExportResult,
  type ScoreObjectImportResult,
} from '../shared/score-object-file';
import type {
  RenderOperationResult,
  FreezeOperationResult,
} from '../shared/render-freeze-contract';
import { createRenderFreezeCoordinator } from './render-freeze-coordinator';
import { createSecondaryEditorCoordinator } from './secondary-editor-coordinator';
import {
  isCancelRenderOperationRequest,
  isFreezeScoreObjectsRequest,
  isRenderToDiskRequest,
} from '../shared/render-freeze-contract';
import {
  generateDiskCsdForScreen,
  generateRealtimeCsdForScreen,
  generateRealtimePlaybackCsd,
} from './csd-generation';
import {
  audioLayoutDiagnosticFromError,
  preflightAudioLayout,
  preflightBlueEngineScoreAudioLayout,
  type PreflightAudioLayoutOptions,
} from './audio-layout-preflight';
import { type AudioLayoutDiagnostic, type AudioLayoutErrorPayload } from '../shared/audio-layout';
import { BlueSynthBuilder } from '@blue/data';
import {
  collectMissingAudioFiles,
  prepareMissingAudioRelink,
  getActiveMissingAudioSession,
  setActiveMissingAudioSession,
  clearMissingAudioSession,
  createMissingAudioSessionId,
} from './missing-audio-assets';
import type {
  MissingAudioAssetsChooseRequest,
  MissingAudioAssetsResolveRequest,
  MissingAudioAssetsResolveResult,
  MissingAudioAssetsSession,
} from '../shared/missing-audio-assets';
import { UnifiedLibraryService } from './unified-library/service';
import { registerUnifiedLibraryIpc } from './unified-library/ipc';
import { UnifiedLibraryProjectAdapter } from './unified-library/project-adapter';
import { CodeRepositoryService } from './code-repository/service';
import { registerCodeRepositoryIpc } from './code-repository/ipc';
import { BlueShareService } from './blueshare/service';
import { RememberedSessionStore } from './blueshare/remembered-session';
import { DEFAULT_BLUESHARE_ORIGIN } from './blueshare/transport';
import { registerBlueShareIpc } from './blueshare/ipc';
import { registerMainProcessDomainIpc } from './ipc/main-process-domain-ipc';
import {
  createClipEligibilityHandlers,
  createLiveOrchestraHandlers,
} from './ipc/playback-runtime-ipc';
import {
  LIVE_ORCHESTRA_READ,
  LIVE_ORCHESTRA_APPLY,
  LIVE_ORCHESTRA_STATUS,
} from '../shared/live-orchestra';
import { getClipPlacementPreview } from './ipc/project-document-ipc';
import type {
  IpcMainEventListener,
  IpcMainInvokeHandler,
  IpcMainLike,
} from './ipc/ipc-registration';
import { createProjectLifecycle } from './project-lifecycle';
import { forkProjectGraph } from './project-history-graph';
import { createProjectHistory, type ProjectHistorySnapshotCaptureContext } from './project-history';
import { ProjectSession } from './project-session';
import {
  PROJECT_HISTORY_COMMIT_CHANNEL,
  PROJECT_HISTORY_UNDO_CHANNEL,
  PROJECT_HISTORY_REDO_CHANNEL,
  PROJECT_HISTORY_READ_CHANNEL,
  PROJECT_HISTORY_ENTRIES_CHANNEL,
  PROJECT_HISTORY_REGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_UNREGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_ACK_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_PREPARE_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_RELEASE_CHANNEL,
  PROJECT_HISTORY_CANCEL_OVERSIZE_CHANNEL,
  PROJECT_HISTORY_AVAILABILITY_CHANNEL,
  PROJECT_RUNTIME_OUTCOME_CHANNEL,
  type ProjectHistoryInvalidResponse,
  type ProjectHistoryOrigin,
  type ProjectRuntimeOutcomeEvent,
  type ProjectDocumentCommitMetadata,
  type ProjectHistoryReadResponse,
  type ProjectHistoryEntriesResponse,
  type ProjectDocumentUpdatedEvent as ProjectHistoryDocumentUpdatedEvent,
  type ProjectHistoryControlResponse,
  type FocusedHistoryAvailability,
  type PrepareHistoryBoundaryEvent,
  type ReleaseHistoryBoundaryEvent,
  isFocusedHistoryAvailability,
  validateProjectHistoryCommitRequest,
  validateProjectHistoryUndoRequest,
  validateProjectHistoryRedoRequest,
  validateProjectDocumentPatchBatchRequest,
  validateProjectHistoryReadRequest,
  validateRegisterHistoryParticipantRequest,
  validateUnregisterHistoryParticipantRequest,
  validatePrepareHistoryBoundaryAck,
  validateCancelOversizeProposalRequest,
} from '../shared/project-history';
import { createStartupLifecycle } from './startup-lifecycle';
import {
  runPackagedMetadataVerificationAndExit,
  runPackagedRuntimeVerificationAndExit,
  verifyPackagedProject,
} from './packaged-runtime-verification';

let mainWindow: BrowserWindow | null = null;
const optimisticMainWindowOperationIds = new Set<string>();
let lastApplicationMenuStateKey: string | null = null;
let lastWindowTitle: string | null = null;
const exampleFactoryManifestProvider = createFactoryManifestProvider();
const projectSession = new ProjectSession();
const audioFiles = new AudioFileAccess(() => projectSession.read());
// Load diagnostics belong to a candidate, not canonical project content. Only
// announce them when that candidate is actually installed (opens may cancel).
const projectCompatibilityWarnings = new WeakMap<BlueData, readonly XmlDiagnostic[]>();
let timelinePerformanceGeneration = 0;
let runtimeScorePlaybackDocumentId: string | null = null;
const runtimeScorePublisher = new RuntimeScorePublisher();
let runtimeScoreMixerGates: RuntimeScoreMixerGates | undefined;
let onRuntimeScoreGestureStart:
  | ((gestureId: string, positionBeat: number, changesStart: boolean) => void)
  | null = null;
let blueLivePerformanceGeneration = 0;

function invalidateTimelinePerformanceGeneration(): void {
  const stoppedGeneration = timelinePerformanceGeneration;
  timelinePerformanceGeneration += 1;
  runtimeScorePlaybackDocumentId = null;
  runtimeScorePublisher.stop();
  runtimeScoreMixerGates = undefined;
  onRuntimeScoreGestureStart = null;
  projectRuntimeReconciliation.stopPerformance('timeline');
  timelineGatePublisher.reset('timeline');
  broadcastRuntimePerformanceCleared('timeline');
  clearActiveBlueX7Bindings(stoppedGeneration);
}

function invalidateBlueLivePerformanceGeneration(): void {
  const stoppedGeneration = blueLivePerformanceGeneration;
  blueLivePerformanceGeneration += 1;
  projectRuntimeReconciliation.stopPerformance('blueLive');
  blueLiveGatePublisher.reset('blueLive');
  broadcastRuntimePerformanceCleared('blueLive');
  clearActiveBlueX7Bindings(stoppedGeneration);
}

const timelineGatePublisher = new MixerGatePublisher({
  setChannels: (entries) =>
    engineBridge
      ? engineBridge.setChannels(entries, { orderedGateWrite: true })
      : Promise.resolve({ ok: false, message: 'no-active-engine-session' }),
  getChannels: (names) =>
    engineBridge
      ? engineBridge.getChannels(names)
      : Promise.resolve({ ok: false, message: 'no-active-engine-session' }),
});
const blueLiveGatePublisher = new MixerGatePublisher({
  setChannels: (entries) =>
    blueLiveSession
      ? blueLiveSession.setChannels(entries, { orderedGateWrite: true })
      : Promise.resolve({ ok: false, message: 'no-active-blue-live-session' }),
  getChannels: (names) =>
    blueLiveSession
      ? blueLiveSession.getChannels(names)
      : Promise.resolve({ ok: false, message: 'no-active-blue-live-session' }),
});

function broadcastLiveMixerIssue(issue: LiveMixerIssue): void {
  const current = projectSession.read();
  if (current.documentId !== issue.documentId) return;
  if (issue.detail === null) {
    broadcastRuntimePerformanceCleared('mixer');
    return;
  }
  const event: ProjectRuntimeOutcomeEvent = {
    documentId: issue.documentId,
    revision: current.revision,
    outcomes: [
      {
        performanceKind: 'mixer',
        generation: timelinePerformanceGeneration,
        desiredRevision: issue.revision,
        status: issue.restartRequired ? 'restart-required' : 'failed',
        affectedOwnerIds: [...issue.owners],
        message: issue.detail,
      },
    ],
  };
  broadcastToWorkbenchWindows(PROJECT_RUNTIME_OUTCOME_CHANNEL, event);
}

const projectRuntimeReconciliation = new ProjectRuntimeReconciliation({
  onLiveOrchestraCommit: (commit) => sharedProjectPlayback.onOrchestraCommit(commit),
  getLiveOrchestraHistoryBytes: (ids) => sharedProjectPlayback.getOrchestraHistoryBytes(ids),
  previewLiveRoute: (key, value, current) => engineBridge?.previewLiveRoute(key, value, current),
  onLiveMixerCommit: (commit) =>
    reconcileLiveMixerCommit(engineBridge, () => projectSession.read(), commit),
  resolveRuntimeScoreGateChange: (kind) => {
    const current = getCurrentData();
    if (current && getCurrentProjectSessionDocumentId() === runtimeScorePlaybackDocumentId) {
      return runtimeScoreMixerGates?.observe(buildMixerRouteGraph(current.getMixer()), kind);
    }
    return undefined;
  },
  onRuntimeScoreCommit: (
    { documentId, revision, label, gestureId, patches },
    gates,
    independent,
  ) => {
    if (independent && documentId === runtimeScorePlaybackDocumentId) return;
    if (gestureId && documentId === runtimeScorePlaybackDocumentId) {
      const current = getCurrentData();
      if (current)
        onRuntimeScoreGestureStart?.(
          gestureId,
          current.getRenderStartTime(),
          patches.some((patch) => patch.transport?.renderStartTime !== undefined),
        );
    }
    runtimeScorePublisher.onCommit(documentId, revision, label, gates);
  },
  resolveMixerGates: () => {
    const data = getCurrentData();
    if (!data) return null;
    return resolveMixerGateIntent(data.getMixer(), engineBridge?.hasLiveMixerRevision());
  },
  onOutcome: (outcome, context) => {
    const current = projectSession.read();
    const event: ProjectRuntimeOutcomeEvent = {
      documentId: context?.documentId ?? current.documentId ?? '',
      revision: outcome.desiredRevision,
      outcomes: [outcome],
    };
    for (const win of BrowserWindow.getAllWindows()) {
      if (!win.isDestroyed()) {
        win.webContents.send(PROJECT_RUNTIME_OUTCOME_CHANNEL, event);
      }
    }
  },
});

function broadcastRuntimePerformanceCleared(
  performanceKind: ProjectRuntimeOutcomeEvent['clearPerformanceKind'],
): void {
  const current = projectSession.read();
  if (!current.documentId || !performanceKind) return;
  const event: ProjectRuntimeOutcomeEvent = {
    documentId: current.documentId,
    revision: current.revision,
    outcomes: [],
    clearPerformanceKind: performanceKind,
  };
  for (const win of BrowserWindow.getAllWindows()) {
    if (!win.isDestroyed() && !win.webContents.isDestroyed()) {
      win.webContents.send(PROJECT_RUNTIME_OUTCOME_CHANNEL, event);
    }
  }
}

const historyParticipantSenders = new Map<string, unknown>();
const historyAvailabilityBySender = new Map<number, FocusedHistoryAvailability>();
const trackedHistorySenders = new WeakSet<Electron.WebContents>();

function isHistoryWebContentsLive(contents: Electron.WebContents): boolean {
  if (contents.isDestroyed() || contents.isCrashed()) return false;
  const frame = contents.mainFrame;
  return !frame.isDestroyed() && !frame.detached;
}

function isHistorySenderActive(contextId: string): boolean {
  const sender = historyParticipantSenders.get(contextId);
  if (!sender || typeof sender !== 'object') return false;
  const webContents = sender as Electron.WebContents;
  if (!isHistoryWebContentsLive(webContents)) return false;
  const win = BrowserWindow.fromWebContents(webContents);
  if (win && win.isDestroyed()) {
    return false;
  }
  return true;
}

function broadcastHistoryBoundary(
  channel: string,
  event: PrepareHistoryBoundaryEvent | ReleaseHistoryBoundaryEvent,
): void {
  for (const win of BrowserWindow.getAllWindows()) {
    if (!win.isDestroyed() && isHistoryWebContentsLive(win.webContents)) {
      win.webContents.send(channel, event);
    }
  }
}

function isMainWindowWebContents(sender: unknown): boolean {
  if (!mainWindow || mainWindow.isDestroyed()) return false;
  if (sender === mainWindow.webContents) return true;
  const senderId = (sender as { id?: number } | null | undefined)?.id;
  return typeof senderId === 'number' && senderId === mainWindow.webContents.id;
}

let lastCapturedChangedTargets: readonly string[] | undefined;

function isNonLibraryScalarTarget(target: string): boolean {
  return (
    target === 'transport' ||
    target === 'transport:timeContext' ||
    target === 'blueLive' ||
    target === 'midiInput' ||
    target === 'clojureProject' ||
    target.startsWith('text:') ||
    target.startsWith('property:') ||
    target.startsWith('mixerChannel:')
  );
}

function hasLibraryRelevantChangedTargets(targets: readonly string[] | undefined): boolean {
  if (!targets || targets.length === 0) return true;
  return targets.some((target) => !isNonLibraryScalarTarget(target));
}

function captureHistoryPublishedSnapshot(context: ProjectHistorySnapshotCaptureContext): unknown {
  lastCapturedChangedTargets = context.changedTargets;
  if (!getCurrentData()) return null;
  if (context.reason === 'rollback' && context.operationId !== undefined) {
    // Rollback restores earlier values, so the originating renderer needs the canonical snapshot.
    optimisticMainWindowOperationIds.delete(context.operationId);
  }
  const isMainWindowOptimistic =
    context.reason === 'commit' &&
    context.operationId !== undefined &&
    optimisticMainWindowOperationIds.has(context.operationId);

  if (isMainWindowOptimistic && !hasFloatingWorkbenchWindows()) {
    const hasEffectWindows = hasOpenProjectEffectWindows();
    const trackTargets = getOpenTrackInstrumentTargets();
    if (!hasEffectWindows && trackTargets.length === 0) {
      return null;
    }
    return captureSecondaryWindowPublishedSnapshot(hasEffectWindows, trackTargets);
  }

  const data = getCurrentData();
  if (!data) return null;
  if (context.changedTargets && context.changedTargets.length > 0) {
    return createScopedProjectEditorSnapshot(
      data,
      getCurrentFilePath(),
      getCurrentProjectSessionId(),
      getCurrentProjectSessionDocumentId(),
      context.changedTargets,
      { includeSerializedXml: false },
    );
  }
  return getCurrentProjectDocument();
}

const projectHistory = createProjectHistory({
  session: projectSession,
  captureSnapshot: captureHistoryPublishedSnapshot,
  reconciliation: projectRuntimeReconciliation,
  isParticipantActive: isHistorySenderActive,
  publishUpdated: async (event) => {
    const changedTargets = lastCapturedChangedTargets;
    lastCapturedChangedTargets = undefined;
    if (!getCurrentData()) {
      console.error('[project-history] Refusing to publish an event without an active project');
      return;
    }
    const isMainWindowOptimistic =
      event.acceptedOperationIds?.some((id) => optimisticMainWindowOperationIds.has(id)) ?? false;
    if (isMainWindowOptimistic && !hasFloatingWorkbenchWindows()) {
      const mainEvent = event.snapshot === null ? event : { ...event, snapshot: null };
      sendToMainWindow(PROJECT_DOCUMENT_UPDATED_CHANNEL, mainEvent);
      if (event.snapshot !== null) {
        broadcastProjectDocumentUpdateToEffectWindows(event as never);
        broadcastProjectDocumentUpdateToTrackInstrumentWindows(event as never);
      }
    } else {
      const fullEvent =
        event.snapshot === null ? { ...event, snapshot: getCurrentProjectDocument() } : event;
      if (fullEvent.snapshot === null) {
        console.error(
          '[project-history] Refusing to publish an event without a canonical snapshot',
        );
        return;
      }
      broadcastToWorkbenchWindows(PROJECT_DOCUMENT_UPDATED_CHANNEL, fullEvent);
      broadcastProjectDocumentUpdateToEffectWindows(fullEvent as never);
      broadcastProjectDocumentUpdateToTrackInstrumentWindows(fullEvent as never);
    }
    if (event.publicationKind !== 'checkpoint') {
      clipPlayback.onProjectEdit(
        changedTargets,
        engineBridge?.handledLiveMixerRevision(event.revision),
      );
      sharedProjectPlayback.onProjectEdit();
    } else {
      sharedProjectPlayback.syncProject();
    }
    if (hasLibraryRelevantChangedTargets(changedTargets)) {
      unifiedLibraryService?.publishProjectChanged();
    }
    mcpServerService?.notifyProjectResourcesUpdated();
    rebuildApplicationMenuIfChanged();
    updateWindowTitleIfChanged();
  },
  broadcastPrepareBoundary: async (event) => {
    broadcastHistoryBoundary(PROJECT_HISTORY_BOUNDARY_PREPARE_CHANNEL, event);
  },
  broadcastReleaseBoundary: async (event) => {
    broadcastHistoryBoundary(PROJECT_HISTORY_BOUNDARY_RELEASE_CHANNEL, event);
  },
});

/**
 * Publishes the history checkpoint taken by a successful save. The document
 * and revision are unchanged, so the event is marked as a checkpoint
 * publication; renderers use it to advance the saved-state marker and dirty
 * projection without a mutation (spec 106 FR-009 / T035).
 */
function publishHistoryCheckpoint(): void {
  const current = projectSession.read();
  if (!current.documentId || !current.data) return;
  // Save checkpoints never alter document content or revision, so omit heavy
  // unchanged sections and let renderers keep existing section references intact.
  const snapshot = {
    filePath: getCurrentFilePath(),
    version: current.data.getVersion(),
    sessionId: current.sessionId,
    documentId: current.documentId,
    loaded: true,
  };
  const event: ProjectHistoryDocumentUpdatedEvent = {
    documentId: current.documentId,
    sessionId: current.sessionId,
    revision: current.revision,
    stateId: current.stateId ?? '',
    isDirty: projectHistory.isDirty(),
    history: projectHistory.read(),
    acceptedOperationIds: [],
    publicationKind: 'checkpoint',
    snapshot,
  };
  broadcastToWorkbenchWindows(PROJECT_DOCUMENT_UPDATED_CHANNEL, event);
  broadcastProjectDocumentUpdateToEffectWindows(event as never);
  broadcastProjectDocumentUpdateToTrackInstrumentWindows(event as never);
  mcpServerService?.notifyProjectResourcesUpdated();
  rebuildApplicationMenuIfChanged();
  updateWindowTitleIfChanged();
}

const collectedIpcHandlers = new Map<string, IpcMainInvokeHandler>();
const collectedIpcListeners = new Map<string, IpcMainEventListener>();

function trackHistorySender(sender: Electron.WebContents): void {
  if (trackedHistorySenders.has(sender)) return;
  trackedHistorySenders.add(sender);
  const senderId = sender.id;
  const clearParticipants = () => {
    historyAvailabilityBySender.delete(senderId);
    for (const [contextId, owner] of historyParticipantSenders) {
      const ownerId = (owner as { id?: number })?.id;
      if (owner !== sender && ownerId !== senderId) continue;
      historyParticipantSenders.delete(contextId);
      projectHistory.unregisterParticipant({ contextId });
    }
  };
  sender.once('destroyed', clearParticipants);
  // A renderer can disappear while its window/WebContents survive. Remove
  // its contexts immediately, including from an in-flight settlement barrier.
  sender.on('render-process-gone', (_event, details) => {
    console.error('[project-history] Renderer process gone:', senderId, details);
    clearParticipants();
  });
  // A committed full-page navigation replaces the JS context. In-page and
  // cancelled navigations leave it alive and must retain edit protection.
  sender.on('did-navigate', clearParticipants);
}

/**
 * Keeps the legacy handler bodies close to their existing owners while the
 * domain registrars own the real Electron registration and teardown. The
 * collector is only used during module evaluation; all side effects happen
 * when the five registrars are composed below.
 */
const ipcRegistration: IpcMainLike = {
  handle(channel, listener) {
    if (collectedIpcHandlers.has(channel) || collectedIpcListeners.has(channel)) {
      throw new Error(`Duplicate collected IPC registration: ${channel}`);
    }
    collectedIpcHandlers.set(channel, listener);
  },
  on(channel, listener) {
    if (collectedIpcHandlers.has(channel) || collectedIpcListeners.has(channel)) {
      throw new Error(`Duplicate collected IPC registration: ${channel}`);
    }
    collectedIpcListeners.set(channel, listener);
  },
  removeHandler() {},
  removeListener() {},
};

function getCurrentData(): BlueData {
  // The session intentionally returns null when no project is loaded. Keep
  // the legacy runtime guard behavior at call sites while giving the many
  // existing guarded paths a stable non-null type after their check.
  return projectSession.read().data as BlueData;
}

function getCurrentFilePath(): string {
  return projectSession.read().filePath as string;
}

function getCurrentProjectRevision(): number {
  return projectSession.read().revision;
}

function getCurrentProjectSessionId(): number {
  return projectSession.read().sessionId;
}

function getCurrentProjectSessionDocumentId(): string {
  return projectSession.read().documentId ?? '';
}
let canAuditionScoreObjects = false;
let unifiedLibraryService: UnifiedLibraryService | null = null;
let unregisterUnifiedLibraryIpc: (() => void) | null = null;
let codeRepositoryService: CodeRepositoryService | null = null;
let unregisterCodeRepositoryIpc: (() => void) | null = null;
let blueShareService: BlueShareService | null = null;
let unregisterBlueShareIpc: (() => void) | null = null;
let unregisterDomainIpc: (() => void) | null = null;

let engineBridge: EngineBridge | null = null;
let blueLiveSession: BlueLiveEngineSession | null = null;
let blueLiveTriggerController: BlueLiveTriggerController | null = null;
let clearOrFlushTimelineOutputBatch: ((discard: boolean) => void) | null = null;
let clearOrFlushBlueLiveOutputBatch: ((discard: boolean) => void) | null = null;
let trackEditorRuntimeStatusCoordinator: TrackEditorRuntimeStatusCoordinator | null = null;

function publishTrackEditorRuntimeStatus(): void {
  trackEditorRuntimeStatusCoordinator?.publish({
    playbackRunning: engineBridge?.isCurrentlyPlaying() ?? false,
    blueLiveRunning: blueLiveSession?.isRunning() ?? false,
  });
}

/**
 * Lazily build (or return the cached) Blue Live trigger controller wired to
 * the current canonical-state accessors. The controller reads module-level
 * state through callbacks so main retains ownership.
 */
function getBlueLiveTriggerController(): BlueLiveTriggerController {
  if (blueLiveTriggerController) return blueLiveTriggerController;
  const accessors: BlueLiveTriggerControllerAccessors = {
    getCanonicalProject: () => getCurrentData(),
    getProjectSessionId: () => getCurrentProjectSessionId(),
    getDocumentRevision: () => getCurrentProjectRevision(),
    getBlueLiveSession: () => blueLiveSession,
    getJavaScriptSession: () => javaScriptSession,
    getJavaRuntimeSessionManager: () => javaRuntimeSessionManager,
    getCurrentFilePath: () => getCurrentFilePath(),
  };
  blueLiveTriggerController = new BlueLiveTriggerController(accessors);
  return blueLiveTriggerController;
}
let engineRuntimeService: EngineRuntimeService | null = null;
// A pending quit decision must not authorize native window destruction.
let isQuitRequestPending = false;
let isQuitting = false;
let shutdownPromise: Promise<void> | null = null;
type ShutdownTrigger = 'user' | 'signal';
const SHUTDOWN_STEP_TIMEOUT_MS = 2_000;
let playbackStartPromise: Promise<boolean> | null = null;
const engineRecoveryCoordinator = new EngineRecoveryCoordinator();
let activeAuditionPlayback = false;
let auditionAudioOwner: symbol | null = null;
let timelineStartupOwner: symbol | null = null;
let javaScriptRuntimeReady: Promise<void> | null = null;
let javaScriptSession: JavaScriptSession | null = null;
let javaRuntimeSessionManager: JavaRuntimeSessionManager | null = null;
let midiInputCoordinator: MidiInputCoordinator | null = null;
let oscControlService: OscControlService | null = null;
let mcpServerService: McpServerService | null = null;
const mcpConsoleTail = new McpConsoleTailBuffer();
let activePlaybackDocumentId: string | null = null;
let recentProjectFiles: string[] = [];
let currentFollowPlaybackEnabled = true;
let currentSavedFollowPlayback = true;
let currentFollowPlaybackOnStartEnabled = true;
let currentPlaybackFps = createDefaultPlaybackSettings().playbackFps;
let lastProjectOnLoadState: ProjectOnLoadState | null = null;

function getConfiguredWorkDirectory(): string | undefined {
  return normalizeWorkDirectory(loadProgramSettings().general.workDirectory);
}

async function showCsoundErrorWarning(message: string): Promise<void> {
  const settings = loadProgramSettings();
  if (!settings.general.csoundErrorWarningEnabled || !mainWindow || mainWindow.isDestroyed()) {
    return;
  }

  const result = await showNativeConfirmation(mainWindow, {
    id: 'csound-error-warning',
    type: 'error',
    title: 'Csound Error',
    message: 'There was an error in running Csound.',
    detail: `Please view the Csound Output panel for more information.\n\n${message}`,
    actions: [{ id: 'ok', label: 'OK', role: 'accept' }],
    defaultActionId: 'ok',
    cancelActionId: 'ok',
    checkbox: {
      label: 'Disable Error Message Dialog',
      checked: false,
    },
  });

  if (result.checkboxChecked) {
    const current = loadProgramSettings();
    saveProgramSettings({
      ...current,
      general: {
        ...current.general,
        csoundErrorWarningEnabled: false,
      },
    });
  }
}

function getConfiguredWorkDirectoryDefaultPath(fileName?: string): string | undefined {
  return resolveWorkDirectoryDefaultPath(getConfiguredWorkDirectory(), fileName);
}

const appZoomController = createAppZoomController({
  loadSnapshot: () => loadProgramSettings(),
  saveSnapshot: (snapshot) => saveProgramSettings(snapshot),
  getAllWindows: () => BrowserWindow.getAllWindows(),
});

const midiImportService = new MidiImportService({
  chooseFile: async () => {
    if (!mainWindow) return null;
    const result = await dialog.showOpenDialog(mainWindow, {
      title: 'Select MIDI File',
      defaultPath: getConfiguredWorkDirectory(),
      filters: [{ name: 'MIDI File (*.mid, *.midi)', extensions: ['mid', 'midi'] }],
      properties: ['openFile'],
    });
    return result.canceled || result.filePaths.length === 0 ? null : result.filePaths[0];
  },
  readFile: (filePath) => fs.readFileSync(filePath),
  parseFile: parseMidiImportBytes,
  getProjectSessionId: () => getCurrentProjectSessionId(),
});

interface ProjectOnLoadState {
  projectSessionId: number;
  javaScriptSession: JavaScriptSession | null;
  jythonStateRevision: number | null;
}

// Set application name early (before ready) so macOS menu bar shows "Blue".
// NOTE: In dev mode (running `electron` CLI directly), macOS may still show
// "Electron" in some system UI until the app is packaged. A full dev server
// restart (Ctrl+C then `pnpm run dev` again) is required for this to take
// effect because it is read once at process startup.
app.setName('Blue');

if (process.env.BLUE_VERIFY_USER_DATA_PATH) {
  app.setPath('userData', path.resolve(process.env.BLUE_VERIFY_USER_DATA_PATH));
}

// Deterministic packaged metadata smoke mode. It verifies the release
// metadata consumed by the About dialog before creating windows or starting
// runtime services. The smoke driver and CI matrix rely on this exit-code
// contract.
if (process.env.BLUE_VERIFY_MODE === 'packaged-metadata') {
  runPackagedMetadataVerificationAndExit({
    isPackaged: app.isPackaged,
    appVersion: app.getVersion(),
    appPath: app.getAppPath(),
    resourcesPath: process.resourcesPath,
    releaseChannel: process.env.BLUE_RELEASE_CHANNEL,
    processVersions: {
      electron: process.versions.electron,
      chromium: process.versions.chrome,
      node: process.versions.node,
    },
  });
}

// Deterministic no-audio packaged-resource smoke mode.
// When BLUE_VERIFY_MODE=packaged-resources the main process verifies
// that every runtime dependency (Java helper, Python library, zeromq,
// node:sqlite, externalized workspace packages) is resolvable from the
// installed application and exits without creating windows or starting
// audio/engine subsystems. The smoke driver (verify-packaged-app.mjs) and
// CI matrix rely on this exit-code-based contract.
//
// Run synchronously before any other top-level side effect so window/engine
// setup never races the verifier. Subsequent IPC registrations and the
// app.whenReady() callback below never execute in this mode.
if (process.env.BLUE_VERIFY_MODE === 'packaged-resources') {
  runPackagedRuntimeVerificationAndExit({
    isPackaged: app.isPackaged,
    mainModuleDir: __dirname,
    resourcesPath: process.resourcesPath,
    userDataPath: app.getPath('userData'),
  });
}

setCurrentSessionWindowResetHandler(() => {
  resetTrackedWindowsToDefaultBounds(BrowserWindow.getAllWindows());
});

function getCurrentProjectDocument() {
  if (!getCurrentData()) {
    return null;
  }

  return createProjectEditorSnapshot(
    getCurrentData(),
    getCurrentFilePath(),
    getCurrentProjectSessionId(),
    getCurrentProjectSessionDocumentId(),
    { includeSerializedXml: false },
  );
}

function broadcastOscSnapshot(snapshot: OscServerRuntimeSnapshot): void {
  for (const window of BrowserWindow.getAllWindows()) {
    if (!window.isDestroyed() && !window.webContents.isDestroyed()) {
      window.webContents.send(OSC_CONTROL_SNAPSHOT_CHANGED_CHANNEL, snapshot);
    }
  }
}

function dispatchOscCommand(event: OscCommandEvent): void {
  if (
    !mainWindow ||
    mainWindow.isDestroyed() ||
    mainWindow.webContents.isDestroyed() ||
    isQuitting ||
    isQuitRequestPending
  ) {
    return;
  }
  mainWindow.webContents.send(OSC_CONTROL_COMMAND_CHANNEL, event);
}

function initializeOscControlService(): void {
  if (oscControlService) return;
  const preferences = loadProgramSettings().osc;
  oscControlService = new OscControlService(preferences, {
    onSnapshot: broadcastOscSnapshot,
    onCommand: dispatchOscCommand,
  });
  void oscControlService.start(preferences);
}

const secondaryEditorCoordinator = createSecondaryEditorCoordinator({
  getCurrentData,
  getCurrentProjectSessionId,
  getCurrentProjectRevision,
  getEngineBridge: () => engineBridge,
  isBlueLiveRunning: () => blueLiveSession?.isRunning() ?? false,
  commitProjectDocumentPatchBatch: (patches, options) =>
    commitProjectDocumentPatchBatch(patches, options),
  syncEngineWithProjectPatch: (data, patch) => syncEngineWithProjectPatch(data, patch),
});

const {
  captureSecondaryWindowPublishedSnapshot,
  getProjectMixerChannelBySnapshotId,
  getProjectEffectEntryByRequest,
  getProjectEffectEditorSnapshot,
  trackInstrumentRequestIsCurrent,
  getCurrentTrackInstrumentEditorSnapshot,
  applyTrackInstrumentEditorPatch,
  computeInterfaceBounds,
  applyProjectEffectEditorPatch,
  maybeCloseRemovedProjectEffectEditors,
  maybeCloseRemovedTrackInstrumentEditors,
} = secondaryEditorCoordinator;

function updateWindowTitleIfChanged(): void {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  const nextTitle = getWindowTitle(getCurrentFilePath(), projectHistory.getSaveState());
  if (nextTitle === lastWindowTitle) return;
  lastWindowTitle = nextTitle;
  mainWindow.setTitle(nextTitle);
}

function computeApplicationMenuStateKey(): string {
  const historyState = projectHistory.read();
  const focusedWindow = BrowserWindow.getFocusedWindow();
  const focusedProjection = focusedWindow
    ? historyAvailabilityBySender.get(focusedWindow.webContents.id)
    : undefined;
  return JSON.stringify([
    hasLoadedProject(),
    isRenderOperationActive(),
    canAuditionScoreObjects,
    Boolean(getCurrentFilePath()) && projectHistory.getSaveState() === 'modified',
    currentFollowPlaybackEnabled,
    currentFollowPlaybackOnStartEnabled,
    historyState.canUndo,
    historyState.canRedo,
    historyState.undoLabel ?? null,
    historyState.redoLabel ?? null,
    focusedWindow?.webContents.id ?? null,
    focusedProjection ?? null,
    getRecentProjectFilesSnapshot(),
  ]);
}

function rebuildApplicationMenuIfChanged(): void {
  const nextKey = computeApplicationMenuStateKey();
  if (nextKey === lastApplicationMenuStateKey) return;
  lastApplicationMenuStateKey = nextKey;
  rebuildApplicationMenu();
}

// ─── Render/Freeze coordinator ───

const renderFreezeCoordinator = createRenderFreezeCoordinator({
  getCurrentData,
  getCurrentFilePath,
  getCurrentProjectDirectory,
  getCurrentProjectSessionId,
  getCurrentProjectSessionDocumentId,
  getCurrentProjectRevision,
  getCurrentProjectStateId: () => projectSession.read().stateId,
  getCurrentProjectDocument,
  getMainWindow: () => mainWindow,
  getEngineRuntimeService: () => engineRuntimeService,
  getJavaScriptSession: () => javaScriptSession,
  getProjectHistory: () => projectHistory,
  loadProgramSettings,
  getConfiguredWorkDirectory,
  runProjectOnLoad: (data) => runProjectOnLoad(data),
  transferProjectEditorIdentities,
  authorizeAudioFilePath: (file) => audioFiles.authorizeSelectedFile(file),
  broadcastToWorkbenchWindows,
  rebuildApplicationMenuIfChanged,
});

const {
  isRenderOperationActive,
  createCsoundExecutionSeam,
  handleRenderToDisk,
  handleFreezeScoreObjects,
  handleCancelRenderOperation,
} = renderFreezeCoordinator;

const clipStretchPreparation = new ClipStretchPreparation({
  executeCsound: (request, hooks) => {
    if (!engineRuntimeService) throw new Error('Blue Engine is unavailable for audio preparation.');
    return engineRuntimeService.executeCsound(request, hooks);
  },
});
const directMixerDeviceBaseline =
  Boolean(process.env.BLUE_LIVE_MIXER_CAPTURE_PATH) &&
  process.env.BLUE_LIVE_MIXER_DEVICE_VARIANT === 'direct';
const sharedProjectPlayback = new SharedProjectPlayback({
  notifyOrchestra: (snapshot) => {
    broadcastToWorkbenchWindows(LIVE_ORCHESTRA_STATUS, snapshot);
    broadcastTrackOrchestraStatus(snapshot, resolveTrackOrchestraKey);
  },
  enabled: () => true,
  requireLiveMixer: !directMixerDeviceBaseline,
  readProject: () => projectSession.read(),
  bridge: () => engineBridge,
  projectDirectory: getCurrentProjectDirectory,
  sampleDirectory: (data, directory) => {
    const media = getProjectMediaDirectory(data, directory);
    return media && fs.existsSync(media) ? media : null;
  },
  prepareStockScore: async (data, options) => {
    await ensureJavaScriptEngine();
    if (getCurrentData() !== data) throw new Error('The project changed during Score preparation.');
    const runtimeClient = await runProjectOnLoad(data);
    if (getCurrentData() !== data) throw new Error('The project changed during Score preparation.');
    return generateRealtimePlaybackCsd(data, {
      ...options,
      session: javaScriptSession ?? undefined,
      runtimeClient,
    });
  },
  automationTiming: buildAutomationRuntimeTimingContext,
  restartStockLoop: () => {
    if (!mcpPlaybackController.canRestartLoopPlayback()) return;
    const fence = mcpPlaybackController.createLoopRestartFence();
    void trackPlaybackStart(startSharedScore(() => fence?.check().ok ?? true));
  },
  engineOptions: buildRealtimeEngineOptions,
  prepareMedia: clipStretchPreparation,
  notify: (status) => {
    broadcastToWorkbenchWindows(SHARED_PLAYBACK_STATUS, status);
    sendProjectAudioStatusToSettings(status);
  },
  onMixerIssue: broadcastLiveMixerIssue,
  registerRuntimePerformance: (data, render, bridge, isCurrent) => {
    syncCompiledRuntimeParameterNames(
      data.getArrangement(),
      data.getMixer(),
      render.parameters,
      data.getScore(),
      render.liveMixer,
    );
    const generation = registerRealtimePerformance(data, render, bridge, {
      sharedCurrent: isCurrent,
    });
    broadcastRuntimePerformanceCleared('timeline');
    return () => {
      if (timelinePerformanceGeneration !== generation) return;
      activePlaybackDocumentId = null;
      invalidateTimelinePerformanceGeneration();
    };
  },
});
const clipPlayback = new ClipPlaybackController({
  playbackProject: (data) => sharedProjectPlayback.playbackProject(data),
  read: () => projectSession.read(),
  prepare: async (data, selection, compiled, scope) => {
    const base = clipMediaBasePath(projectSession.read());
    const directory = base ? path.dirname(base) : null;
    const samples = getProjectMediaDirectory(data, directory);
    const sfDir = samples && fs.existsSync(samples) ? samples : process.env.SFDIR;
    const preparation = { sfDir, preparation: clipStretchPreparation, scope };
    if (compiled)
      return prepareProjectClips(data, selection, directory, { ...preparation, compiled });
    await ensureJavaScriptEngine();
    if (getCurrentData() !== data) throw new Error('The project changed during Clips preparation.');
    const runtimeClient = await runProjectOnLoad(data);
    const [emitMetering, mixerSupported] = await Promise.all([
      engineBridge?.probeMixerMeteringSupport(),
      engineBridge?.probeLiveMixerRevisionSupport(),
    ]);
    if (mixerSupported) ensureMixerEditorIdentities(data);
    return prepareProjectClips(data, selection, directory, {
      ...preparation,
      session: javaScriptSession ?? undefined,
      runtimeClient,
      emitMetering,
      liveMixer: mixerSupported ? engineBridge?.getLiveMixerCompileOptions() : undefined,
    });
  },
  async start(prepared, candidate, documentId, isCurrent, onClipsStatus, onClipsReadersClosed) {
    const bridge = engineBridge;
    if (!bridge || isQuitting) {
      onClipsReadersClosed();
      throw new Error('Open Blue Engine settings and select an available engine.');
    }
    const conflict = sharedProjectPlayback.standaloneClipsConflict();
    if (conflict) {
      onClipsReadersClosed();
      throw new Error(conflict);
    }
    if (playbackStartPromise || bridge.isCurrentlyPlaying()) {
      onClipsReadersClosed();
      throw new Error('Stop Score playback or audition before launching clips.');
    }
    const data = getCurrentData(),
      directory = getCurrentProjectDirectory();
    let transportGeneration = timelinePerformanceGeneration;
    const isCurrentTransport = () =>
      bridge === engineBridge &&
      transportGeneration === timelinePerformanceGeneration &&
      projectSession.read().documentId === documentId;
    const discardStart = async (error: unknown) => {
      const disposal = bridge.discardClipsStartup(onClipsStatus);
      if (!disposal) return;
      if (isCurrentTransport()) {
        activeAuditionPlayback = false;
        activePlaybackDocumentId = null;
        invalidateTimelinePerformanceGeneration();
        clearOrFlushTimelineOutputBatch?.(false);
        broadcastPlaybackError(error);
      }
      await disposal;
    };
    let readersHandedOff = false;
    try {
      const options = buildRealtimeEngineOptions(data, directory);
      const meterBindings =
        prepared.startup.meterBindingMap &&
        buildMeterBindingMapPayload(data, prepared.startup.meterBindingMap);
      mcpPlaybackController.clearMcpPlaybackGrant();
      timelineStartupOwner = null;
      activeAuditionPlayback = true;
      broadcastToWorkbenchWindows('playback-status', {
        status: 'starting',
        message: 'Starting Clips…',
        auditioning: true,
      });
      readersHandedOff = true;
      const result = await bridge.playCSD(
        prepared.startup.csdText,
        prepared.startup.parameters,
        undefined,
        directory,
        options,
        meterBindings,
        undefined,
        {
          candidate,
          startBeat: 0,
          loop: null,
          documentId,
          isCurrent,
          onClipsStatus,
          onClipsReadersClosed,
        },
        undefined,
        liveMixerStartup(
          prepared.startup.liveMixer,
          documentId,
          projectSession.read().revision,
          broadcastLiveMixerIssue,
          data,
        ),
      );
      if (!result.ok)
        throw new Error(
          result.runtimeFallbackReason ??
            result.errorMessage ??
            'Blue Engine could not start Clips.',
        );
    } catch (error) {
      if (!readersHandedOff) onClipsReadersClosed();
      if (isCurrentTransport()) {
        activeAuditionPlayback = false;
        broadcastPlaybackError(error);
      }
      throw error;
    }
    try {
      if (!isCurrentTransport() || !isCurrent())
        throw new Error('The Clips performance is no longer current.');
      syncCompiledRuntimeParameterNames(
        data.getArrangement(),
        data.getMixer(),
        prepared.startup.parameters,
        data.getScore(),
        prepared.startup.liveMixer,
      );
      try {
        registerRealtimePerformance(data, prepared.startup, bridge);
      } finally {
        transportGeneration = timelinePerformanceGeneration;
      }
      broadcastRuntimePerformanceCleared('timeline');
      return discardStart;
    } catch (error) {
      await discardStart(error);
      throw error;
    }
  },
  async publish(candidate, isCurrent) {
    const bridge = engineBridge;
    if (!bridge) throw new Error('The Clips performance stopped.');
    const session = bridge.getActiveSession();
    const result = await bridge.publishClipRevision(candidate, isCurrent);
    if (!result.ok) {
      if (
        result.ambiguous &&
        bridge === engineBridge &&
        session &&
        session === bridge.getActiveSession()
      )
        await stopPlayback();
      throw new Error(result.message);
    }
  },
  stop: () => stopPlayback(),
  notify: (status) => broadcastToWorkbenchWindows(CLIP_PLAYBACK_STATUS, status),
});

function getCurrentProjectReceipt(): McpDocumentReceipt | null {
  const snap = projectSession.read();
  if (!snap.data || !snap.documentId || !snap.stateId) return null;
  return {
    documentId: snap.documentId,
    revision: snap.revision,
    stateId: snap.stateId,
  };
}

function broadcastMcpStatus(status: McpServerStatus): void {
  for (const window of BrowserWindow.getAllWindows()) {
    if (!window.isDestroyed() && !window.webContents.isDestroyed()) {
      window.webContents.send(MCP_SERVER_STATUS_CHANGED_CHANNEL, status);
    }
  }
}

async function confirmMcpAction(
  request: Parameters<typeof showNativeConfirmation>[1],
  signal: AbortSignal,
): Promise<McpPlaybackConfirmationOutcome> {
  if (signal.aborted) {
    return 'cancelled';
  }
  const win = mainWindow;
  if (!win || win.isDestroyed()) {
    return 'owner-unavailable';
  }
  const res = await showNativeConfirmation(win, request);
  if (signal.aborted) {
    return 'cancelled';
  }
  if (res.outcome === 'owner-unavailable' || res.outcome === 'failed') {
    return 'owner-unavailable';
  }
  if (res.outcome === 'dismissed' || res.actionId === 'cancel') {
    return 'declined';
  }
  return res.actionId === 'confirm' ? 'approved' : 'declined';
}

function checkMcpRuntimeGate(
  auth: McpAuthContext,
  expected: McpDocumentReceipt,
): McpResult<McpDocumentReceipt> {
  if (auth.signal.aborted) {
    return { ok: false, code: 'CANCELLED', message: 'The MCP runtime request was cancelled.' };
  }
  if (!auth.isAuthorized() || auth.accessMode !== 'read-write' || auth.action !== 'runtime') {
    return {
      ok: false,
      code: 'ACCESS_DENIED',
      message: 'Read-write MCP authorization is required for this runtime action.',
    };
  }
  const current = getCurrentProjectReceipt();
  if (!current) {
    return {
      ok: false,
      code: 'NO_ACTIVE_PROJECT',
      message: 'No project is currently open in Blue. Open or create a project and retry.',
    };
  }
  if (
    current.documentId !== expected.documentId ||
    current.revision !== expected.revision ||
    current.stateId !== expected.stateId
  ) {
    return {
      ok: false,
      code: 'CONFLICT',
      message:
        'The active project changed before the runtime action completed. Reread the receipt and retry.',
    };
  }
  return { ok: true, value: current };
}

const mcpPlaybackController = createGuardedMcpPlaybackController({
  getCurrentReceipt: getCurrentProjectReceipt,
  isEngineAvailable: () => Boolean(engineBridge && engineRuntimeService && !isQuitting),
  isCurrentlyPlaying: () =>
    Boolean(
      engineBridge?.isCurrentlyPlaying() || sharedProjectPlayback.status().scoreParticipating,
    ),
  isTransportActive: () =>
    Boolean(engineBridge?.isCurrentlyPlaying()) ||
    isSharedPlaybackActive(sharedProjectPlayback.status()),
  getPlayingDocumentId: () => {
    const shared = sharedProjectPlayback.status();
    return isSharedPlaybackActive(shared)
      ? (shared.fence?.documentId ?? null)
      : activePlaybackDocumentId;
  },
  isLoopAuthorityCurrent: (grant) => Boolean(mcpServerService?.isWriteGrantCurrent(grant)),
  confirmPlayback: async ({ receipt, signal }) =>
    confirmMcpAction(
      {
        id: 'mcp-transport-play',
        type: 'question',
        title: 'Allow MCP Timeline Playback',
        message: 'Allow the connected MCP client to start timeline playback?',
        detail: `Project receipt: ${receipt.documentId} (revision ${receipt.revision})`,
        actions: [
          { id: 'confirm', label: 'Start Playback', role: 'accept' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
        defaultActionId: 'confirm',
        cancelActionId: 'cancel',
      },
      signal,
    ),
  startPlayback: async (fence) => {
    if (playbackStartPromise) {
      await playbackStartPromise;
    }
    let fenceFailure: McpResult<void> | null = null;
    const trackedFence: McpPlaybackFence = {
      check: () => {
        const gate = fence.check();
        if (!gate.ok) {
          fenceFailure = gate;
        }
        return gate;
      },
    };
    const gateBefore = trackedFence.check();
    if (!gateBefore.ok) {
      return gateBefore;
    }
    const started = await trackPlaybackStart(startSharedScore(() => trackedFence.check().ok));
    if (started) activePlaybackDocumentId = projectSession.read().documentId;
    if (fenceFailure) {
      return fenceFailure;
    }
    if (!started) {
      return {
        ok: false,
        code: 'ENGINE_UNAVAILABLE',
        message:
          sharedProjectPlayback.status().reason ??
          'Timeline playback failed to start in the Blue Csound engine.',
      };
    }
    return { ok: true, value: undefined };
  },
  stopPlayback: () => stopPlaybackInternal(),
});

const mcpBridge = new McpBridge({
  readSession: () => projectSession.read(),
  getSaveState: () => projectHistory.getSaveState(),
  isDirty: () => projectHistory.isDirty(),
  getEngineStatus: () =>
    buildMcpEngineStatusSnapshot({
      isQuitting,
      hasBridge: Boolean(engineBridge),
      hasRuntimeService: Boolean(engineRuntimeService),
      isPlaying: Boolean(engineBridge?.isCurrentlyPlaying()),
      sharedPlayback: sharedProjectPlayback.status(),
      activeSessionAcceptingCommands: Boolean(
        engineBridge?.getActiveSession()?.isCommandAccepting(),
      ),
      activePlaybackDocumentId,
      consoleTail: mcpConsoleTail.read(),
    }),
  history: projectHistory,
  runtime: {
    transportPlay: (auth, expected) => mcpPlaybackController.transportPlay(auth, expected),
    transportStop: (auth, expected) => mcpPlaybackController.transportStop(auth, expected),
    renderToDisk: async (auth, input) => {
      const preGate = checkMcpRuntimeGate(auth, input.expected);
      if (!preGate.ok) return preGate;

      let nativeRoot: string | null = null;
      if (input.destination === 'project') {
        const filePath = getCurrentFilePath();
        if (!filePath) {
          return {
            ok: false,
            code: 'OUTPUT_REJECTED',
            message:
              'Unsaved project has no project folder. Save the project or choose destination "choose".',
          };
        }
        nativeRoot = path.dirname(filePath);
      } else {
        if (!mainWindow || mainWindow.isDestroyed()) {
          return {
            ok: false,
            code: 'ACCESS_DENIED',
            message: 'Main window is unavailable to choose an output directory.',
          };
        }
        const picked = await dialog.showOpenDialog(mainWindow, {
          title: 'Select Output Folder for MCP WAV Render',
          defaultPath: getCurrentProjectDirectory() ?? getConfiguredWorkDirectory(),
          properties: ['openDirectory'],
        });
        if (auth.signal.aborted) {
          return { ok: false, code: 'CANCELLED', message: 'Render request was cancelled.' };
        }
        if (picked.canceled || picked.filePaths.length === 0) {
          return {
            ok: false,
            code: 'CANCELLED',
            message: 'Destination folder selection was cancelled.',
          };
        }
        nativeRoot = picked.filePaths[0]!;
      }

      const capturedRoot = captureAuthorizedRenderRoot(nativeRoot);
      if (!capturedRoot.ok) {
        return capturedRoot;
      }

      try {
        const postPickGate = checkMcpRuntimeGate(auth, input.expected);
        if (!postPickGate.ok) return postPickGate;

        const confirmation = await confirmMcpAction(
          {
            id: 'mcp-render-to-disk',
            type: 'question',
            title: 'Allow MCP WAV Render',
            message: `Allow the connected MCP client to render "${input.filename}" to disk?`,
            detail: `Destination folder: ${nativeRoot}`,
            actions: [
              { id: 'confirm', label: 'Render WAV', role: 'accept' },
              { id: 'cancel', label: 'Cancel', role: 'cancel' },
            ],
            defaultActionId: 'confirm',
            cancelActionId: 'cancel',
          },
          auth.signal,
        );
        if (confirmation === 'cancelled') {
          return { ok: false, code: 'CANCELLED', message: 'Render request was cancelled.' };
        }
        if (confirmation !== 'approved') {
          return {
            ok: false,
            code: 'ACCESS_DENIED',
            message:
              confirmation === 'owner-unavailable'
                ? 'Confirmation dialog window is unavailable for MCP render.'
                : 'Local approval for MCP WAV render was declined.',
          };
        }

        return await renderFreezeCoordinator.handleMcpRenderToDisk({
          auth,
          expectedReceipt: input.expected,
          getCurrentReceipt: getCurrentProjectReceipt,
          nativeRoot,
          authorizedRoot: capturedRoot.value,
          filename: input.filename,
        });
      } finally {
        capturedRoot.value.dispose();
      }
    },
  },
});

function initializeMcpServerService(): void {
  if (mcpServerService) return;
  const preferences = loadProgramSettings().mcp;
  const credentialManager = new McpCredentialManager({
    interlock: createFileCredentialInterlock(
      path.join(app.getPath('userData'), 'mcp-credential.interlock'),
    ),
  });
  mcpServerService = new McpServerService(preferences, {
    credentialManager,
    onStatusChanged: broadcastMcpStatus,
    onError: (error) => {
      console.error('[mcp-server] Request/handler error:', error);
    },
    serverFactory: (ctx) =>
      createBlueMcpServer(
        mcpBridge,
        (action, signal) => {
          const requestAuth = ctx.authContext.forAction(action, signal);
          return {
            listenerGeneration: requestAuth.listenerGeneration,
            credentialEpoch: requestAuth.credentialEpoch,
            writeAccessEpoch: requestAuth.writeAccessEpoch,
            accessMode: requestAuth.accessMode,
            action,
            signal: requestAuth.signal,
            isAuthorized: () => requestAuth.isAuthorized(action),
          };
        },
        app.getVersion(),
      ),
  });
  void mcpServerService.applyPreferences(preferences);
}

async function rollbackMcpStage(): Promise<void> {
  const service = mcpServerService;
  mcpServerService = null;
  await service?.shutdown();
}

function syncRecentProjectFiles(files: string[]): void {
  recentProjectFiles = [...files];
  rebuildApplicationMenuIfChanged();
}

function getRecentProjectFilesSnapshot(): string[] {
  return [...recentProjectFiles];
}

function getCurrentProjectDirectory(): string | null {
  return getCurrentFilePath() ? path.dirname(getCurrentFilePath()) : null;
}

function getProjectMediaDirectory(data: BlueData, projectDirectory: string | null): string | null {
  if (!projectDirectory) return null;

  const mediaFolder = data.getProjectProperties().mediaFolder?.trim() ?? '';
  return path.isAbsolute(mediaFolder)
    ? mediaFolder
    : path.resolve(projectDirectory, mediaFolder.length > 0 ? mediaFolder : 'media');
}

function getScoreObjectFileResolutionContext(data: BlueData): {
  projectDirectory: string | null;
  sfDir: string | null;
} {
  const projectDirectory = getCurrentProjectDirectory();
  const sfDir =
    getProjectMediaDirectory(data, projectDirectory) ??
    (process.env.SFDIR && process.env.SFDIR.length > 0 ? process.env.SFDIR : null);
  return { projectDirectory, sfDir };
}

function getRealtimeSfDirOption(data: BlueData, projectDirectory: string | null): string | null {
  const sfDir = getProjectMediaDirectory(data, projectDirectory);
  // Do not create the media folder here; it is created only when a file is written to it.
  if (!sfDir || !fs.existsSync(sfDir)) return null;
  return `--env:SFDIR=${sfDir}`;
}

function buildRealtimeEngineOptions(data: BlueData, projectDirectory: string | null): string[] {
  const settings = loadProgramSettings();
  const options = buildRealtimeEngineOptionsFromSettings(data, projectDirectory, settings);

  const sfDirOption = getRealtimeSfDirOption(data, projectDirectory);
  if (sfDirOption) {
    options.push(sfDirOption);
  }

  return options;
}

function hasLoadedProject(): boolean {
  return Boolean(getCurrentData());
}

function setAuditionScoreObjectAvailability(enabled: boolean): void {
  const next = Boolean(enabled && getCurrentData());
  if (canAuditionScoreObjects === next) return;
  canAuditionScoreObjects = next;
  rebuildApplicationMenuIfChanged();
}

async function canReplaceProjectWhileRenderActive(): Promise<boolean> {
  if (!isRenderOperationActive()) return true;
  if (mainWindow && !mainWindow.isDestroyed()) {
    await showNativeConfirmation(mainWindow, {
      id: 'render-in-progress-notice',
      type: 'info',
      title: 'Render in Progress',
      message:
        'Wait for the active render/freeze operation to finish or cancel it before changing projects.',
      actions: [{ id: 'ok', label: 'OK', role: 'accept' }],
      defaultActionId: 'ok',
      cancelActionId: 'ok',
    });
  }
  return false;
}

/**
 * Presents the native Save Changes decision for the active project. Only
 * reached when the authoritative save state requires a decision (spec 109).
 */
async function chooseProjectSaveDecision(): Promise<ReplacementSaveChoice> {
  if (!mainWindow || mainWindow.isDestroyed()) return 'cancel';
  const result = await showNativeConfirmation(mainWindow, {
    id: 'confirm-save-before-replace',
    type: 'question',
    title: 'Save Changes?',
    message: 'Save changes before proceeding?',
    detail: getCurrentFilePath()
      ? `File: ${path.basename(getCurrentFilePath())}`
      : 'This project has not been saved yet.',
    actions: [
      { id: 'save', label: 'Save', role: 'accept' },
      { id: 'discard', label: "Don't Save", role: 'destructive' },
      { id: 'cancel', label: 'Cancel', role: 'cancel' },
    ],
    defaultActionId: 'save',
    cancelActionId: 'cancel',
  });
  if (result.actionId === 'save' && result.outcome === 'selected') return 'save';
  if (result.actionId === 'discard' && result.outcome === 'selected') return 'discard';
  return 'cancel';
}

/**
 * Presents the native Revert confirmation dialog for the active project.
 * Warns that current work will be lost; user can confirm (default) or cancel.
 */
async function confirmRevertProject(): Promise<boolean> {
  if (!mainWindow || mainWindow.isDestroyed()) return false;
  const result = await showNativeConfirmation(mainWindow, {
    id: 'confirm-revert-project',
    type: 'question',
    title: 'Revert',
    message: 'Are you sure you want to revert to the last saved version of this project?',
    detail: 'You will lose your current work if you proceed.',
    actions: [
      { id: 'revert', label: 'Revert', role: 'accept' },
      { id: 'cancel', label: 'Cancel', role: 'cancel' },
    ],
    defaultActionId: 'revert',
    cancelActionId: 'cancel',
  });
  return result.actionId === 'revert' && result.outcome === 'selected';
}

/**
 * Resolve the save decision for a close, quit, or replacement transition
 * from the authoritative save state (spec 109). One settlement boundary is
 * held through state evaluation, the decision, and the settled save, so
 * buffered editor commits are counted before the state is read. Clean
 * projects ('none'/'saved') proceed without a dialog; 'unsaved'/'modified'
 * keep the existing Save / Don't Save / Cancel outcomes. Never quits: the
 * caller that owns the terminal action decides what proceeding means.
 */
function projectSaveDecisionDependencies(
  runSettlementBarrier: <T>(action: () => Promise<T>) => Promise<T>,
) {
  return {
    runSettlementBarrier,
    getSaveState: () => projectHistory.getSaveState(),
    choose: chooseProjectSaveDecision,
    hasCurrentPath: () => Boolean(getCurrentFilePath()),
    saveCurrent: () => (getCurrentFilePath() ? doSave(getCurrentFilePath()) : false),
    saveAs: () => saveFileAsInternal(),
  };
}

async function confirmSaveBeforeReplace(): Promise<boolean> {
  if (!(await canReplaceProjectWhileRenderActive())) return false;

  const outcome = await resolveProjectSaveDecision(
    projectSaveDecisionDependencies((action) =>
      projectHistory.runSettlementBarrier('replacement', action),
    ),
  );
  return outcome === 'saved' || outcome === 'discarded';
}

/**
 * The terminal-transition boundary (spec 109 T029): one settlement barrier
 * held from editor settlement and save-state evaluation through the library
 * guard, Save/Save As, and the terminal close/quit/replacement action, so no
 * editor commit can land unprotected between the decision and the terminal
 * action. Saves inside it use the internal helpers; never nest the
 * barrier-owning public save wrappers or this confirm inside another barrier.
 */
async function runTerminalProjectTransition<T>(transition: () => Promise<T>): Promise<T> {
  return projectHistory.runSettlementBarrier('replacement', transition);
}

/**
 * Save-decision confirm for use inside {@link runTerminalProjectTransition}:
 * the boundary is already held, so the coordinator runs settled instead of
 * opening a second (deadlocking) barrier.
 */
async function confirmSaveBeforeReplaceInsideBoundary(): Promise<boolean> {
  if (!(await canReplaceProjectWhileRenderActive())) return false;

  const outcome = await resolveProjectSaveDecision(
    projectSaveDecisionDependencies(async (action) => await action()),
  );
  return outcome === 'saved' || outcome === 'discarded';
}

function sendNativeMenuCommandToFocusedWindow(command: NativeMenuCommand): void {
  const focused = BrowserWindow.getFocusedWindow();
  if (focused && !focused.isDestroyed() && !focused.webContents.isDestroyed()) {
    focused.webContents.send('native-menu-command', command);
    return;
  }
  sendToFocusedWorkbenchWindow('native-menu-command', command);
}

function sendHistoryCommandToFocusedWindow(command: { type: 'undo' | 'redo' }): void {
  sendToFocusedWorkbenchWindow('native-menu-command', command);
}

function applyWindowMenuBarVisibility(window: BrowserWindow): void {
  if (process.platform === 'darwin') return;
  // Keep native menu shortcuts available in secondary windows without showing a menu bar.
  window.setAutoHideMenuBar(false);
  window.setMenuBarVisibility(window === mainWindow);
}

function rebuildApplicationMenu(): void {
  const historyState = projectHistory.read();
  const focusedWindow = BrowserWindow.getFocusedWindow();
  const focusedProjection = focusedWindow
    ? historyAvailabilityBySender.get(focusedWindow.webContents.id)
    : undefined;
  const fallbackFocusedHistory: FocusedHistoryAvailability = {
    scope: hasLoadedProject() ? 'project' : 'none',
    canUndo: hasLoadedProject() && historyState.canUndo,
    canRedo: hasLoadedProject() && historyState.canRedo,
    undoLabel: hasLoadedProject() ? historyState.undoLabel : null,
    redoLabel: hasLoadedProject() ? historyState.redoLabel : null,
  };
  const menu = Menu.buildFromTemplate(
    buildApplicationMenuTemplate({
      hasLoadedProject: hasLoadedProject(),
      isRenderOperationActive: isRenderOperationActive(),
      canAuditionScoreObjects,
      isDarwin: process.platform === 'darwin',
      recentProjects: getRecentProjectFilesSnapshot(),
      canRevertProject:
        Boolean(getCurrentFilePath()) && projectHistory.getSaveState() === 'modified',
      followPlaybackEnabled: currentFollowPlaybackEnabled,
      followPlaybackOnStartEnabled: currentFollowPlaybackOnStartEnabled,
      canUndo: historyState.canUndo,
      canRedo: historyState.canRedo,
      undoLabel: historyState.undoLabel ?? undefined,
      redoLabel: historyState.redoLabel ?? undefined,
      focusedHistory: focusedProjection ?? fallbackFocusedHistory,
      onUndo: () => {
        sendHistoryCommandToFocusedWindow({ type: 'undo' });
      },
      onRedo: () => {
        sendHistoryCommandToFocusedWindow({ type: 'redo' });
      },
      onNewFile: () => {
        void newFile();
      },
      onOpenFile: () => {
        void handleOpenFile();
      },
      onOpenExampleProject: () => {
        void openExampleProject();
      },
      onImportCsdFile: () => {
        void importCsdFile();
      },
      onImportOrcSco: () => {
        void importOrcSco();
      },
      onImportMidiFile: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'open-midi-import' });
      },
      onOpenRecentProject: (filePath) => {
        void openRecentProject(filePath);
      },
      onCloseProject: () => {
        void closeProject();
      },
      onRevertProject: () => {
        void revertProject();
      },
      onSaveFile: () => {
        void saveFile();
      },
      onSaveFileAs: () => {
        void saveFileAs();
      },
      onGenerateCsdToScreen: () => {
        sendNativeMenuCommandToFocusedWindow({ type: 'generate-csd-to-screen' });
      },
      onGenerateRealtimeCsdToScreen: () => {
        sendNativeMenuCommandToFocusedWindow({ type: 'generate-realtime-csd-to-screen' });
      },
      onGenerateCsdToDisk: () => {
        sendNativeMenuCommandToFocusedWindow({ type: 'generate-csd-to-disk' });
      },
      onRequestQuit: () => {
        void requestQuit();
      },
      onOpenSettings: () => {
        if (mainWindow) {
          openSettingsWindow(mainWindow, {
            initialZoomFactor: appZoomController.getCurrentFactor(),
          });
        }
      },
      onOpenAbout: () => {
        openAboutWindow(mainWindow, {
          icon: getAppIcon(),
          initialZoomFactor: appZoomController.getCurrentFactor(),
        });
      },
      onOpenManual: () => {
        const manualIndex = app.isPackaged
          ? path.join(process.resourcesPath, 'assets', 'manual', 'index.html')
          : path.resolve(app.getAppPath(), '../../docs/manual/_build/html/index.html');
        if (!fs.existsSync(manualIndex)) {
          dialog.showErrorBox('Blue Manual', 'The Blue Manual is missing from this installation.');
          return;
        }
        void shell
          .openPath(manualIndex)
          .then((error) => {
            if (error) dialog.showErrorBox('Blue Manual', error);
          })
          .catch((error: unknown) => dialog.showErrorBox('Blue Manual', String(error)));
      },
      onOpenEffectsLibrary: () => {
        if (mainWindow) {
          routeFocusPanel('LibrariesTopComponent');
          mainWindow.webContents.send('native-menu-command', { type: 'open-effects-library' });
        }
      },
      onOpenFTableConverter: () => {
        if (mainWindow) {
          mainWindow.webContents.send('native-menu-command', { type: 'open-ftable-converter' });
        }
      },
      onOpenCsoundRCEditor: () => {
        if (mainWindow) {
          mainWindow.webContents.send('native-menu-command', { type: 'open-csoundrc-editor' });
        }
      },
      onOpenCodeRepositoryEditor: () => {
        mainWindow?.webContents.send('native-menu-command', {
          type: 'open-code-repository-editor',
        });
      },
      onOpenBlueShare: () => {
        mainWindow?.webContents.send('native-menu-command', {
          type: 'open-blue-share',
        });
      },
      onReinitializeJavaScriptRuntime: () => {
        void reinitializeJavaScriptRuntime();
      },
      onReinitializeJythonRuntime: () => {
        void reinitializeJythonRuntime();
      },
      onFocusPanel: (panelId) => {
        // Route through the workbench window registry so an already-floating panel
        // is focused in its own OS window instead of opening a duplicate (SPEC 055 US6).
        routeFocusPanel(panelId);
      },
      onToggleDevTools: () => {
        mainWindow?.webContents.toggleDevTools();
      },
      onResetLayout: () => {
        try {
          // Reset Windows: clear app-wide layout state, persist defaults, and
          // broadcast the reset to every active renderer window so the
          // workbench store immediately returns to defaults.
          resetWindowLayout();
        } catch {
          // Persistence failure must not strand the user; still notify the
          // workbench so the in-memory layout returns to defaults.
        }
        if (mainWindow) {
          mainWindow.webContents.send('native-menu-command', { type: 'reset-windows' });
        }
      },
      onToggleFollowPlayback: () => {
        const next = !currentFollowPlaybackEnabled;
        const result = updatePlaybackPreferences({ followPlayback: next });
        if (result.ok) {
          currentFollowPlaybackEnabled = next;
          currentSavedFollowPlayback = next;
          mainWindow?.webContents.send('native-menu-command', {
            type: 'set-follow-playback',
            enabled: next,
          });
          lastApplicationMenuStateKey = computeApplicationMenuStateKey();
          rebuildApplicationMenu();
        }
      },
      onToggleFollowPlaybackOnStart: () => {
        const next = !currentFollowPlaybackOnStartEnabled;
        const result = updatePlaybackPreferences({ followPlaybackOnStart: next });
        if (result.ok) {
          currentFollowPlaybackOnStartEnabled = next;
          mainWindow?.webContents.send('native-menu-command', {
            type: 'set-follow-playback-on-render-start',
            enabled: next,
          });
          lastApplicationMenuStateKey = computeApplicationMenuStateKey();
          rebuildApplicationMenu();
        }
      },
      onToggleLoopRendering: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'toggle-loop-rendering' });
      },
      onAddMarker: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'add-marker' });
      },
      onNavigateNextMarker: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'navigate-next-marker' });
      },
      onNavigatePreviousMarker: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'navigate-previous-marker' });
      },
      onRewindToStart: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'rewind-to-start' });
      },
      onRenderStopProject: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'render-stop-project' });
      },
      onAuditionScoreObjects: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'audition-score-objects' });
      },
      onToggleBlueLive: () => {
        void blueLiveToggle();
      },
      onRecompileBlueLive: () => {
        void blueLiveRecompile();
      },
      onBlueLiveAllNotesOff: () => {
        void blueLiveAllNotesOff();
      },
      onEditTempoMap: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'edit-tempo-map' });
      },
      onEditMeterMap: () => {
        mainWindow?.webContents.send('native-menu-command', { type: 'edit-meter-map' });
      },
      onRenderToDisk: () => {
        sendNativeMenuCommandToFocusedWindow({ type: 'render-to-disk', action: 'render' });
      },
      onRenderToDiskAndPlay: () => {
        sendNativeMenuCommandToFocusedWindow({ type: 'render-to-disk', action: 'play' });
      },
      onRenderToDiskAndOpen: () => {
        sendNativeMenuCommandToFocusedWindow({ type: 'render-to-disk', action: 'open' });
      },
      onZoomIn: () => {
        appZoomController.execute('zoom-in');
        syncAboutWindowZoom();
      },
      onZoomOut: () => {
        appZoomController.execute('zoom-out');
        syncAboutWindowZoom();
      },
      onActualSize: () => {
        appZoomController.execute('actual-size');
        syncAboutWindowZoom();
      },
    }),
  );

  Menu.setApplicationMenu(menu);
  BrowserWindow.getAllWindows().forEach(applyWindowMenuBarVisibility);
}

function getAppIcon(): Electron.NativeImage | undefined {
  const iconFile = (() => {
    if (process.platform === 'darwin') return 'blue.icns';
    if (process.platform === 'win32') return 'blue.ico';
    return 'blueIcon.png';
  })();

  // In dev mode vite-plugin-electron may place __dirname in a temp folder,
  // so we try several candidate roots.
  const candidates = [
    path.join(__dirname, '..', '..', 'assets', iconFile),
    path.join(__dirname, '..', 'assets', iconFile),
    path.join(__dirname, 'assets', iconFile),
    path.join(app.getAppPath(), 'assets', iconFile),
    path.join(process.cwd(), 'assets', iconFile),
  ];

  for (const p of candidates) {
    if (fs.existsSync(p)) {
      return nativeImage.createFromPath(p);
    }
  }

  console.warn(
    `[main] App icon not found. Tried:\n${candidates.map((c) => '  - ' + c).join('\n')}`,
  );
  return undefined;
}

function createWindow(): void {
  mainWindow = new BrowserWindow({
    width: 1200,
    height: 800,
    backgroundColor: '#1a1a2e',
    title: getWindowTitle(getCurrentFilePath(), projectHistory.getSaveState()),
    icon: getAppIcon(),
    show: false,
    webPreferences: {
      preload: path.join(__dirname, '..', 'preload', 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      devTools: true,
      zoomFactor: appZoomController.getCurrentFactor(),
    },
  });

  // Restore persisted bounds/display state before the window is shown so the
  // user sees their saved workspace immediately on launch.
  restoreWindowState(mainWindow, 'main');
  attachWindowStateHandlers(mainWindow, 'main');
  registerMainWindow(mainWindow);
  trackEditorRuntimeStatusCoordinator = createTrackEditorRuntimeStatusCoordinator({
    isAuthorized: (subscriber, request) => isTrackInstrumentEditorWebContents(subscriber, request),
  });

  mainWindow.once('ready-to-show', () => {
    mainWindow?.show();
  });

  mainWindow.on('close', (event) => {
    if (!isQuitting) {
      event.preventDefault();
      void requestQuit();
    }
  });

  mainWindow.on('closed', () => {
    mainWindow = null;
  });

  mainWindow.webContents.on('did-start-loading', () => {
    midiImportService.clearAll();
  });

  // MIDI Input coordinator (SPEC 058). Main owns permission policy, cached
  // snapshots, and command/status relay; raw Web MIDI stays in the primary
  // renderer. Initialized here so the coordinator's IPC handlers exist before
  // the primary renderer becomes ready.
  midiInputCoordinator = new MidiInputCoordinator({
    getProgramSettings: () => loadProgramSettings(),
    isPrimaryWebContents: (contents) =>
      !!mainWindow && !mainWindow.isDestroyed() && contents.id === mainWindow.webContents.id,
    isApplicationWebContents: (contents) => {
      // Every BrowserWindow in this app loads our preload and serves
      // application content (main workbench, Settings, effect editors,
      // floating popouts). Treat any non-destroyed application window as a
      // legitimate observer so the Settings child renderer can pull cached
      // snapshots and request rescans. Raw `midi` access (the actual Web MIDI
      // transport) stays restricted to the primary webContents above.
      return BrowserWindow.getAllWindows().some(
        (window) =>
          !window.isDestroyed() &&
          !window.webContents.isDestroyed() &&
          window.webContents.id === contents.id,
      );
    },
  });
  midiInputCoordinator.registerIpcHandlers();

  mainWindow.webContents.session.setPermissionCheckHandler(
    (webContents, permission, _requestingOrigin, details) => {
      const isPrimary = !!webContents && webContents.id === mainWindow?.webContents.id;
      const applicationUrl = webContents?.getURL() ?? '';
      const requestingUrl = details.requestingUrl ?? applicationUrl;
      return decideMidiPermission({
        permission,
        isPrimary,
        isTrustedLocation:
          details.isMainFrame && isSameApplicationLocation(requestingUrl, applicationUrl),
      });
    },
  );
  mainWindow.webContents.session.setPermissionRequestHandler(
    (webContents, permission, callback, details) => {
      const isPrimary = webContents.id === mainWindow?.webContents.id;
      callback(
        decideMidiPermission({
          permission,
          isPrimary,
          isTrustedLocation:
            details.isMainFrame &&
            isSameApplicationLocation(details.requestingUrl, webContents.getURL()),
        }),
      );
    },
  );

  const rendererEntry = path.join(__dirname, '..', 'renderer', 'index.html');
  configureWorkbenchPopouts(
    mainWindow.webContents,
    process.env.VITE_DEV_SERVER_URL || pathToFileURL(rendererEntry).href,
    path.join(__dirname, '..', 'preload', 'preload.js'),
    () => appZoomController.getCurrentFactor(),
    (child, options) => {
      registerFloatingWindow(child, options);
      // Dockview can mount and read before did-finish-load registers this sender.
      // Publish once after registration even when the running Orchestra is idle.
      liveOrchestraIpc.publish(child.webContents, sharedProjectPlayback.readLiveOrchestra());
    },
  );

  // During development, load from Vite dev server for HMR
  if (process.env.VITE_DEV_SERVER_URL) {
    mainWindow.loadURL(process.env.VITE_DEV_SERVER_URL);
  } else {
    mainWindow.loadFile(rendererEntry);
  }

  // Resolve the workspace artifact in development and the installed resource
  // in packaged builds. Neither path consults the system executable search path.
  const scratchProfile = app.getPath('userData');
  if (process.platform === 'darwin') {
    try {
      recoverMacRenderScratch(scratchProfile, fs.realpathSync(tmpdir()));
    } catch (error) {
      console.warn('Could not recover MCP render scratch.', error);
    }
  }
  engineRuntimeService = new EngineRuntimeService({
    scratchProfile,
    isPackaged: app.isPackaged,
    resourcesPath: process.resourcesPath,
    repoRoot: path.resolve(app.getAppPath(), '..', '..'),
    getSettingsEnginePath: () => loadProgramSettings().appSpecific.enginePath,
    getCsoundLibraryPath: () => loadProgramSettings().appSpecific.csoundLibraryPath,
  });

  // Initialize engine bridge
  engineBridge = new EngineBridge(
    mainWindow,
    undefined,
    undefined,
    undefined,
    'realtime',
    engineRuntimeService,
    {
      liveMixerEnabled: !directMixerDeviceBaseline,
    },
  );
  engineBridge.setPlaybackStateChangeCallback(() => publishTrackEditorRuntimeStatus());
  engineBridge.setPlaybackErrorWarningCallback((message) => {
    void showCsoundErrorWarning(message);
  });

  engineBridge.setPlaybackCompleteCallback((stopReason) => {
    const runtimeCompleted = runtimeScorePlaybackDocumentId !== null;
    activePlaybackDocumentId = null;
    // Native terminal status can already have retired Clips with a diagnostic.
    if (clipPlayback.ownsPerformance) clipPlayback.reset();
    invalidateTimelinePerformanceGeneration();
    if (activeAuditionPlayback) {
      activeAuditionPlayback = false;
      mcpPlaybackController.clearMcpPlaybackGrant();
      clearOrFlushTimelineOutputBatch?.(false);
      endAuditionAudio(auditionAudioOwner);
      return;
    }
    if (runtimeCompleted || stopReason !== 'completed') {
      mcpPlaybackController.clearMcpPlaybackGrant();
      clearOrFlushTimelineOutputBatch?.(false);
      return;
    }
    if (!getCurrentData() || !getCurrentData().isLoopRendering()) {
      mcpPlaybackController.clearMcpPlaybackGrant();
      clearOrFlushTimelineOutputBatch?.(false);
      return;
    }
    if (!mcpPlaybackController.canRestartLoopPlayback()) {
      // Keep the revoked MCP performance origin until playback stops or UI starts
      // so repeated completion events never treat a revoked MCP run as a UI loop.
      clearOrFlushTimelineOutputBatch?.(false);
      return;
    }
    const loopFence = mcpPlaybackController.createLoopRestartFence();
    void startSharedScore(() => loopFence?.check().ok ?? true);
  });

  let outputBatch: EngineOutputChunk[] = [];
  let outputBatchTimer: ReturnType<typeof setTimeout> | null = null;

  function flushOutputBatch(discard = false) {
    if (outputBatchTimer) {
      clearTimeout(outputBatchTimer);
      outputBatchTimer = null;
    }
    if (outputBatch.length === 0) return;
    const batch = outputBatch;
    outputBatch = [];
    if (discard || !mainWindow || mainWindow.isDestroyed()) return;

    const payload = buildBatchedEngineOutputPayload('Csound', batch);
    if (payload) {
      mainWindow.webContents.send('engine-output', payload);
    }
  }
  clearOrFlushTimelineOutputBatch = flushOutputBatch;

  engineBridge.setOutputCallback((text, type) => {
    mcpConsoleTail.append(text, type);
    outputBatch.push({ text, type });
    if (!outputBatchTimer) {
      outputBatchTimer = setTimeout(() => flushOutputBatch(false), 50);
    }
  });

  // Initialize Blue Live engine session on separate port
  blueLiveSession = new BlueLiveEngineSession(
    mainWindow,
    undefined,
    5560,
    5561,
    engineRuntimeService,
  );
  blueLiveSession.setRuntimeStateChangeCallback(() => {
    if (blueLiveSession?.isRunning()) {
      const repeatSync = getBlueLiveTriggerController().syncRepeatSchedule();
      if (!repeatSync.ok) console.warn(`[Blue Live] ${repeatSync.message}`);
    } else {
      getBlueLiveTriggerController().stopRepeatSchedule();
      invalidateBlueLivePerformanceGeneration();
      clearOrFlushBlueLiveOutputBatch?.(false);
      if (!blueLiveSession?.isActive() && !isQuitting)
        sharedProjectPlayback.exclusiveEnded('blueLive');
    }
    publishTrackEditorRuntimeStatus();
  });
  javaRuntimeSessionManager = new JavaRuntimeSessionManager({
    isPackaged: app.isPackaged,
    mainModuleDir: __dirname,
    resourcesPath: process.resourcesPath,
    userDataPath: app.getPath('userData'),
  });
  let blueLiveOutputBatch: EngineOutputChunk[] = [];
  let blueLiveOutputTimer: ReturnType<typeof setTimeout> | null = null;

  function flushBlueLiveOutputBatch(discard = false) {
    if (blueLiveOutputTimer) {
      clearTimeout(blueLiveOutputTimer);
      blueLiveOutputTimer = null;
    }
    if (blueLiveOutputBatch.length === 0) return;
    const batch = blueLiveOutputBatch;
    blueLiveOutputBatch = [];
    if (discard || !mainWindow || mainWindow.isDestroyed()) return;

    const payload = buildBatchedEngineOutputPayload('Csound (Blue Live)', batch);
    if (payload) {
      mainWindow.webContents.send('engine-output', payload);
    }
  }
  clearOrFlushBlueLiveOutputBatch = flushBlueLiveOutputBatch;

  blueLiveSession.setOutputCallback((text, type) => {
    blueLiveOutputBatch.push({ text, type });
    if (!blueLiveOutputTimer) {
      blueLiveOutputTimer = setTimeout(() => flushBlueLiveOutputBatch(false), 50);
    }
  });

  lastApplicationMenuStateKey = null;
  lastWindowTitle = null;
  rebuildApplicationMenuIfChanged();
  updateWindowTitleIfChanged();
}

async function confirmLibraryDraftTransition(
  reason: 'quit' | 'closeProject' | 'switchProject',
): Promise<boolean> {
  const preview = unifiedLibraryService?.prepareLibraryDraftShutdown(reason);
  if (!preview || preview.mayContinue) return true;
  if (!mainWindow || mainWindow.isDestroyed()) return false;
  const result = await showNativeConfirmation(mainWindow, {
    id: 'unsaved-library-editors',
    type: 'warning',
    title: 'Unsaved Library Editors',
    message: `${preview.dirtySessionIds.length} Library editor${preview.dirtySessionIds.length === 1 ? ' has' : 's have'} unsaved changes.`,
    detail: 'Save all drafts, discard them, or cancel this operation.',
    actions: [
      { id: 'save', label: 'Save All', role: 'accept' },
      { id: 'discard', label: 'Discard', role: 'destructive' },
      { id: 'cancel', label: 'Cancel', role: 'cancel' },
    ],
    defaultActionId: 'save',
    cancelActionId: 'cancel',
    noLink: true,
  });
  const decision =
    result.actionId === 'save' && result.outcome === 'selected'
      ? 'save'
      : result.actionId === 'discard' && result.outcome === 'selected'
        ? 'discard'
        : 'cancel';
  const resolved = await unifiedLibraryService?.resolveLibraryDraftShutdown(decision);
  return resolved?.mayContinue ?? false;
}

/**
 * Request app exit — prompts only when the authoritative save state requires
 * a decision (spec 109). requestQuit owns the single terminal shutdown
 * action: a clean project, a successful save, and an explicit discard all
 * reach doQuit here once, while cancel, settlement failure, and write
 * failures abort the quit and leave the project open and protected. The
 * library guard, save decision, and terminal shutdown share one settlement
 * boundary (T029).
 */
async function requestQuit(): Promise<void> {
  // A signal-triggered shutdown may be waiting on a cleanup operation while
  // the dev server still has the old Electron process open. Do not start a
  // second history transition in that state; give the explicit user action a
  // deterministic escape hatch.
  if (shutdownPromise) {
    app.exit(0);
    return;
  }
  if (isQuitting || isQuitRequestPending) return;

  isQuitRequestPending = true;

  try {
    await runTerminalProjectTransition(async () => {
      if (!(await confirmLibraryDraftTransition('quit'))) {
        return false;
      }

      // Stop engine first
      if (engineBridge && engineBridge.isCurrentlyPlaying()) {
        await engineBridge.stopPlayback();
      }

      if (!(await confirmSaveBeforeReplaceInsideBoundary())) {
        return false;
      }

      if (!(await requestSettingsWindowCloseForQuit())) {
        return false;
      }

      await doQuit();
      return true;
    });
  } catch (error) {
    // Leave the document and live participant ownership intact on failure.
    // A retry must settle the same editors before making any save decision.
    console.error('[main] Quit transition failed:', error);
  } finally {
    isQuitRequestPending = false;
  }
}

async function runShutdownStep(
  label: string,
  operation: () => void | Promise<void>,
): Promise<void> {
  let timeoutHandle: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      Promise.resolve().then(operation),
      new Promise<void>((resolve) => {
        timeoutHandle = setTimeout(() => {
          console.warn(`[main] Shutdown step timed out: ${label}`);
          resolve();
        }, SHUTDOWN_STEP_TIMEOUT_MS);
      }),
    ]);
  } catch (error: unknown) {
    console.warn(
      `[main] Shutdown step failed: ${label}`,
      error instanceof Error ? error.message : String(error),
    );
  } finally {
    if (timeoutHandle !== undefined) clearTimeout(timeoutHandle);
  }
}

function clearHistoryParticipantsForShutdown(): void {
  for (const participant of projectHistory.getParticipants()) {
    projectHistory.unregisterParticipant({ contextId: participant.contextId });
  }
  historyParticipantSenders.clear();
}

/**
 * Actually quit the app — clean up engine and exit.
 */
async function doQuit(trigger: ShutdownTrigger = 'user'): Promise<void> {
  if (shutdownPromise) {
    return shutdownPromise;
  }

  const shutdown = (async () => {
    isQuitting = true;

    try {
      // A renderer reload can leave its old history context registered until
      // the asynchronous cleanup IPC completes. Shutdown owns the document,
      // so no participant can safely fence this terminal transition.
      clearHistoryParticipantsForShutdown();

      await runShutdownStep('OSC control', async () => {
        await oscControlService?.shutdown();
      });
      oscControlService = null;

      await runShutdownStep('MCP server', async () => {
        try {
          await mcpServerService?.shutdown();
        } finally {
          await renderFreezeCoordinator.shutdownMcpRender();
        }
      });
      mcpServerService = null;

      await runShutdownStep('domain IPC teardown', () => {
        try {
          unregisterDomainIpc?.();
        } finally {
          unregisterDomainIpc = null;
        }
      });

      // Settings persistence must survive domain teardown while renderer
      // windows are still alive. Window beforeunload handlers persist the FINAL
      // workbench layout, and a late React effect can still synchronize the
      // recent-files list before final application shutdown closes the renderer.
      // These handlers only touch program settings, so they are safe to keep
      // alive after the engine/service-backed handlers have stopped.
      //
      // Late updates are DROPPED once quitting has begun: closing the popout
      // windows makes dockview redock their groups into the main grid, which
      // fires one last "everything docked" layout — persisting that would
      // clobber the floated state the user quit with and un-restore it on the
      // next launch. The in-session saves already captured the floated layout.
      await runShutdownStep('shutdown settings handlers', () => {
        const layoutUpdateHandler = collectedIpcHandlers.get('window-layout:update');
        const layoutGetHandler = collectedIpcHandlers.get('window-layout:get');
        if (layoutUpdateHandler) {
          electronIpcMain.handle('window-layout:update', (event, request) =>
            isQuitting ? loadWindowLayoutSettings() : layoutUpdateHandler(event, request),
          );
        }
        if (layoutGetHandler) {
          electronIpcMain.handle('window-layout:get', layoutGetHandler);
        }
        for (const channel of ['set-recent-files', 'get-recent-files'] as const) {
          const handler = collectedIpcHandlers.get(channel);
          if (handler) electronIpcMain.handle(channel, handler);
        }
      });

      await runShutdownStep('unified library', async () => {
        // Keep the handler while renderer windows are still open. A late
        // library refresh can then receive the service's not-ready result.
        await unifiedLibraryService?.stop();
      });
      unifiedLibraryService = null;

      await runShutdownStep('code repository', async () => {
        unregisterCodeRepositoryIpc?.();
        unregisterCodeRepositoryIpc = null;
        await codeRepositoryService?.stop();
      });
      codeRepositoryService = null;

      await runShutdownStep('MIDI input', async () => {
        try {
          await midiInputCoordinator?.requestShutdown();
        } finally {
          midiInputCoordinator?.disposeIpcHandlers();
        }
      });
      midiInputCoordinator = null;

      projectRuntimeReconciliation.stopPerformance('timeline');
      projectRuntimeReconciliation.stopPerformance('blueLive');
      timelineGatePublisher.reset('timeline');
      blueLiveGatePublisher.reset('blueLive');

      await runShutdownStep('project audio', () => sharedProjectPlayback.dispose());
      await runShutdownStep('Blue Live', async () => {
        if (blueLiveSession) {
          await blueLiveSession.stop();
        }
      });

      // Close the native readers before releasing prepared media.
      clipPlayback.reset();
      await runShutdownStep('engine', async () => {
        if (engineBridge) await engineBridge.dispose();
        await clipStretchPreparation.dispose();
      });
      engineBridge = null;
      activePlaybackDocumentId = null;
      mcpConsoleTail.clear();
      mcpPlaybackController.clearMcpPlaybackGrant();

      trackEditorRuntimeStatusCoordinator?.dispose();
      trackEditorRuntimeStatusCoordinator = null;

      blueLiveSession = null;
      await runShutdownStep('Java runtime', async () => {
        await javaRuntimeSessionManager?.dispose();
      });
      javaRuntimeSessionManager = null;
      disposeJavaScriptSession();

      closeEffectEditorWindowsForOwner('project');
      closeEffectEditorWindowsForOwner('library');
      closeTrackInstrumentEditorWindows();
      disposeWorkbenchWindowHost();
      projectSession.resetForShutdown();
      canAuditionScoreObjects = false;
      setActiveMissingAudioSession(null);
      rebuildApplicationMenuIfChanged();
      await runShutdownStep('temporary CSD cleanup', cleanupTempCsdSnapshots);
    } finally {
      // SIGTERM is how vite-plugin-electron asks the old main process to leave
      // during a dev hot restart. app.exit bypasses another window-close pass,
      // which could otherwise re-enter the quit path while cleanup is timed out.
      if (trigger === 'signal') {
        app.exit(0);
      } else {
        app.quit();
      }
    }
  })().finally(() => {
    shutdownPromise = null;
  });

  shutdownPromise = shutdown;
  return shutdown;
}

// ─── File Operations ───

async function handleOpenFile(): Promise<void> {
  await openFile();
}

/**
 * Build the project-loaded payload and run the Java-parity missing-audio scan.
 * New projects (no filePath) skip the scan, mirroring Java Blue which only
 * runs checkDependencies for OpenProject/OpenExampleProject actions.
 */
function buildAndSendProjectLoaded(data: BlueData, filePath: string | null): void {
  if (!mainWindow) return;

  const projectProperties = data.getProjectProperties();
  const payload: ProjectLoadedPayload = {
    ...createProjectEditorSnapshot(
      data,
      filePath,
      getCurrentProjectSessionId(),
      getCurrentProjectSessionDocumentId(),
      { includeSerializedXml: false },
    ),
    title: filePath ? projectProperties.title || path.basename(filePath) : 'Untitled',
    author: projectProperties.author,
    sampleRate: projectProperties.sampleRate,
    compatibilityWarnings: projectCompatibilityWarnings.get(data),
  };
  projectCompatibilityWarnings.delete(data);

  const missingSession = scanMissingAudioAssets(data, filePath);
  if (missingSession) {
    payload.missingAudioAssets = missingSession;
  }

  broadcastToWorkbenchWindows('project-loaded', payload);
}

function scanMissingAudioAssets(
  data: BlueData,
  filePath: string | null,
): MissingAudioAssetsSession | undefined {
  if (!filePath) {
    return undefined;
  }

  const projectDirectory = path.dirname(filePath);
  const sfDir = process.env.SFDIR && process.env.SFDIR.length > 0 ? process.env.SFDIR : null;
  const missingFiles = collectMissingAudioFiles(data, { projectDirectory, sfDir });

  if (missingFiles.length === 0) {
    return undefined;
  }

  const session: MissingAudioAssetsSession = {
    sessionId: createMissingAudioSessionId(),
    projectSessionId: getCurrentProjectSessionId(),
    projectFilePath: filePath,
    missingFiles: missingFiles.map(({ originalPath }) => ({ originalPath, replacementPath: '' })),
  };
  setActiveMissingAudioSession({ ...session, missingFiles });
  return session;
}

const projectLifecycle = createProjectLifecycle({
  session: projectSession,
  history: projectHistory,
  stopProjectRuntimes: async () => {
    await sharedProjectPlayback.dispose();
    await stopActiveBlueLiveBeforeProjectReplacement();
    await disposeJavaRuntimeSession();
  },
  closeProjectEditors: async () => {
    closeEffectEditorWindowsForOwner('project');
    closeTrackInstrumentEditorWindows();
    trackEditorRuntimeStatusCoordinator?.resetSubscriptions();
  },
  clearProjectServices: () => {
    midiImportService.clearAll();
    setActiveMissingAudioSession(null);
    mcpConsoleTail.clear();
    mcpPlaybackController.clearMcpPlaybackGrant();
    activePlaybackDocumentId = null;
  },
  publishProjectChanged: () => {
    unifiedLibraryService?.publishProjectChanged();
  },
  publishProjectLoaded: (snapshot) => {
    sharedProjectPlayback.syncProject();
    clipPlayback.reset(snapshot.sessionId);
    historyAvailabilityBySender.clear();
    lastApplicationMenuStateKey = null;
    lastWindowTitle = null;
    mcpServerService?.notifyProjectResourcesUpdated();
    rebuildApplicationMenuIfChanged();
    updateWindowTitleIfChanged();
  },
  publishProjectClosed: (snapshot) => {
    sharedProjectPlayback.syncProject();
    clipPlayback.reset(snapshot.sessionId);
    historyAvailabilityBySender.clear();
    lastApplicationMenuStateKey = null;
    lastWindowTitle = null;
    mcpServerService?.notifyProjectResourcesUpdated();
    rebuildApplicationMenuIfChanged();
    updateWindowTitleIfChanged();
    broadcastToWorkbenchWindows('project-closed', null);
  },
});

async function openFile(): Promise<boolean> {
  if (!mainWindow) return false;
  if (!(await canReplaceProjectWhileRenderActive())) return false;

  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Open Blue Project',
    defaultPath: getConfiguredWorkDirectory(),
    filters: [{ name: 'Blue Project', extensions: ['blue'] }],
    properties: ['openFile'],
  });

  if (result.canceled || result.filePaths.length === 0) return false;

  return openProjectFile(result.filePaths[0]);
}

async function openFilePath(filePath: string): Promise<boolean> {
  if (!mainWindow) return false;
  return openProjectFile(filePath);
}

/**
 * Opens an example through the user-owned example library (spec
 * 091-factory-examples). Packaged examples are immutable factory input: this
 * action lazily creates/updates the per-user copy when needed, shows the
 * picker from Blue-owned content, and routes the selected `.blue` file
 * through the accepted-target replacement flow. Created only on invocation —
 * never at startup (FR-002).
 */
async function openExampleProject(): Promise<boolean> {
  if (!mainWindow) return false;
  const win = mainWindow;

  const factoryResolution = resolveExampleProjectPath({
    isPackaged: app.isPackaged,
    mainModuleDir: __dirname,
    resourcesPath: process.resourcesPath,
  });
  const libraryRoot = path.join(app.getPath('userData'), 'examples');
  const currentContentRoot = path.join(libraryRoot, 'current', 'content');

  const libraryService = createExampleLibraryService({
    libraryRoot,
    manifestProvider: exampleFactoryManifestProvider,
    getFactoryRoot: async () => (factoryResolution.exists ? factoryResolution.examplesPath : null),
  });

  let lastInspection: ExampleLibraryInspection | null = null;

  async function askNativeDecision(
    request: Parameters<typeof showNativeConfirmation>[1],
  ): Promise<string> {
    const result = await showNativeConfirmation(win, request);
    return result.outcome === 'selected' ? result.actionId : 'cancel';
  }

  function showLibraryError(message: string): void {
    dialog.showErrorBox('Examples', message);
  }

  const prepared = await runOpenExampleProjectFlow<BlueData>({
    preflight: () => canReplaceProjectWhileRenderActive(),
    runRecoveryAndInspect: async () => {
      const outcome = await libraryService.inspect();
      if (!outcome.ok) {
        return {
          ok: false as const,
          kind: 'inspection-blocked' as const,
          diagnostic: outcome.message,
        };
      }
      if (
        outcome.value.status === 'invalid-user-library' ||
        outcome.value.status === 'unavailable'
      ) {
        return {
          ok: false as const,
          kind: 'inspection-blocked' as const,
          diagnostic:
            outcome.value.status === 'unavailable'
              ? outcome.value.diagnostic
              : `${outcome.value.diagnostic} Nothing was modified.`,
        };
      }
      lastInspection = outcome.value;
      return { ok: true as const, inspection: outcome.value };
    },
    prepareFirstUseCopy: async () => {
      const inspection = lastInspection;
      if (inspection === null || inspection.status !== 'needs-initialization') {
        return {
          ok: false,
          code: 'conflict',
          message: 'The example library changed while preparing the copy.',
          retryable: true,
        };
      }
      const copy = await libraryService.prepareInitialCopy(inspection.factory);
      if (!copy.ok) {
        return {
          ok: false,
          code: copy.code,
          message: copy.message,
          retryable: copy.retryable,
        };
      }
      return { ok: true, candidate: copy.value };
    },
    prepareUpdateCandidate: async () => {
      const outcome = await libraryService.prepareUpdate();
      if (!outcome.ok) {
        return {
          ok: false,
          code: outcome.code,
          message: outcome.message,
          retryable: outcome.retryable,
        };
      }
      return { ok: true, candidate: outcome.value };
    },
    recordKeepCurrentDecline: async () => {
      const inspection = lastInspection;
      if (inspection === null || inspection.status !== 'update-available') {
        return {
          ok: false,
          message: 'No example update is currently available.',
          retryable: false,
        };
      }
      const outcome = await libraryService.recordDeclinedRevision(
        inspection.current.state,
        inspection.factory.revision,
      );
      return outcome.ok
        ? { ok: true }
        : { ok: false, message: outcome.message, retryable: outcome.retryable };
    },
    commitCandidateOrNull: async (candidate) => {
      if (candidate === null) return { ok: true };
      const committed = await libraryService.commit(candidate);
      return committed.ok
        ? { ok: true }
        : { ok: false, message: committed.message, retryable: committed.retryable };
    },
    discardCandidate: async (candidate) => {
      if (candidate !== null) await libraryService.abort(candidate);
    },

    chooseFirstUseCopy: async () => {
      const decision = await askNativeDecision({
        id: 'open-example-first-use',
        type: 'question',
        title: 'Open Example Project',
        message:
          'Blue examples ship with the application and stay untouched. Create your own writable copy so you can edit and render them?',
        detail: 'Your copy lives in your Blue user data. The packaged examples are never modified.',
        actions: [
          { id: 'copy-and-open', label: 'Copy and Open' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
        defaultActionId: 'copy-and-open',
        cancelActionId: 'cancel',
      });
      return decision === 'copy-and-open';
    },

    chooseForUpdateOffer: async (): Promise<UpdateOfferChoice> => {
      const raw = await askNativeDecision({
        id: 'open-example-update-offer',
        type: 'question',
        title: 'Example Updates Available',
        message: 'The examples bundled with this version of Blue differ from your example library.',
        detail:
          'Update refreshes examples you have not modified. Your edited files, new files, and deletions are always kept.',
        actions: [
          { id: 'update-and-open', label: 'Update and Open' },
          { id: 'keep-current-and-open', label: 'Keep Current and Open', role: 'secondary' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
        defaultActionId: 'update-and-open',
        cancelActionId: 'cancel',
      });
      if (raw === 'update-and-open' || raw === 'keep-current-and-open') {
        return raw;
      }
      return 'cancel';
    },

    chooseContinueDespiteUpdateConflicts: async (report) => {
      const decision = await askNativeDecision({
        id: 'open-example-update-conflicts',
        type: 'warning',
        title: 'Examples Kept As-Is',
        message: 'Some updated examples conflict with your own changes. Your versions are kept.',
        detail: formatExampleConflictDetail(report),
        actions: [
          { id: 'continue', label: 'Continue' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
        defaultActionId: 'continue',
        cancelActionId: 'cancel',
      });
      return decision === 'continue';
    },

    chooseOpenCurrentExamplesWithoutUpdateCheck: async () => {
      const decision = await askNativeDecision({
        id: 'open-example-factory-unavailable',
        type: 'question',
        title: 'Open Example Project',
        message: 'Opening your existing example library without checking for updates.',
        detail: 'The packaged examples on this installation could not be read.',
        actions: [
          { id: 'open-current', label: 'Open Current Examples' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
        defaultActionId: 'open-current',
        cancelActionId: 'cancel',
      });
      return decision === 'open-current';
    },

    // Spec edge case: never modify an open example's file underneath the
    // user. When the active project lives inside the current library, run
    // its existing save/discard/cancel protection before the library swap.
    ensureActiveProjectSafeBeforeLibrarySwap: () => {
      if (!hasLoadedProject()) return true;
      const activeFilePath = getCurrentFilePath();
      if (!activeFilePath) return true;
      const relative = path.relative(currentContentRoot, activeFilePath);
      const activeProjectIsLibraryExample =
        relative !== '' && !relative.startsWith('..') && !path.isAbsolute(relative);
      if (!activeProjectIsLibraryExample) return true;
      return confirmSaveBeforeReplace();
    },

    showProjectPicker: (defaultRoot) =>
      dialog
        .showOpenDialog(win, {
          title: 'Open Example Project',
          defaultPath: defaultRoot,
          filters: [{ name: 'Blue Project', extensions: ['blue'] }],
          properties: ['openFile'],
        })
        .then((result) => (result.canceled ? null : (result.filePaths[0] ?? null))),

    resolvePickerSelection: (selectedPath, offeredRoot) =>
      resolveExampleLibraryPickerSelection(selectedPath, offeredRoot, currentContentRoot),

    loadProjectFromFile: async (filePath) => {
      try {
        const project = await readProjectFromDisk(filePath);
        return { ok: true, project };
      } catch (err) {
        return {
          ok: false,
          message:
            err instanceof XmlLoadError
              ? formatProjectXmlDiagnostics(err.diagnostics)
              : err instanceof Error
                ? err.message
                : String(err),
        };
      }
    },

    isSameFileAsCurrent: (finalContentPath) =>
      hasLoadedProject() && isCurrentProjectFilePath(finalContentPath),
    confirmLibraryDraftTransition: () => confirmLibraryDraftTransition('switchProject'),
    confirmSaveBeforeReplace: () => confirmSaveBeforeReplace(),
    getCurrentContentRoot: () => currentContentRoot,

    installParsedProject: (project, finalContentPath) =>
      installProjectData(project as BlueData, finalContentPath),

    reportBlockedLibrary: (diagnostic) => {
      showLibraryError(diagnostic);
    },
    reportRejectedSelection: () => {
      showLibraryError(
        'Examples open from your Blue example library. Pick a .blue project from the offered folder. To open a project elsewhere, use Open Project.',
      );
    },
    reportPreparationFailure: async (message, retryable) => {
      if (!retryable) {
        showLibraryError(message);
        return false;
      }
      const decision = await askNativeDecision({
        id: 'open-example-library-failure',
        type: 'error',
        title: 'Example Library Problem',
        message,
        detail: 'You can try again; nothing in your projects or bundled examples was changed.',
        actions: [
          { id: 'retry', label: 'Try Again' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
        defaultActionId: 'retry',
        cancelActionId: 'cancel',
      });
      return decision === 'retry';
    },
    reportProjectLoadFailure: (message) => {
      showLibraryError(`Could not open the selected example:\n${message}`);
    },
    reportPostCommitInstallFailure: (message) => {
      showLibraryError(
        `The example library was updated, but opening the example failed:\n${message}`,
      );
    },
  });

  return prepared.status === 'committed';
}

async function importCsdFile(): Promise<boolean> {
  if (!mainWindow) return false;
  if (!hasLoadedProject()) return false;
  const win = mainWindow;

  let selectedPath: string | null = null;
  try {
    const outcome = await runCsdImportReplacement<BlueData, CSDImportMode>({
      preflight: () => canReplaceProjectWhileRenderActive(),
      showSourceDialog: async () => {
        const result = await dialog.showOpenDialog(win, {
          title: 'Select CSD File',
          defaultPath: getConfiguredWorkDirectory(),
          filters: [{ name: 'CSD File (*.csd)', extensions: ['csd', 'CSD'] }],
          properties: ['openFile'],
        });
        if (!result.canceled && result.filePaths.length > 0) {
          selectedPath = result.filePaths[0];
        }
        return result;
      },
      showModeDialog: async () => {
        const res = await showNativeConfirmation(win, {
          id: 'csd-import-method',
          type: 'question',
          title: 'CSD Import Method',
          message: 'How would you like to import the score?',
          actions: [
            { id: 'global-score', label: 'Global Score' },
            { id: 'single-sound-object', label: 'Single Sound Object' },
            { id: 'sound-object-per-instrument', label: 'Sound Object per Instrument' },
            { id: 'cancel', label: 'Cancel', role: 'cancel' },
          ],
          defaultActionId: 'global-score',
          cancelActionId: 'cancel',
        });
        const actionToIndex: Record<string, number> = {
          'global-score': 0,
          'single-sound-object': 1,
          'sound-object-per-instrument': 2,
          cancel: 3,
        };
        const responseIndex =
          res.outcome === 'selected' && res.actionId in actionToIndex
            ? actionToIndex[res.actionId]
            : 3;
        return { response: responseIndex, checkboxChecked: false };
      },
      cancelModeResponse: 3,
      readSource: (filePath) => fs.readFileSync(filePath, 'utf-8'),
      convert: (csdText, modeType) => convertCSDtoBlue(csdText, modeType),
      confirmLibraryDraft: () => confirmLibraryDraftTransition('switchProject'),
      confirmSave: () => confirmSaveBeforeReplaceInsideBoundary(),
      commit: (data) => installProjectData(data, null),
      runDecisionBoundary: runTerminalProjectTransition,
    });

    return outcome.status === 'committed';
  } catch (err: unknown) {
    const target = selectedPath ? path.basename(selectedPath) : 'CSD file';
    const message = `Failed to import ${target}:\n${err instanceof Error ? err.message : String(err)}`;
    await dialog.showErrorBox('Error Importing File', message);
    return false;
  }
}

async function importOrcSco(): Promise<boolean> {
  if (!mainWindow) return false;
  if (!hasLoadedProject()) return false;
  const win = mainWindow;

  try {
    const outcome = await runOrcScoImportReplacement<BlueData, CSDImportMode>({
      preflight: () => canReplaceProjectWhileRenderActive(),
      showOrcDialog: () =>
        dialog.showOpenDialog(win, {
          title: 'Select ORC File',
          defaultPath: getConfiguredWorkDirectory(),
          filters: [{ name: 'Csound ORC File (*.orc)', extensions: ['orc', 'ORC'] }],
          properties: ['openFile'],
        }),
      showScoDialog: () =>
        dialog.showOpenDialog(win, {
          title: 'Select SCO File',
          defaultPath: getConfiguredWorkDirectory(),
          filters: [{ name: 'Csound SCO File (*.sco)', extensions: ['sco', 'SCO'] }],
          properties: ['openFile'],
        }),
      showModeDialog: async () => {
        const res = await showNativeConfirmation(win, {
          id: 'csd-import-method',
          type: 'question',
          title: 'CSD Import Method',
          message: 'How would you like to import the score?',
          actions: [
            { id: 'global-score', label: 'Global Score' },
            { id: 'single-sound-object', label: 'Single Sound Object' },
            { id: 'sound-object-per-instrument', label: 'Sound Object per Instrument' },
            { id: 'cancel', label: 'Cancel', role: 'cancel' },
          ],
          defaultActionId: 'global-score',
          cancelActionId: 'cancel',
        });
        const actionToIndex: Record<string, number> = {
          'global-score': 0,
          'single-sound-object': 1,
          'sound-object-per-instrument': 2,
          cancel: 3,
        };
        const responseIndex =
          res.outcome === 'selected' && res.actionId in actionToIndex
            ? actionToIndex[res.actionId]
            : 3;
        return { response: responseIndex, checkboxChecked: false };
      },
      cancelModeResponse: 3,
      readSource: (filePath) => fs.readFileSync(filePath, 'utf-8'),
      convert: (orcText, scoText, modeType) => convertOrcScoToBlue(orcText, scoText, modeType),
      confirmLibraryDraft: () => confirmLibraryDraftTransition('switchProject'),
      confirmSave: () => confirmSaveBeforeReplaceInsideBoundary(),
      commit: (data) => installProjectData(data, null),
      runDecisionBoundary: runTerminalProjectTransition,
    });

    return outcome.status === 'committed';
  } catch (err: unknown) {
    const message = `Failed to import ORC/SCO:\n${err instanceof Error ? err.message : String(err)}`;
    await dialog.showErrorBox('Error Importing File', message);
    return false;
  }
}

/**
 * Canonical same-file detection for project-file targets: the selected path
 * identifies the current project when it matches canonically (resolve,
 * normalize, platform case rules), not by raw string comparison.
 */
function isCurrentProjectFilePath(filePath: string): boolean {
  return (
    getCurrentData() !== null &&
    getCurrentFilePath() !== null &&
    isSameProjectPathIdentity(filePath, getCurrentFilePath())
  );
}

/**
 * Read and parse a `.blue` file without installing it. Used to prepare a
 * replacement candidate so invalid files fail before any replacement prompt.
 */
async function readProjectFromDisk(filePath: string): Promise<BlueData> {
  const xml = fs.readFileSync(filePath, 'utf-8');
  return prepareProjectForLoad(xml, filePath);
}

async function prepareProjectForLoad(xml: string, filePath: string): Promise<BlueData> {
  let warnings: readonly XmlDiagnostic[] = [];
  const data = await prepareProjectXml(xml, filePath, (diagnostics) => {
    warnings = diagnostics;
    if (
      process.env.BLUE_VERIFY_MODE === 'packaged-project' ||
      process.env.BLUE_VERIFY_MODE === 'packaged-engine-mismatch'
    ) {
      process.stderr.write(`[WARN] ${formatProjectXmlDiagnostics(diagnostics)}\n`);
    }
  });
  if (warnings.length) projectCompatibilityWarnings.set(data, warnings);
  return data;
}

/**
 * Install a prepared project as the canonical current project: stop runtimes,
 * close project-owned editors, roll the project session, and emit
 * project-loaded. Callers own every decision that leads here.
 */
async function installProjectData(data: BlueData, filePath: string | null): Promise<void> {
  await projectLifecycle.replace({ data, filePath });
  canAuditionScoreObjects = false;
  getBlueLiveTriggerController().openGate();

  disposeJavaScriptSession();
  try {
    javaScriptSession = await createJavaScriptSession();
  } catch (sessionErr: unknown) {
    console.warn('[App] Failed to create JavaScript session for installed project:', sessionErr);
  }

  try {
    await runProjectOnLoad(data);
  } catch (sessionErr: unknown) {
    console.warn('[App] Failed to run processOnLoad for installed project:', sessionErr);
  }

  buildAndSendProjectLoaded(data, filePath);
}

async function reportProjectLoadError(filePath: string, err: unknown): Promise<void> {
  const detail =
    err instanceof XmlLoadError
      ? formatProjectXmlDiagnostics(err.diagnostics)
      : err instanceof Error
        ? err.message
        : String(err);
  const message = `Failed to load ${path.basename(filePath)}:\n${detail}`;
  if (
    process.env.BLUE_VERIFY_MODE === 'packaged-project' ||
    process.env.BLUE_VERIFY_MODE === 'packaged-engine-mismatch'
  ) {
    process.stderr.write(`[FAIL] ${message}\n`);
  } else {
    await dialog.showErrorBox('Error Loading File', message);
  }
}

/**
 * Accepted-target replacement for a project file: read and parse the source
 * before any replacement decision, treat the current project canonically as
 * a no-op, re-check render safety, resolve save and library decisions, then
 * install through the shared lifecycle. Errors use the existing load error
 * dialog and leave the current project unchanged.
 */
async function openProjectFile(filePath: string): Promise<boolean> {
  try {
    const outcome = await runProjectFileReplacement<BlueData>({
      selectFile: () => filePath,
      readFile: (sourcePath) => fs.readFileSync(sourcePath, 'utf-8'),
      parseProject: prepareProjectForLoad,
      isSameFile: isCurrentProjectFilePath,
      preflight: () => canReplaceProjectWhileRenderActive(),
      confirmLibraryDraft: () => confirmLibraryDraftTransition('switchProject'),
      confirmSave: () => confirmSaveBeforeReplaceInsideBoundary(),
      commit: (data, sourcePath) => installProjectData(data, sourcePath),
      runDecisionBoundary: runTerminalProjectTransition,
    });
    return outcome.status === 'committed';
  } catch (err: unknown) {
    await reportProjectLoadError(filePath, err);
    return false;
  }
}

/**
 * Reads, parses, and installs a project from disk without replacement
 * decisions. Revert and packaged verification intentionally use this
 * non-interactive path; user-driven opens go through {@link openProjectFile}.
 */
async function loadProjectFromDisk(filePath: string): Promise<boolean> {
  return runNonInteractiveProjectLoad<BlueData>({
    filePath,
    preflight: () => canReplaceProjectWhileRenderActive(),
    readProject: readProjectFromDisk,
    installProject: installProjectData,
    reportError: reportProjectLoadError,
  });
}

async function runPackagedProjectVerificationAndExit(): Promise<never> {
  const projectPath = process.env.BLUE_VERIFY_PROJECT_PATH
    ? path.resolve(process.env.BLUE_VERIFY_PROJECT_PATH)
    : null;
  const projectSavePath = process.env.BLUE_VERIFY_SAVE_PATH
    ? path.resolve(process.env.BLUE_VERIFY_SAVE_PATH)
    : null;
  const result = await verifyPackagedProject({
    isPackaged: app.isPackaged,
    projectPath,
    projectSavePath,
    loadProject: loadProjectFromDisk,
    getLoadedProject: () =>
      getCurrentData()
        ? {
            filePath: getCurrentFilePath(),
            title: getCurrentData().getProjectProperties().title,
          }
        : null,
    saveProjectCopy: async (savePath) => {
      if (!writeProjectToDisk(savePath)) return false;
      try {
        await readProjectFromDisk(savePath);
        return true;
      } catch {
        return false;
      }
    },
  });

  process.stderr.write(`${result.ok ? '[ok]' : '[FAIL]'} ${result.message}\n`);
  process.stderr.write(`\nPackaged project verification ${result.ok ? 'passed' : 'failed'}.\n`);
  process.exit(result.ok ? 0 : 1);
}

async function runPackagedEngineMismatchVerificationAndExit(): Promise<never> {
  const projectPath = process.env.BLUE_VERIFY_PROJECT_PATH
    ? path.resolve(process.env.BLUE_VERIFY_PROJECT_PATH)
    : null;
  const fixturePath = process.env.BLUE_VERIFY_ENGINE_REPORT_FIXTURE
    ? path.resolve(process.env.BLUE_VERIFY_ENGINE_REPORT_FIXTURE)
    : null;
  if (!projectPath || !fixturePath || !(await loadProjectFromDisk(projectPath))) {
    process.stderr.write(
      '[FAIL] Packaged mismatch verification could not open its project or fixture.\n',
    );
    process.exit(1);
  }
  const executableName = process.platform === 'win32' ? 'blue-engine.exe' : 'blue-engine';
  const bundledEnginePath = path.join(process.resourcesPath, 'assets', 'engine', executableName);
  const fixtureReport = fs.readFileSync(fixturePath, 'utf8');
  const runtime = new EngineRuntimeService({
    isPackaged: true,
    resourcesPath: process.resourcesPath,
    repoRoot: '',
    getSettingsEnginePath: () => 'blue-engine',
    runProbeProcess: async () => ({
      exitCode: 0,
      stdout: fixtureReport,
      stderr: '',
      timedOut: false,
    }),
  });
  const result = await runtime.probe({ enginePathOverride: bundledEnginePath }, { retry: true });
  const passed =
    result.errorCode === 'ENGINE_PROTOCOL_MISMATCH' &&
    result.selection?.source === 'settings-override' &&
    getCurrentData() !== null &&
    getCurrentFilePath() === projectPath;
  process.stderr.write(
    `${passed ? '[ok]' : '[FAIL]'} Incompatible engine was ` +
      `${passed ? 'rejected before playback while the project remained open' : 'not rejected safely'}.\n`,
  );
  if (passed) {
    process.stderr.write('Packaged engine mismatch verification passed.\n');
  }
  process.exit(passed ? 0 : 1);
}

async function newFile(): Promise<void> {
  if (!mainWindow) return;
  if (!(await canReplaceProjectWhileRenderActive())) return;

  await runTerminalProjectTransition(async () => {
    if (!(await confirmSaveBeforeReplaceInsideBoundary())) return;
    if (!(await confirmLibraryDraftTransition('switchProject'))) return;

    const data = new BlueData();
    const settings = loadProgramSettings();
    applyProgramSettingsToNewProject(data, settings);
    await installProjectData(data, null);
  });
}

async function closeProject(): Promise<void> {
  if (!mainWindow) return;

  await runTerminalProjectTransition(async () => {
    if (!(await confirmSaveBeforeReplaceInsideBoundary())) return;
    if (!(await confirmLibraryDraftTransition('closeProject'))) return;

    // Stop any non-idle Blue Live session before clearing the canonical project.
    disposeJavaScriptSession();
    await projectLifecycle.close();
    canAuditionScoreObjects = false;
  });
}

async function revertProject(): Promise<void> {
  if (!mainWindow) return;
  const filePath = getCurrentFilePath();
  if (!filePath) return;
  if (projectHistory.getSaveState() !== 'modified') return;
  if (!(await canReplaceProjectWhileRenderActive())) return;

  await runTerminalProjectTransition(async () => {
    if (!(await confirmRevertProject())) return;
    if (!(await confirmLibraryDraftTransition('switchProject'))) return;
    await loadProjectFromDisk(filePath);
  });
}

async function openRecentProject(filePath: string): Promise<void> {
  if (!mainWindow) return;
  await openFilePath(filePath);
}

async function saveFile(): Promise<void> {
  if (!getCurrentData() || !getCurrentFilePath()) {
    await saveFileAs();
    return;
  }
  await saveCurrentProject();
}

async function saveFileAs(): Promise<boolean> {
  try {
    return await projectHistory.runSettlementBarrier('save', () => saveFileAsInternal());
  } catch (error) {
    mainWindow?.webContents.send(
      'save-error',
      error instanceof Error ? error.message : String(error),
    );
    return false;
  }
}

async function saveFileAsInternal(): Promise<boolean> {
  if (!mainWindow || !getCurrentData()) return false;

  const previousProjectDir = getCurrentFilePath() ? path.dirname(getCurrentFilePath()) : null;

  const saved = await runTransactionalSaveAs({
    chooseDestination: async () => {
      const result = await dialog.showSaveDialog(mainWindow!, {
        title: 'Save Blue Project',
        defaultPath: getCurrentFilePath() ?? getConfiguredWorkDirectoryDefaultPath('project.blue'),
        filters: [{ name: 'Blue Project', extensions: ['blue'] }],
      });
      if (result.canceled || !result.filePath) return null;
      return result.filePath;
    },
    writeProject: (filePath) => writeProjectToDisk(filePath),
    publishPath: (filePath) => {
      projectSession.publishPath(filePath);
    },
  });

  if (!saved) return false;

  sharedProjectPlayback.onProjectSavedAs();
  // Save As succeeds against the same document content, so it takes the same
  // history checkpoint and fenced projection publication as a regular save
  // (spec 106 FR-009 / T035).
  projectHistory.checkpointSave();
  publishHistoryCheckpoint();
  updateWindowTitleIfChanged();
  rebuildApplicationMenuIfChanged();
  mainWindow?.webContents.send('save-complete', { filePath: getCurrentFilePath() });

  const nextProjectDir = getCurrentFilePath() ? path.dirname(getCurrentFilePath()) : null;
  if (previousProjectDir !== nextProjectDir) {
    await disposeJavaRuntimeSession();
  }

  return true;
}

async function saveCurrentProject(): Promise<boolean> {
  const filePath = getCurrentFilePath();
  if (!getCurrentData() || !filePath) return false;
  try {
    return await projectHistory.runSettlementBarrier('save', async () => doSave(filePath));
  } catch (error) {
    mainWindow?.webContents.send(
      'save-error',
      error instanceof Error ? error.message : String(error),
    );
    return false;
  }
}

function normalizeBsbSelectedPath(filePath: string): string {
  const normalized = filePath.replace(/\\/g, '/');
  if (!getCurrentFilePath()) {
    return normalized;
  }

  const projectDir = path.dirname(getCurrentFilePath());
  const relativePath = path.relative(projectDir, filePath);
  if (!relativePath || path.isAbsolute(relativePath) || relativePath.startsWith('..')) {
    return normalized;
  }

  return relativePath.replace(/\\/g, '/');
}

function resolveBsbDefaultPath(currentValue?: string): string | undefined {
  if (!currentValue || currentValue.trim().length === 0) {
    return getCurrentFilePath()
      ? path.dirname(getCurrentFilePath())
      : getConfiguredWorkDirectoryDefaultPath();
  }

  if (path.isAbsolute(currentValue)) {
    return currentValue;
  }

  if (!getCurrentFilePath()) {
    return getConfiguredWorkDirectoryDefaultPath(currentValue);
  }

  return path.resolve(path.dirname(getCurrentFilePath()), currentValue);
}

async function openBsbFileSelector(currentValue?: string): Promise<string | null> {
  if (!mainWindow) return null;

  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Select File',
    properties: ['openFile'],
    defaultPath: resolveBsbDefaultPath(currentValue),
  });

  if (result.canceled || result.filePaths.length === 0) {
    return null;
  }

  return normalizeBsbSelectedPath(result.filePaths[0]);
}

async function normalizeBsbFileSelectorPath(filePath: string): Promise<string | null> {
  if (!filePath || filePath.trim().length === 0) {
    return null;
  }

  return normalizeBsbSelectedPath(filePath);
}

async function copyBsbFileSelectorToMediaFolder(currentValue?: string): Promise<string | null> {
  if (
    !getCurrentData() ||
    !getCurrentFilePath() ||
    !currentValue ||
    currentValue.trim().length === 0
  ) {
    return null;
  }

  const projectDir = path.dirname(getCurrentFilePath());
  const sourceFile = path.isAbsolute(currentValue)
    ? currentValue
    : path.resolve(projectDir, currentValue);

  if (!fs.existsSync(sourceFile) || !fs.statSync(sourceFile).isFile()) {
    return null;
  }

  const mediaFolder = getCurrentData().getProjectProperties().mediaFolder?.trim() ?? '';
  const targetDir = path.isAbsolute(mediaFolder)
    ? mediaFolder
    : path.resolve(projectDir, mediaFolder.length > 0 ? mediaFolder : 'media');
  fs.mkdirSync(targetDir, { recursive: true });

  const targetFile = path.join(targetDir, path.basename(sourceFile));
  if (path.resolve(targetFile) !== path.resolve(sourceFile)) {
    fs.copyFileSync(sourceFile, targetFile);
  }

  return normalizeBsbSelectedPath(targetFile);
}

/**
 * Durable write of the current project. Returns false (and reports the
 * save error) when the write fails; callers must treat false as a blocked
 * replacement rather than discard consent. Never performs shutdown.
 */
function writeProjectToDisk(filePath: string): boolean {
  const snapshot = projectSession.read();
  if (!snapshot.data) return false;
  try {
    const xml = prepareProjectForSave(
      snapshot.data,
      clipMediaBasePath(snapshot),
      filePath,
    ).saveToString();
    writeProjectXml(filePath, xml);
    return true;
  } catch (err: unknown) {
    if (mainWindow) {
      mainWindow.webContents.send('save-error', err instanceof Error ? err.message : String(err));
    }
    return false;
  }
}

function doSave(filePath: string): boolean {
  if (!getCurrentData()) return false;
  if (!writeProjectToDisk(filePath)) return false;

  // A successful save checkpoints the history (saved-state marker, closed
  // gesture groups) and publishes the fresh projection at the unchanged
  // revision to every workbench renderer (spec 106 FR-009 / T035).
  projectHistory.checkpointSave();
  publishHistoryCheckpoint();
  updateWindowTitleIfChanged();
  rebuildApplicationMenuIfChanged();
  if (mainWindow) {
    mainWindow.webContents.send('save-complete', { filePath });
  }
  return true;
}

function notifyNoProjectLoaded(channel: 'playback-error' | 'generated-csd-error'): void {
  mainWindow?.webContents.send(channel, 'No project loaded');
}

function audioLayoutErrorPayload(
  message: string,
  layoutDiagnostic: AudioLayoutDiagnostic | null,
): string | AudioLayoutErrorPayload {
  return layoutDiagnostic ? { message, layoutDiagnostic } : message;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function sendGeneratedCsdError(error: unknown, diagnostic?: AudioLayoutDiagnostic | null): void {
  const layoutDiagnostic = diagnostic ?? audioLayoutDiagnosticFromError(error);
  mainWindow?.webContents.send(
    'generated-csd-error',
    audioLayoutErrorPayload(errorMessage(error), layoutDiagnostic),
  );
}

function broadcastPlaybackError(error: unknown, diagnostic?: AudioLayoutDiagnostic | null): void {
  const layoutDiagnostic = diagnostic ?? audioLayoutDiagnosticFromError(error);
  broadcastToWorkbenchWindows(
    'playback-error',
    audioLayoutErrorPayload(errorMessage(error), layoutDiagnostic),
  );
}

async function ensureJavaScriptEngine(): Promise<void> {
  if (!javaScriptRuntimeReady) {
    javaScriptRuntimeReady = initializeJavaScriptRuntime().catch((err: unknown) => {
      javaScriptRuntimeReady = null;
      throw err;
    });
  }

  await javaScriptRuntimeReady;
}

async function createJavaScriptSession(): Promise<JavaScriptSession> {
  await ensureJavaScriptEngine();
  return new JavaScriptSession();
}

function disposeJavaScriptSession(): void {
  if (javaScriptSession) {
    javaScriptSession.dispose();
    javaScriptSession = null;
  }
  lastProjectOnLoadState = null;
}

async function ensureJavaScriptConsoleSession(): Promise<JavaScriptSession> {
  if (!javaScriptSession) {
    javaScriptSession = await createJavaScriptSession();
  }
  return javaScriptSession;
}

const replConsoleCoordinator = createReplConsoleCoordinator({
  getCurrentData,
  getCurrentFilePath,
  getCurrentProjectSessionId,
  ensureJavaScriptSession: ensureJavaScriptConsoleSession,
  getJavaRuntimeSessionManager: () => javaRuntimeSessionManager,
  invalidateProjectOnLoadCache: () => {
    lastProjectOnLoadState = null;
  },
  runProjectOnLoad: (data) => runProjectOnLoad(data),
});

const {
  createReplOpenResult,
  openReplConsole,
  evaluateReplConsole,
  reinitializeReplConsole,
  reinitializeJavaScriptRuntime,
  reinitializeJythonRuntime,
} = replConsoleCoordinator;

async function disposeJavaRuntimeSession(): Promise<void> {
  lastProjectOnLoadState = null;
  if (javaRuntimeSessionManager) {
    await javaRuntimeSessionManager.dispose();
  }
}

function clojureProjectPatchChangesRuntimeDependencies(
  data: BlueData,
  patch: ClojureProjectSnapshot,
): boolean {
  const currentEntries = data.getClojureProjectData()?.getLibraryEntries() ?? [];
  if (currentEntries.length !== patch.libraryEntries.length) {
    return true;
  }

  return patch.libraryEntries.some((entry, index) => {
    const current = currentEntries[index];
    return (
      current?.getDependencyCoordinates() !== entry.dependencyCoordinates ||
      current?.getVersion() !== entry.version
    );
  });
}

async function ensureJavaRuntimeSession(data: BlueData | null): Promise<JavaRuntimeClient | null> {
  if (!data || !javaRuntimeSessionManager || !data.usesJavaRuntime()) {
    return null;
  }

  return javaRuntimeSessionManager.ensureReady(
    data,
    getCurrentProjectSessionId(),
    getCurrentFilePath(),
  );
}

function getProjectOnLoadState(
  data: BlueData,
  javaRuntimeClient: JavaRuntimeClient | null,
): ProjectOnLoadState {
  const jythonStateRevision =
    data.usesJavaRuntime() && javaRuntimeClient && javaRuntimeSessionManager
      ? javaRuntimeSessionManager.getJythonStateRevision()
      : null;

  return {
    projectSessionId: getCurrentProjectSessionId(),
    javaScriptSession,
    jythonStateRevision,
  };
}

function projectOnLoadStateMatches(
  current: ProjectOnLoadState | null,
  next: ProjectOnLoadState,
): boolean {
  return (
    current !== null &&
    current.projectSessionId === next.projectSessionId &&
    current.javaScriptSession === next.javaScriptSession &&
    current.jythonStateRevision === next.jythonStateRevision
  );
}

async function runProjectOnLoad(data: BlueData, force = false): Promise<JavaRuntimeClient | null> {
  const javaRuntimeClient = await ensureJavaRuntimeSession(data);
  const nextState = getProjectOnLoadState(data, javaRuntimeClient);

  if (force || !projectOnLoadStateMatches(lastProjectOnLoadState, nextState)) {
    await data.processOnLoadAsync(javaScriptSession ?? undefined, javaRuntimeClient ?? undefined);
    if (!force) lastProjectOnLoadState = nextState;
  }

  return javaRuntimeClient;
}

// ─── Playback ───

function trackPlaybackStart(start: Promise<boolean>): Promise<boolean> {
  const pending = start.finally(() => {
    if (playbackStartPromise === pending) playbackStartPromise = null;
  });
  playbackStartPromise = pending;
  return pending;
}

async function togglePlay(): Promise<boolean> {
  if (!engineBridge) return false;
  if (!getCurrentData()) {
    notifyNoProjectLoaded('playback-error');
    return false;
  }

  mcpPlaybackController.clearMcpPlaybackGrant();

  if (clipPlayback.ownsPerformance) {
    await stopPlayback();
    return false;
  }

  if (playbackStartPromise) {
    return playbackStartPromise;
  }

  const shared = sharedProjectPlayback.status();
  if (
    shared.transport === 'playing' ||
    shared.transport === 'draining' ||
    shared.transport === 'paused'
  ) {
    const joined = sharedProjectPlayback.joinRunningScore();
    if (joined) return joined;
    await stopPlayback();
    return false;
  }

  if (engineBridge.isCurrentlyPlaying()) {
    await stopPlayback();
    return false;
  }

  return trackPlaybackStart(startSharedScore());
}

/**
 * Starts a fresh regular render. Unlike the toolbar toggle, this is never a
 * request to leave playback stopped and therefore matches Java OSC
 * `/score/play` semantics.
 */
async function restartPlayback(): Promise<boolean> {
  if (!engineBridge) return false;
  if (!getCurrentData()) {
    notifyNoProjectLoaded('playback-error');
    return false;
  }

  mcpPlaybackController.clearMcpPlaybackGrant();

  if (playbackStartPromise) {
    await playbackStartPromise;
  }
  const shared = sharedProjectPlayback.status();
  const joined = sharedProjectPlayback.joinRunningScore();
  if (joined) return joined;
  const sharedTransport = shared.transport;
  if (
    clipPlayback.ownsPerformance ||
    engineBridge.isCurrentlyPlaying() ||
    sharedTransport === 'playing' ||
    sharedTransport === 'paused' ||
    sharedTransport === 'draining'
  ) {
    await stopPlayback();
  }

  return trackPlaybackStart(startSharedScore());
}

async function startSharedScore(canStart: () => boolean = () => true): Promise<boolean> {
  const documentId = projectSession.read().documentId;
  try {
    const started = await sharedProjectPlayback.play(canStart);
    if (started) return true;
    if (canStart() && projectSession.read().documentId === documentId) {
      const { reason } = sharedProjectPlayback.status();
      broadcastPlaybackError(reason ?? 'Blue could not start Score playback.');
    }
  } catch (error) {
    if (canStart() && projectSession.read().documentId === documentId)
      broadcastPlaybackError(error);
  }
  return false;
}

function resolveBsbInstrumentByOwnerKey(data: BlueData, ownerKey: string): BlueSynthBuilder | null {
  if (ownerKey.startsWith('arrangement:')) {
    const assignmentId = ownerKey.slice('arrangement:'.length);
    const instrument = data.getArrangement().getInstrumentById(assignmentId);
    return instrument instanceof BlueSynthBuilder ? instrument : null;
  }
  if (ownerKey.startsWith('track:')) {
    const [, rootGroupId, trackId] = ownerKey.split(':');
    const group = data
      .getScore()
      .find(
        (candidate): candidate is TrackLayerGroup =>
          candidate instanceof TrackLayerGroup && candidate.getUniqueId() === rootGroupId,
      );
    const instrument = group?.find((track) => track.getUniqueId() === trackId)?.getInstrument();
    return instrument instanceof BlueSynthBuilder ? instrument : null;
  }
  return null;
}

async function applyMixerGatesOperation(
  publisher: MixerGatePublisher,
  kind: 'timeline' | 'blueLive',
  operation: RuntimeMixerGatesOperation,
): Promise<RuntimeOperationAck> {
  const result = await publisher.publish(
    kind,
    operation.signature,
    operation.change?.values ?? operation.values,
    operation.expectedGeneration,
    { onApplied: operation.change?.applied },
  );
  return result.ok
    ? { status: 'applied' }
    : { status: 'rejected', message: result.message ?? 'Mixer gate publication failed' };
}

async function applyRuntimeWorkOperation(
  operation: RuntimeWorkOperation,
  setChannel: (channel: string, value: number) => Promise<{ ok: boolean; message: string }>,
  blueX7Deps: BlueX7EngineSyncDeps,
): Promise<RuntimeOperationAck> {
  if (operation.kind === 'blue-live-repeat') {
    return {
      status: 'rejected',
      message: 'Blue Live Repeat operation was routed to the wrong performance',
    };
  }

  if (operation.kind === 'channel-value') {
    try {
      const response = await setChannel(operation.channel, operation.value);
      return response.ok
        ? { status: 'applied' }
        : { status: 'rejected', message: response.message || 'Engine rejected the channel write' };
    } catch (err) {
      return {
        status: 'rejected',
        message: err instanceof Error ? err.message : String(err),
      };
    }
  }

  if (operation.kind === 'automation' && operation.parameterId === 'bluex7:voice') {
    try {
      const payload = operation.payload as { voice?: BlueX7Voice };
      if (!payload?.voice) {
        return { status: 'rejected', message: 'BlueX7 voice payload is missing' };
      }
      return syncBlueX7InstrumentPatchToRuntime(blueX7Deps, getCurrentData(), operation.ownerKey, {
        blueX7: { type: 'replaceVoice', voice: payload.voice },
      });
    } catch (err) {
      return {
        status: 'rejected',
        message: err instanceof Error ? err.message : String(err),
      };
    }
  }

  if (operation.kind === 'preset') {
    try {
      const data = getCurrentData();
      if (data) {
        const instrument = resolveBsbInstrumentByOwnerKey(data, operation.ownerKey);
        if (instrument) {
          // Write through the plan's own channel writer. Routing these through
          // Reconciliation previews would re-enter the performance chain that
          // is currently executing this plan and deadlock until the watchdog
          // fences the performance.
          await syncBsbInstrumentRuntimeChannels(
            instrument,
            { bsbInterface: { type: 'applyPreset', presetUniqueId: operation.presetUniqueId } },
            async (channel, value) => {
              await setChannel(channel, value);
            },
          );
        }
      }
      return { status: 'applied' };
    } catch (err) {
      return {
        status: 'rejected',
        message: err instanceof Error ? err.message : String(err),
      };
    }
  }

  return { status: 'applied' };
}

type EligibleRuntimeScore = Extract<RuntimeScorePreparation, { eligible: true }>;
function getRuntimeScoreLoop(prepared: EligibleRuntimeScore, data: BlueData) {
  return data.isLoopRendering()
    ? { startBeat: prepared.startBeat, endBeat: prepared.endBeat }
    : null;
}

function startRuntimeScorePublication(
  bridge: EngineBridge,
  documentId: string,
  initial: EligibleRuntimeScore,
  revision: bigint,
  keys: Map<string, bigint>,
  emitMetering: boolean,
  mixerGates: RuntimeScoreMixerGates | undefined,
  fixedChannels: RuntimeScoreFixedChannels,
): void {
  const sessionId = bridge.getRuntimeScoreSessionId();
  if (sessionId === null) return;
  runtimeScorePlaybackDocumentId = documentId;
  runtimeScoreMixerGates = mixerGates;
  const isOwner = () =>
    getCurrentProjectSessionDocumentId() === documentId &&
    bridge.getRuntimeScoreSessionId() === sessionId;
  const submission = createRuntimeScoreSubmissionController({
    bridge,
    sessionId,
    initialStartBeat: initial.startBeat,
    isOwner,
    isStartCurrent: (beat) => getCurrentData()?.getRenderStartTime() === beat,
  });
  onRuntimeScoreGestureStart = submission.onGestureStartBeat;

  runtimeScorePublisher.start({
    documentId,
    revision,
    prepare(nextRevision, editLabel) {
      const current = getCurrentData();
      if (!current || !isOwner()) {
        return { ok: false, reason: 'The Runtime Score session has ended' };
      }
      const preflight = preflightBlueEngineScoreAudioLayout(current, {
        projectDirectory: getCurrentProjectDirectory(),
      });
      if (!preflight.success) {
        return {
          ok: false,
          reason: formatRuntimeScoreIneligibleReason(
            preflight.diagnostics[0]?.message ?? 'Audio layout is unavailable',
          ),
        };
      }
      const prepared = prepareRuntimeScore(current, {
        emitMetering,
        liveMixer: initial.startup.liveMixer
          ? {
              ...compileLiveMixer,
              routing: Boolean(initial.startup.liveMixer.routing),
              coldInstrumentBank: initial.startup.liveMixer.coldInstrumentBank,
            }
          : undefined,
        layoutManifest: preflight.manifest,
        getSourceIdentity: getRuntimeScoreSourceIdentity,
      });
      if (!prepared.eligible) {
        return { ok: false, reason: formatRuntimeScoreIneligibleReason(prepared.reason) };
      }
      if (prepared.startupDependencySignature !== initial.startupDependencySignature) {
        return {
          ok: false,
          reason: 'The orchestra or startup dependencies changed. Stop and play to apply them.',
        };
      }
      return {
        ok: true,
        snapshot: {
          candidate: {
            ...makeRuntimeScoreCandidate(prepared, nextRevision, keys, (entry) =>
              bridge.isMixerEffectAudible(entry),
            ),
            editLabel,
          },
          gates: prepared.startup.mixerGateBindings,
          startBeat: prepared.startBeat,
          loop: getRuntimeScoreLoop(prepared, current),
        },
      };
    },
    async submit(snapshot, isCurrent, _label, withGates) {
      const settled = await timelineGatePublisher.settleScoreCommit(
        'timeline',
        timelinePerformanceGeneration,
      );
      const superseded = {
        ok: false as const,
        message: 'Runtime Score revision was superseded before publication.',
      };
      if (!isCurrent()) return superseded;
      if (!settled.ok)
        return {
          ok: false,
          message: settled.message ?? 'The previous mixer gate switch is unconfirmed.',
        };
      const gateChange = withGates ? mixerGates?.pending() : undefined;
      const recover = () =>
        bridge.getRuntimeScoreRevisionOutcome(sessionId, snapshot.candidate.revision);
      return fixedChannels.publish(
        snapshot.candidate,
        async (candidate) => {
          if (!isCurrent()) return superseded;
          const gates = snapshot.gates;
          if (!gateChange || !gates)
            return submission.submit({ ...snapshot, candidate }, isCurrent);
          let submitted = false;
          const result = await timelineGatePublisher.publish(
            'timeline',
            gates.signature,
            gateChange.values,
            timelinePerformanceGeneration,
            {
              adoptWithScore: async (entries) => {
                if (!isCurrent()) return superseded;
                submitted = true;
                return submission.submit(
                  {
                    ...snapshot,
                    candidate: {
                      ...candidate,
                      fixedChannels: [...candidate.fixedChannels, ...entries],
                    },
                  },
                  isCurrent,
                );
              },
              onApplied: () => {
                if (gateChange.applied() && isOwner()) {
                  projectRuntimeReconciliation.confirmRuntimeScoreMixerGates(
                    documentId,
                    Number(candidate.revision - 1n),
                    timelinePerformanceGeneration,
                  );
                }
              },
              recoverScore: recover,
            },
          );
          return result.ok
            ? { ok: true, appliedRevision: candidate.revision }
            : {
                ok: false,
                ambiguous: (submitted && result.unconfirmed) || undefined,
                message: result.message ?? 'Runtime Score mixer gates could not be applied.',
              };
        },
        recover,
      );
    },
    report: (requested, diagnostic) => bridge.reportRuntimeScorePreparation(requested, diagnostic),
  });
}

async function startPlayback(
  data: BlueData | null = getCurrentData(),
  forceProcessOnLoad = false,
  mcpFence?: McpPlaybackFence,
): Promise<boolean> {
  if (!engineBridge || !data || !mainWindow) return false;
  if (clipPlayback.ownsPerformance) return false;
  if (mcpFence && !mcpFence.check().ok) return false;
  const canonicalDataAtStart = getCurrentData();
  const projectSessionAtStart = getCurrentProjectSessionId();
  const attemptGeneration = timelinePerformanceGeneration;
  const owner = Symbol();
  timelineStartupOwner = owner;
  const audition = data !== canonicalDataAtStart;
  activeAuditionPlayback = audition;
  let registeredPerformance = false;

  const isSessionCurrent = (): boolean =>
    timelineStartupOwner === owner &&
    timelinePerformanceGeneration === attemptGeneration &&
    getCurrentProjectSessionId() === projectSessionAtStart &&
    getCurrentData() === canonicalDataAtStart;

  const attemptFence: McpPlaybackFence = {
    check: () =>
      !isSessionCurrent()
        ? { ok: false, code: 'CANCELLED', message: 'Playback was stopped or the project changed.' }
        : (mcpFence?.check() ?? { ok: true, value: true }),
  };

  const documentAtStart = projectSession.read();
  const endMixerPreparation =
    !audition && documentAtStart.documentId
      ? engineBridge.beginMixerPreparation(documentAtStart.documentId)
      : undefined;

  try {
    const preflight = preflightBlueEngineScoreAudioLayout(data, {
      projectDirectory: getCurrentProjectDirectory(),
    });
    let emitMetering = false;
    let liveMixer: LiveMixerCompileOptions | undefined;

    type PlaybackRender = ReturnType<BlueData['toRealtimePlaybackCSD']>;
    let preparedRender: PlaybackRender | null = null;
    let renderWholeCsd = (): PlaybackRender | Promise<PlaybackRender> => {
      throw new Error('Playback preparation was skipped');
    };
    let runtimeScore: EligibleRuntimeScore | null = null;
    let initialGates: RuntimeScoreMixerGates | undefined;
    let fixedForPerformance: RuntimeScoreFixedChannels | undefined;
    let runtimeFallbackReason: string | undefined;
    const runtimeKeys = new Map<string, bigint>();
    let renderMixerRevision = documentAtStart.revision;
    const runtimeRevision = BigInt(documentAtStart.revision) + 1n;
    let beginPublication: (() => void) | undefined;
    let extraRealtimeOptions: string[] = [];
    const dispatched = await runGuardedPlaybackSequence(
      {
        prepareRuntime: async () => {
          broadcastToWorkbenchWindows('playback-status', {
            status: 'starting',
            message: 'Preparing playback...',
            renderStartTime: data.getRenderStartTime(),
            auditioning: data !== getCurrentData(),
          });

          clearOrFlushTimelineOutputBatch?.(true);
          if (!audition) {
            mcpConsoleTail.clear();
          }
          mainWindow!.webContents.send('engine-output-reset', { tabName: 'Csound' });
          mainWindow!.webContents.send('engine-output-select', { tabName: 'Csound' });

          // T070: panning-enabled scores must clear audio layout preflight before any
          // engine work so unsupported/unreadable layouts fail with a typed
          // diagnostic instead of MISSING_AUDIO_LAYOUT during CSD generation.
          if (!preflight.success) {
            const diag = preflight.diagnostics[0];
            const message = diag?.message ?? 'Audio layout preflight failed';
            activeAuditionPlayback = false;
            broadcastToWorkbenchWindows('playback-status', {
              status: 'error',
              message,
              auditioning: data !== getCurrentData(),
            });
            broadcastPlaybackError(message, diag ?? null);
            return false;
          }

          await ensureJavaScriptEngine();
          const [meters, mixerSupported] = await Promise.all([
            engineBridge?.probeMixerMeteringSupport(),
            engineBridge?.probeLiveMixerRevisionSupport(),
          ]);
          emitMetering = meters ?? false;
          if (mixerSupported && !audition && documentAtStart.documentId) {
            ensureMixerEditorIdentities(data);
            liveMixer = engineBridge?.getLiveMixerCompileOptions();
          }
          return isSessionCurrent();
        },
        runProjectOnLoad: () => runProjectOnLoad(data, forceProcessOnLoad),
        generateRealtimeCsd: async (javaRuntimeClient) => {
          renderWholeCsd = () => {
            renderMixerRevision = projectSession.read().revision;
            return generateRealtimePlaybackCsd(data, {
              session: javaScriptSession ?? undefined,
              runtimeClient: javaRuntimeClient,
              emitMetering,
              layoutManifest: preflight.manifest,
              liveMixer,
            });
          };
          extraRealtimeOptions = buildRealtimeEngineOptions(data, getCurrentProjectDirectory());
          const timeline = !audition && documentAtStart.documentId !== null;
          const properties = data.getProjectProperties();
          if (timeline) {
            runtimeFallbackReason = runtimeScoreProfileReason({
              platform: process.platform,
              arch: process.arch,
              isPackaged: app.isPackaged,
              testProfileEnv: process.env.BLUE_RUNTIME_SCORE_TEST_PROFILE,
              sampleRate: Number(properties.sampleRate),
              ksmps: Number(properties.ksmps),
              options: extraRealtimeOptions,
            });
          }
          if (timeline && !runtimeFallbackReason) {
            renderMixerRevision = projectSession.read().revision;
            const prepared = prepareRuntimeScore(data, {
              emitMetering,
              liveMixer,
              layoutManifest: preflight.manifest,
              getSourceIdentity: getRuntimeScoreSourceIdentity,
            });
            if (prepared.eligible) {
              runtimeScore = prepared;
              initialGates = prepared.startup.mixerGateBindings
                ? new RuntimeScoreMixerGates(
                    buildMixerRouteGraph(data.getMixer()),
                    Boolean(prepared.startup.liveMixer),
                  )
                : undefined;
              preparedRender = prepared.startup;
              return preparedRender;
            }
            runtimeFallbackReason = prepared.reason;
          }
          preparedRender = await renderWholeCsd();
          return preparedRender;
        },
        dispatchAndRecover: async (render) => {
          const automationTiming = buildAutomationRuntimeTimingContext(data);
          const projectDirectory = getCurrentProjectDirectory();
          let selectedRender = render;

          const playAttempt = async (): Promise<boolean> => {
            if (!attemptFence.check().ok) return false;
            const bridge = engineBridge!;
            const initialCandidate = runtimeScore
              ? makeRuntimeScoreCandidate(runtimeScore, runtimeRevision, runtimeKeys)
              : undefined;
            const launch = (runtime?: EligibleRuntimeScore) => {
              const parameters = selectedRender.parameters;
              const runtimeParameterSync = syncCompiledRuntimeParameterNames(
                data.getArrangement(),
                data.getMixer(),
                parameters,
                data.getScore(),
                selectedRender.liveMixer,
              );
              if (runtimeParameterSync.liveCount !== runtimeParameterSync.compiledCount) {
                console.warn(
                  '[main] Runtime parameter sync count mismatch:',
                  runtimeParameterSync.liveCount,
                  runtimeParameterSync.compiledCount,
                );
              }
              const meterBindingMapPayload =
                selectedRender.meterBindingMap && emitMetering
                  ? buildMeterBindingMapPayload(data, selectedRender.meterBindingMap)
                  : undefined;
              return bridge.playCSD(
                selectedRender.csdText,
                parameters,
                automationTiming,
                projectDirectory,
                extraRealtimeOptions,
                meterBindingMapPayload,
                attemptFence,
                runtime && initialCandidate && documentAtStart.documentId
                  ? {
                      candidate: initialCandidate,
                      startBeat: runtime.startBeat,
                      loop: getRuntimeScoreLoop(runtime, data),
                      documentId: documentAtStart.documentId,
                      isCurrent: isSessionCurrent,
                    }
                  : undefined,
                undefined,
                liveMixerStartup(
                  selectedRender.liveMixer,
                  documentAtStart.documentId,
                  renderMixerRevision,
                  broadcastLiveMixerIssue,
                  data,
                ),
              );
            };
            let result = await launch(runtimeScore ?? undefined);
            if (result.runtimeFallbackReason && runtimeScore) {
              runtimeFallbackReason = result.runtimeFallbackReason;
              if (!attemptFence.check().ok) return false;
              selectedRender = await renderWholeCsd();
              runtimeScore = null;
              if (!attemptFence.check().ok) return false;
              result = await launch();
            }
            if (!result.ok) {
              if (result.fenced || result.failureKind === 'project') return false;
              throw new EngineRecoveryError(
                result.errorMessage || 'Engine playback initialization failed',
                result.failureCategory || 'unexpected',
              );
            }
            preparedRender = selectedRender;
            if (runtimeScore && initialCandidate && documentAtStart.documentId) {
              runtimeScorePlaybackDocumentId = documentAtStart.documentId;
              const initial = runtimeScore;
              const fixedChannels = new RuntimeScoreFixedChannels(initialCandidate);
              fixedForPerformance = fixedChannels;
              const documentId = documentAtStart.documentId;
              beginPublication = () => {
                startRuntimeScorePublication(
                  bridge,
                  documentId,
                  initial,
                  runtimeRevision,
                  runtimeKeys,
                  emitMetering,
                  initialGates,
                  fixedChannels,
                );
                const current = projectSession.read();
                if (
                  current.documentId === documentId &&
                  projectRuntimeReconciliation.hasRuntimeCommitAfter(
                    documentId,
                    documentAtStart.revision,
                  )
                ) {
                  // Edits committed during startup predate the live gate bindings.
                  if (current.data)
                    initialGates?.observe(buildMixerRouteGraph(current.data.getMixer()), 'mixed');
                  runtimeScorePublisher.onCommit(documentId, current.revision, undefined, 'mixed');
                }
              };
            } else if (runtimeFallbackReason && documentAtStart.documentId) {
              bridge.sendRuntimeScoreFallback(documentAtStart.documentId, runtimeFallbackReason);
            }
            return true;
          };

          const recoveryResult = await engineRecoveryCoordinator.runWithRecovery(
            'realtime',
            playAttempt,
            async () => {
              if (!attemptFence.check().ok) return;
              await engineBridge?.killAndWait();
              // FR-017: recovery cleanup also removes obsolete records and
              // terminates only provably orphaned managed engines (dead owner plus
              // verified process identity); live-owner sessions are never touched.
              await sweepStaleBlueEngineProcesses();
            },
          );

          if (!attemptFence.check().ok) return false;
          if (!recoveryResult.ok) {
            activeAuditionPlayback = false;
            broadcastToWorkbenchWindows('playback-status', {
              status: 'error',
              message: recoveryResult.errorMessage || 'Failed to start playback',
            });

            if (mainWindow && !mainWindow.isDestroyed()) {
              void presentEngineRecoveryFailure(
                'realtime',
                recoveryResult.errorMessage || 'Failed to start playback',
                recoveryResult.diagnostics,
              );
            }
            return false;
          }

          return Boolean(recoveryResult.result);
        },
      },
      attemptFence,
    );

    if (!attemptFence.check().ok) return false;
    if (!dispatched || !preparedRender) {
      activeAuditionPlayback = false;
      return false;
    }
    registerRealtimePerformance(data, preparedRender, engineBridge, { fixedForPerformance });
    registeredPerformance = true;
    beginPublication?.();
    broadcastRuntimePerformanceCleared('timeline');

    return true;
  } catch (err: unknown) {
    if (!attemptFence.check().ok) return false;
    activeAuditionPlayback = false;
    broadcastPlaybackError(err);
    return false;
  } finally {
    if (timelineStartupOwner === owner) {
      if (audition && !registeredPerformance && timelinePerformanceGeneration === attemptGeneration)
        activeAuditionPlayback = false;
      timelineStartupOwner = null;
    }
    endMixerPreparation?.();
  }
}

function registerRealtimePerformance(
  data: BlueData,
  render: ReturnType<BlueData['toRealtimePlaybackCSD']>,
  bridgedEngine: EngineBridge,
  {
    fixedForPerformance,
    sharedCurrent,
  }: {
    fixedForPerformance?: RuntimeScoreFixedChannels;
    sharedCurrent?: () => boolean;
  } = {},
): number {
  const parameters = render.parameters;

  if (!sharedCurrent) {
    activePlaybackDocumentId = activeAuditionPlayback ? null : projectSession.read().documentId;
  }
  timelinePerformanceGeneration += 1;
  const timelineGeneration = timelinePerformanceGeneration;
  const timelineSession = bridgedEngine?.getActiveSession() ?? null;
  const expectedTimelineGeneration = timelineGeneration;
  const isTimelineGenerationCurrent = (): boolean =>
    timelinePerformanceGeneration === expectedTimelineGeneration &&
    (sharedCurrent ? sharedCurrent() : bridgedEngine.isCurrentlyPlaying()) &&
    timelineSession !== null &&
    bridgedEngine?.getActiveSession() === timelineSession;
  const timelineEngineClient = bridgedEngine.getClient();
  const timelineGateIO: MixerGateEngineIO = timelineEngineClient
    ? {
        setChannels: (entries) =>
          timelineEngineClient.setChannels(entries, { orderedGateWrite: true }),
        getChannels: (names) => timelineEngineClient.getChannels(names),
      }
    : {
        setChannels: async () => ({ ok: false, message: 'no-active-engine-session' }),
        getChannels: async () => ({ ok: false, message: 'no-active-engine-session' }),
      };
  setActiveBlueX7Bindings(render.blueX7Bindings, timelineGeneration);
  const timelineBlueX7Bindings = new Map(
    render.blueX7Bindings.map((binding) => [binding.ownerIdentity, binding]),
  );
  const timelineBlueX7Deps = getBlueX7EngineSyncDeps('timeline', {
    isPlaying: () => isTimelineGenerationCurrent(),
    getBinding: (ownerIdentity) =>
      isTimelineGenerationCurrent() ? timelineBlueX7Bindings.get(ownerIdentity) : undefined,
    writeChannels: (entries) =>
      isTimelineGenerationCurrent()
        ? bridgedEngine.setChannels(entries)
        : Promise.resolve({ ok: false, message: 'no-active-engine-session' }),
    readChannels: (names) =>
      isTimelineGenerationCurrent()
        ? bridgedEngine.getChannels(names)
        : Promise.resolve({ ok: false, message: 'no-active-engine-session' }),
  });
  const timelineFixedChannels = fixedForPerformance;
  const writeTimelineChannels = (entries: readonly { name: string; value: number }[]) =>
    timelineFixedChannels &&
    entries.some((entry) => timelineFixedChannels.parameters.has(entry.name))
      ? timelineFixedChannels.writeLive(entries, () => bridgedEngine.setChannels(entries))
      : bridgedEngine.setChannels(entries);
  const writeTimelineChannel = (channel: string, value: number) =>
    timelineFixedChannels?.parameters.has(channel)
      ? writeTimelineChannels([{ name: channel, value }])
      : bridgedEngine.setChannel(channel, value);
  const timelineClient: AcknowledgedRuntimeClient = {
    applyOperation(operation) {
      if (!isTimelineGenerationCurrent()) {
        return Promise.resolve({
          status: 'rejected',
          message: 'Timeline performance is no longer active',
        });
      }
      if (operation.kind === 'mixer-gates') {
        return applyMixerGatesOperation(timelineGatePublisher, 'timeline', operation);
      }
      return applyRuntimeWorkOperation(
        operation,
        (channel, value) =>
          isTimelineGenerationCurrent()
            ? writeTimelineChannel(channel, value)
            : Promise.resolve({ ok: false, message: 'no-active-engine-session' }),
        timelineBlueX7Deps,
      );
    },
    applyChannelValues(operations, isExecutionCurrent) {
      if (!isTimelineGenerationCurrent()) {
        return Promise.resolve({
          status: 'rejected',
          message: 'Timeline performance is no longer active',
        });
      }
      return applyRuntimeChannelValuesBatch(operations, {
        isCurrent: () =>
          isTimelineGenerationCurrent() && (isExecutionCurrent ? isExecutionCurrent() : true),
        supportsBatchChannels: () => bridgedEngine.supportsBatchChannels(),
        setChannels: (entries) =>
          isTimelineGenerationCurrent()
            ? writeTimelineChannels(entries)
            : Promise.resolve({ ok: false, message: 'no-active-engine-session' }),
        setChannel: (channel, value) =>
          isTimelineGenerationCurrent()
            ? writeTimelineChannel(channel, value)
            : Promise.resolve({ ok: false, message: 'no-active-engine-session' }),
      });
    },
  };
  const timelineBindings = buildRuntimeBindingRegistry(
    data,
    parameters,
    render.blueX7Bindings,
    render.pannerBindings,
  );
  if (!sharedCurrent && render.mixerGateBindings) {
    timelineGatePublisher.setBindings('timeline', render.mixerGateBindings, {
      generation: timelineGeneration,
      io: timelineGateIO,
    });
    timelineBindings.set('mixer-gates::gates', {
      kind: 'mixer-gates',
      signature: render.mixerGateBindings.signature,
    });
  } else {
    timelineGatePublisher.setBindings('timeline', null, {
      generation: timelineGeneration,
      io: timelineGateIO,
    });
  }
  projectRuntimeReconciliation.registerPerformance(
    'timeline',
    timelineGeneration,
    timelineClient,
    timelineBindings,
    {
      runtimeScoreOwned: runtimeScorePlaybackDocumentId !== null,
      sharedScoreOwned: Boolean(sharedCurrent),
      fixedChannels: fixedForPerformance,
    },
  );
  return timelineGeneration;
}

/**
 * Builds the FR-018 diagnostic text: the failed operation, the sanitized
 * failure detail, and the structured lifecycle report (session kind, owner,
 * communication readiness, actions performed, outcome) recorded by the
 * engine bridge for the failed session.
 */
function collectEngineDiagnostics(
  kind: EngineRecoverySessionKind,
  base: string | undefined,
): string {
  const sections: string[] = [
    `Failed operation: start ${kind === 'blue-live' ? 'Blue Live' : 'realtime playback'}`,
  ];
  if (base && base.trim()) {
    sections.push(base.trim());
  }
  const lifecycleReport =
    kind === 'blue-live'
      ? blueLiveSession?.getLastDiagnosticReport()
      : engineBridge?.getLastDiagnosticReport();
  if (lifecycleReport) {
    sections.push(lifecycleReport);
  }
  return sections.join('\n\n');
}

/**
 * FR-017 restart: clean up current-owner sessions, remove obsolete records,
 * terminate only provably orphaned managed engines, then make one fresh
 * attempt at the requested engine activity.
 */
async function restartEngineActivityAfterRecovery(kind: EngineRecoverySessionKind): Promise<void> {
  try {
    if (kind === 'blue-live') {
      await blueLiveSession?.stop();
    } else {
      await engineBridge?.killAndWait();
    }
    await sweepStaleBlueEngineProcesses();
  } catch (error: unknown) {
    console.warn(
      `[EngineRecovery] pre-restart cleanup failed: ${error instanceof Error ? error.message : String(error)}`,
    );
  }

  if (kind === 'blue-live') {
    await blueLiveToggle();
  } else {
    await restartPlayback();
  }
}

async function presentEngineRecoveryFailure(
  kind: EngineRecoverySessionKind,
  errorMessage: string,
  baseDiagnostics: string | undefined,
): Promise<void> {
  if (!mainWindow || mainWindow.isDestroyed()) return;

  await showEngineRecoveryFailureDialog(
    mainWindow,
    errorMessage,
    collectEngineDiagnostics(kind, baseDiagnostics),
    {
      onRestart: () => restartEngineActivityAfterRecovery(kind),
    },
  );
}

function endAuditionAudio(owner: symbol | null): void {
  if (!owner || auditionAudioOwner !== owner) return;
  auditionAudioOwner = null;
  sharedProjectPlayback.exclusiveEnded('audition');
}

async function auditionScoreObjects(objectIds: unknown): Promise<boolean> {
  const data = getCurrentData();
  const projectSessionAtStart = getCurrentProjectSessionId();
  if (!data || !engineBridge || !mainWindow || isRenderOperationActive()) return false;
  const engine = engineBridge;
  const isCurrentProject = () =>
    engineBridge === engine &&
    getCurrentData() === data &&
    getCurrentProjectSessionId() === projectSessionAtStart;
  const librarySessionId =
    objectIds &&
    typeof objectIds === 'object' &&
    !Array.isArray(objectIds) &&
    'librarySessionId' in objectIds &&
    typeof objectIds.librarySessionId === 'string'
      ? objectIds.librarySessionId
      : null;
  const selected =
    Array.isArray(objectIds) &&
    objectIds.length > 0 &&
    objectIds.every((id) => typeof id === 'string')
      ? resolveTimelineScoreObjects(data, objectIds)
      : null;
  if (librarySessionId === null && !selected) {
    setAuditionScoreObjectAvailability(false);
    return false;
  }

  const owner = Symbol();
  let started = false;
  try {
    if (playbackStartPromise) await playbackStartPromise;
    if (!isCurrentProject()) return false;
    const preview =
      librarySessionId === null ? null : prepareLibraryScorePreview(data, librarySessionId);
    if (activeAuditionPlayback) await stopPlayback();
    if (!isCurrentProject()) return false;
    if (!(await sharedProjectPlayback.yieldForExclusive('audition'))) {
      if (isCurrentProject())
        broadcastPlaybackError('Stop project playback before auditioning score objects.');
      return false;
    }
    auditionAudioOwner = owner;
    if (!isCurrentProject()) return false;

    const startAudition = async (auditionData: BlueData) =>
      isCurrentProject() &&
      auditionAudioOwner === owner &&
      !isRenderOperationActive() &&
      trackPlaybackStart(startPlayback(auditionData, true));
    if (preview) {
      if (engine.isCurrentlyPlaying()) await stopPlayback();
      started = await startAudition(preview.data);
    } else if (selected) {
      started = await auditionSelectedScoreObjects(data, selected, {
        isRenderOperationActive: isRenderOperationActive(),
        isRealtimePlaying: () => engine.isCurrentlyPlaying(),
        stopRealtime: stopPlayback,
        startRealtime: startAudition,
      });
    }
    return started;
  } catch (error) {
    if (isCurrentProject()) broadcastPlaybackError(error);
    return false;
  } finally {
    if (!started) endAuditionAudio(owner);
  }
}

async function stopPlaybackInternal(): Promise<void> {
  const auditionOwner = activeAuditionPlayback ? auditionAudioOwner : null;
  activeAuditionPlayback = false;
  activePlaybackDocumentId = null;
  clipPlayback.reset();
  if (!(await sharedProjectPlayback.stop())) {
    invalidateTimelinePerformanceGeneration();
    await engineBridge?.stopPlayback();
  }
  endAuditionAudio(auditionOwner);
  clearOrFlushTimelineOutputBatch?.(false);
}

async function stopPlayback(): Promise<void> {
  mcpPlaybackController.clearMcpPlaybackGrant();
  await stopPlaybackInternal();
}

function registerBlueLivePerformance(): void {
  if (!blueLiveSession || !blueLiveSession.isRunning() || !getCurrentData()) return;
  blueLivePerformanceGeneration += 1;
  const generation = blueLivePerformanceGeneration;
  const liveSession = blueLiveSession;
  const expectedBlueLiveSessionId = liveSession.getStatus().sessionId ?? null;
  const expectedBlueLiveGeneration = generation;
  const isBlueLiveGenerationCurrent = (): boolean =>
    blueLivePerformanceGeneration === expectedBlueLiveGeneration &&
    Boolean(liveSession?.isRunning()) &&
    expectedBlueLiveSessionId !== null &&
    liveSession.getStatus().sessionId === expectedBlueLiveSessionId;
  const blueLiveBindings = liveSession.getBlueX7Bindings();
  setActiveBlueX7Bindings(blueLiveBindings, generation);
  const blueLiveBlueX7Deps = getBlueX7EngineSyncDeps('blueLive', {
    isPlaying: () => isBlueLiveGenerationCurrent(),
    getBinding: (ownerIdentity) =>
      isBlueLiveGenerationCurrent()
        ? blueLiveBindings.find((binding) => binding.ownerIdentity === ownerIdentity)
        : undefined,
    writeChannels: (entries) =>
      isBlueLiveGenerationCurrent()
        ? liveSession.setChannels(entries)
        : Promise.resolve({ ok: false, message: 'no-active-blue-live-session' }),
    readChannels: (names) =>
      isBlueLiveGenerationCurrent()
        ? liveSession.getChannels(names)
        : Promise.resolve({ ok: false, message: 'no-active-blue-live-session' }),
  });
  const client: AcknowledgedRuntimeClient = {
    applyOperation(operation) {
      if (!isBlueLiveGenerationCurrent()) {
        return Promise.resolve({
          status: 'rejected',
          message: 'Blue Live performance is no longer active',
        });
      }
      if (operation.kind === 'blue-live-repeat') {
        const result = getBlueLiveTriggerController().syncRepeatSchedule();
        return Promise.resolve(
          result.ok ? { status: 'applied' } : { status: 'rejected', message: result.message },
        );
      }
      if (operation.kind === 'mixer-gates') {
        return applyMixerGatesOperation(blueLiveGatePublisher, 'blueLive', operation);
      }
      return applyRuntimeWorkOperation(
        operation,
        (channel, value) =>
          isBlueLiveGenerationCurrent()
            ? liveSession.setChannel(channel, value)
            : Promise.resolve({ ok: false, message: 'no-active-blue-live-session' }),
        blueLiveBlueX7Deps,
      );
    },
    applyChannelValues(operations, isExecutionCurrent) {
      if (!isBlueLiveGenerationCurrent()) {
        return Promise.resolve({
          status: 'rejected',
          message: 'Blue Live performance is no longer active',
        });
      }
      return applyRuntimeChannelValuesBatch(operations, {
        isCurrent: () =>
          isBlueLiveGenerationCurrent() && (isExecutionCurrent ? isExecutionCurrent() : true),
        supportsBatchChannels: () => liveSession.supportsBatchChannels(),
        setChannels: (entries) =>
          isBlueLiveGenerationCurrent()
            ? liveSession.setChannels(entries)
            : Promise.resolve({ ok: false, message: 'no-active-blue-live-session' }),
        setChannel: (channel, value) =>
          isBlueLiveGenerationCurrent()
            ? liveSession.setChannel(channel, value)
            : Promise.resolve({ ok: false, message: 'no-active-blue-live-session' }),
      });
    },
  };
  const bindings = buildRuntimeBindingRegistry(
    getCurrentData()!,
    blueLiveSession.getParameters?.() ?? [],
    blueLiveBindings,
    blueLiveSession.getPannerBindings?.() ?? undefined,
  );
  const blueLiveGateBindings = blueLiveSession.getMixerGateBindings();
  const blueLiveGateIO = blueLiveSession.getMixerGateEngineIO();
  if (blueLiveGateBindings) {
    blueLiveGatePublisher.setBindings('blueLive', blueLiveGateBindings, {
      generation,
      io: blueLiveGateIO ?? {
        setChannels: async () => ({ ok: false, message: 'no-active-blue-live-session' }),
        getChannels: async () => ({ ok: false, message: 'no-active-blue-live-session' }),
      },
    });
    bindings.set('mixer-gates::gates', {
      kind: 'mixer-gates',
      signature: blueLiveGateBindings.signature,
    });
  } else {
    blueLiveGatePublisher.setBindings('blueLive', null, {
      generation,
      io: blueLiveGateIO ?? {
        setChannels: async () => ({ ok: false, message: 'no-active-blue-live-session' }),
        getChannels: async () => ({ ok: false, message: 'no-active-blue-live-session' }),
      },
    });
  }
  projectRuntimeReconciliation.registerPerformance('blueLive', generation, client, bindings);
  broadcastRuntimePerformanceCleared('blueLive');
}

async function blueLiveToggle(): Promise<
  | ReturnType<BlueLiveEngineSession['start'] | BlueLiveEngineSession['stop']>
  | { status: string; running: boolean; sessionId: number; message?: string }
> {
  if (!blueLiveSession || !getCurrentData()) {
    return { status: 'idle', running: false, sessionId: 0, message: 'No project loaded' };
  }

  if (blueLiveSession.isRunning()) {
    invalidateBlueLivePerformanceGeneration();
    const stopped = await blueLiveSession.stop();
    sharedProjectPlayback.exclusiveEnded('blueLive');
    return stopped;
  }
  const liveProject = projectSession.read();
  if (!(await sharedProjectPlayback.yieldForExclusive('blueLive'))) {
    return {
      status: 'error',
      running: false,
      sessionId: blueLiveSession.getStatus().sessionId,
      message: 'Stop project playback or audition before starting Blue Live.',
    };
  }
  if (liveProject.documentId !== projectSession.read().documentId || isQuitting) {
    sharedProjectPlayback.exclusiveEnded('blueLive');
    return { status: 'idle', running: false, sessionId: 0, message: 'The project changed.' };
  }

  // Start/recompile is a runtime lifecycle change, not a project edit: do not
  // advance the document revision. The Blue Live engine session generation
  // (sessionId) is the independent runtime fence key.
  clearOrFlushBlueLiveOutputBatch?.(true);
  mainWindow?.webContents.send('engine-output-reset', { tabName: 'Csound (Blue Live)' });
  mainWindow?.webContents.send('engine-output-select', { tabName: 'Csound (Blue Live)' });

  const liveProjectData = getCurrentData();
  let startSnapshot: BlueLiveStatusSnapshot | null = null;
  const liveStart = async (): Promise<boolean> => {
    startSnapshot = await blueLiveSession!.start(
      liveProjectData,
      getCurrentProjectRevision(),
      getCurrentProjectDirectory(),
      javaScriptSession ?? undefined,
      await runProjectOnLoad(liveProjectData),
    );
    if (startSnapshot.status === 'error') {
      const message = startSnapshot.message || 'Blue Live engine start failed';
      throw new EngineRecoveryError(message, classifyEngineFailure(message));
    }
    return true;
  };

  const liveRecovery = await engineRecoveryCoordinator.runWithRecovery(
    'blue-live',
    liveStart,
    async () => {
      await blueLiveSession?.stop();
      await sweepStaleBlueEngineProcesses();
    },
  );

  if (!liveRecovery.ok) {
    sharedProjectPlayback.exclusiveEnded('blueLive');
    if (mainWindow && !mainWindow.isDestroyed()) {
      void presentEngineRecoveryFailure(
        'blue-live',
        liveRecovery.errorMessage || 'Failed to start Blue Live',
        liveRecovery.diagnostics,
      );
    }
    if (!startSnapshot) {
      return {
        status: 'error',
        running: false,
        sessionId: 0,
        message: liveRecovery.errorMessage || 'Failed to start Blue Live',
      };
    }
  }

  if (blueLiveSession.isRunning()) {
    registerBlueLivePerformance();
  } else {
    sharedProjectPlayback.exclusiveEnded('blueLive');
  }
  return startSnapshot!;
}

async function blueLiveRecompile(): Promise<void> {
  if (!blueLiveSession || !getCurrentData()) return;
  if (!blueLiveSession.isActive()) {
    await blueLiveToggle();
    return;
  }
  // Start/recompile is a runtime lifecycle change, not a project edit: do not
  // advance the document revision.
  // Fence the old generation before stopping/rebuilding the engine. A delayed
  // project history outcome must not target the performance while its client
  // is being torn down, and a failed recompile should leave no stale action
  // enabled for the stopped generation.
  invalidateBlueLivePerformanceGeneration();
  clearOrFlushBlueLiveOutputBatch?.(true);
  mainWindow?.webContents.send('engine-output-reset', { tabName: 'Csound (Blue Live)' });
  mainWindow?.webContents.send('engine-output-select', { tabName: 'Csound (Blue Live)' });
  await blueLiveSession.recompile(
    getCurrentData(),
    getCurrentProjectRevision(),
    getCurrentProjectDirectory(),
    javaScriptSession ?? undefined,
    await runProjectOnLoad(getCurrentData()),
  );
  if (blueLiveSession.isRunning()) {
    registerBlueLivePerformance();
  } else {
    sharedProjectPlayback.exclusiveEnded('blueLive');
  }
}

async function blueLiveAllNotesOff(): Promise<void> {
  if (!blueLiveSession) return;
  await blueLiveSession.sendAllNotesOff();
}

/**
 * Stop any non-idle Blue Live session (starting/running/stopping) before a
 * project replacement (close/new/open/revert). A session still starting can
 * retain the old BlueData reference and complete after replacement, so the
 * full active lifecycle must be awaited — not just `isRunning()`.
 */
async function stopActiveBlueLiveBeforeProjectReplacement(): Promise<void> {
  await stopPlayback();
  invalidateBlueLivePerformanceGeneration();
  await stopBlueLiveForProjectReplacement(getBlueLiveTriggerController(), blueLiveSession);
}

interface CsdGenerationPreparation {
  readonly javaRuntimeClient: JavaRuntimeClient | null;
  readonly layoutManifest: AudioLayoutManifest | null;
}

async function prepareCsdGeneration(
  data: BlueData,
  options: PreflightAudioLayoutOptions,
): Promise<CsdGenerationPreparation | null> {
  const preflight = preflightAudioLayout(data, options);
  if (!preflight.success) {
    const diagnostic = preflight.diagnostics[0] ?? null;
    sendGeneratedCsdError(diagnostic?.message ?? 'Audio layout preflight failed', diagnostic);
    return null;
  }

  await ensureJavaScriptEngine();
  return {
    javaRuntimeClient: await runProjectOnLoad(data),
    layoutManifest: preflight.manifest,
  };
}

async function generateCsdToScreen(): Promise<void> {
  if (!mainWindow) return;
  const data = getCurrentData();
  if (!data) {
    notifyNoProjectLoaded('generated-csd-error');
    return;
  }
  try {
    const preparation = await prepareCsdGeneration(data, {
      isDiskRender: true,
      projectDirectory: getCurrentProjectDirectory(),
    });
    if (!preparation) return;
    // "Generate CSD to Screen" mirrors Java's GenerateCsdToScreenAction, which
    // generates a disk-profile CSD (isRealTime=false).
    const csdText = await generateDiskCsdForScreen(
      data,
      javaScriptSession ?? undefined,
      preparation.javaRuntimeClient,
      preparation.layoutManifest,
    );
    mainWindow.webContents.send('generated-csd', csdText);
  } catch (err) {
    sendGeneratedCsdError(err);
  }
}

async function generateRealtimeCsdToScreen(): Promise<void> {
  if (!mainWindow) return;
  const data = getCurrentData();
  if (!data) {
    notifyNoProjectLoaded('generated-csd-error');
    return;
  }
  try {
    const preparation = await prepareCsdGeneration(data, {
      projectDirectory: getCurrentProjectDirectory(),
    });
    if (!preparation) return;
    // "Generate Realtime CSD to Screen" mirrors Java's
    // GenerateRealtimeCsdToScreenAction, which generates a realtime-profile
    // CSD (isRealTime=true).
    const csdText = await generateRealtimeCsdForScreen(
      data,
      javaScriptSession ?? undefined,
      preparation.javaRuntimeClient,
      preparation.layoutManifest,
    );
    mainWindow.webContents.send('generated-csd', csdText);
  } catch (err) {
    sendGeneratedCsdError(err);
  }
}

async function generateCsdToDisk(): Promise<void> {
  if (!mainWindow) return;
  const data = getCurrentData();
  if (!data) {
    notifyNoProjectLoaded('generated-csd-error');
    return;
  }
  try {
    const preparation = await prepareCsdGeneration(data, {
      isDiskRender: true,
      projectDirectory: getCurrentProjectDirectory(),
    });
    if (!preparation) return;
    await saveGeneratedCsdToDisk({
      currentData: data,
      currentFilePath: getCurrentFilePath(),
      workDirectory: getConfiguredWorkDirectory(),
      mainWindow,
      session: javaScriptSession ?? undefined,
      runtimeClient: preparation.javaRuntimeClient ?? undefined,
      layoutManifest: preparation.layoutManifest,
    });
  } catch (err) {
    sendGeneratedCsdError(err);
  }
}

// ─── IPC Handlers ───

async function chooseMissingAudioReplacement(
  request: MissingAudioAssetsChooseRequest,
): Promise<string | null> {
  if (!mainWindow) return null;
  const session = getActiveMissingAudioSession();
  if (!session || session.sessionId !== request.sessionId) {
    return null;
  }

  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Choose Replacement File',
    defaultPath: request.currentReplacementPath || getConfiguredWorkDirectoryDefaultPath(),
    properties: ['openFile'],
  });

  if (result.canceled || result.filePaths.length === 0) {
    return null;
  }

  return result.filePaths[0]!;
}

async function resolveMissingAudioAssets(
  request: MissingAudioAssetsResolveRequest,
): Promise<MissingAudioAssetsResolveResult> {
  const session = getActiveMissingAudioSession();
  const current = projectSession.read();

  if (
    !session ||
    session.sessionId !== request.sessionId ||
    session.projectSessionId !== current.sessionId ||
    !current.data
  ) {
    return { ok: false, changed: false, stale: true };
  }

  if (!request.replacements || request.replacements.length === 0) {
    clearMissingAudioSession(session.sessionId);
    return { ok: true, changed: false };
  }

  const mutation = prepareMissingAudioRelink(
    current,
    session.missingFiles,
    request.replacements,
    session.sessionId,
  );

  if (!mutation) {
    clearMissingAudioSession(session.sessionId);
    return { ok: true, changed: false };
  }

  const receipt = await projectHistory.commitScopedMutation({
    ...mutation,
    label: 'Relink Missing Audio',
    expectedDocumentId: current.documentId ?? undefined,
    expectedSessionId: current.sessionId,
    expectedRevision: current.revision,
    proposalToken: request.historyProposalToken,
  });

  if (!receipt.changed) {
    if (receipt.oversizeProposal) {
      return {
        ok: false,
        changed: false,
        historyOversizeProposal: receipt.oversizeProposal,
      };
    }
    return {
      ok: false,
      changed: false,
      error: receipt.error ?? 'The missing-audio changes were not committed.',
    };
  }

  clearMissingAudioSession(session.sessionId);

  const project = createProjectEditorSnapshot(
    getCurrentData(),
    getCurrentFilePath(),
    getCurrentProjectSessionId(),
    getCurrentProjectSessionDocumentId(),
    { includeSerializedXml: false },
  );
  return { ok: true, changed: true, project };
}

ipcRegistration.handle('open-file', async () => {
  const loaded = await openFile();
  return loaded ? getCurrentFilePath() : null;
});

ipcRegistration.handle('start-midi-import', async (): Promise<MidiImportStartResult> => {
  if (!mainWindow || !hasLoadedProject()) {
    return { status: 'error', message: 'No project is loaded.' };
  }
  if (!(await canReplaceProjectWhileRenderActive())) {
    return { status: 'cancelled' };
  }
  return midiImportService.start();
});

ipcRegistration.handle('cancel-midi-import', (_event, token: string): void => {
  midiImportService.clear(token);
});

ipcRegistration.handle(
  'commit-midi-import',
  async (_event, token: string, settings: unknown): Promise<MidiImportCommitResult> => {
    const validation = midiImportService.validateCommit(token, settings);
    if (!validation.ok) {
      return { status: 'error', message: validation.message };
    }

    try {
      const outcome = await runMidiImportReplacement<BlueData>({
        preflight: () => canReplaceProjectWhileRenderActive(),
        prepare: async () => {
          const { data, warnings } = buildMidiImportProject(
            validation.pending.document,
            validation.settings,
            {
              layerGroupType: normalizeDefaultLayerGroupType(
                loadProgramSettings().projectDefaults.defaultLayerGroupType,
              ),
            },
          );
          if (warnings.length > 0) {
            console.warn(`[MIDI import] ${warnings.length} note-pairing warning(s)`);
          }
          return data;
        },
        confirmLibraryDraft: () => confirmLibraryDraftTransition('switchProject'),
        confirmSave: () => confirmSaveBeforeReplaceInsideBoundary(),
        runDecisionBoundary: runTerminalProjectTransition,
        revalidate: () => {
          const currentValidation = midiImportService.validateCommit(token, settings);
          if (!currentValidation.ok) {
            throw new Error(currentValidation.message);
          }
        },
        commit: async (data) => {
          await installProjectData(data, null);
        },
      });

      if (outcome.status !== 'committed') {
        return { status: 'cancelled' };
      }

      const project = getCurrentProjectDocument();
      if (!project) {
        return {
          status: 'error',
          message: 'MIDI project was installed but could not be read back.',
        };
      }
      return { status: 'installed', project };
    } catch (error) {
      return {
        status: 'error',
        message: `Failed to import MIDI file: ${error instanceof Error ? error.message : String(error)}`,
      };
    }
  },
);

ipcRegistration.handle('open-file-path', async (_event, filePath: string) => {
  const loaded = await openFilePath(filePath);
  return loaded ? getCurrentFilePath() : null;
});

ipcRegistration.handle('new-file', async () => {
  await newFile();
  return getCurrentFilePath();
});

ipcRegistration.handle(
  'missing-audio-assets:choose-replacement',
  async (_event, request: MissingAudioAssetsChooseRequest) => {
    return chooseMissingAudioReplacement(request);
  },
);

ipcRegistration.handle(
  'missing-audio-assets:resolve',
  async (_event, request: MissingAudioAssetsResolveRequest) => {
    return resolveMissingAudioAssets(request);
  },
);

ipcRegistration.handle(
  'missing-audio-assets:dismiss',
  async (_event, request: { sessionId: string }) => {
    clearMissingAudioSession(request.sessionId);
    return { ok: true };
  },
);

ipcRegistration.handle('open-bsb-file-selector', async (_event, currentValue?: string) => {
  return openBsbFileSelector(currentValue);
});

ipcRegistration.handle('set-bsb-file-selector-path', async (_event, filePath: string) => {
  return normalizeBsbFileSelectorPath(filePath);
});

ipcRegistration.handle(
  'copy-bsb-file-selector-to-media-folder',
  async (_event, currentValue?: string) => {
    return copyBsbFileSelectorToMediaFolder(currentValue);
  },
);

ipcRegistration.handle('save-file', async () => {
  await saveFile();
  return getCurrentFilePath();
});

ipcRegistration.handle('save-file-as', async () => {
  await saveFileAs();
  return getCurrentFilePath();
});

ipcRegistration.handle('toggle-play', async () => {
  return togglePlay();
});

ipcRegistration.handle('restart-playback', async () => {
  return restartPlayback();
});

ipcRegistration.handle('stop-playback', async () => {
  await stopPlayback();
});

ipcRegistration.handle(
  CLIP_PLAYBACK_REQUEST,
  async (_event, request: unknown): Promise<ClipPlaybackResult> => {
    if (!isClipPlaybackRequest(request))
      return { ok: false, reason: 'The clip playback request is invalid.' };
    return sharedProjectPlayback.commandFromClipControls(request);
  },
);
ipcRegistration.handle(CLIP_PLAYBACK_READ, () => clipPlayback.readStatus());
ipcRegistration.handle(SHARED_PLAYBACK_READ, () => sharedProjectPlayback.status());
function resolveTrackOrchestraKey({ track }: TrackInstrumentEditorRequest): string | undefined {
  const current = projectSession.read();
  if (!current.data || track.projectSessionId !== current.sessionId) return;
  const group = current.data
    .getScore()
    .find(
      (candidate): candidate is TrackLayerGroup =>
        candidate instanceof TrackLayerGroup && candidate.getUniqueId() === track.rootGroupId,
    );
  const target = group?.find((t) => t.getUniqueId() === track.trackId);
  return group && target?.getInstrument() ? getLiveOrchestraTrackKey(group, target) : undefined;
}

const liveOrchestraIpc = createLiveOrchestraHandlers({
  binding: (sender) => {
    const window = BrowserWindow.fromWebContents(sender);
    if (!window || window.isDestroyed() || window.webContents !== sender) return null;
    return getWorkbenchWindowManager()
      .getAll()
      .some((known) => known.browserWindowId === window.id)
      ? 'project'
      : trackOrchestraBinding(sender, resolveTrackOrchestraKey);
  },
  read: () => sharedProjectPlayback.readLiveOrchestra(),
  apply: (request) => {
    projectHistory.closeGroup();
    return sharedProjectPlayback.applyLiveOrchestra(request);
  },
});
ipcRegistration.handle(LIVE_ORCHESTRA_READ, liveOrchestraIpc.read);
ipcRegistration.handle(LIVE_ORCHESTRA_APPLY, liveOrchestraIpc.apply);
ipcRegistration.handle(SHARED_PLAYBACK_INTENT, async (_event, value: unknown) => {
  if (!isSharedPlaybackIntent(value))
    return { ok: false, reason: 'The shared playback request is invalid.' };
  return sharedProjectPlayback.command(value, true);
});
const clipEligibility = createClipEligibilityHandlers((request, signal) =>
  clipPlayback.assessEligibility(request, signal),
);
ipcRegistration.handle(CLIP_ELIGIBILITY_READ, clipEligibility.read);
ipcRegistration.handle(CLIP_ELIGIBILITY_CANCEL, clipEligibility.cancel);

ipcRegistration.handle(
  RUNTIME_SCORE_CONTROL_CHANNEL,
  async (_event, request: unknown): Promise<RuntimeScoreControlResult> => {
    if (!isRuntimeScoreControlRequest(request) || !engineBridge) {
      return { status: 'unavailable', reason: 'The Runtime Score control is unavailable' };
    }
    const result = await engineBridge.runtimeScoreControl(request);
    if (request.type === 'stop' && result.status === 'applied') {
      runtimeScorePublisher.stop();
      onRuntimeScoreGestureStart = null;
      mcpPlaybackController.clearMcpPlaybackGrant();
    }
    return result;
  },
);

ipcRegistration.handle('audition-score-objects', async (_event, objectIds: unknown) => {
  return auditionScoreObjects(objectIds);
});

ipcRegistration.on('sync-audition-score-object-availability', (event, enabled: unknown) => {
  if (event.sender !== mainWindow?.webContents) return;
  setAuditionScoreObjectAvailability(enabled === true);
});

ipcRegistration.on('sync-follow-playback-state', (event, enabled: boolean) => {
  if (event.sender !== mainWindow?.webContents) return;
  if (currentFollowPlaybackEnabled !== enabled) {
    currentFollowPlaybackEnabled = enabled;
    rebuildApplicationMenuIfChanged();
  }
});

ipcRegistration.handle('generate-csd-to-screen', async () => {
  await generateCsdToScreen();
});

ipcRegistration.handle('generate-realtime-csd-to-screen', async () => {
  await generateRealtimeCsdToScreen();
});

ipcRegistration.handle('generate-csd-to-disk', async () => {
  await generateCsdToDisk();
});

ipcRegistration.handle('get-project-info', () => {
  if (!getCurrentData()) return null;
  return {
    title: getCurrentData().getProjectProperties().title,
    author: getCurrentData().getProjectProperties().author,
    sampleRate: getCurrentData().getProjectProperties().sampleRate,
    ksmps: getCurrentData().getProjectProperties().ksmps,
    nchnls: getCurrentData().getProjectProperties().nchnls,
    version: getCurrentData().getVersion(),
  };
});

ipcRegistration.handle(SOUND_FONT_FILE_SELECT_CHANNEL, async (): Promise<string | null> => {
  if (!mainWindow) return null;
  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Choose SoundFont File',
    defaultPath: getConfiguredWorkDirectory(),
    properties: ['openFile'],
    filters: [
      { name: 'SoundFont Files', extensions: ['sf2'] },
      { name: 'All Files', extensions: ['*'] },
    ],
  });
  return result.canceled || result.filePaths.length === 0 ? null : (result.filePaths[0] ?? null);
});

ipcRegistration.handle(SOUND_FONT_INSPECT_CHANNEL, async (_event, filePath: unknown) => {
  if (typeof filePath !== 'string' || filePath.trim().length === 0) {
    throw new Error('SoundFont file path is required.');
  }

  const seam = createCsoundExecutionSeam(undefined, undefined, {
    trackRenderProcess: false,
  });
  return inspectSoundFont(filePath, seam, app.getPath('temp'));
});

ipcRegistration.handle('set-recent-files', (_event, files: string[]) => {
  if (!Array.isArray(files)) {
    return getRecentProjectFilesSnapshot();
  }

  syncRecentProjectFiles(files.filter((filePath) => typeof filePath === 'string'));
  return getRecentProjectFilesSnapshot();
});

ipcRegistration.handle('get-recent-files', () => {
  return getRecentProjectFilesSnapshot();
});

ipcRegistration.handle('import-blue-udo', async () => {
  if (!mainWindow) return null;
  const result = await dialog.showOpenDialog(mainWindow, {
    defaultPath: getConfiguredWorkDirectory(),
    filters: [{ name: 'Blue UDO File', extensions: ['blueUDO'] }],
    properties: ['openFile'],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const xml = await fs.promises.readFile(result.filePaths[0], 'utf-8');
  return xml;
});

ipcRegistration.handle('import-arrangement-instrument', async (): Promise<string | null> => {
  if (!mainWindow) return null;
  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Import Instrument',
    defaultPath: getConfiguredWorkDirectory(),
    filters: [{ name: 'blue Instrument File', extensions: ['binstr'] }],
    properties: ['openFile'],
  });
  return readArrangementInstrumentImport(result);
});

ipcRegistration.handle('import-csound-udo', async () => {
  if (!mainWindow) return null;
  const result = await dialog.showOpenDialog(mainWindow, {
    defaultPath: getConfiguredWorkDirectory(),
    filters: [{ name: 'Csound File', extensions: ['udo', 'orc', 'csd'] }],
    properties: ['openFile'],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const text = await fs.promises.readFile(result.filePaths[0], 'utf-8');
  return text;
});

ipcRegistration.handle('import-preset-file', async (): Promise<string | null> => {
  if (!mainWindow) return null;
  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Import Presets',
    defaultPath: getConfiguredWorkDirectory(),
    filters: [{ name: 'Preset file', extensions: ['preset'] }],
    properties: ['openFile'],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  return fs.promises.readFile(result.filePaths[0], 'utf-8');
});

ipcRegistration.handle(BLUE_X7_IMPORT_SYSEX_CHANNEL, async (event) => {
  const window = BrowserWindow.fromWebContents(event.sender);
  return selectBlueX7SysexFile(window, mainWindow);
});

ipcRegistration.handle('import-score-object', async (): Promise<ScoreObjectImportResult | null> => {
  if (!mainWindow) return null;
  const result = await dialog.showOpenDialog(mainWindow, {
    defaultPath: getConfiguredWorkDirectory(),
    filters: [{ name: 'Blue Sound Object File', extensions: ['blueObject', 'xml'] }],
    properties: ['openFile'],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const xml = await fs.promises.readFile(result.filePaths[0], 'utf-8');
  const data = getCurrentData();
  if (!data) return { ok: false, error: 'No project is loaded.' };
  const score = data.getScore();
  const prepared = prepareScoreObjectImport(
    xml,
    score.getTimeContext(),
    String(score.getTimeState().getTimeDisplay()),
    { kind: 'soundObject', label: result.filePaths[0], nativePath: result.filePaths[0] },
  );
  if (prepared.ok && prepared.diagnostics?.length)
    dialog.showErrorBox(
      'Sound Object Compatibility Warnings',
      formatProjectXmlDiagnostics(prepared.diagnostics),
    );
  return prepared;
});

ipcRegistration.handle('read-csoundrc', () => {
  const csoundRcEnv = process.env.CSOUNDRC;
  const filePath = csoundRcEnv || path.join(app.getPath('home'), '.csound7rc');
  let content = '';
  try {
    if (fs.existsSync(filePath)) {
      content = fs.readFileSync(filePath, 'utf-8');
    }
  } catch {
    // Ignore read failure
  }
  return { filePath, content };
});

ipcRegistration.handle('write-csoundrc', (_event, text: string) => {
  const csoundRcEnv = process.env.CSOUNDRC;
  const filePath = csoundRcEnv || path.join(app.getPath('home'), '.csound7rc');
  fs.writeFileSync(filePath, text ?? '', 'utf-8');
  return { success: true, filePath };
});

ipcRegistration.handle('export-blue-udo', async (_event, xmlText: string) => {
  if (!mainWindow) return;
  const result = await dialog.showSaveDialog(mainWindow, {
    defaultPath: getConfiguredWorkDirectory(),
    filters: [{ name: 'Blue UDO File', extensions: ['blueUDO'] }],
  });
  if (result.canceled || !result.filePath) return;
  let filePath = result.filePath;
  if (!filePath.endsWith('.blueUDO')) filePath += '.blueUDO';
  await fs.promises.writeFile(filePath, xmlText, 'utf-8');
});

ipcRegistration.handle(
  'export-arrangement-instrument',
  async (_event, assignmentId: unknown): Promise<void> => {
    if (!mainWindow || !getCurrentData() || typeof assignmentId !== 'string') return;
    const instrument = getCurrentData().getArrangement().getInstrumentById(assignmentId);
    if (!instrument) return;
    const result = await dialog.showSaveDialog(mainWindow, {
      title: 'Export Instrument',
      defaultPath: getConfiguredWorkDirectoryDefaultPath('default.binstr'),
      filters: [{ name: 'blue Instrument File', extensions: ['binstr'] }],
      properties: ['showOverwriteConfirmation'],
    });
    if (result.canceled || !result.filePath) return;
    let filePath = result.filePath;
    if (!filePath.toLowerCase().endsWith('.binstr')) filePath += '.binstr';
    await fs.promises.writeFile(filePath, instrument.saveAsXML().toXml(), 'utf-8');
  },
);

ipcRegistration.handle('export-csound-udo', async (_event, codeText: string, udoName: string) => {
  if (!mainWindow) return;
  const result = await dialog.showSaveDialog(mainWindow, {
    defaultPath: getConfiguredWorkDirectoryDefaultPath(`${udoName}.udo`),
    filters: [{ name: 'Csound UDO File', extensions: ['udo', 'inc'] }],
  });
  if (result.canceled || !result.filePath) return;
  await fs.promises.writeFile(result.filePath, codeText, 'utf-8');
});

ipcRegistration.handle(
  'export-preset-file',
  async (_event, xmlText: string, presetName: string) => {
    if (!mainWindow || typeof xmlText !== 'string') return;
    const safeName =
      typeof presetName === 'string'
        ? presetName.trim().replace(/[\\/:*?"<>|]/g, '_') || 'presets'
        : 'presets';
    const result = await dialog.showSaveDialog(mainWindow, {
      title: 'Export Presets',
      defaultPath: getConfiguredWorkDirectoryDefaultPath(`${safeName}.preset`),
      filters: [{ name: 'Preset file', extensions: ['preset'] }],
      properties: ['showOverwriteConfirmation'],
    });
    if (result.canceled || !result.filePath) return;
    let filePath = result.filePath;
    if (!filePath.toLowerCase().endsWith('.preset')) filePath += '.preset';
    await fs.promises.writeFile(filePath, xmlText, 'utf-8');
  },
);

ipcRegistration.handle(
  'export-score-object',
  async (_event, xmlText: string, objectName: string): Promise<ScoreObjectExportResult> => {
    if (!mainWindow) return { status: 'error', error: 'The main window is not available.' };
    if (typeof xmlText !== 'string' || xmlText.trim().length === 0) {
      return { status: 'error', error: 'The selected Sound Object has no XML to export.' };
    }
    const validation = validateScoreObjectExport(xmlText);
    if (!validation.ok) return { status: 'error', error: validation.error };

    const safeName =
      typeof objectName === 'string'
        ? objectName.trim().replace(/[\\/:*?"<>|]/g, '_') || 'SoundObject'
        : 'SoundObject';
    const result = await dialog.showSaveDialog(mainWindow, {
      defaultPath: getConfiguredWorkDirectoryDefaultPath(`${safeName}.xml`),
      filters: [{ name: 'Blue SoundObject XML', extensions: ['xml'] }],
    });
    if (result.canceled || !result.filePath) return { status: 'cancelled' };
    await fs.promises.writeFile(result.filePath, xmlText, 'utf-8');
    return { status: 'saved' };
  },
);

// ─── Blue Live IPC Handlers ───

ipcRegistration.handle('blue-live:toggle', async () => {
  return blueLiveToggle();
});

ipcRegistration.handle('blue-live:stop', async () => {
  if (!blueLiveSession) {
    return { status: 'idle', running: false, sessionId: 0 };
  }
  projectRuntimeReconciliation.stopPerformance('blueLive');
  broadcastRuntimePerformanceCleared('blueLive');
  const result = await blueLiveSession.stop();
  sharedProjectPlayback.exclusiveEnded('blueLive');
  clearOrFlushBlueLiveOutputBatch?.(false);
  return result;
});

ipcRegistration.handle('blue-live:recompile', async () => {
  if (!blueLiveSession || !getCurrentData()) {
    return { status: 'idle', running: false, sessionId: 0, message: 'No project loaded' };
  }
  // Recompile is a runtime lifecycle change, not a project edit.
  clearOrFlushBlueLiveOutputBatch?.(true);
  mainWindow?.webContents.send('engine-output-reset', { tabName: 'Csound (Blue Live)' });
  mainWindow?.webContents.send('engine-output-select', { tabName: 'Csound (Blue Live)' });
  await blueLiveRecompile();
  return {
    status: blueLiveSession.isRunning() ? 'running' : 'idle',
    running: blueLiveSession.isRunning(),
    sessionId: blueLiveSession.getStatus().sessionId,
  };
});

ipcRegistration.handle('blue-live:all-notes-off', async () => {
  if (!blueLiveSession) {
    return { ok: false, message: 'Blue Live not initialized' };
  }
  return blueLiveSession.sendAllNotesOff();
});

ipcRegistration.handle(
  'blue-live:trigger-note',
  async (_event, request: BlueLiveNoteTriggerRequest): Promise<BlueLiveNoteTriggerResult> => {
    if (!blueLiveSession || !getCurrentData()) {
      return { ok: false, message: 'No project loaded' };
    }

    return blueLiveSession.triggerNote(request);
  },
);

ipcRegistration.handle(
  'blue-live:trigger-objects',
  async (_event, request: LegacyBlueLiveTriggerRequest): Promise<LegacyBlueLiveTriggerResult> => {
    const controller = getBlueLiveTriggerController();
    return controller.trigger(request);
  },
);

ipcRegistration.handle('blue-live:get-status', async () => {
  if (!blueLiveSession) {
    return { status: 'idle', running: false, sessionId: 0 };
  }
  return blueLiveSession.getStatus();
});

// ─── Confirmation and Settings IPC Handlers ───

ipcRegistration.handle(
  NATIVE_CONFIRMATION_CHANNEL,
  async (event, request: unknown): Promise<NativeConfirmationResult> => {
    const owner = BrowserWindow.fromWebContents(event.sender);
    return showNativeConfirmation(owner, request);
  },
);

ipcRegistration.handle(
  SETTINGS_CONFIRM_CLOSE_CHANNEL,
  async (event): Promise<SettingsClosePromptResponse> => {
    const owner = BrowserWindow.fromWebContents(event.sender);
    const result = await showNativeConfirmation(owner, {
      id: 'settings-confirm-close',
      type: 'question',
      title: 'Unsaved Settings',
      message: 'You have unsaved settings.',
      detail: 'Do you want to apply them before closing Settings?',
      actions: [
        { id: 'yes', label: 'Yes', role: 'accept' },
        { id: 'no', label: 'No', role: 'destructive' },
        { id: 'cancel', label: 'Cancel', role: 'cancel' },
      ],
      defaultActionId: 'yes',
      cancelActionId: 'cancel',
      noLink: true,
    });
    if (result.outcome !== 'selected') return 'cancel';
    return result.actionId === 'yes' ? 'yes' : result.actionId === 'no' ? 'no' : 'cancel';
  },
);

ipcRegistration.on(SETTINGS_CLOSE_RESPONSE_CHANNEL, (_event, resolution: unknown) => {
  if (resolution === 'allow' || resolution === 'cancel') {
    resolveSettingsWindowClose(resolution as SettingsCloseResolution);
  }
});

ipcRegistration.handle('clipboard:read-text', () => clipboard.readText());
ipcRegistration.handle('clipboard:write-text', (_event, text: unknown) => {
  if (typeof text !== 'string') throw new TypeError('Clipboard text must be a string');
  return clipboard.writeText(text);
});

ipcRegistration.handle('settings:open', async () => {
  if (!mainWindow) return;
  openSettingsWindow(mainWindow, {
    initialZoomFactor: appZoomController.getCurrentFactor(),
  });
});

ipcRegistration.handle(APP_METADATA_GET_CHANNEL, () =>
  resolveAppMetadata({
    appVersion: app.getVersion(),
    appPath: app.getAppPath(),
    resourcesPath: process.resourcesPath,
    isPackaged: app.isPackaged,
    releaseChannel: process.env.BLUE_RELEASE_CHANNEL,
    processVersions: {
      electron: process.versions.electron,
      chromium: process.versions.chrome,
      node: process.versions.node,
    },
  }),
);

ipcRegistration.handle(ABOUT_WINDOW_CLOSE_CHANNEL, (event) => closeAboutWindow(event.sender));

// ─── Program Settings IPC Handlers ───

/**
 * Refresh the native follow menu cache and broadcast changed playback
 * preferences from an authoritative settings snapshot.
 */
function syncPlaybackPreferencesFromSnapshot(snapshot: ProgramSettingsSnapshot): void {
  // The active menu mirror can be false during a session-only suspension, so
  // compare full-settings saves against the durable preference separately.
  const followChanged = snapshot.playback.followPlayback !== currentSavedFollowPlayback;
  const onStartChanged =
    snapshot.playback.followPlaybackOnStart !== currentFollowPlaybackOnStartEnabled;
  const fpsChanged = snapshot.playback.playbackFps !== currentPlaybackFps;
  currentSavedFollowPlayback = snapshot.playback.followPlayback;
  currentFollowPlaybackOnStartEnabled = snapshot.playback.followPlaybackOnStart;
  currentPlaybackFps = snapshot.playback.playbackFps;
  if (followChanged) {
    currentFollowPlaybackEnabled = snapshot.playback.followPlayback;
    mainWindow?.webContents.send('native-menu-command', {
      type: 'set-follow-playback',
      enabled: currentFollowPlaybackEnabled,
    });
  }
  if (onStartChanged) {
    mainWindow?.webContents.send('native-menu-command', {
      type: 'set-follow-playback-on-render-start',
      enabled: currentFollowPlaybackOnStartEnabled,
    });
  }
  if (fpsChanged) {
    mainWindow?.webContents.send('native-menu-command', {
      type: 'set-playback-fps',
      fps: currentPlaybackFps,
    });
  }
  if (followChanged || onStartChanged) {
    rebuildApplicationMenuIfChanged();
  }
}

ipcRegistration.handle('program-settings:get', () => {
  return loadProgramSettings();
});

function applySharedOutputSettings(
  previous: ProgramSettingsSnapshot,
  next: ProgramSettingsSnapshot,
): void {
  const data = getCurrentData();
  const engineOverride = process.env.BLUE_ENGINE_PATH;
  if (
    data &&
    getSharedOutputSettingsIdentity(data, previous, engineOverride) !==
      getSharedOutputSettingsIdentity(data, next, engineOverride)
  ) {
    void sharedProjectPlayback.outputChanged();
  } else {
    sharedProjectPlayback.syncProject();
  }
}

ipcRegistration.handle(
  'program-settings:save',
  (_event, snapshot: ProgramSettingsSnapshot, saveProjectAudioLifetime?: boolean) => {
    const previous = loadProgramSettings();
    // SPEC 061: prevent a stale full-Settings renderer draft from reverting a
    // later main-owned View-menu zoom change. The Settings renderer does not
    // expose app zoom, so the controller's current value always wins.
    const preserved = appZoomController.preserveCurrentZoom(snapshot);
    const result = saveProgramSettings(
      saveProjectAudioLifetime === true
        ? preserved
        : {
            ...preserved,
            realtimeRender: {
              ...preserved.realtimeRender,
              projectAudioLifetime: previous.realtimeRender.projectAudioLifetime,
            },
          },
    );
    if (result.ok) {
      engineRuntimeService?.invalidate();
    }
    if (result.ok && result.snapshot && midiInputCoordinator) {
      midiInputCoordinator.onProgramSettingsSaved(result.snapshot);
    }
    if (
      result.ok &&
      result.snapshot &&
      oscControlService &&
      previous.osc.preferredPort !== result.snapshot.osc.preferredPort
    ) {
      void oscControlService.restart(result.snapshot.osc);
    }
    if (result.ok && result.snapshot && mcpServerService) {
      void mcpServerService.applyPreferences(result.snapshot.mcp);
    }
    // Broadcast changed playback preferences after the full Settings save.
    if (result.ok && result.snapshot) {
      syncPlaybackPreferencesFromSnapshot(result.snapshot);
      applySharedOutputSettings(previous, result.snapshot);
    }
    return result;
  },
);

ipcRegistration.handle(
  'engine-runtime:probe',
  async (_event, request?: EngineProbeRequest): Promise<EngineProbeResult> => {
    if (!engineRuntimeService) {
      return {
        ok: false,
        selection: null,
        report: null,
        errorCode: 'ENGINE_NOT_FOUND',
        message: 'Blue Engine runtime service is not initialized',
        durationMs: 0,
      };
    }
    return engineRuntimeService.probe(request, { retry: true });
  },
);

ipcRegistration.handle(
  'engine-runtime:query-csound-io',
  async (_event, request?: CsoundIoQueryRequest): Promise<CsoundIoQueryResult> => {
    if (!engineRuntimeService) {
      return {
        ok: false,
        selection: null,
        report: null,
        errorCode: 'ENGINE_NOT_FOUND',
        message: 'Blue Engine runtime service is not initialized',
        durationMs: 0,
      };
    }
    return engineRuntimeService.queryCsoundIo(request, { retry: true });
  },
);

ipcRegistration.handle('program-settings:reset-panel', (_event, panel: string) => {
  const previous = loadProgramSettings();
  const snapshot = resetPanel(panel as any);
  if (panel === 'midi' && midiInputCoordinator) {
    midiInputCoordinator.onProgramSettingsSaved(snapshot);
  }
  if (panel === 'osc' && oscControlService) {
    void oscControlService.restart(snapshot.osc);
  }
  if (panel === 'mcp' && mcpServerService) {
    void mcpServerService.applyPreferences(snapshot.mcp);
  }
  if (panel === 'playback') {
    syncPlaybackPreferencesFromSnapshot(snapshot);
  }
  if (panel === 'realtimeRender') applySharedOutputSettings(previous, snapshot);
  return snapshot;
});

ipcRegistration.handle(OSC_CONTROL_GET_SNAPSHOT_CHANNEL, () => {
  return (
    oscControlService?.getSnapshot() ??
    createInitialOscServerRuntimeSnapshot(loadProgramSettings().osc)
  );
});

ipcRegistration.handle(MCP_SERVER_GET_STATUS_CHANNEL, () => {
  return mcpServerService?.getStatus() ?? createInitialMcpServerStatus(loadProgramSettings().mcp);
});

ipcRegistration.handle(MCP_SERVER_COPY_CREDENTIAL_CHANNEL, (): McpCopyResult => {
  const token = mcpServerService?.getCredentialForMain();
  if (!token) {
    return {
      ok: false,
      code: 'MCP_UNAVAILABLE',
      message: 'Start the local MCP server before copying its bearer credential.',
    };
  }
  clipboard.writeText(token);
  return { ok: true };
});

ipcRegistration.handle(
  MCP_SERVER_COPY_CLIENT_CONFIG_CHANNEL,
  (_event, target: unknown): McpCopyResult => {
    if (!isMcpClientConfigTarget(target)) {
      return {
        ok: false,
        code: 'MCP_UNAVAILABLE',
        message: 'Unsupported MCP client configuration target.',
      };
    }
    const status = mcpServerService?.getStatus();
    const token = mcpServerService?.getCredentialForMain();
    if (!status || status.phase !== 'listening' || status.activePort === null || !token) {
      return {
        ok: false,
        code: 'MCP_UNAVAILABLE',
        message: 'Start the local MCP server before copying client configuration.',
      };
    }
    const endpointUrl = `http://127.0.0.1:${status.activePort}/mcp`;
    clipboard.writeText(buildMcpClientConfig(target, endpointUrl, token));
    return { ok: true };
  },
);

ipcRegistration.handle(MCP_SERVER_ROTATE_CREDENTIAL_CHANNEL, async (): Promise<McpRotateResult> => {
  if (!mcpServerService) {
    return {
      ok: false,
      code: 'MCP_UNAVAILABLE',
      message: 'MCP server service is not initialized.',
    };
  }
  const result = await mcpServerService.rotateCredential();
  if (result.kind === 'ready') {
    return { ok: true, storage: result.storage };
  }
  return {
    ok: false,
    code: 'ROTATION_FAILED',
    message: result.message,
  };
});

ipcRegistration.handle('program-settings:usage-matrix', () => {
  return buildUsageMatrix();
});

ipcRegistration.handle('program-settings:sync-legacy-renderer-settings', (_event, legacy: any) => {
  return syncLegacyRendererSettings(legacy);
});

ipcRegistration.handle('program-settings:update-playback-preferences', (_event, patch: unknown) => {
  const result = updatePlaybackPreferences(patch as any);
  if (result.ok && result.snapshot) {
    // Refresh main menu cache from the updated settings
    currentFollowPlaybackEnabled = result.snapshot.playback.followPlayback;
    currentSavedFollowPlayback = result.snapshot.playback.followPlayback;
    currentFollowPlaybackOnStartEnabled = result.snapshot.playback.followPlaybackOnStart;
    rebuildApplicationMenuIfChanged();
  }
  return result;
});

// ─── File Manager IPC Handlers (SPEC 076) ───

ipcRegistration.handle(FILE_MANAGER_GET_ROOTS_CHANNEL, () => {
  const settings = loadProgramSettings();
  return getFileManagerRoots({
    loadFavoritePaths: () => settings.appSpecific.fileManagerFavorites,
    loadRootLabels: () => settings.appSpecific.fileManagerRootLabels,
  });
});

ipcRegistration.handle(FILE_MANAGER_LIST_DIRECTORY_CHANNEL, (event, request: { path: string }) => {
  return audioFiles.listDirectory(event.sender, request);
});

ipcRegistration.handle(
  FILE_MANAGER_VALIDATE_DIRECTORY_CHANNEL,
  (_event, request: { path: string }) => {
    return validateFileManagerDirectory(request);
  },
);

ipcRegistration.handle(COMMIT_AUDIO_FILE_DROP_CHANNEL, (event, request: unknown) => {
  const { isOwnerCurrent, consumeNativeDrop } = workbenchMediaOrigin(event);
  return commitAudioFileDrop(request, {
    isOwnerCurrent,
    consumeNativeDrop,
    authorizeListedFile: (file) => {
      if (audioFiles.authorizeListedScoreFile(event.sender, file)) return true;
      // File Manager and Score can be docked in different workbench windows.
      return getWorkbenchWindowManager()
        .getAll()
        .some(({ browserWindowId }) => {
          if (browserWindowId === undefined) return false;
          const window = BrowserWindow.fromId(browserWindowId);
          return (
            !!window &&
            !window.isDestroyed() &&
            audioFiles.authorizeListedScoreFile(window.webContents, file)
          );
        });
    },
    getCurrentProject: () =>
      getCurrentData()
        ? {
            sessionId: getCurrentProjectSessionId(),
            revision: getCurrentProjectRevision(),
            projectDirectory: getCurrentProjectDirectory(),
            copyToMediaFileOnImport:
              getCurrentData().getProjectProperties().copyToMediaFileOnImport,
            mediaFolder: getCurrentData().getProjectProperties().mediaFolder,
          }
        : null,
    commitProjectDocumentPatch: (patch) =>
      commitProjectDocumentPatchBatch([patch], { label: 'Drop Audio File on Score' }),
  });
});

function workbenchMediaOrigin(event: Electron.IpcMainInvokeEvent | Electron.IpcMainEvent) {
  const owner = BrowserWindow.fromWebContents(event.sender);
  const frame = event.senderFrame;
  const isOwnerCurrent = () =>
    owner !== null &&
    !owner.isDestroyed() &&
    !event.sender.isDestroyed() &&
    frame !== null &&
    event.sender.mainFrame === frame &&
    getWorkbenchWindowManager()
      .getAll()
      .some((known) => known.browserWindowId === owner.id);
  async function pickAudioFile(title: string, defaultPath?: string) {
    if (!owner || !isOwnerCurrent()) return null;
    const picked = await dialog.showOpenDialog(owner, {
      title,
      defaultPath: defaultPath ?? getConfiguredWorkDirectory(),
      properties: ['openFile'],
      filters: [
        { name: 'WAV and AIFF recordings', extensions: ['wav', 'wave', 'aif', 'aiff', 'aifc'] },
      ],
    });
    return !picked.canceled && picked.filePaths.length === 1 ? picked.filePaths[0]! : null;
  }
  const consumeNativeDrop = (file: string) =>
    !!frame &&
    isOwnerCurrent() &&
    clipDropGrants.consume(frame, projectSession.read().sessionId, file);
  return { isOwnerCurrent, pickAudioFile, consumeNativeDrop };
}

async function commitGuardedAudioClipEdit(
  patch: ProjectDocumentPatch,
  label: string,
  isCurrent: () => boolean,
): Promise<ProjectDocumentCommitReceipt | null> {
  const current = projectSession.read();
  if (!isCurrent() || !current.documentId || !current.stateId) return null;
  const result = await projectHistory.commitGuarded(
    {
      operationId: randomUUID(),
      documentId: current.documentId,
      expectedRevision: current.revision,
      contextSequence: 0,
      label,
      phase: 'single',
      patches: [patch],
    },
    {
      expectedDocumentId: current.documentId,
      expectedRevision: current.revision,
      expectedStateId: current.stateId,
      authorizeBeforeCommit: () =>
        isCurrent()
          ? { ok: true }
          : { ok: false, code: 'CONFLICT', reason: 'The AudioClip edit destination changed.' },
      rejectOversize: true,
    },
  );
  if (result.status === 'denied' || result.status === 'stale') return null;
  if (result.status === 'committed' || result.status === 'unchanged') {
    return (
      result.receipt ?? {
        revision: result.revision,
        sessionId: current.sessionId,
        changed: result.status === 'committed',
        documentId: result.documentId,
      }
    );
  }
  throw new Error(
    result.status === 'failed'
      ? result.error
      : result.status === 'oversize'
        ? result.explanation
        : result.reason,
  );
}

const audioClipMediaEdits = new AudioClipMediaEdits({
  readProject: () => projectSession.read(),
  measurePeak: (...args) => audioFiles.measureExcerptPeak(...args),
  commit: commitGuardedAudioClipEdit,
});

ipcRegistration.handle('edit-audio-clip-media', (event, request: unknown) => {
  const { isOwnerCurrent, pickAudioFile } = workbenchMediaOrigin(event);
  return audioClipMediaEdits.edit(request, {
    owner: event.sender,
    isOwnerCurrent,
    pickFile: (defaultPath) => pickAudioFile('Replace Audio Clip File', defaultPath),
  });
});

const clipDropGrants = new AudioClipDropGrants();
ipcRegistration.on(AUDIO_CLIP_DROP_CHANNEL, (event, file: unknown) => {
  const frame = event.senderFrame;
  if (frame && workbenchMediaOrigin(event).isOwnerCurrent()) {
    clipDropGrants.record(frame, projectSession.read().sessionId, file);
  }
});

ipcRegistration.handle(IMPORT_AUDIO_CLIP_CHANNEL, (event, request: unknown) => {
  const { isOwnerCurrent, pickAudioFile, consumeNativeDrop } = workbenchMediaOrigin(event);
  return importAudioClip(request, {
    consumeNativeDrop,
    readProject: () => projectSession.read(),
    isOwnerCurrent,
    pickAudioFile: (defaultPath) => pickAudioFile('Import Audio Clip', defaultPath),
    authorizeListedFile: async (file) =>
      (await audioFiles.authorizeListedFile(event.sender, file)) ||
      Boolean(
        mainWindow &&
        !mainWindow.isDestroyed() &&
        (await audioFiles.authorizeListedFile(mainWindow.webContents, file)),
      ),
    commit: commitGuardedAudioClipEdit,
  });
});

// ─── Window Layout IPC Handlers ───

ipcRegistration.handle('window-layout:get', () => {
  return loadWindowLayoutSettings();
});

ipcRegistration.handle(WINDOW_LAYOUT_DISPLAY_WORK_AREAS_CHANNEL, () => {
  return getAvailableDisplayWorkAreas();
});

ipcRegistration.handle(
  'window-layout:update',
  (_event, request: import('../shared/window-layout-settings').WindowLayoutUpdateRequest) => {
    return updateWindowLayout(request);
  },
);

ipcRegistration.handle('window-layout:reset', () => {
  return resetWindowLayout();
});

const csoundManualService = createCsoundManualService({
  getProgramSettings: () => loadProgramSettings(),
});

ipcRegistration.handle('csound-manual:open', async (_event, request: unknown) => {
  return await csoundManualService.openManual(request);
});

ipcRegistration.handle('open-effect-editor', async (_event, request: EffectEditorRequest) => {
  openEffectEditorWindow(mainWindow, request, {
    initialZoomFactor: appZoomController.getCurrentFactor(),
  });
});

ipcRegistration.handle('open-effect-interface', async (_event, request: EffectEditorRequest) => {
  if (!isEffectEditorRequest(request)) {
    throw new Error('Effect interface request is invalid.');
  }
  let interfaceWidth: number | undefined;
  let interfaceHeight: number | undefined;

  if (request.ownerType === 'project' && request.projectRef) {
    const effectEntry = getProjectEffectEntryByRequest(request);
    if (effectEntry) {
      const bounds = computeInterfaceBounds(effectEntry.entry);
      if (bounds.maxW > 1 || bounds.maxH > 1) {
        interfaceWidth = bounds.maxW + 10;
        interfaceHeight = bounds.maxH + 10;
      }
    }
  }

  openEffectInterfaceWindow(mainWindow, request, interfaceWidth, interfaceHeight, {
    initialZoomFactor: appZoomController.getCurrentFactor(),
  });
});

ipcRegistration.handle('get-effect-editor-document', (_event, request: EffectEditorRequest) => {
  if (!isEffectEditorRequest(request)) return null;
  if (request.ownerType === 'library') {
    return null;
  }
  return getProjectEffectEditorSnapshot(request);
});

ipcRegistration.handle(
  'update-effect-editor-document',
  (event, request: EffectEditorPatchRequest) => {
    if (!isEffectEditorPatchRequest(request)) return null;
    if (request.ownerType === 'project') {
      const senderError = validateHistoryRequestSender(
        event,
        request.historyContext ? { contextId: request.historyContext.contextId } : undefined,
      );
      if (senderError) return null;
    }
    return applyProjectEffectEditorPatch(request);
  },
);

ipcRegistration.handle('focus-effect-editor', (_event, request: EffectEditorRequest) => {
  if (!isEffectEditorRequest(request)) return false;
  return focusEffectEditorWindowMode(request) !== null;
});

ipcRegistration.handle(
  'open-track-instrument-editor',
  async (_event, request: TrackInstrumentEditorRequest) => {
    if (
      !isTrackInstrumentEditorRequest(request) ||
      request.track.projectSessionId !== getCurrentProjectSessionId()
    ) {
      throw new Error('Track instrument editor request is no longer valid.');
    }

    if (focusTrackInstrumentEditorWindow(request)) {
      return;
    }

    // Opening is a read/focus action. A pending renderer patch may have moved
    // the document revision since the tiny Track control rendered, so resolve
    // the stable Track identity against the current canonical snapshot and use
    // its current revision for the editor window fence.
    const snapshot = getCurrentTrackInstrumentEditorSnapshot(request);
    if (!snapshot) {
      throw new Error('Track instrument is not available. Assign it again and retry.');
    }
    openTrackInstrumentEditorWindow(
      mainWindow,
      { track: snapshot.track },
      {
        orchestraKey: resolveTrackOrchestraKey(request),
        initialZoomFactor: appZoomController.getCurrentFactor(),
      },
    );
  },
);

ipcRegistration.handle(
  'focus-track-instrument-editor',
  (_event, request: TrackInstrumentEditorRequest) => {
    if (!isTrackInstrumentEditorRequest(request) || !trackInstrumentRequestIsCurrent(request))
      return false;
    return focusTrackInstrumentEditorWindow(request);
  },
);

ipcRegistration.handle('show-track-instrument-csound-output', (event, request: unknown) => {
  if (
    !mainWindow ||
    mainWindow.isDestroyed() ||
    !isTrackInstrumentEditorRequest(request) ||
    request.track.projectSessionId !== getCurrentProjectSessionId() ||
    !isTrackInstrumentEditorWebContents(event.sender, request)
  ) {
    return false;
  }
  const editor = BrowserWindow.fromWebContents(event.sender);
  if (!editor || editor.isDestroyed()) return false;
  clearOrFlushTimelineOutputBatch?.(false);
  sendToMainWindow('engine-output-select', { tabName: 'Csound' });
  // The Track editor stays above its parent even when the workbench is focused.
  editor.hide();
  mainWindow.show();
  routeFocusPanel('OutputTopComponent');
  return true;
});

ipcRegistration.handle(
  'get-track-instrument-editor-document',
  (_event, request: TrackInstrumentEditorRequest) => {
    if (!isTrackInstrumentEditorRequest(request)) return null;
    return getCurrentTrackInstrumentEditorSnapshot(request);
  },
);

ipcRegistration.handle(
  'update-track-instrument-editor-document',
  (event, request: TrackInstrumentEditorPatchRequest) => {
    if (!isTrackInstrumentEditorPatchRequest(request)) {
      return { status: 'unavailable', snapshot: null } satisfies TrackInstrumentEditorPatchResult;
    }
    const senderError = validateHistoryRequestSender(
      event,
      request.historyContext ? { contextId: request.historyContext.contextId } : undefined,
    );
    if (senderError) {
      return { status: 'unavailable', snapshot: null } satisfies TrackInstrumentEditorPatchResult;
    }
    return applyTrackInstrumentEditorPatch(request);
  },
);

ipcRegistration.handle(TRACK_INSTRUMENT_RUNTIME_STATUS_QUERY_CHANNEL, (event, request: unknown) => {
  if (!trackEditorRuntimeStatusCoordinator || !isTrackInstrumentEditorRequest(request)) return null;
  return trackEditorRuntimeStatusCoordinator.getStatus(event.sender, request);
});

ipcRegistration.handle(
  TRACK_INSTRUMENT_RUNTIME_STATUS_SUBSCRIBE_CHANNEL,
  (event, request: unknown) => {
    if (!trackEditorRuntimeStatusCoordinator || !isTrackInstrumentEditorRequest(request))
      return null;
    return trackEditorRuntimeStatusCoordinator.subscribe(event.sender, request);
  },
);

ipcRegistration.handle(
  TRACK_INSTRUMENT_RUNTIME_STATUS_UNSUBSCRIBE_CHANNEL,
  (event, request: unknown) => {
    if (!trackEditorRuntimeStatusCoordinator || !isTrackInstrumentEditorRequest(request))
      return false;
    trackEditorRuntimeStatusCoordinator.unsubscribe(event.sender, request);
    return true;
  },
);

// ─── Evaluate Code IPC Handler ───

ipcRegistration.handle(
  'engine:evaluate-code',
  async (_event, request: { editorKind: string; text: string; sourcePanelId: string }) => {
    const trimmed = request.text?.trim();
    if (!trimmed) {
      return { routedTo: 'none', ok: false, message: 'No text selected' };
    }

    const target = codeEvaluationTarget(
      Boolean(blueLiveSession?.isRunning()),
      Boolean(engineBridge?.isCurrentlyPlaying()),
      sharedProjectPlayback.status(),
    );
    if (target === 'shared') {
      return { routedTo: 'none', ok: false, message: SHARED_EVALUATION_GUIDANCE };
    }
    if (target === 'blueLive' && blueLiveSession) {
      if (request.editorKind === 'orc') {
        return {
          ...(await blueLiveSession.evaluateOrchestra(trimmed)),
          routedTo: 'blueLive' as const,
        };
      } else {
        return { ...(await blueLiveSession.sendScore(trimmed)), routedTo: 'blueLive' as const };
      }
    }

    if (target === 'realtime' && engineBridge) {
      const client = engineBridge.getClient();
      if (!client) {
        return { routedTo: 'none', ok: false, message: 'Realtime engine not connected' };
      }
      try {
        if (request.editorKind === 'orc') {
          const resp = await client.compileOrc(trimmed);
          return { routedTo: 'realtime', ok: resp.ok, message: resp.ok ? undefined : resp.message };
        } else {
          const resp = await client.readScore(trimmed);
          return { routedTo: 'realtime', ok: resp.ok, message: resp.ok ? undefined : resp.message };
        }
      } catch (err) {
        return {
          routedTo: 'realtime',
          ok: false,
          message: err instanceof Error ? err.message : String(err),
        };
      }
    }

    return { routedTo: 'none', ok: false, message: 'No engine running' };
  },
);

/**
 * Synchronize real-time parameter changes to active engine sessions.
 */
async function syncActiveRuntimeChannels(
  entries: readonly { name: string; value: number }[],
  gestureId?: string,
): Promise<void> {
  if (entries.length === 0) return;
  await projectRuntimeReconciliation.previewChannelValues({
    entries: entries.map((entry) => ({ channel: entry.name, value: entry.value })),
    gestureId,
  });
}

function getBlueX7EngineSyncDeps(
  performanceKind: BlueX7PerformanceKind,
  overrides: Partial<
    Pick<BlueX7EngineSyncDeps, 'isPlaying' | 'getBinding' | 'writeChannels' | 'readChannels'>
  > = {},
): BlueX7EngineSyncDeps {
  return {
    getData: getCurrentData,
    getSessionId: getCurrentProjectSessionId,
    getRevision: getCurrentProjectRevision,
    isPlaying:
      overrides.isPlaying ??
      (performanceKind === 'timeline'
        ? () => engineBridge?.isCurrentlyPlaying() ?? false
        : () => blueLiveSession?.isRunning() ?? false),
    getBinding:
      overrides.getBinding ??
      ((ownerIdentity) =>
        getActiveBlueX7Binding(
          ownerIdentity,
          performanceKind === 'timeline'
            ? timelinePerformanceGeneration
            : blueLivePerformanceGeneration,
        )),
    writeChannels:
      overrides.writeChannels ??
      ((entries) =>
        performanceKind === 'timeline'
          ? engineBridge!.setChannels(entries)
          : blueLiveSession!.setChannels(entries)),
    readChannels:
      overrides.readChannels ??
      ((names) =>
        performanceKind === 'timeline'
          ? engineBridge!.getChannels(names)
          : blueLiveSession!.getChannels(names)),
  };
}

async function syncEngineWithProjectPatch(
  data: BlueData,
  patch: ProjectDocumentPatch,
  scoreAutomationParameterIds: Set<string> = new Set(),
) {
  if (scoreAutomationParameterIds.size > 0) {
    const timing = buildAutomationRuntimeTimingContext(data);
    if (engineBridge?.isCurrentlyPlaying() && !engineBridge.hasRuntimeScorePlayback()) {
      await syncScoreAutomationParametersToEngine(
        data,
        scoreAutomationParameterIds,
        engineBridge,
        timing,
      );
    }
    if (blueLiveSession?.isRunning()) {
      await syncScoreAutomationParametersToEngine(
        data,
        scoreAutomationParameterIds,
        blueLiveSession,
        timing,
      );
    }
  }

  if ((engineBridge?.isCurrentlyPlaying() || blueLiveSession?.isRunning()) && patch.mixer) {
    const mixerPatch = patch.mixer;

    if (mixerPatch.type === 'updateChannel') {
      const channel = getProjectMixerChannelBySnapshotId(mixerPatch.channelId);
      if (channel) {
        const channelEntries: { name: string; value: number }[] = [];
        const varName = channel.getLevelParameter().getCompilationVarName();
        if (varName && mixerPatch.patch.level !== undefined) {
          channelEntries.push({ name: varName, value: mixerPatch.patch.level });
        }
        const panVarName = channel.getPanParameter().getCompilationVarName();
        if (panVarName && mixerPatch.patch.pan !== undefined) {
          channelEntries.push({ name: panVarName, value: mixerPatch.patch.pan });
        }
        const panWidthVarName = channel.getPanWidthParameter().getCompilationVarName();
        if (panWidthVarName && mixerPatch.patch.panWidth !== undefined) {
          channelEntries.push({ name: panWidthVarName, value: mixerPatch.patch.panWidth });
        }
        const dualLeftVarName = channel.getDualPanLeftParameter().getCompilationVarName();
        if (dualLeftVarName && mixerPatch.patch.dualPanLeft !== undefined) {
          channelEntries.push({ name: dualLeftVarName, value: mixerPatch.patch.dualPanLeft });
        }
        const dualRightVarName = channel.getDualPanRightParameter().getCompilationVarName();
        if (dualRightVarName && mixerPatch.patch.dualPanRight !== undefined) {
          channelEntries.push({ name: dualRightVarName, value: mixerPatch.patch.dualPanRight });
        }
        if (channelEntries.length > 0) {
          await syncActiveRuntimeChannels(channelEntries);
        }
      }
    }
  }

  if (patch.orchestra) {
    const arrangement = data.getArrangement();
    const orchestraPatch = patch.orchestra;

    if (orchestraPatch.type === 'updateInstrument') {
      const instrument = arrangement.getInstrumentById(orchestraPatch.assignmentId);
      if (instrument instanceof BlueSynthBuilder) {
        await syncActiveRuntimeChannels(
          collectBsbInstrumentRuntimeChannels(instrument, orchestraPatch.patch),
        );
      }
    }
  }

  const scorePatch = patch.score;
  if (scorePatch?.type === 'updateTrackInstrument') {
    const group = data
      .getScore()
      .find(
        (candidate): candidate is TrackLayerGroup =>
          candidate instanceof TrackLayerGroup &&
          candidate.getUniqueId() === scorePatch.track.rootGroupId,
      );
    const instrument = group
      ?.find((track) => track.getUniqueId() === scorePatch.track.trackId)
      ?.getInstrument();
    if (instrument instanceof BlueSynthBuilder) {
      await syncActiveRuntimeChannels(
        collectBsbInstrumentRuntimeChannels(instrument, scorePatch.patch),
      );
    }
  }
}

ipcRegistration.handle('preview-clip-placement', (_event, request: unknown) =>
  getClipPlacementPreview(projectSession.read(), request),
);

ipcRegistration.handle('get-project-document', () => {
  return getCurrentProjectDocument();
});

ipcRegistration.handle(
  'read-score-object-xml',
  (_event, target: ScoreObjectEditorTargetSnapshot): string | null => {
    const data = getCurrentData();
    if (!data || !target || typeof target !== 'object') {
      return null;
    }
    const resolved = resolveEditorTarget(data, createScoreObjectPropertiesTarget(target));
    if (!resolved) return null;
    let item = resolved.sObj;
    const project = projectSession.read();
    const clipBase = clipMediaBasePath(project);
    if (target.clips && clipBase !== project.filePath) {
      item = item instanceof AudioClip ? AudioClip.copyFrom(item) : item.deepCopy('history');
      visitClipItemMedia(item, (file, set) =>
        set(relocateClipMediaPath(file, clipBase, project.filePath)),
      );
    }
    return item.saveAsXML(clipboardSaveRefs(data.getSoundObjectLibrary())).toXml();
  },
);

async function commitProjectDocumentPatchBatch(
  patches: ProjectDocumentPatch[],
  options?: ProjectDocumentCommitMetadata & {
    expectedRevision?: number;
  },
): Promise<ProjectDocumentCommitReceipt> {
  const validation = validateProjectDocumentPatchBatchRequest(patches, options);
  if (!validation.valid) {
    throw new Error(validation.reason);
  }

  const preCommitData = getCurrentData();
  if (!preCommitData) {
    throw new Error('No project loaded');
  }

  if (!Array.isArray(patches) || patches.length === 0) {
    throw new Error('Empty project document patch batch');
  }

  // Collect affected IDs before commit so clears/removals preserve targets that the patch detaches.
  const preCommitScoreAutomationParameterIds = patches.map((patch) =>
    collectAffectedProjectScoreAutomationParameterIds(preCommitData, patch),
  );

  const res = await projectHistory.commit({
    documentId: getCurrentProjectSessionDocumentId(),
    operationId: options?.operationId ?? randomUUID(),
    expectedRevision: options?.expectedRevision ?? getCurrentProjectRevision(),
    contextSequence: options?.contextSequence ?? 0,
    patches,
    label: options?.label ?? 'Edit Project',
    gestureId: options?.gestureId,
    fieldId: options?.fieldId,
    phase: options?.phase ?? 'single',
    origin: options?.origin,
    barrierId: options?.barrierId,
    proposalToken: options?.proposalToken,
  });

  if (res.status === 'stale') {
    throw new Error('Stale project document commit: expected revision mismatch');
  }
  if (res.status === 'invalid') {
    throw new Error(`Invalid project document patch: ${res.reason}`);
  }
  if (res.status === 'busy') {
    throw new Error(`Project history busy: ${res.reason}`);
  }
  if (res.status === 'failed') {
    throw new Error(`Project document commit failed: ${res.error}`);
  }
  if (res.status === 'oversize') {
    return {
      revision: getCurrentProjectRevision(),
      sessionId: getCurrentProjectSessionId(),
      changed: false,
      documentId: getCurrentProjectSessionDocumentId(),
      oversizeProposal: {
        token: res.proposalToken,
        estimatedBytes: res.estimatedBytes,
        limitBytes: res.limitBytes,
        explanation: res.explanation,
      },
    };
  }

  const isCommitted = res.status === 'committed';
  let javaRuntimeDependenciesChanged = false;

  for (let patchIndex = 0; patchIndex < patches.length; patchIndex += 1) {
    const patch = patches[patchIndex]!;
    const blueX7BindingsToInvalidate = collectBlueX7BindingsToInvalidate(getCurrentData(), patch);
    const clojureDependenciesChanged = patch.clojureProject
      ? clojureProjectPatchChangesRuntimeDependencies(getCurrentData(), patch.clojureProject)
      : false;
    const scoreAutomationParameterIds =
      preCommitScoreAutomationParameterIds[patchIndex] ?? new Set<string>();
    maybeCloseRemovedProjectEffectEditors(patch);
    maybeCloseRemovedTrackInstrumentEditors(patch);

    if (isCommitted) {
      for (const ownerIdentity of blueX7BindingsToInvalidate) {
        invalidateActiveBlueX7Binding(ownerIdentity);
      }
      if (patch.score?.type === 'clearLayerAutomations') {
        for (const id of collectAffectedProjectScoreAutomationParameterIds(
          getCurrentData(),
          patch,
        )) {
          scoreAutomationParameterIds.add(id);
        }
      }
      if (engineBridge?.isCurrentlyPlaying() || blueLiveSession?.isRunning()) {
        void syncEngineWithProjectPatch(getCurrentData(), patch, scoreAutomationParameterIds).catch(
          (error) => {
            console.error('[main] Failed to sync engine with project patch:', error);
          },
        );
      }
    }
    javaRuntimeDependenciesChanged =
      javaRuntimeDependenciesChanged || (isCommitted && clojureDependenciesChanged);
  }

  if (javaRuntimeDependenciesChanged) {
    midiImportService.clearAll();
    await disposeJavaRuntimeSession();
  }

  return (
    res.receipt ?? {
      revision: getCurrentProjectRevision(),
      sessionId: getCurrentProjectSessionId(),
      changed: isCommitted,
      patchChanged: patches.map(() => isCommitted),
      patchAccepted: patches.map(() => true),
      documentId: getCurrentProjectSessionDocumentId(),
    }
  );
}

function collectBlueX7BindingsToInvalidate(
  data: BlueData,
  patch: ProjectDocumentPatch,
): Set<string> {
  const owners = new Set<string>();
  const orchestraPatch = patch.orchestra;
  if (orchestraPatch) {
    if (
      orchestraPatch.type === 'removeAssignment' ||
      orchestraPatch.type === 'replaceInstrument' ||
      orchestraPatch.type === 'convertGenericToBsb' ||
      orchestraPatch.type === 'updateAssignment' ||
      (orchestraPatch.type === 'updateInstrument' && orchestraPatch.patch.enabled !== undefined)
    ) {
      owners.add(`arrangement:${orchestraPatch.assignmentId}`);
    }
  }

  const scorePatch = patch.score;
  if (!scorePatch) return owners;
  if (
    scorePatch.type === 'createTrackInstrument' ||
    scorePatch.type === 'replaceTrackInstrument' ||
    scorePatch.type === 'clearTrackInstrument' ||
    (scorePatch.type === 'updateTrackInstrument' && scorePatch.patch.enabled !== undefined)
  ) {
    owners.add(`track:${scorePatch.track.rootGroupId}:${scorePatch.track.trackId}`);
  }
  const addTrackGroup = (groupId: string, start = 0, end = Number.POSITIVE_INFINITY): void => {
    const group = data
      .getScore()
      .find(
        (candidate): candidate is TrackLayerGroup =>
          candidate instanceof TrackLayerGroup && candidate.getUniqueId() === groupId,
      );
    if (!group) return;
    for (let index = start; index <= Math.min(end, group.length - 1); index += 1) {
      const track = group[index];
      if (track) owners.add(`track:${groupId}:${track.getUniqueId()}`);
    }
  };
  if (scorePatch.type === 'removeLayerGroup') {
    addTrackGroup(scorePatch.groupId);
  } else if (scorePatch.type === 'removeLayer') {
    addTrackGroup(scorePatch.groupId, scorePatch.layerIndex, scorePatch.layerIndex);
  } else if (scorePatch.type === 'removeLayerRanges') {
    for (const range of scorePatch.ranges) {
      addTrackGroup(range.groupId, range.startIndex, range.endIndex);
    }
  }
  return owners;
}

function invalidProjectHistoryRequest(
  request: unknown,
  reason: string,
): ProjectHistoryInvalidResponse {
  const candidate =
    typeof request === 'object' && request !== null
      ? (request as { operationId?: unknown; documentId?: unknown })
      : {};
  return {
    status: 'invalid',
    operationId:
      typeof candidate.operationId === 'string' && candidate.operationId.length > 0
        ? candidate.operationId
        : 'invalid-history-request',
    documentId: typeof candidate.documentId === 'string' ? candidate.documentId : '',
    reason,
  };
}

function invalidProjectDocumentCommit(reason: string): ProjectDocumentCommitReceipt {
  return {
    revision: getCurrentProjectRevision(),
    sessionId: getCurrentProjectSessionId(),
    changed: false,
    documentId: getCurrentProjectSessionDocumentId(),
    error: reason,
  };
}

/**
 * Durable history requests must come from the renderer context that first
 * registered the supplied context id. The payload can describe that context,
 * but it cannot assign ownership to itself.
 */
function validateHistoryRequestSender(
  event: unknown,
  origin: ProjectHistoryOrigin | undefined,
): string | null {
  const contextId = origin?.contextId;
  if (!contextId) {
    return 'History request requires a registered participant context';
  }
  const sender =
    typeof event === 'object' && event !== null
      ? (event as { sender?: unknown }).sender
      : undefined;
  const currentSender = historyParticipantSenders.get(contextId);
  const currentSenderId = (currentSender as { id?: number })?.id;
  const senderId = (sender as { id?: number })?.id;
  if (currentSender !== sender && (currentSenderId === undefined || currentSenderId !== senderId)) {
    return 'History request context is unknown or owned by another window';
  }
  return null;
}

ipcRegistration.on(PROJECT_HISTORY_AVAILABILITY_CHANNEL, (event, payload: unknown) => {
  if (!isFocusedHistoryAvailability(payload)) return;
  const sender = event.sender as Electron.WebContents;
  if (typeof sender?.id !== 'number') return;
  historyAvailabilityBySender.set(sender.id, payload);
  trackHistorySender(sender);
  rebuildApplicationMenuIfChanged();
});

ipcRegistration.handle(
  'commit-project-document-patches',
  async (event, patches: unknown, options?: unknown) => {
    const validation = validateProjectDocumentPatchBatchRequest(patches, options);
    if (!validation.valid) return invalidProjectDocumentCommit(validation.reason);
    const senderError = validateHistoryRequestSender(event, validation.value.options?.origin);
    if (senderError) return invalidProjectDocumentCommit(senderError);
    const operationId = validation.value.options?.operationId;
    const isMainWindowOptimistic = Boolean(
      operationId &&
      !validation.value.options?.proposalToken &&
      isMainWindowWebContents(event.sender),
    );
    if (isMainWindowOptimistic && operationId) {
      optimisticMainWindowOperationIds.add(operationId);
    }
    try {
      return await commitProjectDocumentPatchBatch(
        validation.value.patches,
        validation.value.options,
      );
    } finally {
      if (isMainWindowOptimistic && operationId) {
        optimisticMainWindowOperationIds.delete(operationId);
      }
    }
  },
);

ipcRegistration.handle(PROJECT_HISTORY_COMMIT_CHANNEL, async (event, request: unknown) => {
  const validation = validateProjectHistoryCommitRequest(request);
  if (!validation.valid) return invalidProjectHistoryRequest(request, validation.reason);
  const senderError = validateHistoryRequestSender(event, validation.value.origin);
  if (senderError) return invalidProjectHistoryRequest(request, senderError);
  return projectHistory.commit(validation.value);
});

ipcRegistration.handle(PROJECT_HISTORY_UNDO_CHANNEL, async (event, request: unknown) => {
  const validation = validateProjectHistoryUndoRequest(request);
  if (!validation.valid) return invalidProjectHistoryRequest(request, validation.reason);
  const senderError = validateHistoryRequestSender(event, validation.value.origin);
  if (senderError) return invalidProjectHistoryRequest(request, senderError);
  return projectHistory.undo(validation.value);
});

ipcRegistration.handle(PROJECT_HISTORY_REDO_CHANNEL, async (event, request: unknown) => {
  const validation = validateProjectHistoryRedoRequest(request);
  if (!validation.valid) return invalidProjectHistoryRequest(request, validation.reason);
  const senderError = validateHistoryRequestSender(event, validation.value.origin);
  if (senderError) return invalidProjectHistoryRequest(request, senderError);
  return projectHistory.redo(validation.value);
});

ipcRegistration.handle(PROJECT_HISTORY_READ_CHANNEL, async (_event, request: unknown) => {
  const validation = validateProjectHistoryReadRequest(request);
  if (!validation.valid) return invalidProjectHistoryRequest(request, validation.reason);
  const requestedDocumentId = validation.value?.documentId;
  const activeDocumentId = getCurrentProjectSessionDocumentId();
  if (requestedDocumentId !== undefined && requestedDocumentId !== activeDocumentId) {
    return invalidProjectHistoryRequest(
      request,
      'History read request does not match the active project document',
    );
  }
  return projectHistory.read(validation.value) as ProjectHistoryReadResponse;
});

// Read-only entry summaries for the Undo History panel (spec 106). Like the
// read channel it requires no participant-sender ownership and must never
// mutate history, document state, or revisions.
ipcRegistration.handle(PROJECT_HISTORY_ENTRIES_CHANNEL, async (_event, request: unknown) => {
  const validation = validateProjectHistoryReadRequest(request);
  if (!validation.valid) return invalidProjectHistoryRequest(request, validation.reason);
  const requestedDocumentId = validation.value?.documentId;
  const activeDocumentId = getCurrentProjectSessionDocumentId();
  if (requestedDocumentId !== undefined && requestedDocumentId !== activeDocumentId) {
    return invalidProjectHistoryRequest(
      request,
      'History entries request does not match the active project document',
    );
  }
  return projectHistory.readEntries(validation.value) as ProjectHistoryEntriesResponse;
});

ipcRegistration.handle(
  PROJECT_HISTORY_REGISTER_PARTICIPANT_CHANNEL,
  async (event, request: unknown) => {
    const validation = validateRegisterHistoryParticipantRequest(request);
    if (!validation.valid) return { ok: false, reason: validation.reason };
    const req = validation.value;
    const currentSender = historyParticipantSenders.get(req.contextId);
    const currentSenderId = (currentSender as { id?: number })?.id;
    const eventSenderId = (event.sender as { id?: number })?.id;
    if (
      currentSender !== undefined &&
      currentSender !== event.sender &&
      (currentSenderId === undefined || currentSenderId !== eventSenderId)
    ) {
      return { ok: false, reason: 'History participant context is owned by another window' };
    }
    const response = projectHistory.registerParticipant(req);
    if (!response.ok) return response;
    historyParticipantSenders.set(req.contextId, event.sender);
    trackHistorySender(event.sender);
    return response;
  },
);

ipcRegistration.handle(
  PROJECT_HISTORY_UNREGISTER_PARTICIPANT_CHANNEL,
  async (event, request: unknown): Promise<ProjectHistoryControlResponse> => {
    const validation = validateUnregisterHistoryParticipantRequest(request);
    if (!validation.valid) return { ok: false, reason: validation.reason };
    const req = validation.value;
    const currentSender = historyParticipantSenders.get(req.contextId);
    const currentSenderId = (currentSender as { id?: number })?.id;
    const eventSenderId = (event.sender as { id?: number })?.id;
    if (
      currentSender !== undefined &&
      currentSender !== event.sender &&
      (currentSenderId === undefined || currentSenderId !== eventSenderId)
    ) {
      return { ok: false, reason: 'History participant context is owned by another window' };
    }
    projectHistory.unregisterParticipant(req);
    historyParticipantSenders.delete(req.contextId);
    return { ok: true };
  },
);

ipcRegistration.handle(
  PROJECT_HISTORY_BOUNDARY_ACK_CHANNEL,
  async (event, request: unknown): Promise<ProjectHistoryControlResponse> => {
    const validation = validatePrepareHistoryBoundaryAck(request);
    if (!validation.valid) return { ok: false, reason: validation.reason };
    const req = validation.value;
    const currentSender = historyParticipantSenders.get(req.contextId);
    const currentSenderId = (currentSender as { id?: number })?.id;
    const eventSenderId = (event.sender as { id?: number })?.id;
    if (
      currentSender !== event.sender &&
      (currentSenderId === undefined || currentSenderId !== eventSenderId)
    ) {
      return { ok: false, reason: 'Unknown or foreign history participant context' };
    }
    return projectHistory.acknowledgeBoundary(req);
  },
);

ipcRegistration.handle(
  PROJECT_HISTORY_CANCEL_OVERSIZE_CHANNEL,
  async (event, request: unknown): Promise<ProjectHistoryControlResponse> => {
    void event;
    const validation = validateCancelOversizeProposalRequest(request);
    if (!validation.valid) return { ok: false, reason: validation.reason };
    return projectHistory.cancelOversizeProposal(validation.value);
  },
);

// Spec 092: visible-only effective-value readback for open BlueX7 editors.
// Fails closed for stale sessions, stopped playback, and missing owners;
// never mutates canonical project state.
ipcRegistration.handle('blue-x7-effective-values', async (_event, request: unknown) => {
  if (!isBlueX7EffectiveValuesRequest(request)) {
    return { ok: false, reason: 'channel-unavailable' } as const;
  }
  return requestBlueX7EffectiveValues(
    createBlueX7RuntimeEnvironment(getBlueX7EngineSyncDeps(request.performanceKind)),
    request as BlueX7EffectiveValuesRequest,
  );
});

ipcRegistration.handle('get-audio-file-metadata', (_event, file: unknown, owner?: unknown) =>
  audioFiles.metadata(file, owner),
);
ipcRegistration.handle(
  'read-audio-file-bytes',
  (_event, file: unknown, owner?: unknown, expectedIdentity?: unknown) =>
    audioFiles.readScoreBytes(file, owner, expectedIdentity),
);
ipcRegistration.handle('read-authorized-audio-file-bytes', (_event, file: unknown) =>
  audioFiles.readPlayerBytes(file),
);

ipcRegistration.handle('open-audio-file', async (): Promise<string | null> => {
  if (!mainWindow) return null;
  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Open Audio File',
    defaultPath: getConfiguredWorkDirectory(),
    properties: ['openFile'],
    filters: [
      {
        name: 'Audio Files',
        extensions: [...AUDIO_FILE_PLAYER_EXTENSIONS],
      },
      { name: 'All Files', extensions: ['*'] },
    ],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const filePath = result.filePaths[0];
  return filePath && audioFiles.authorizeSelectedFile(filePath) ? filePath : null;
});

ipcRegistration.handle('authorize-audio-file', (event, file: unknown) =>
  audioFiles.authorizeListedFile(event.sender, file),
);
ipcRegistration.handle('get-audio-file-stat', (_event, file: unknown) =>
  audioFiles.playerStat(file),
);

ipcRegistration.handle(
  'get-score-object-editor-document',
  (_event, request: ScoreObjectEditorRequest): ScoreObjectEditorDocumentSnapshot | null => {
    if (!getCurrentData()) return null;
    const doc = createScoreObjectEditorDocument(getCurrentData(), request);
    if (!doc) return null;

    const context = getScoreObjectFileResolutionContext(getCurrentData());

    if (doc.editor.kind === 'audioFile') {
      doc.editor.metadata = inspectAudioFileMetadata(doc.editor.filePath, context);
    } else if (doc.editor.kind === 'frozenSoundObject') {
      const inspection = inspectFrozenArtifact(doc.editor.frozenWaveFileName, context);
      doc.editor.artifactStatus = inspection.artifactStatus;
      doc.editor.canSaveCopy = inspection.canSaveCopy;
      if (inspection.message) {
        doc.editor.message = inspection.message;
      }
    }

    return doc;
  },
);

ipcRegistration.handle(
  'select-score-object-audio-file',
  async (event, request?: { currentPath?: string }): Promise<AudioFileSelectionResult> => {
    const owner = BrowserWindow.fromWebContents(event.sender);
    if (!owner || owner.isDestroyed()) {
      return {
        status: 'error',
        code: 'no-project',
        message: 'No active owner window.',
      };
    }

    if (!getCurrentData()) {
      return {
        status: 'error',
        code: 'no-project',
        message: 'No project open.',
      };
    }

    const projectProps = getCurrentData().getProjectProperties();
    const context = getScoreObjectFileResolutionContext(getCurrentData());

    return selectScoreObjectAudioFile(
      {
        currentPath: request?.currentPath,
        context,
        projectProps: {
          copyToMediaFileOnImport: projectProps.copyToMediaFileOnImport,
          mediaFolder: projectProps.mediaFolder,
        },
      },
      {
        showOpenDialog: async (defaultPath) => {
          const result = await dialog.showOpenDialog(owner, {
            title: 'Select Audio File',
            defaultPath,
            properties: ['openFile'],
            filters: [
              {
                name: 'Audio Files (*.wav, *.aif, *.aiff, *.aifc)',
                extensions: ['wav', 'aif', 'aiff', 'aifc', 'WAV', 'AIF', 'AIFF', 'AIFC'],
              },
              { name: 'All Files (*.*)', extensions: ['*'] },
            ],
          });
          return result.canceled || result.filePaths.length === 0 ? null : result.filePaths[0]!;
        },
      },
    );
  },
);

ipcRegistration.handle(
  'save-frozen-sound-object-copy',
  async (
    event,
    request: { frozenWaveFileName: string },
  ): Promise<FrozenSoundObjectSaveCopyResult> => {
    const owner = BrowserWindow.fromWebContents(event.sender);
    if (!owner || owner.isDestroyed()) {
      return {
        status: 'error',
        code: 'no-project',
        message: 'No active owner window.',
      };
    }

    if (!getCurrentData() || !getCurrentFilePath()) {
      return {
        status: 'error',
        code: 'no-project',
        message: 'No saved project open.',
      };
    }

    const context = getScoreObjectFileResolutionContext(getCurrentData());

    return saveFrozenSoundObjectCopy(
      {
        frozenWaveFileName: request.frozenWaveFileName,
        context,
      },
      {
        showSaveDialog: async (defaultPath, defaultFileName) => {
          const result = await dialog.showSaveDialog(owner, {
            title: 'Save Copy of Frozen Audio',
            defaultPath:
              defaultPath && defaultFileName
                ? path.join(defaultPath, defaultFileName)
                : defaultPath,
            filters: [
              { name: 'Audio Files (*.wav, *.aif, *.aiff)', extensions: ['wav', 'aif', 'aiff'] },
              { name: 'All Files (*.*)', extensions: ['*'] },
            ],
          });
          return result.canceled || !result.filePath ? null : result.filePath;
        },
        confirmOverwrite: async (fileName) => {
          const res = await showNativeConfirmation(owner, {
            id: 'overwrite-frozen-audio',
            type: 'question',
            title: 'Overwrite File?',
            message: `File already exists: ${fileName}\n\nDo you want to overwrite it?`,
            actions: [
              { id: 'overwrite', label: 'Overwrite', role: 'destructive' },
              { id: 'cancel', label: 'Cancel', role: 'cancel' },
            ],
            defaultActionId: 'cancel',
            cancelActionId: 'cancel',
          });
          return res.actionId === 'overwrite' && res.outcome === 'selected';
        },
      },
    );
  },
);

ipcRegistration.handle('get-named-chain-names', (): string[] => {
  if (!getCurrentData()) return [];
  return getCurrentData().getNoteProcessorChainMap().getChainNames();
});

ipcRegistration.handle(
  'get-named-chain',
  (_event, name: string): NoteProcessorChainSnapshot | null => {
    if (!getCurrentData()) return null;
    const chain = getCurrentData().getNoteProcessorChainMap().getNoteProcessorChain(name);
    if (!chain) return null;
    return createNoteProcessorChainSnapshot(chain);
  },
);

ipcRegistration.handle(
  'get-nested-poly-object-snapshot',
  (_event, location: ScoreObjectLocationRef): PolyObjectLayerGroupSnapshot | null => {
    if (!getCurrentData()) return null;
    return createNestedPolyObjectSnapshot(getCurrentData(), location);
  },
);

async function runScoreObjectTestRequest(
  request: ScoreObjectEditorRequest,
): Promise<ScoreObjectTestResult> {
  if (request.libraryEditorSessionId) {
    try {
      const source = getCurrentData();
      if (!source) return { ok: false, output: '', error: 'No project loaded.' };
      const sessionId = getCurrentProjectSessionId();
      const preview = prepareLibraryScorePreview(source, request.libraryEditorSessionId);
      const javaRuntimeClient = await runProjectOnLoad(preview.data, true);
      if (source !== getCurrentData() || sessionId !== getCurrentProjectSessionId()) {
        return { ok: false, output: '', error: 'The project changed while preparing the preview.' };
      }
      return await testScoreObject(
        preview.data,
        { target: preview.target },
        {
          ensureJavaScriptEngine,
          javaScriptSession,
          javaRuntimeClient,
        },
      );
    } catch (error) {
      return {
        ok: false,
        output: '',
        error: error instanceof Error ? error.message : String(error),
      };
    }
  }
  return runFencedScoreObjectTestRequest(request, {
    getProjectState: () => ({
      data: getCurrentData() ?? null,
      revision: getCurrentProjectRevision(),
      sessionId: getCurrentProjectSessionId(),
    }),
    prepareJavaRuntime: runProjectOnLoad,
    ensureJavaScriptEngine,
    javaScriptSession,
    testScoreObject,
  });
}

function prepareLibraryScorePreview(source: BlueData, sessionId: string) {
  const draft = unifiedLibraryService?.getSoundObjectDraftForPreview(sessionId);
  if (!draft) throw new Error('The library editor is unavailable.');
  if (draft.key.scope !== 'user' && draft.key.projectSessionId !== getCurrentProjectSessionId()) {
    throw new Error('The library editor belongs to a different project.');
  }
  return createLibraryScorePreview(source, draft.payloadXml);
}

for (const channel of [
  'test-score-object',
  'test-external-sound-object',
  'test-javascript-sound-object',
] as const) {
  ipcRegistration.handle(channel, (_event, request: ScoreObjectEditorRequest) =>
    runScoreObjectTestRequest(request),
  );
}

async function runPythonInstrumentTestRequest(
  request: PythonInstrumentTestRequest,
): Promise<PythonInstrumentTestResult> {
  let javaRuntimeClient: JavaRuntimeClient | null = null;

  try {
    if (getCurrentData()) {
      javaRuntimeClient = await runProjectOnLoad(getCurrentData());
    }
  } catch (error) {
    return {
      ok: false,
      output: '',
      error: error instanceof Error ? error.message : String(error),
    };
  }

  return testPythonInstrument(request, {
    javaRuntimeClient,
  });
}

ipcRegistration.handle('test-python-instrument', (_event, request: PythonInstrumentTestRequest) =>
  runPythonInstrumentTestRequest(request),
);

ipcRegistration.handle(
  REPL_CONSOLE_OPEN_CHANNEL,
  async (_event, request: ReplConsoleOpenRequest): Promise<ReplConsoleOpenResult> => {
    if (!isReplConsoleLanguage(request?.language)) {
      return createReplOpenResult('javascript', 'error', 'Invalid console language.');
    }
    return openReplConsole(request.language);
  },
);

ipcRegistration.handle(
  REPL_CONSOLE_EVALUATE_CHANNEL,
  async (_event, request: ReplConsoleEvaluateRequest): Promise<ReplConsoleEvaluateResult> =>
    evaluateReplConsole(request),
);

ipcRegistration.handle(
  REPL_CONSOLE_REINITIALIZE_CHANNEL,
  async (_event, request: ReplConsoleReinitializeRequest): Promise<ReplConsoleReinitializeResult> =>
    reinitializeReplConsole(request),
);

ipcRegistration.handle(
  REPL_CONSOLE_CLOSE_CHANNEL,
  (_event, _request: ReplConsoleCloseRequest): ReplConsoleCloseResult => ({ ok: true }),
);

ipcRegistration.handle(
  JAVASCRIPT_RUNTIME_REINITIALIZE_CHANNEL,
  async (): Promise<ScriptRuntimeReinitializeResult> => reinitializeJavaScriptRuntime(),
);

ipcRegistration.handle('java-runtime:reinitialize', async () => {
  if (!getCurrentData()) {
    return { ok: false, error: 'No project loaded.' };
  }

  if (!getCurrentData().usesJavaRuntime()) {
    return { ok: false, error: 'Active project does not use the Java runtime.' };
  }

  if (!javaRuntimeSessionManager) {
    return { ok: false, error: 'Java runtime manager is unavailable.' };
  }

  try {
    const javaRuntimeClient = await javaRuntimeSessionManager.reinitializeClojure(
      getCurrentData(),
      getCurrentProjectSessionId(),
      getCurrentFilePath(),
    );
    await getCurrentData().processOnLoadAsync(javaScriptSession ?? undefined, javaRuntimeClient);
    lastProjectOnLoadState = getProjectOnLoadState(getCurrentData(), javaRuntimeClient);
    return { ok: true };
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : String(error) };
  }
});

ipcRegistration.handle('java-runtime:reinitialize-jython', async () => reinitializeJythonRuntime());

ipcRegistration.handle(
  'send-bsb-realtime-control-update',
  (_event, update: BsbRealtimeControlUpdate) => {
    if (!getCurrentData() || !isBsbRealtimeControlUpdate(update)) {
      return;
    }

    const gestureId = (update as unknown as { gestureId?: string }).gestureId;
    void syncBsbRealtimeControlUpdate(
      getCurrentData(),
      update,
      getCurrentProjectSessionId(),
      (entries) => syncActiveRuntimeChannels(entries, gestureId),
    ).catch((error) => {
      console.error('[main] Failed to sync realtime BSB control update:', error);
    });
  },
);

const mixerGainPreviewAdapter = new MixerGainPreviewAdapter({
  getCurrentDocumentId: () => getCurrentProjectSessionDocumentId() || null,
  getCurrentRevision: () => getCurrentProjectRevision(),
  getChannel: (channelId) => getProjectMixerChannelBySnapshotId(channelId),
  getChannelOwnerKey: (channel) =>
    getMixerChannelSnapshotId(channel as import('@blue/data').Channel),
  getCurrentSessionId: getCurrentProjectSessionId,
  getSendAmount: (channelId, entryId) => {
    const channel = getProjectMixerChannelBySnapshotId(channelId);
    if (!channel || getMixerChannelSnapshotId(channel) !== channelId) return undefined;
    for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
      if (!(entry instanceof Send) || getKnownMixerEntrySnapshotId(entry) !== entryId) continue;
      return {
        amount: entry.getLevel(),
        automated: entry.getLevelParameter().isAutomationEnabled(),
      };
    }
    return undefined;
  },
  previewChannelValue: (args) => projectRuntimeReconciliation.previewChannelValue(args),
  drainPreviews: (gestureId) => projectRuntimeReconciliation.drainPreviews(gestureId),
  getActivePerformanceGenerations: () => [
    timelinePerformanceGeneration,
    blueLivePerformanceGeneration,
  ],
});

const mixerPreviewSenders = new WeakSet<Electron.WebContents>();
function trackMixerPreviewSender(sender: Electron.WebContents): void {
  if (sender.isDestroyed() || mixerPreviewSenders.has(sender)) return;
  mixerPreviewSenders.add(sender);
  const senderId = sender.id;
  sender.once('destroyed', () => mixerGainPreviewAdapter.onSenderDestroyed(senderId));
}

ipcRegistration.handle('send-mixer-realtime-level-update', async (event, update: unknown) => {
  trackMixerPreviewSender(event.sender);
  return mixerGainPreviewAdapter.handleUpdate(event.sender.id, update);
});

ipcRegistration.handle('send-mixer-realtime-pan-update', async (event, update: unknown) => {
  trackMixerPreviewSender(event.sender);
  return mixerGainPreviewAdapter.handlePanUpdate(event.sender.id, update);
});

ipcRegistration.handle('send-mixer-realtime-send-update', async (event, update: unknown) => {
  const window = BrowserWindow.fromWebContents(event.sender);
  if (!window || window.isDestroyed() || event.senderFrame !== event.sender.mainFrame) {
    return { status: 'rejected', reason: 'Sender is unavailable' };
  }
  trackMixerPreviewSender(event.sender);
  return mixerGainPreviewAdapter.handleSendUpdate(event.sender.id, update);
});

ipcRegistration.handle(
  'send-effect-realtime-update',
  async (_event, update: import('../shared/project-editor').EffectRealtimeUpdate) => {
    if (!getCurrentData() || !update.bsbWidgetValues) {
      return;
    }

    const effectEntry = getProjectEffectEntryByRequest({
      ownerType: 'project',
      effectId: update.entryId,
      projectRef: { channelId: update.channelId, chain: update.chain, entryId: update.entryId },
    });
    if (!effectEntry) return;

    const bridged = engineBridge;
    if (bridged?.hasLiveMixerRevision()) {
      const parameters = effectEntry.entry.getParameters();
      const values = Object.entries(update.bsbWidgetValues).flatMap(([name, value]) => {
        const matches = parameters.filter(
          (parameter) => parameter.getName() === name && !parameter.isAutomationEnabled(),
        );
        return matches.length === 1 ? [{ parameterId: matches[0]!.getUniqueId(), value }] : [];
      });
      const documentId = projectSession.read().documentId;
      await bridged.writeLiveMixerEffectValues(effectEntry.entry, values, () => {
        const latest = projectSession.read();
        return (
          latest.documentId === documentId &&
          Boolean(
            latest.data &&
            findMixerEffect(latest.data, effectEntry.effectId)?.entry === effectEntry.entry,
          )
        );
      });
      return;
    }

    const gestureId = (update as unknown as { gestureId?: string }).gestureId;
    const params = effectEntry.entry.getParameters();
    const entries: { channel: string; value: number }[] = [];
    for (const [objectName, value] of Object.entries(update.bsbWidgetValues)) {
      const param = params.find((p) => p.getName() === objectName);
      const varName = param?.getCompilationVarName();
      if (varName) {
        entries.push({ channel: varName, value });
      }
    }
    if (entries.length > 0) {
      void projectRuntimeReconciliation.previewChannelValues({
        entries,
        gestureId,
      });
    }
  },
);

ipcRegistration.handle('update-project-document', async (_event, patch) => {
  if (!getCurrentData()) {
    throw new Error('No project loaded');
  }

  if (!patch || isEmptyProjectDocumentPatch(patch)) {
    throw new Error('Empty project document patch');
  }

  await commitProjectDocumentPatchBatch([patch], { label: 'Update Project' });
  return getCurrentProjectDocument();
});

// ─── App Lifecycle ───

// ─── Render/Freeze IPC Handlers ───

ipcRegistration.handle('render-to-disk', (_event, request: unknown) => {
  if (!isRenderToDiskRequest(request)) {
    return {
      ok: false,
      operationId: '',
      cancelled: false,
      outputPath: null,
      error: 'Invalid render-to-disk request.',
    } satisfies RenderOperationResult;
  }
  return handleRenderToDisk(request.action, request.operationId);
});

ipcRegistration.handle('freeze-score-objects', (_event, request: unknown) => {
  if (!isFreezeScoreObjectsRequest(request)) {
    return {
      ok: false,
      operationId: '',
      cancelled: false,
      frozenCount: 0,
      unfrozenCount: 0,
      deletedFiles: [],
      rejectedTargets: [],
      error: 'Invalid freeze request.',
      project: null,
    } satisfies FreezeOperationResult;
  }
  return handleFreezeScoreObjects(request);
});

ipcRegistration.handle('cancel-render-operation', (_event, request: unknown) => {
  if (!isCancelRenderOperationRequest(request)) return false;
  return handleCancelRenderOperation(request);
});

function registerDomainIpc(): void {
  unregisterDomainIpc = registerMainProcessDomainIpc({
    ipcMain: electronIpcMain,
    handlers: collectedIpcHandlers,
    listeners: collectedIpcListeners,
  });
}

function unregisterDomainIpcStage(): void {
  unregisterDomainIpc?.();
  unregisterDomainIpc = null;
}

function handleBrowserWindowCreated(_event: Electron.Event, window: BrowserWindow): void {
  applyWindowMenuBarVisibility(window);
  const applyCurrentZoom = (): void => {
    appZoomController.applyToWindow(window);
  };
  applyCurrentZoom();
  window.webContents.on('did-start-navigation', applyCurrentZoom);
  window.webContents.on('did-navigate', applyCurrentZoom);
}

async function rollbackApplicationShellStage(): Promise<void> {
  app.removeListener('browser-window-created', handleBrowserWindowCreated);

  await midiInputCoordinator?.requestShutdown();
  midiInputCoordinator?.disposeIpcHandlers();
  midiInputCoordinator = null;

  if (blueLiveSession) {
    projectRuntimeReconciliation.stopPerformance('blueLive');
    blueLiveGatePublisher.reset('blueLive');
    await blueLiveSession.stop();
  }
  blueLiveSession = null;
  blueLiveTriggerController = null;

  projectRuntimeReconciliation.stopPerformance('timeline');
  timelineGatePublisher.reset('timeline');
  await engineBridge?.dispose();
  engineBridge = null;
  engineRuntimeService = null;

  trackEditorRuntimeStatusCoordinator?.dispose();
  trackEditorRuntimeStatusCoordinator = null;

  await javaRuntimeSessionManager?.dispose();
  javaRuntimeSessionManager = null;
  disposeJavaScriptSession();

  clearOrFlushTimelineOutputBatch?.(true);
  clearOrFlushBlueLiveOutputBatch?.(true);
  clearOrFlushTimelineOutputBatch = null;
  clearOrFlushBlueLiveOutputBatch = null;

  for (const window of BrowserWindow.getAllWindows().slice().reverse()) {
    if (!window.isDestroyed()) window.destroy();
  }
  mainWindow = null;
}

async function startApplicationShellStage(): Promise<void> {
  try {
    if (process.platform === 'darwin' && app.dock) {
      const dockIcon = getAppIcon();
      if (dockIcon) {
        app.dock.setIcon(dockIcon);
      }
    }

    // Install window defaults, including SPEC 061 zoom, before the first BrowserWindow.
    appZoomController.initialize();
    app.on('browser-window-created', handleBrowserWindowCreated);

    const initialSettings = loadProgramSettings();
    currentFollowPlaybackEnabled = initialSettings.playback.followPlayback;
    currentSavedFollowPlayback = initialSettings.playback.followPlayback;
    currentFollowPlaybackOnStartEnabled = initialSettings.playback.followPlaybackOnStart;
    currentPlaybackFps = initialSettings.playback.playbackFps;

    createWindow();
  } catch (error) {
    try {
      await rollbackApplicationShellStage();
    } catch (cleanupError) {
      console.error('[startup] Failed to clean up the partial application shell:', cleanupError);
    }
    throw error;
  }
}

async function rollbackUnifiedLibraryStage(): Promise<void> {
  unregisterUnifiedLibraryIpc?.();
  unregisterUnifiedLibraryIpc = null;
  const service = unifiedLibraryService;
  unifiedLibraryService = null;
  await service?.stop();
}

async function startUnifiedLibraryStage(): Promise<void> {
  try {
    unifiedLibraryService = new UnifiedLibraryService(
      path.join(app.getPath('userData'), 'blue_libraries.sqlite'),
      undefined,
      new UnifiedLibraryProjectAdapter((options) => {
        const data = getCurrentData();
        if (!data) return null;
        const initialDocId = getCurrentProjectSessionDocumentId();
        const initialSessionId = getCurrentProjectSessionId();
        const initialRevision = getCurrentProjectRevision();
        if (!options?.mutable) {
          return {
            data,
            sessionId: initialSessionId,
            revision: initialRevision,
          };
        }
        const candidate = forkProjectGraph(data, new Set(options.rootFields));
        const project = projectSession.read();
        return {
          data: candidate,
          sessionId: initialSessionId,
          revision: initialRevision,
          relocateClipMedia: options.rootFields.includes('clips')
            ? (item) =>
                visitClipItemMedia(item, (file, setPath) =>
                  setPath(
                    relocateClipMediaPath(file, project.filePath, clipMediaBasePath(project)),
                  ),
                )
            : undefined,
          commit: async (label, clipsOnly) => {
            if (
              getCurrentProjectSessionDocumentId() !== initialDocId ||
              getCurrentProjectSessionId() !== initialSessionId ||
              getCurrentProjectRevision() !== initialRevision
            ) {
              throw new Error(
                'The project changed before the library mutation could be committed.',
              );
            }
            const receipt = await projectHistory.commitPreparedStructuralMutation({
              label: label ?? 'Library Transfer',
              candidate,
              rootFields: options.rootFields,
              expectedDocumentId: initialDocId,
              expectedSessionId: initialSessionId,
              expectedRevision: initialRevision,
              clipsOnly,
            });
            const error = receipt.oversizeProposal?.explanation ?? receipt.error;
            if (error) throw new Error(error);
            return receipt.revision;
          },
        };
      }),
      {
        legacyConfigurationDirectory: path.join(app.getPath('home'), '.blue'),
        migrationStatePath: path.join(app.getPath('userData'), 'blue-libraries-state.json'),
        settleProjectEdits: () => projectHistory.settleBoundary('save'),
      },
    );
    unregisterUnifiedLibraryIpc = registerUnifiedLibraryIpc({
      ipcMain: electronIpcMain,
      service: unifiedLibraryService,
      getWindows: () => BrowserWindow.getAllWindows(),
      getWorkDirectory: getConfiguredWorkDirectory,
    });
    await unifiedLibraryService.start();
  } catch (error) {
    try {
      await rollbackUnifiedLibraryStage();
    } catch (cleanupError) {
      console.error('[startup] Failed to clean up the partial unified library:', cleanupError);
    }
    throw error;
  }
}

async function rollbackBlueShareStage(): Promise<void> {
  unregisterBlueShareIpc?.();
  unregisterBlueShareIpc = null;
  const service = blueShareService;
  blueShareService = null;
  service?.destroy();
}

async function startBlueShareStage(): Promise<void> {
  try {
    blueShareService = new BlueShareService({
      rememberedSession: new RememberedSessionStore({
        filePath: path.join(app.getPath('userData'), 'blueshare-session.enc'),
        origin: DEFAULT_BLUESHARE_ORIGIN,
        encryption: safeStorage,
      }),
      libraryService: unifiedLibraryService ?? undefined,
    });
    unregisterBlueShareIpc = registerBlueShareIpc({
      ipcMain: electronIpcMain,
      service: blueShareService,
      getWindows: () => BrowserWindow.getAllWindows(),
    });
  } catch (error) {
    try {
      await rollbackBlueShareStage();
    } catch (cleanupError) {
      console.error('[startup] Failed to clean up BlueShare stage:', cleanupError);
    }
    throw error;
  }
}

async function rollbackCodeRepositoryStage(): Promise<void> {
  unregisterCodeRepositoryIpc?.();
  unregisterCodeRepositoryIpc = null;
  const service = codeRepositoryService;
  codeRepositoryService = null;
  await service?.stop();
}

async function startCodeRepositoryStage(): Promise<void> {
  try {
    codeRepositoryService = new CodeRepositoryService(
      path.join(app.getPath('userData'), 'blue_code_repository.sqlite'),
      {
        legacyConfigurationDirectory: path.join(app.getPath('home'), '.blue'),
        migrationStatePath: path.join(app.getPath('userData'), 'blue-code-repository-state.json'),
      },
    );
    unregisterCodeRepositoryIpc = registerCodeRepositoryIpc({
      ipcMain: electronIpcMain,
      service: codeRepositoryService,
      getWindows: () => BrowserWindow.getAllWindows(),
      getWorkDirectory: getConfiguredWorkDirectory,
    });
    await codeRepositoryService.start();
  } catch (error) {
    try {
      await rollbackCodeRepositoryStage();
    } catch (cleanupError) {
      console.error('[startup] Failed to clean up the partial code repository:', cleanupError);
    }
    throw error;
  }
}

async function rollbackOscStage(): Promise<void> {
  const service = oscControlService;
  oscControlService = null;
  await service?.shutdown();
}

function handleAppActivate(): void {
  if (isQuitting) return;
  if (BrowserWindow.getAllWindows().length === 0) {
    createWindow();
  }
}

function registerWindowHooksStage(): void {
  app.on('activate', handleAppActivate);
}

function rollbackWindowHooksStage(): void {
  app.removeListener('activate', handleAppActivate);
}

const preReadyStartupLifecycle = createStartupLifecycle([
  {
    name: 'domain IPC registrars',
    start: registerDomainIpc,
    rollback: unregisterDomainIpcStage,
  },
  {
    name: 'blue audio scheme',
    start: registerBlueAudioScheme,
    irreversible: true,
  },
]);
const preReadyStartupPromise = preReadyStartupLifecycle.start();
const applicationReadyPromise = Promise.all([app.whenReady(), preReadyStartupPromise]);

applicationReadyPromise.then(async () => {
  const readyStartupLifecycle = createStartupLifecycle([
    {
      name: 'protocol and verification',
      irreversible: true,
      start: async () => {
        registerBlueAudioProtocolHandler(audioFiles);
        setExternalCommandExecutor(
          createMainExternalExecutor(() =>
            getCurrentFilePath() ? path.dirname(getCurrentFilePath()) : null,
          ),
        );

        if (process.env.BLUE_VERIFY_MODE === 'packaged-project') {
          await runPackagedProjectVerificationAndExit();
        }
        if (process.env.BLUE_VERIFY_MODE === 'packaged-engine-mismatch') {
          await runPackagedEngineMismatchVerificationAndExit();
        }
      },
    },
    {
      name: 'workbench IPC',
      start: initWorkbenchWindowHost,
      rollback: disposeWorkbenchWindowHost,
    },
    {
      name: 'stale engine sweep',
      irreversible: true,
      start: async () => {
        try {
          const report = await sweepStaleBlueEngineProcesses();
          if (
            report.inspected > 0 ||
            report.removed > 0 ||
            report.terminated > 0 ||
            report.retained > 0
          ) {
            console.log(
              `[main] Blue engine startup sweep: inspected=${report.inspected}, removed=${report.removed}, terminated=${report.terminated}, kept=${report.kept}, retained=${report.retained}`,
            );
          }
        } catch (error: unknown) {
          console.warn(
            `[main] Blue engine startup sweep failed: ${error instanceof Error ? error.message : String(error)}`,
          );
        }
      },
    },
    {
      name: 'code repository',
      start: startCodeRepositoryStage,
      rollback: rollbackCodeRepositoryStage,
    },
    {
      name: 'unified library',
      start: startUnifiedLibraryStage,
      rollback: rollbackUnifiedLibraryStage,
    },
    {
      name: 'blue share',
      start: startBlueShareStage,
      rollback: rollbackBlueShareStage,
    },
    {
      name: 'application shell',
      start: startApplicationShellStage,
      rollback: rollbackApplicationShellStage,
    },
    {
      name: 'OSC control',
      start: initializeOscControlService,
      rollback: rollbackOscStage,
    },
    {
      name: 'MCP server',
      start: initializeMcpServerService,
      rollback: rollbackMcpStage,
    },
    {
      name: 'window hooks',
      start: registerWindowHooksStage,
      rollback: rollbackWindowHooksStage,
    },
  ]);

  try {
    await readyStartupLifecycle.start();
  } catch (error) {
    await preReadyStartupLifecycle.rollbackFailedStartup();
    throw error;
  }
});

// Intercept Cmd+Q and window close buttons
app.on('will-quit', () => {
  unregisterUnifiedLibraryIpc?.();
  unregisterUnifiedLibraryIpc = null;
  unregisterBlueShareIpc?.();
  unregisterBlueShareIpc = null;
});

app.on('before-quit', (event: Electron.Event) => {
  if (!isQuitting) {
    event.preventDefault();
    requestQuit();
  }
});

app.on('window-all-closed', () => {
  if (!isQuitting) {
    void requestQuit();
  }
});

process.once('SIGINT', () => {
  void doQuit('signal').catch((error: unknown) => {
    console.error('[main] Signal shutdown failed:', error);
    app.exit(1);
  });
});

process.once('SIGTERM', () => {
  void doQuit('signal').catch((error: unknown) => {
    console.error('[main] Signal shutdown failed:', error);
    app.exit(1);
  });
});
