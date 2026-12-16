import type {
  ProjectAudioAuditionRequest,
  ProjectAudioMachineApplyRequest,
  ProjectAudioRequestResult,
} from '../../shared/project-performance';
import type {
  LiveOrchestraApplyRequest,
  LiveOrchestraApplyResult,
  LiveOrchestraStatusSnapshot,
} from '../../shared/live-orchestra';
import type {
  RuntimeScoreControlRequest,
  RuntimeScoreControlResult,
  RuntimeScorePlaybackStatus,
} from '../../shared/runtime-score-playback';
import type {
  ClipEligibilityRequest,
  ClipEligibilityResult,
  ClipPlaybackRequest,
  ClipPlaybackResult,
  ClipPlaybackStatus,
  SharedPlaybackIntent,
  SharedPlaybackStatus,
} from '../../shared/clip-playback';
import type { AudioFileMetadata } from '@blue/data';
import type { ProjectAudioOwner } from '../../shared/audio-player-formats';
export {};

import type {
  EffectEditorPatchRequest,
  EffectEditorRequest,
  EffectEditorSnapshot,
  TrackInstrumentEditorPatchRequest,
  TrackInstrumentEditorPatchResult,
  TrackInstrumentEditorRequest,
  TrackInstrumentEditorSnapshot,
  BsbRealtimeControlUpdate,
  MixerRealtimeLevelResult,
  MixerRealtimeLevelUpdate,
  MixerRealtimePanResult,
  MixerRealtimePanUpdate,
  EffectRealtimeUpdate,
  BlueLiveNoteTriggerRequest,
  BlueLiveNoteTriggerResult,
  PolyObjectLayerGroupSnapshot,
  ProjectDocumentCommitReceipt,
  ProjectDocumentPatch,
  ProjectEditorSnapshot,
  ClipPlacementPreviewRequest,
  ClipPlacementPreviewResponse,
  ProjectLoadedPayload,
  PlaybackClockSnapshot,
  NoteProcessorChainSnapshot,
  ScoreObjectEditorRequest,
  ScoreObjectEditorDocumentSnapshot,
  ScoreObjectEditorTargetSnapshot,
  ScoreObjectTestResult,
  ScoreObjectLocationRef,
  AudioFileSelectionResult,
  FrozenSoundObjectSaveCopyResult,
} from '../../shared/project-editor';
import type {
  ScoreObjectExportResult,
  ScoreObjectImportResult,
} from '../../shared/score-object-file';
import type {
  BlueX7EffectiveValuesRequest,
  BlueX7EffectiveValuesResult,
} from '../../shared/project-editor/contract';
import type { TrackInstrumentRuntimeStatus } from '../../shared/track-instrument-editor-contract';
import type { ProjectDocumentUpdatedEvent } from '../../shared/workbench-window-contract';
import type {
  ReplConsoleCloseRequest,
  ReplConsoleCloseResult,
  ReplConsoleEvaluateRequest,
  ReplConsoleEvaluateResult,
  ReplConsoleOpenRequest,
  ReplConsoleOpenResult,
  ReplConsoleReinitializeRequest,
  ReplConsoleReinitializeResult,
} from '../../shared/repl-console';
import type {
  MissingAudioAssetsChooseRequest,
  MissingAudioAssetsDismissRequest,
  MissingAudioAssetsResolveRequest,
  MissingAudioAssetsResolveResult,
} from '../../shared/missing-audio-assets';
import type {
  RenderToDiskRequest,
  FreezeScoreObjectsRequest,
  CancelRenderOperationRequest,
  RenderOperationResult,
  RenderOperationStatus,
  FreezeItemStatus,
  FreezeOperationResult,
} from '../../shared/render-freeze-contract';
import type { NativeMenuCommand } from '../../shared/workbench-menu';
import type { ScriptRuntimeReinitializeResult } from '../../shared/script-runtime';
import type { SoundFontInfo } from '../../shared/soundfont-viewer';
import type {
  MidiImportCommitResult,
  MidiImportSettings,
  MidiImportStartResult,
} from '../../shared/midi-import';
import type { AppMetadata } from '../../shared/app-metadata';
import type {
  ProjectHistoryCommitRequest,
  ProjectHistoryUndoRequest,
  ProjectHistoryRedoRequest,
  ProjectHistoryReadRequest,
  ProjectHistoryResponse,
  ProjectHistoryReadResponse,
  ProjectHistoryEntriesResponse,
  ProjectHistoryControlResponse,
  RegisterHistoryParticipantRequest,
  RegisterHistoryParticipantResponse,
  UnregisterHistoryParticipantRequest,
  PrepareHistoryBoundaryEvent,
  PrepareHistoryBoundaryAck,
  ReleaseHistoryBoundaryEvent,
  CancelOversizeProposalRequest,
  ProjectRuntimeOutcomeEvent,
  FocusedHistoryAvailability,
  ProjectDocumentCommitMetadata,
} from '../../shared/project-history';
import type {
  NativeConfirmationRequest,
  NativeConfirmationResult,
} from '../../shared/confirmation-dialog';
import type { EngineOutputPayload } from '../../shared/io-provider';
import type { AudioLayoutDiagnostic } from '../../shared/audio-layout';
import type { EngineProbeRequest, EngineProbeResult } from '../../shared/engine-runtime';
import type { CsoundIoQueryRequest, CsoundIoQueryResult } from '../../shared/csound-runtime';
import type {
  DisplayWorkArea,
  WindowLayoutSettingsSnapshot,
  WindowLayoutUpdateRequest,
} from '../../shared/window-layout-settings';
import type {
  MidiInputCommandAck,
  MidiInputServiceCommand,
  MidiInputServiceInitialization,
  MidiInputServiceSnapshot,
} from '../../shared/midi-input';
import type { OscCommandEvent, OscServerRuntimeSnapshot } from '../../shared/osc-control';
import type {
  McpClientConfigTarget,
  McpCopyResult,
  McpRotateResult,
  McpServerStatus,
} from '../../shared/mcp-server';
import type {
  BrowseLibraryRequest,
  BeginLibraryDragRequest,
  BrowseLibraryResult,
  LibraryContextRequest,
  LibraryDragDescriptor,
  LibraryTransferPreview,
  LibraryTransferPreviewRequest,
  LibraryTransferSourceReference,
  LibraryContextSnapshot,
  LibraryChangedEvent,
  LibraryItemKey,
  LibraryItemPreview,
  LibraryInsertionPreview,
  LibraryInsertionRequest,
  LibraryResult,
  LibraryServiceSnapshot,
  SearchLibrariesRequest,
  SearchLibrariesResult,
  ProjectMutationReceipt,
  LibraryMutationReceipt,
  LibraryMutationPreview,
  PrepareLibraryMutationRequest,
  UserLibraryMutation,
  CutLibraryToClipboardRequest,
  CutLibraryToClipboardResult,
  LibraryInteractionClipboard,
  SharedLibraryClipboard,
  BsbCanvasClipboard,
  ScoreTimelineSoundObjectRequest,
  TrackInstrumentClipboardRequest,
  BlueLiveSoundObjectClipboardRequest,
  OpenLibraryEditorRequest,
  LibraryEditorPatchRequest,
  LibraryEditorConflictDecision,
  LibraryEditorSessionSnapshot,
  LibraryEditorSaveResult,
  LibraryDraftShutdownPreview,
  ProjectLibraryUsage,
  ProjectLibraryDeletePreview,
  ManualLibraryImportPreview,
  ManualLibraryImportExecutionRequest,
  ManualLibraryImportResult,
} from '../../shared/unified-library';
import type {
  CodeRepositoryChangedEvent,
  CodeRepositoryCommitDraftRequest,
  CodeRepositoryCreateGroupRequest,
  CodeRepositoryCreateSnippetRequest,
  CodeRepositoryDeleteNodeRequest,
  CodeRepositoryExportFileResult,
  CodeRepositoryImportFileRequest,
  CodeRepositoryImportResult,
  CodeRepositoryMoveNodeRequest,
  CodeRepositoryResult,
  CodeRepositorySnapshot,
  CodeRepositoryStatus,
  CodeRepositoryUpdateNodeRequest,
} from '../../shared/code-repository';

export type { EvaluateCodeRequest, EvaluateCodeResult } from '../../shared/project-performance';
import type { EvaluateCodeRequest, EvaluateCodeResult } from '../../shared/project-performance';

declare global {
  interface Window {
    blueAPI: {
      // Unified Libraries
      getLibraryServiceSnapshot: () => Promise<LibraryServiceSnapshot>;
      browseLibraries: (
        request: BrowseLibraryRequest,
      ) => Promise<LibraryResult<BrowseLibraryResult>>;
      searchLibraries: (
        request: SearchLibrariesRequest,
      ) => Promise<LibraryResult<SearchLibrariesResult>>;
      getLibraryItemPreview: (key: LibraryItemKey) => Promise<LibraryResult<LibraryItemPreview>>;
      beginLibraryDrag: (
        request: BeginLibraryDragRequest,
      ) => Promise<LibraryResult<LibraryDragDescriptor>>;
      cancelLibraryDrag: (dragSessionId: string) => Promise<void>;
      previewLibraryTransfer: (
        request: LibraryTransferPreviewRequest,
      ) => Promise<LibraryResult<LibraryTransferPreview>>;
      applyLibraryTransfer: (
        previewToken: string,
      ) => Promise<LibraryResult<ProjectMutationReceipt>>;
      setLibraryContext: (
        request: LibraryContextRequest,
      ) => Promise<LibraryResult<LibraryContextSnapshot>>;
      clearLibraryInsertionTarget: () => Promise<LibraryContextSnapshot>;
      previewLibraryInsertion: (
        request: LibraryInsertionRequest,
      ) => Promise<LibraryResult<LibraryInsertionPreview>>;
      applyLibraryInsertion: (
        previewToken: string,
      ) => Promise<LibraryResult<ProjectMutationReceipt>>;
      applyLibraryMutation: (
        request: UserLibraryMutation,
      ) => Promise<LibraryResult<LibraryMutationReceipt>>;
      prepareLibraryMutation: (
        request: PrepareLibraryMutationRequest,
      ) => Promise<LibraryResult<LibraryMutationPreview>>;
      cutLibraryToClipboard: (
        request: CutLibraryToClipboardRequest,
      ) => Promise<LibraryResult<CutLibraryToClipboardResult>>;
      setLibraryClipboard: (clipboard: SharedLibraryClipboard | null) => Promise<boolean>;
      setBsbClipboard: (clipboard: BsbCanvasClipboard | null) => Promise<boolean>;
      captureScoreSoundObjectClipboard: (
        request: ScoreTimelineSoundObjectRequest,
      ) => Promise<LibraryResult<LibraryInteractionClipboard>>;
      captureTrackInstrumentClipboard: (
        request: TrackInstrumentClipboardRequest,
      ) => Promise<LibraryResult<LibraryInteractionClipboard>>;
      captureBlueLiveSoundObjectClipboard: (
        request: BlueLiveSoundObjectClipboardRequest,
      ) => Promise<LibraryResult<LibraryInteractionClipboard>>;
      addScoreSoundObjectToProjectLibrary: (
        request: ScoreTimelineSoundObjectRequest,
      ) => Promise<LibraryResult<ProjectMutationReceipt>>;
      showNativeConfirmation: (
        request: NativeConfirmationRequest,
      ) => Promise<NativeConfirmationResult>;
      openLibraryItemEditor: (
        request: OpenLibraryEditorRequest,
      ) => Promise<LibraryResult<LibraryEditorSessionSnapshot>>;
      getLibraryEditorSession: (
        sessionId: string,
      ) => Promise<LibraryResult<LibraryEditorSessionSnapshot>>;
      patchLibraryEditorSession: (
        request: LibraryEditorPatchRequest,
      ) => Promise<LibraryResult<LibraryEditorSessionSnapshot>>;
      saveLibraryEditorSession: (
        sessionId: string,
      ) => Promise<LibraryResult<LibraryEditorSaveResult>>;
      revertLibraryEditorSession: (
        sessionId: string,
      ) => Promise<LibraryResult<LibraryEditorSessionSnapshot>>;
      resolveLibraryEditorConflict: (
        sessionId: string,
        decision: LibraryEditorConflictDecision,
      ) => Promise<LibraryResult<LibraryEditorSessionSnapshot>>;
      closeLibraryEditorSession: (
        sessionId: string,
        decision?: 'discard' | 'cancel',
      ) => Promise<LibraryResult<boolean>>;
      prepareLibraryDraftShutdown: (
        reason: LibraryDraftShutdownPreview['reason'],
      ) => Promise<LibraryDraftShutdownPreview>;
      resolveLibraryDraftShutdown: (
        decision: 'save' | 'discard' | 'cancel',
      ) => Promise<{ mayContinue: boolean }>;
      getProjectLibraryUsage: (key: LibraryItemKey) => Promise<LibraryResult<ProjectLibraryUsage>>;
      previewProjectLibraryDelete: (
        key: LibraryItemKey,
      ) => Promise<LibraryResult<ProjectLibraryDeletePreview>>;
      deleteProjectLibraryItem: (
        key: LibraryItemKey,
        confirmationToken: string,
      ) => Promise<LibraryResult<ProjectMutationReceipt>>;
      copyLibraryTransferToUser: (
        source: LibraryTransferSourceReference,
        parentId: string,
      ) => Promise<LibraryResult<LibraryMutationReceipt>>;
      importLibraryInstrument: (
        parentId: string,
      ) => Promise<LibraryResult<LibraryMutationReceipt> | null>;
      exportLibraryInstrument: (key: LibraryItemKey) => Promise<LibraryResult<true> | null>;
      selectLibraryImportFiles: () => Promise<LibraryResult<ManualLibraryImportPreview> | null>;
      selectLibraryImportDirectory: () => Promise<LibraryResult<ManualLibraryImportPreview> | null>;
      executeLibraryImport: (
        request: ManualLibraryImportExecutionRequest,
      ) => Promise<LibraryResult<ManualLibraryImportResult>>;
      exportCurrentLibrary: (libraryType: LibraryType) => Promise<LibraryResult<true> | null>;
      exportAllLibraries: () => Promise<LibraryResult<true> | null>;
      retryLibraryRecovery: () => Promise<LibraryResult<LibraryServiceSnapshot>>;
      restoreLibraryBackup: () => Promise<LibraryResult<LibraryServiceSnapshot> | null>;
      createFreshLibraryDatabase: () => Promise<LibraryResult<LibraryServiceSnapshot>>;
      onLibraryEditorSessionChanged: (
        callback: (session: LibraryEditorSessionSnapshot) => void,
      ) => () => void;
      onLibraryContextChanged: (callback: (context: LibraryContextSnapshot) => void) => () => void;
      onLibraryServiceSnapshot: (
        callback: (snapshot: LibraryServiceSnapshot) => void,
      ) => () => void;
      onLibraryChanged: (callback: (event: LibraryChangedEvent) => void) => () => void;

      // Code Repository
      getCodeRepositorySnapshot: () => Promise<CodeRepositoryResult<CodeRepositorySnapshot>>;
      getCodeRepositoryStatus: () => Promise<CodeRepositoryStatus>;
      commitCodeRepositoryDraft: (
        request: CodeRepositoryCommitDraftRequest,
      ) => Promise<CodeRepositoryResult<CodeRepositorySnapshot>>;
      createCodeRepositoryGroup: (
        request: CodeRepositoryCreateGroupRequest,
      ) => Promise<CodeRepositoryResult<CodeRepositorySnapshot>>;
      createCodeRepositorySnippet: (
        request: CodeRepositoryCreateSnippetRequest,
      ) => Promise<CodeRepositoryResult<CodeRepositorySnapshot>>;
      moveCodeRepositoryNode: (
        request: CodeRepositoryMoveNodeRequest,
      ) => Promise<CodeRepositoryResult<CodeRepositorySnapshot>>;
      updateCodeRepositoryNode: (
        request: CodeRepositoryUpdateNodeRequest,
      ) => Promise<CodeRepositoryResult<CodeRepositorySnapshot>>;
      deleteCodeRepositoryNode: (
        request: CodeRepositoryDeleteNodeRequest,
      ) => Promise<CodeRepositoryResult<CodeRepositorySnapshot>>;
      importCodeRepositoryFile: (
        request: CodeRepositoryImportFileRequest,
      ) => Promise<CodeRepositoryResult<CodeRepositoryImportResult> | null>;
      exportCodeRepositoryXml: () => Promise<CodeRepositoryResult<CodeRepositoryExportFileResult> | null>;
      retryCodeRepository: () => Promise<CodeRepositoryResult<CodeRepositoryStatus>>;
      onCodeRepositoryChanged: (
        callback: (event: CodeRepositoryChangedEvent) => void,
      ) => () => void;

      openFile: () => Promise<string | null>;
      openFilePath: (filePath: string) => Promise<string | null>;
      newFile: () => Promise<string | null>;
      openBsbFileSelector: (currentValue?: string) => Promise<string | null>;
      setBsbFileSelectorPath: (filePath: string) => Promise<string | null>;
      copyBsbFileSelectorToMediaFolder: (currentValue?: string) => Promise<string | null>;
      setRecentFiles: (files: string[]) => Promise<string[]>;
      saveFile: () => Promise<string | null>;
      saveFileAs: () => Promise<string | null>;
      startMidiImport: () => Promise<MidiImportStartResult>;
      commitMidiImport: (
        token: string,
        settings: MidiImportSettings[],
      ) => Promise<MidiImportCommitResult>;
      cancelMidiImport: (token: string) => Promise<void>;
      getProjectDocument: () => Promise<ProjectEditorSnapshot | null>;
      previewClipPlacement: (
        request: ClipPlacementPreviewRequest,
      ) => Promise<ClipPlacementPreviewResponse>;
      updateProjectDocument: (patch: ProjectDocumentPatch) => Promise<ProjectEditorSnapshot | null>;
      focusEffectEditor: (request: EffectEditorRequest) => Promise<boolean>;
      openEffectEditor: (request: EffectEditorRequest) => Promise<void>;
      openEffectInterface: (request: EffectEditorRequest) => Promise<void>;
      openTrackInstrumentEditor: (request: TrackInstrumentEditorRequest) => Promise<void>;
      focusTrackInstrumentEditor: (request: TrackInstrumentEditorRequest) => Promise<boolean>;
      showTrackInstrumentCsoundOutput: (request: TrackInstrumentEditorRequest) => Promise<boolean>;
      getTrackInstrumentEditorDocument: (
        request: TrackInstrumentEditorRequest,
      ) => Promise<TrackInstrumentEditorSnapshot | null>;
      updateTrackInstrumentEditorDocument: (
        request: TrackInstrumentEditorPatchRequest,
      ) => Promise<TrackInstrumentEditorPatchResult>;
      getTrackInstrumentRuntimeStatus: (
        request: TrackInstrumentEditorRequest,
      ) => Promise<TrackInstrumentRuntimeStatus | null>;
      subscribeTrackInstrumentRuntimeStatus: (
        request: TrackInstrumentEditorRequest,
        callback: (status: TrackInstrumentRuntimeStatus) => void,
      ) => Promise<{
        status: TrackInstrumentRuntimeStatus;
        unsubscribe: () => Promise<void>;
      } | null>;
      getEffectEditorDocument: (
        request: EffectEditorRequest,
      ) => Promise<EffectEditorSnapshot | null>;
      updateEffectEditorDocument: (
        request: EffectEditorPatchRequest,
      ) => Promise<EffectEditorSnapshot | null>;
      onProjectDocumentUpdated: (
        callback: (event: ProjectDocumentUpdatedEvent) => void,
      ) => () => void;
      commitProjectDocumentPatches: (
        patches: ProjectDocumentPatch[],
        metadata?: ProjectDocumentCommitMetadata,
      ) => Promise<ProjectDocumentCommitReceipt>;
      syncHistoryAvailability: (projection: FocusedHistoryAvailability) => void;
      commitProjectHistory: (
        request: ProjectHistoryCommitRequest,
      ) => Promise<ProjectHistoryResponse>;
      undoProjectHistory: (request: ProjectHistoryUndoRequest) => Promise<ProjectHistoryResponse>;
      redoProjectHistory: (request: ProjectHistoryRedoRequest) => Promise<ProjectHistoryResponse>;
      readProjectHistory: (
        request?: ProjectHistoryReadRequest,
      ) => Promise<ProjectHistoryReadResponse>;
      readProjectHistoryEntries: (
        request?: ProjectHistoryReadRequest,
      ) => Promise<ProjectHistoryEntriesResponse>;
      registerHistoryParticipant: (
        request: RegisterHistoryParticipantRequest,
      ) => Promise<RegisterHistoryParticipantResponse>;
      unregisterHistoryParticipant: (
        request: UnregisterHistoryParticipantRequest,
      ) => Promise<ProjectHistoryControlResponse>;
      acknowledgeHistoryBoundary: (
        ack: PrepareHistoryBoundaryAck,
      ) => Promise<ProjectHistoryControlResponse>;
      cancelOversizeProposal: (
        request: CancelOversizeProposalRequest,
      ) => Promise<ProjectHistoryControlResponse>;
      onPrepareHistoryBoundary: (
        callback: (event: PrepareHistoryBoundaryEvent) => void,
      ) => () => void;
      onReleaseHistoryBoundary: (
        callback: (event: ReleaseHistoryBoundaryEvent) => void,
      ) => () => void;
      onProjectRuntimeOutcome: (
        callback: (event: ProjectRuntimeOutcomeEvent) => void,
      ) => () => void;
      getBlueX7EffectiveValues: (
        request: BlueX7EffectiveValuesRequest,
      ) => Promise<BlueX7EffectiveValuesResult>;
      readAudioFileBytes: (
        filePath: string,
        owner?: ProjectAudioOwner,
        expectedIdentity?: string,
      ) => Promise<ArrayBuffer | null>;
      readAuthorizedAudioFileBytes: (filePath: string) => Promise<ArrayBuffer | null>;
      getScoreObjectEditorDocument: (
        request: ScoreObjectEditorRequest,
      ) => Promise<ScoreObjectEditorDocumentSnapshot | null>;
      selectScoreObjectAudioFile: (request?: {
        currentPath?: string;
      }) => Promise<AudioFileSelectionResult>;
      editAudioClipMedia: (
        request: import('../../shared/audio-clip-media-edit').AudioClipMediaEditRequest,
      ) => Promise<import('../../shared/audio-clip-media-edit').AudioClipMediaEditResult>;
      saveFrozenSoundObjectCopy: (request: {
        frozenWaveFileName: string;
      }) => Promise<FrozenSoundObjectSaveCopyResult>;
      testScoreObject: (request: ScoreObjectEditorRequest) => Promise<ScoreObjectTestResult>;
      testExternalSoundObject: (
        request: ScoreObjectEditorRequest,
      ) => Promise<ScoreObjectTestResult>;
      testJavascriptSoundObject: (
        request: ScoreObjectEditorRequest,
      ) => Promise<ScoreObjectTestResult>;
      testPythonInstrument: (request: {
        code: string;
        assignmentId?: string;
      }) => Promise<{ ok: boolean; output: string; error?: string }>;
      openReplConsole: (request: ReplConsoleOpenRequest) => Promise<ReplConsoleOpenResult>;
      evaluateReplConsole: (
        request: ReplConsoleEvaluateRequest,
      ) => Promise<ReplConsoleEvaluateResult>;
      reinitializeReplConsole: (
        request: ReplConsoleReinitializeRequest,
      ) => Promise<ReplConsoleReinitializeResult>;
      closeReplConsole: (request: ReplConsoleCloseRequest) => Promise<ReplConsoleCloseResult>;
      reinitializeClojureRuntime: () => Promise<{ ok: boolean; error?: string }>;
      reinitializeJythonRuntime: () => Promise<{ ok: boolean; error?: string }>;
      reinitializeJavaScriptRuntime: () => Promise<ScriptRuntimeReinitializeResult>;
      getNestedPolyObjectSnapshot: (
        location: ScoreObjectLocationRef,
      ) => Promise<PolyObjectLayerGroupSnapshot | null>;
      sendBsbRealtimeControlUpdate: (update: BsbRealtimeControlUpdate) => Promise<void>;
      sendMixerRealtimeLevelUpdate: (
        update: MixerRealtimeLevelUpdate,
      ) => Promise<MixerRealtimeLevelResult>;
      sendMixerRealtimePanUpdate?: (
        update: MixerRealtimePanUpdate,
      ) => Promise<MixerRealtimePanResult>;
      sendMixerRealtimeSendUpdate?: (
        update: import('../../shared/project-editor').MixerRealtimeSendUpdate,
      ) => Promise<MixerRealtimeLevelResult>;
      sendEffectRealtimeUpdate: (update: EffectRealtimeUpdate) => Promise<void>;
      readClipboardText: () => Promise<string>;
      writeClipboardText: (text: string) => Promise<void>;
      togglePlay: () => Promise<boolean>;
      restartPlayback: () => Promise<boolean>;
      stopPlayback: () => Promise<void>;
      controlRuntimeScore: (
        request: RuntimeScoreControlRequest,
      ) => Promise<RuntimeScoreControlResult>;
      requestClipPlayback: (request: ClipPlaybackRequest) => Promise<ClipPlaybackResult>;
      getClipPlaybackStatus: () => Promise<ClipPlaybackStatus>;
      requestSharedPlayback?: (request: SharedPlaybackIntent) => Promise<ClipPlaybackResult>;
      getSharedPlaybackStatus?: () => Promise<SharedPlaybackStatus>;
      getLiveOrchestraStatus: () => Promise<LiveOrchestraStatusSnapshot | null>;
      onLiveOrchestraStatus: (
        callback: (snapshot: LiveOrchestraStatusSnapshot | null) => void,
      ) => () => void;
      applyLiveOrchestra: (request: LiveOrchestraApplyRequest) => Promise<LiveOrchestraApplyResult>;
      onSharedPlaybackStatus?: (callback: (status: SharedPlaybackStatus) => void) => () => void;
      readClipEligibility: (
        request: ClipEligibilityRequest,
        requestId: string,
      ) => Promise<ClipEligibilityResult>;
      cancelClipEligibility: (requestId: string) => Promise<void>;
      onClipPlaybackStatus: (callback: (status: ClipPlaybackStatus) => void) => () => void;
      onRuntimeScoreStatus: (callback: (status: RuntimeScorePlaybackStatus) => void) => () => void;
      syncFollowPlaybackState: (enabled: boolean) => void;
      syncAuditionScoreObjectAvailability: (canAudition: boolean) => void;
      auditionScoreObjects: (
        objectIds: string[] | { librarySessionId: string },
      ) => Promise<boolean>;
      requestScoreObjectAudition?: (
        request: ProjectAudioAuditionRequest,
      ) => Promise<ProjectAudioRequestResult>;
      applyMachineToAudio?: (
        request: ProjectAudioMachineApplyRequest,
      ) => Promise<ProjectAudioRequestResult>;
      getProjectInfo: () => Promise<Record<string, string> | null>;
      getPathForFile: (file: File) => string;
      selectSoundFontFile: () => Promise<string | null>;
      inspectSoundFont: (filePath: string) => Promise<SoundFontInfo>;

      // File Manager (SPEC 076)
      getFileManagerRoots: () => Promise<
        import('../../shared/file-manager').FileManagerRootSnapshot[]
      >;
      listFileManagerDirectory: (request: {
        path: string;
      }) => Promise<import('../../shared/file-manager').FileManagerDirectoryResult>;
      validateFileManagerDirectory: (request: {
        path: string;
      }) => Promise<import('../../shared/file-manager').FileManagerValidateDirectoryResult>;
      commitAudioFileDrop: (
        request: import('../../shared/file-manager').CommitAudioFileDropIntent,
      ) => Promise<import('../../shared/file-manager').CommitAudioFileDropResult>;
      importAudioClip: (
        intent: import('../../shared/file-manager').AudioClipImportIntent,
      ) => Promise<import('../../shared/file-manager').AudioClipImportResult>;
      getAppMetadata: () => Promise<AppMetadata>;
      closeAboutWindow: () => Promise<boolean>;
      generateCsdToScreen: () => Promise<void>;
      generateRealtimeCsdToScreen: () => Promise<void>;
      generateCsdToDisk: () => Promise<void>;
      importBlueUdo: () => Promise<string | null>;
      importCsoundUdo: () => Promise<string | null>;
      exportBlueUdo: (xmlText: string) => Promise<void>;
      exportCsoundUdo: (codeText: string, udoName: string) => Promise<void>;
      importArrangementInstrument: () => Promise<string | null>;
      exportArrangementInstrument: (assignmentId: string) => Promise<void>;
      importPresetFile: () => Promise<string | null>;
      exportPresetFile: (xmlText: string, presetName: string) => Promise<void>;
      exportScoreObject: (xmlText: string, objectName: string) => Promise<ScoreObjectExportResult>;
      importScoreObject: () => Promise<ScoreObjectImportResult | null>;
      readScoreObjectXml: (target: ScoreObjectEditorTargetSnapshot) => Promise<string | null>;
      readCsoundRC: () => Promise<{ filePath: string; content: string }>;
      writeCsoundRC: (text: string) => Promise<{ success: boolean; filePath: string }>;
      onProjectLoaded: (cb: (info: ProjectLoadedPayload) => void) => () => void;
      onProjectClosed: (cb: () => void) => () => void;
      onPlaybackStatus: (
        cb: (status: {
          status: string;
          message?: string;
          renderStartTime?: number;
          auditioning?: boolean;
        }) => void,
      ) => () => void;
      onPlaybackClock: (cb: (clock: PlaybackClockSnapshot) => void) => () => void;
      onPlaybackError: (
        cb: (error: string, layoutDiagnostic?: AudioLayoutDiagnostic) => void,
      ) => () => void;
      onMeterBindingMap: (
        cb: (map: import('../../shared/meter-types').MeterBindingMapPayload) => void,
      ) => () => void;
      onMeterFrame: (
        cb: (frame: import('../../shared/meter-types').MeterFramePayload) => void,
      ) => () => void;
      onMeterReset: (cb: () => void) => () => void;
      onNativeMenuCommand: (cb: (command: NativeMenuCommand) => void) => () => void;
      onSaveComplete: (cb: (info: { filePath: string }) => void) => () => void;
      onSaveError: (cb: (error: string) => void) => () => void;
      onEngineOutput: (cb: (payload: EngineOutputPayload) => void) => () => void;
      onEngineOutputSelect: (cb: (payload: { tabName: string }) => void) => () => void;
      onEngineOutputReset: (cb: (payload: { tabName: string }) => void) => () => void;
      onGeneratedCsd: (cb: (csdText: string) => void) => () => void;
      onGeneratedCsdError: (
        cb: (error: string, layoutDiagnostic?: AudioLayoutDiagnostic) => void,
      ) => () => void;
      onEngineRecoveryStatus: (
        cb: (status: import('../../shared/engine-recovery').EngineRecoveryStatus) => void,
      ) => () => void;

      // Blue Live
      sendBlueLiveAllNotesOff: (sessionId: number) => Promise<{ ok: boolean; message?: string }>;
      auditionPianoRoll: (
        request: import('../../shared/project-performance').PianoRollAuditionRequest,
      ) => Promise<import('../../shared/project-performance').ProjectInputOutcome>;
      triggerBlueLiveNote: (
        request: BlueLiveNoteTriggerRequest,
      ) => Promise<BlueLiveNoteTriggerResult>;
      setBlueLiveRepeat: (
        armed: boolean,
        fence: import('../../shared/project-performance').ProjectInputFence,
      ) => Promise<{ ok: boolean; message?: string }>;
      triggerBlueLiveObjects: (
        request: import('../../shared/project-editor').LegacyBlueLiveTriggerRequest,
        fence?: import('../../shared/project-performance').ProjectInputFence,
      ) => Promise<import('../../shared/project-editor').LegacyBlueLiveTriggerResult>;

      // Settings
      openSettingsWindow: () => Promise<void>;
      onSettingsCloseRequest: (callback: () => void) => () => void;
      confirmSettingsClose: () => Promise<
        import('../../shared/settings-window').SettingsClosePromptResponse
      >;
      resolveSettingsClose: (
        resolution: import('../../shared/settings-window').SettingsCloseResolution,
      ) => void;
      getProgramSettings: () => Promise<
        import('../../shared/program-settings').ProgramSettingsSnapshot
      >;
      saveProgramSettings: (
        snapshot: import('../../shared/program-settings').ProgramSettingsSnapshot,
        saveProjectAudioLifetime?: boolean,
      ) => Promise<import('../../shared/program-settings').ProgramSettingsSaveResult>;
      resetProgramSettingsPanel: (
        panel: import('../../shared/program-settings').ProgramSettingsPanelId,
      ) => Promise<import('../../shared/program-settings').ProgramSettingsSnapshot>;
      getProgramSettingsUsageMatrix: () => Promise<
        import('../../shared/program-settings').UsageParityMatrixEntry[]
      >;
      syncLegacyRendererSettings: (
        snapshot: import('../../shared/program-settings').LegacyRendererSettingsSnapshot,
      ) => Promise<import('../../shared/program-settings').ProgramSettingsSnapshot>;
      updatePlaybackPreferences: (
        patch: import('../../shared/program-settings').PlaybackPreferencePatch,
      ) => Promise<import('../../shared/program-settings').ProgramSettingsSaveResult>;
      probeEngineRuntime: (request?: EngineProbeRequest) => Promise<EngineProbeResult>;
      queryCsoundIo: (request?: CsoundIoQueryRequest) => Promise<CsoundIoQueryResult>;
      openCsoundManual: (
        request: import('../../shared/csound-manual').OpenCsoundManualRequest,
      ) => Promise<import('../../shared/csound-manual').OpenCsoundManualResult>;

      // OSC Control
      getOscServerSnapshot: () => Promise<OscServerRuntimeSnapshot>;
      onOscServerSnapshot: (callback: (snapshot: OscServerRuntimeSnapshot) => void) => () => void;
      onOscCommand: (callback: (event: OscCommandEvent) => void) => () => void;

      // MCP Server
      getMcpServerStatus: () => Promise<McpServerStatus>;
      onMcpServerStatus: (callback: (status: McpServerStatus) => void) => () => void;
      copyMcpCredential: () => Promise<McpCopyResult>;
      copyMcpClientConfig: (target: McpClientConfigTarget) => Promise<McpCopyResult>;
      rotateMcpCredential: () => Promise<McpRotateResult>;

      // Window Layout
      getWindowLayout: () => Promise<WindowLayoutSettingsSnapshot>;
      getDisplayWorkAreas: () => Promise<DisplayWorkArea[]>;
      updateWindowLayout: (
        request: WindowLayoutUpdateRequest,
      ) => Promise<WindowLayoutSettingsSnapshot>;
      resetWindows: () => Promise<WindowLayoutSettingsSnapshot>;
      onWindowLayoutReset: (callback: () => void) => () => void;

      // Named Chains
      getNamedChainNames: () => Promise<string[]>;
      getNamedChain: (name: string) => Promise<NoteProcessorChainSnapshot | null>;

      // Evaluate Code
      evaluateCode: (request: EvaluateCodeRequest) => Promise<EvaluateCodeResult>;

      // Missing Audio Assets
      chooseMissingAudioReplacement: (
        request: MissingAudioAssetsChooseRequest,
      ) => Promise<string | null>;
      resolveMissingAudioAssets: (
        request: MissingAudioAssetsResolveRequest,
      ) => Promise<MissingAudioAssetsResolveResult>;
      dismissMissingAudioAssets: (
        request: MissingAudioAssetsDismissRequest,
      ) => Promise<{ ok: boolean }>;

      // Render / Freeze
      renderToDisk: (request: RenderToDiskRequest) => Promise<RenderOperationResult>;
      freezeScoreObjects: (request: FreezeScoreObjectsRequest) => Promise<FreezeOperationResult>;
      cancelRenderOperation: (request: CancelRenderOperationRequest) => Promise<boolean>;
      onRenderOperationStatus: (callback: (status: RenderOperationStatus) => void) => () => void;
      onFreezeItemStatus: (callback: (item: FreezeItemStatus) => void) => () => void;

      // Audio File Player
      openAudioFile: () => Promise<string | null>;
      authorizeAudioFile: (filePath: string) => Promise<boolean>;
      getAudioFileMetadata: (
        filePath: string,
        owner?: ProjectAudioOwner,
      ) => Promise<(AudioFileMetadata & { mediaIdentity?: string }) | null>;
      getAudioFileStat: (filePath: string) => Promise<{ size: number; mtime: number } | null>;

      // MIDI Input (SPEC 058)
      initializeMidiInputService: () => Promise<MidiInputServiceInitialization | null>;
      reportMidiInputServiceSnapshot: (snapshot: MidiInputServiceSnapshot) => void;
      acknowledgeMidiInputCommand: (ack: MidiInputCommandAck) => void;
      onMidiInputServiceCommand: (
        callback: (command: MidiInputServiceCommand) => void,
      ) => () => void;
      getMidiInputServiceSnapshot: () => Promise<MidiInputServiceSnapshot | null>;
      requestMidiInputRescan: () => Promise<{ accepted: boolean; message?: string }>;
      onMidiInputServiceSnapshot: (
        callback: (snapshot: MidiInputServiceSnapshot) => void,
      ) => () => void;

      // BlueX7 Yamaha SysEx Import (SPEC 081)
      selectBlueX7SysexFile: () => Promise<
        import('../../shared/blue-x7-sysex').BlueX7SysexReadResult
      >;

      // BlueShare (SPEC 117)
      openBlueShare: () => Promise<
        import('../../shared/blueshare').BlueShareResult<{
          contextId: string;
          serviceScope: string;
          account: import('../../shared/blueshare').AccountSessionSnapshot;
        }>
      >;
      getBlueShareAccount: (
        contextId: string,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').AccountSessionSnapshot
        >
      >;
      signInBlueShare: (
        contextId: string,
        requestId: string,
        email: string,
        password: string,
        rememberMe?: boolean,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').AccountSessionSnapshot
        >
      >;
      signOutBlueShare: (
        contextId: string,
        requestId: string,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<{
          signedOut: boolean;
          remoteRevocationConfirmed: boolean;
        }>
      >;
      getBlueShareCategories: (
        contextId: string,
        requestId: string,
        kind: import('../../shared/blueshare').ResourceKind,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          readonly import('../../shared/blueshare').Category[]
        >
      >;
      listBlueShareResources: (
        contextId: string,
        requestId: string,
        kind: import('../../shared/blueshare').ResourceKind,
        categoryId?: number | null,
        beforeId?: number | null,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').ResourcePage
        >
      >;
      getBlueShareLatest: (
        contextId: string,
        requestId: string,
        kind: import('../../shared/blueshare').ResourceKind,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').LatestResult
        >
      >;
      getBlueShareResource: (
        contextId: string,
        requestId: string,
        key: import('../../shared/blueshare').ResourceKey,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').ResourceSummary
        >
      >;
      importBlueShareResource: (
        contextId: string,
        requestId: string,
        key: import('../../shared/blueshare').ResourceKey,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/unified-library').LibraryMutationReceipt
        >
      >;
      prepareBlueSharePublish: (
        contextId: string,
        requestId: string,
        itemKey: {
          scope: 'user';
          libraryType: import('../../shared/blueshare').ResourceKind;
          nodeId: string;
        },
        expectedRevision: number,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').PublishSourceSeed
        >
      >;
      resetBlueSharePublish: (
        contextId: string,
        requestId: string,
      ) => Promise<import('../../shared/blueshare').BlueShareResult<{ readonly cleared: true }>>;
      publishBlueShareResource: (
        contextId: string,
        requestId: string,
        sourceToken: string,
        categoryId: number,
        description: string | null,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').ResourceSummary
        >
      >;
      listBlueShareMine: (
        contextId: string,
        requestId: string,
        kind: import('../../shared/blueshare').ResourceKind,
        beforeId?: number | null,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<
          import('../../shared/blueshare').ResourcePage
        >
      >;
      removeBlueShareResource: (
        contextId: string,
        requestId: string,
        key: import('../../shared/blueshare').ResourceKey,
      ) => Promise<
        import('../../shared/blueshare').BlueShareResult<{
          kind: import('../../shared/blueshare').ResourceKind;
          id: number;
          removed: boolean;
          alreadyRemoved: boolean;
        }>
      >;
      openBlueShareWebsite: (
        contextId: string,
        purpose: import('../../shared/blueshare').BlueShareWebsitePurpose,
      ) => Promise<import('../../shared/blueshare').BlueShareResult<{ opened: boolean }>>;
      closeBlueShare: (contextId: string) => Promise<void>;
      onBlueShareAccountChanged: (
        callback: (snapshot: import('../../shared/blueshare').AccountSessionSnapshot) => void,
      ) => () => void;
    };
  }
}
