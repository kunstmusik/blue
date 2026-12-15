import type { ProjectInputFence, PianoRollAuditionRequest } from '../shared/project-performance';
import {
  LIVE_ORCHESTRA_APPLY,
  LIVE_ORCHESTRA_READ,
  LIVE_ORCHESTRA_STATUS,
  isLiveOrchestraApplyResult,
  isLiveOrchestraStatusSnapshot,
  type LiveOrchestraApplyRequest,
  type LiveOrchestraApplyResult,
  type LiveOrchestraStatusSnapshot,
} from '../shared/live-orchestra';
import {
  RUNTIME_SCORE_CONTROL_CHANNEL,
  RUNTIME_SCORE_STATUS_CHANNEL,
  type RuntimeScoreControlRequest,
  type RuntimeScoreControlResult,
  type RuntimeScorePlaybackStatus,
} from '../shared/runtime-score-playback';
import {
  CLIP_ELIGIBILITY_CANCEL,
  CLIP_ELIGIBILITY_READ,
  CLIP_PLAYBACK_READ,
  CLIP_PLAYBACK_REQUEST,
  CLIP_PLAYBACK_STATUS,
  SHARED_PLAYBACK_READ,
  SHARED_PLAYBACK_INTENT,
  SHARED_PLAYBACK_STATUS,
  isClipEligibilityResult,
  isClipPlaybackStatus,
  type ClipEligibilityRequest,
  type ClipEligibilityResult,
  type ClipPlaybackRequest,
  type ClipPlaybackResult,
  type ClipPlaybackStatus,
  type SharedPlaybackIntent,
  type SharedPlaybackStatus,
} from '../shared/clip-playback';
import type { AudioFileMetadata } from '@blue/data';
import type { ProjectAudioOwner } from '../shared/audio-player-formats';
/**
 * Preload script — exposes safe IPC bridges to the renderer process.
 */
import { contextBridge, ipcRenderer, webUtils } from 'electron';
import { validateBlueX7SysexReadResult } from '../shared/blue-x7-sysex';
import type {
  EffectEditorPatchRequest,
  EffectEditorRequest,
  EffectEditorSnapshot,
  TrackInstrumentEditorPatchRequest,
  TrackInstrumentEditorPatchResult,
  TrackInstrumentEditorRequest,
  TrackInstrumentEditorSnapshot,
  BsbRealtimeControlUpdate,
  BlueLiveNoteTriggerRequest,
  BlueLiveNoteTriggerResult,
  LegacyBlueLiveTriggerRequest,
  LegacyBlueLiveTriggerResult,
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
} from '../shared/project-editor';
import type {
  BlueX7EffectiveValuesRequest,
  BlueX7EffectiveValuesResult,
} from '../shared/project-editor/contract';
import {
  isTrackInstrumentRuntimeStatus,
  TRACK_INSTRUMENT_RUNTIME_STATUS_CHANGED_CHANNEL,
  TRACK_INSTRUMENT_RUNTIME_STATUS_QUERY_CHANNEL,
  TRACK_INSTRUMENT_RUNTIME_STATUS_SUBSCRIBE_CHANNEL,
  TRACK_INSTRUMENT_RUNTIME_STATUS_UNSUBSCRIBE_CHANNEL,
  type TrackInstrumentRuntimeStatus,
} from '../shared/track-instrument-editor-contract';
import type { ScoreObjectExportResult, ScoreObjectImportResult } from '../shared/score-object-file';
import type { NativeMenuCommand } from '../shared/workbench-menu';
import {
  JAVASCRIPT_RUNTIME_REINITIALIZE_CHANNEL,
  type ScriptRuntimeReinitializeResult,
} from '../shared/script-runtime';
import {
  ENGINE_RECOVERY_STATUS_CHANNEL,
  decodeEngineRecoveryStatus,
  type EngineRecoveryStatus,
} from '../shared/engine-recovery';
import {
  NATIVE_CONFIRMATION_CHANNEL,
  type NativeConfirmationRequest,
  type NativeConfirmationResult,
} from '../shared/confirmation-dialog';
import {
  CSOUND_MANUAL_OPEN_CHANNEL,
  type OpenCsoundManualRequest,
  type OpenCsoundManualResult,
} from '../shared/csound-manual';
import {
  SOUND_FONT_FILE_SELECT_CHANNEL,
  SOUND_FONT_INSPECT_CHANNEL,
  type SoundFontInfo,
} from '../shared/soundfont-viewer';
import {
  BLUESHARE_CHANNELS,
  isAccountSessionSnapshot,
  isOpenDialogResult,
  isSignOutResult,
  isPublishSourceSeed,
  isResetPublishResult,
  isRemoveResourceResult,
  isOpenWebsiteResult,
  isLibraryMutationReceipt,
  isCategoryList,
  isResourcePage,
  isLatestResult,
  isResourceSummary,
  validateBlueShareResult,
  type AccountSessionSnapshot,
  type BlueShareWebsitePurpose,
  type Category,
  type LatestResult,
  type ResourceKey,
  type ResourceKind,
  type ResourcePage,
  type ResourceSummary,
} from '../shared/blueshare';
import {
  COMMIT_AUDIO_FILE_DROP_CHANNEL,
  AUDIO_CLIP_DROP_CHANNEL,
  IMPORT_AUDIO_CLIP_CHANNEL,
  FILE_MANAGER_GET_ROOTS_CHANNEL,
  FILE_MANAGER_LIST_DIRECTORY_CHANNEL,
  FILE_MANAGER_VALIDATE_DIRECTORY_CHANNEL,
  isCommitAudioFileDropRequest,
  type CommitAudioFileDropIntent,
  type CommitAudioFileDropResult,
  type AudioClipImportIntent,
  type AudioClipImportResult,
  isAudioClipImportRequest,
  type FileManagerDirectoryResult,
  type FileManagerRootSnapshot,
  type FileManagerValidateDirectoryResult,
} from '../shared/file-manager';
import type {
  MidiImportCommitResult,
  MidiImportSettings,
  MidiImportStartResult,
} from '../shared/midi-import';
import {
  ABOUT_WINDOW_CLOSE_CHANNEL,
  APP_METADATA_GET_CHANNEL,
  type AppMetadata,
} from '../shared/app-metadata';
import type { MeterBindingMapPayload, MeterFramePayload } from '../shared/meter-types';
import type { EngineOutputPayload } from '../shared/io-provider';
import { isAudioLayoutErrorPayload, type AudioLayoutDiagnostic } from '../shared/audio-layout';
import { isBlueLiveStatusSnapshot, type BlueLiveStatusSnapshot } from '../shared/blue-live-status';

function decodeBlueLiveStatusSnapshot(value: unknown): BlueLiveStatusSnapshot {
  if (!isBlueLiveStatusSnapshot(value)) {
    throw new Error('Invalid Blue Live status payload');
  }
  return value;
}
import {
  REPL_CONSOLE_CLOSE_CHANNEL,
  REPL_CONSOLE_EVALUATE_CHANNEL,
  REPL_CONSOLE_OPEN_CHANNEL,
  REPL_CONSOLE_REINITIALIZE_CHANNEL,
  type ReplConsoleCloseRequest,
  type ReplConsoleCloseResult,
  type ReplConsoleEvaluateRequest,
  type ReplConsoleEvaluateResult,
  type ReplConsoleOpenRequest,
  type ReplConsoleOpenResult,
  type ReplConsoleReinitializeRequest,
  type ReplConsoleReinitializeResult,
} from '../shared/repl-console';
import type {
  MissingAudioAssetsChooseRequest,
  MissingAudioAssetsDismissRequest,
  MissingAudioAssetsResolveRequest,
  MissingAudioAssetsResolveResult,
} from '../shared/missing-audio-assets';
import type {
  RenderToDiskRequest,
  FreezeScoreObjectsRequest,
  CancelRenderOperationRequest,
  RenderOperationResult,
  RenderOperationStatus,
  FreezeItemStatus,
  FreezeOperationResult,
} from '../shared/render-freeze-contract';
import {
  RENDER_OPERATION_STATUS_CHANNEL,
  FREEZE_ITEM_STATUS_CHANNEL,
  isRenderOperationStatus,
  isFreezeItemStatus,
} from '../shared/render-freeze-contract';
import type {
  ProgramSettingsSnapshot,
  ProgramSettingsSaveResult,
  ProgramSettingsPanelId,
  PlaybackPreferencePatch,
  LegacyRendererSettingsSnapshot,
  UsageParityMatrixEntry,
} from '../shared/program-settings';
import type { EngineProbeRequest, EngineProbeResult } from '../shared/engine-runtime';
import type { CsoundIoQueryRequest, CsoundIoQueryResult } from '../shared/csound-runtime';
import {
  SETTINGS_CLOSE_REQUEST_CHANNEL,
  SETTINGS_CLOSE_RESPONSE_CHANNEL,
  SETTINGS_CONFIRM_CLOSE_CHANNEL,
  type SettingsClosePromptResponse,
  type SettingsCloseResolution,
} from '../shared/settings-window';
import type {
  DisplayWorkArea,
  WindowLayoutSettingsSnapshot,
  WindowLayoutUpdateRequest,
} from '../shared/window-layout-settings';
import {
  WINDOW_LAYOUT_DISPLAY_WORK_AREAS_CHANNEL,
  WINDOW_LAYOUT_RESET_CHANNEL,
} from '../shared/window-layout-settings';
import {
  PROJECT_DOCUMENT_UPDATED_CHANNEL,
  WORKBENCH_WINDOW_DOCK_GROUP_CHANNEL,
  WORKBENCH_WINDOW_REGISTER_CHANNEL,
  WORKBENCH_WINDOW_REQUEST_CLOSE_CHANNEL,
  WORKBENCH_WINDOW_REVEAL_PANEL_CHANNEL,
  WORKBENCH_WINDOW_UPDATE_OWNERSHIP_CHANNEL,
  type DockFloatingGroupRequest,
  type DockFloatingGroupResult,
  type ProjectDocumentUpdatedEvent,
  type WorkbenchRevealPanelRequest,
  type WorkbenchRevealPanelResult,
  type WorkbenchWindowCloseRequest,
  type WorkbenchWindowCloseResult,
  type WorkbenchWindowOwnershipUpdate,
  type WorkbenchWindowRegisterRequest,
  type WorkbenchWindowRegisterResponse,
} from '../shared/workbench-window-contract';
import {
  PROJECT_HISTORY_COMMIT_CHANNEL,
  PROJECT_HISTORY_UNDO_CHANNEL,
  PROJECT_HISTORY_REDO_CHANNEL,
  PROJECT_HISTORY_READ_CHANNEL,
  PROJECT_HISTORY_ENTRIES_CHANNEL,
  PROJECT_HISTORY_REGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_UNREGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_PREPARE_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_ACK_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_RELEASE_CHANNEL,
  PROJECT_HISTORY_CANCEL_OVERSIZE_CHANNEL,
  PROJECT_HISTORY_AVAILABILITY_CHANNEL,
  PROJECT_RUNTIME_OUTCOME_CHANNEL,
  type ProjectHistoryCommitRequest,
  type ProjectHistoryUndoRequest,
  type ProjectHistoryRedoRequest,
  type ProjectHistoryReadRequest,
  type ProjectHistoryResponse,
  type ProjectHistoryReadResponse,
  type ProjectHistoryEntriesResponse,
  type ProjectHistoryControlResponse,
  type RegisterHistoryParticipantRequest,
  type RegisterHistoryParticipantResponse,
  type UnregisterHistoryParticipantRequest,
  type PrepareHistoryBoundaryEvent,
  type ProjectDocumentCommitMetadata,
  type PrepareHistoryBoundaryAck,
  type ReleaseHistoryBoundaryEvent,
  type CancelOversizeProposalRequest,
  type ProjectRuntimeOutcomeEvent,
  type FocusedHistoryAvailability,
  isPrepareHistoryBoundaryEvent,
  isReleaseHistoryBoundaryEvent,
  isProjectDocumentUpdatedEvent,
  isProjectRuntimeOutcomeEvent,
} from '../shared/project-history';
import {
  MIDI_INPUT_COMMAND_ACK_CHANNEL,
  MIDI_INPUT_GET_SNAPSHOT_CHANNEL,
  MIDI_INPUT_INITIALIZE_CHANNEL,
  MIDI_INPUT_REPORT_SNAPSHOT_CHANNEL,
  MIDI_INPUT_REQUEST_RESCAN_CHANNEL,
  MIDI_INPUT_SERVICE_COMMAND_CHANNEL,
  MIDI_INPUT_SNAPSHOT_CHANGED_CHANNEL,
  type MidiInputCommandAck,
  type MidiInputServiceCommand,
  type MidiInputServiceInitialization,
  type MidiInputServiceSnapshot,
} from '../shared/midi-input';
import {
  OSC_CONTROL_COMMAND_CHANNEL,
  OSC_CONTROL_GET_SNAPSHOT_CHANNEL,
  OSC_CONTROL_SNAPSHOT_CHANGED_CHANNEL,
  isOscCommandEvent,
  isOscServerRuntimeSnapshot,
  type OscCommandEvent,
  type OscServerRuntimeSnapshot,
} from '../shared/osc-control';
import {
  MCP_SERVER_COPY_CLIENT_CONFIG_CHANNEL,
  MCP_SERVER_COPY_CREDENTIAL_CHANNEL,
  MCP_SERVER_GET_STATUS_CHANNEL,
  MCP_SERVER_ROTATE_CREDENTIAL_CHANNEL,
  MCP_SERVER_STATUS_CHANGED_CHANNEL,
  isMcpClientConfigTarget,
  isMcpCopyResult,
  isMcpRotateResult,
  isMcpServerStatus,
  type McpClientConfigTarget,
  type McpCopyResult,
  type McpRotateResult,
  type McpServerStatus,
} from '../shared/mcp-server';
import {
  UNIFIED_LIBRARY_BROWSE_CHANNEL,
  UNIFIED_LIBRARY_APPLY_INSERTION_CHANNEL,
  UNIFIED_LIBRARY_DRAFT_RESOLVE_CHANNEL,
  UNIFIED_LIBRARY_DRAFT_SHUTDOWN_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_CHANGED_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_CLOSE_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_GET_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_OPEN_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_PATCH_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_REVERT_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_RESOLVE_CONFLICT_CHANNEL,
  UNIFIED_LIBRARY_EDITOR_SAVE_CHANNEL,
  UNIFIED_LIBRARY_MUTATE_CHANNEL,
  UNIFIED_LIBRARY_PREPARE_MUTATION_CHANNEL,
  UNIFIED_LIBRARY_CUT_TO_CLIPBOARD_CHANNEL,
  UNIFIED_LIBRARY_SET_CLIPBOARD_CHANNEL,
  UNIFIED_LIBRARY_SET_BSB_CLIPBOARD_CHANNEL,
  UNIFIED_LIBRARY_CAPTURE_SCORE_SOUND_OBJECT_CHANNEL,
  UNIFIED_LIBRARY_CAPTURE_TRACK_INSTRUMENT_CHANNEL,
  UNIFIED_LIBRARY_CAPTURE_BLUE_LIVE_SOUND_OBJECT_CHANNEL,
  UNIFIED_LIBRARY_ADD_SCORE_SOUND_OBJECT_CHANNEL,
  UNIFIED_LIBRARY_BEGIN_DRAG_CHANNEL,
  UNIFIED_LIBRARY_CANCEL_DRAG_CHANNEL,
  UNIFIED_LIBRARY_PREVIEW_TRANSFER_CHANNEL,
  UNIFIED_LIBRARY_APPLY_TRANSFER_CHANNEL,
  UNIFIED_LIBRARY_TRANSFER_TO_USER_CHANNEL,
  UNIFIED_LIBRARY_PROJECT_DELETE_CHANNEL,
  UNIFIED_LIBRARY_PROJECT_DELETE_PREVIEW_CHANNEL,
  UNIFIED_LIBRARY_PROJECT_USAGE_CHANNEL,
  UNIFIED_LIBRARY_IMPORT_SELECT_CHANNEL,
  UNIFIED_LIBRARY_IMPORT_DIRECTORY_CHANNEL,
  UNIFIED_LIBRARY_IMPORT_EXECUTE_CHANNEL,
  UNIFIED_LIBRARY_IMPORT_INSTRUMENT_CHANNEL,
  UNIFIED_LIBRARY_EXPORT_CURRENT_CHANNEL,
  UNIFIED_LIBRARY_EXPORT_ALL_CHANNEL,
  UNIFIED_LIBRARY_EXPORT_INSTRUMENT_CHANNEL,
  UNIFIED_LIBRARY_RECOVERY_RETRY_CHANNEL,
  UNIFIED_LIBRARY_RECOVERY_RESTORE_CHANNEL,
  UNIFIED_LIBRARY_RECOVERY_FRESH_CHANNEL,
  UNIFIED_LIBRARY_CLEAR_TARGET_CHANNEL,
  UNIFIED_LIBRARY_CHANGED_CHANNEL,
  UNIFIED_LIBRARY_CONTEXT_CHANGED_CHANNEL,
  UNIFIED_LIBRARY_GET_SNAPSHOT_CHANNEL,
  UNIFIED_LIBRARY_PREVIEW_CHANNEL,
  UNIFIED_LIBRARY_PREVIEW_INSERTION_CHANNEL,
  UNIFIED_LIBRARY_SEARCH_CHANNEL,
  UNIFIED_LIBRARY_SET_CONTEXT_CHANNEL,
  UNIFIED_LIBRARY_SNAPSHOT_CHANGED_CHANNEL,
  isLibraryChangedEvent,
  isLibraryServiceSnapshot,
  isLibraryEditorSessionSnapshot,
  type LibraryChangedEvent,
  type BeginLibraryDragRequest,
  type LibraryDragDescriptor,
  type LibraryTransferPreview,
  type LibraryTransferPreviewRequest,
  type LibraryTransferSourceReference,
  type BrowseLibraryRequest,
  type BrowseLibraryResult,
  type LibraryItemKey,
  type LibraryType,
  type LibraryItemPreview,
  type LibraryContextRequest,
  type LibraryContextSnapshot,
  type LibraryInsertionPreview,
  type LibraryInsertionRequest,
  type LibraryMutationReceipt,
  type LibraryMutationPreview,
  type PrepareLibraryMutationRequest,
  type CutLibraryToClipboardRequest,
  type CutLibraryToClipboardResult,
  type LibraryInteractionClipboard,
  type SharedLibraryClipboard,
  type BsbCanvasClipboard,
  type ScoreTimelineSoundObjectRequest,
  type TrackInstrumentClipboardRequest,
  type BlueLiveSoundObjectClipboardRequest,
  type UserLibraryMutation,
  type OpenLibraryEditorRequest,
  type LibraryEditorPatchRequest,
  type LibraryEditorConflictDecision,
  type LibraryEditorSessionSnapshot,
  type LibraryEditorSaveResult,
  type LibraryDraftShutdownPreview,
  type ProjectLibraryUsage,
  type ProjectLibraryDeletePreview,
  type ManualLibraryImportPreview,
  type ManualLibraryImportExecutionRequest,
  type ManualLibraryImportResult,
  type ProjectMutationReceipt,
  type LibraryResult,
  type LibraryServiceSnapshot,
  type SearchLibrariesRequest,
  type SearchLibrariesResult,
} from '../shared/unified-library';
import {
  CODE_REPOSITORY_CHANGED_CHANNEL,
  CODE_REPOSITORY_COMMIT_DRAFT_CHANNEL,
  CODE_REPOSITORY_CREATE_GROUP_CHANNEL,
  CODE_REPOSITORY_CREATE_SNIPPET_CHANNEL,
  CODE_REPOSITORY_DELETE_NODE_CHANNEL,
  CODE_REPOSITORY_EXPORT_XML_CHANNEL,
  CODE_REPOSITORY_GET_SNAPSHOT_CHANNEL,
  CODE_REPOSITORY_GET_STATUS_CHANNEL,
  CODE_REPOSITORY_IMPORT_FILE_CHANNEL,
  CODE_REPOSITORY_MOVE_NODE_CHANNEL,
  CODE_REPOSITORY_RETRY_CHANNEL,
  CODE_REPOSITORY_UPDATE_NODE_CHANNEL,
  createCodeRepositoryError,
  isCodeRepositoryChangedEvent,
  isCodeRepositoryExportFileResult,
  isCodeRepositoryImportResult,
  isCodeRepositoryResult,
  isCodeRepositorySnapshot,
  isCodeRepositoryStatus,
  type CodeRepositoryChangedEvent,
  type CodeRepositoryCommitDraftRequest,
  type CodeRepositoryCreateGroupRequest,
  type CodeRepositoryCreateSnippetRequest,
  type CodeRepositoryDeleteNodeRequest,
  type CodeRepositoryExportFileResult,
  type CodeRepositoryImportFileRequest,
  type CodeRepositoryImportResult,
  type CodeRepositoryMoveNodeRequest,
  type CodeRepositoryResult,
  type CodeRepositoryStatus,
  type CodeRepositoryUpdateNodeRequest,
} from '../shared/code-repository';

function invalidCodeRepositoryResponse<T>(message: string): CodeRepositoryResult<T> {
  return {
    ok: false,
    error: createCodeRepositoryError('storage-unavailable', message, true),
  };
}

function invokeCodeRepository<T>(
  channel: string,
  isSuccessValue: (value: unknown) => value is T,
  ...args: readonly unknown[]
): Promise<CodeRepositoryResult<T>> {
  return ipcRenderer.invoke(channel, ...args).then(
    (value: unknown) =>
      isCodeRepositoryResult(value, isSuccessValue)
        ? value
        : invalidCodeRepositoryResponse<T>('Invalid response from the Code Repository service.'),
    () => invalidCodeRepositoryResponse<T>('Unable to reach the Code Repository service.'),
  );
}

function invokeCodeRepositoryStatus(): Promise<CodeRepositoryStatus> {
  return ipcRenderer.invoke(CODE_REPOSITORY_GET_STATUS_CHANNEL).then(
    (value: unknown) =>
      isCodeRepositoryStatus(value)
        ? value
        : {
            available: false,
            migrationStatus: 'failed',
            diagnostic: {
              code: 'storage-unavailable',
              message: 'Invalid response from the Code Repository service.',
            },
          },
    () => ({
      available: false,
      migrationStatus: 'failed',
      diagnostic: {
        code: 'storage-unavailable',
        message: 'Unable to reach the Code Repository service.',
      },
    }),
  );
}

// Observe native drops before React settles pending edits. Never expose this
// registration path on blueAPI or trust a synthetic drop dispatched by a page.
if (typeof window !== 'undefined') {
  window.addEventListener(
    'drop',
    (event) => {
      if (!event.isTrusted) return;
      const files = event.dataTransfer?.files;
      ipcRenderer.send(
        AUDIO_CLIP_DROP_CHANNEL,
        files?.length === 1 ? webUtils.getPathForFile(files[0]!) : '',
      );
    },
    true,
  );
}

contextBridge.exposeInMainWorld('blueAPI', {
  // Unified Libraries
  getLibraryServiceSnapshot: () =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_GET_SNAPSHOT_CHANNEL) as Promise<LibraryServiceSnapshot>,
  browseLibraries: (request: BrowseLibraryRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_BROWSE_CHANNEL, request) as Promise<
      LibraryResult<BrowseLibraryResult>
    >,
  searchLibraries: (request: SearchLibrariesRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_SEARCH_CHANNEL, request) as Promise<
      LibraryResult<SearchLibrariesResult>
    >,
  getLibraryItemPreview: (key: LibraryItemKey) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_PREVIEW_CHANNEL, key) as Promise<
      LibraryResult<LibraryItemPreview>
    >,
  beginLibraryDrag: (request: BeginLibraryDragRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_BEGIN_DRAG_CHANNEL, request) as Promise<
      LibraryResult<LibraryDragDescriptor>
    >,
  cancelLibraryDrag: (dragSessionId: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_CANCEL_DRAG_CHANNEL, dragSessionId) as Promise<void>,
  previewLibraryTransfer: (request: LibraryTransferPreviewRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_PREVIEW_TRANSFER_CHANNEL, request) as Promise<
      LibraryResult<LibraryTransferPreview>
    >,
  applyLibraryTransfer: (previewToken: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_APPLY_TRANSFER_CHANNEL, previewToken) as Promise<
      LibraryResult<ProjectMutationReceipt>
    >,
  setLibraryContext: (request: LibraryContextRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_SET_CONTEXT_CHANNEL, request) as Promise<
      LibraryResult<LibraryContextSnapshot>
    >,
  clearLibraryInsertionTarget: () =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_CLEAR_TARGET_CHANNEL) as Promise<LibraryContextSnapshot>,
  previewLibraryInsertion: (request: LibraryInsertionRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_PREVIEW_INSERTION_CHANNEL, request) as Promise<
      LibraryResult<LibraryInsertionPreview>
    >,
  applyLibraryInsertion: (previewToken: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_APPLY_INSERTION_CHANNEL, { previewToken }) as Promise<
      LibraryResult<ProjectMutationReceipt>
    >,
  applyLibraryMutation: (request: UserLibraryMutation) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_MUTATE_CHANNEL, request) as Promise<
      LibraryResult<LibraryMutationReceipt>
    >,
  prepareLibraryMutation: (request: PrepareLibraryMutationRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_PREPARE_MUTATION_CHANNEL, request) as Promise<
      LibraryResult<LibraryMutationPreview>
    >,
  cutLibraryToClipboard: (request: CutLibraryToClipboardRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_CUT_TO_CLIPBOARD_CHANNEL, request) as Promise<
      LibraryResult<CutLibraryToClipboardResult>
    >,
  setLibraryClipboard: (clipboard: SharedLibraryClipboard | null) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_SET_CLIPBOARD_CHANNEL, clipboard) as Promise<boolean>,
  setBsbClipboard: (clipboard: BsbCanvasClipboard | null) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_SET_BSB_CLIPBOARD_CHANNEL, clipboard) as Promise<boolean>,
  captureScoreSoundObjectClipboard: (request: ScoreTimelineSoundObjectRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_CAPTURE_SCORE_SOUND_OBJECT_CHANNEL, request) as Promise<
      LibraryResult<LibraryInteractionClipboard>
    >,
  captureTrackInstrumentClipboard: (request: TrackInstrumentClipboardRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_CAPTURE_TRACK_INSTRUMENT_CHANNEL, request) as Promise<
      LibraryResult<LibraryInteractionClipboard>
    >,
  captureBlueLiveSoundObjectClipboard: (request: BlueLiveSoundObjectClipboardRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_CAPTURE_BLUE_LIVE_SOUND_OBJECT_CHANNEL, request) as Promise<
      LibraryResult<LibraryInteractionClipboard>
    >,
  addScoreSoundObjectToProjectLibrary: (request: ScoreTimelineSoundObjectRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_ADD_SCORE_SOUND_OBJECT_CHANNEL, request) as Promise<
      LibraryResult<ProjectMutationReceipt>
    >,
  showNativeConfirmation: (request: NativeConfirmationRequest) =>
    ipcRenderer.invoke(NATIVE_CONFIRMATION_CHANNEL, request) as Promise<NativeConfirmationResult>,
  openLibraryItemEditor: (request: OpenLibraryEditorRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EDITOR_OPEN_CHANNEL, request) as Promise<
      LibraryResult<LibraryEditorSessionSnapshot>
    >,
  getLibraryEditorSession: (sessionId: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EDITOR_GET_CHANNEL, sessionId) as Promise<
      LibraryResult<LibraryEditorSessionSnapshot>
    >,
  patchLibraryEditorSession: (request: LibraryEditorPatchRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EDITOR_PATCH_CHANNEL, request) as Promise<
      LibraryResult<LibraryEditorSessionSnapshot>
    >,
  saveLibraryEditorSession: (sessionId: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EDITOR_SAVE_CHANNEL, sessionId) as Promise<
      LibraryResult<LibraryEditorSaveResult>
    >,
  revertLibraryEditorSession: (sessionId: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EDITOR_REVERT_CHANNEL, sessionId) as Promise<
      LibraryResult<LibraryEditorSessionSnapshot>
    >,
  resolveLibraryEditorConflict: (sessionId: string, decision: LibraryEditorConflictDecision) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EDITOR_RESOLVE_CONFLICT_CHANNEL, {
      sessionId,
      decision,
    }) as Promise<LibraryResult<LibraryEditorSessionSnapshot>>,
  closeLibraryEditorSession: (sessionId: string, decision?: 'discard' | 'cancel') =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EDITOR_CLOSE_CHANNEL, { sessionId, decision }) as Promise<
      LibraryResult<boolean>
    >,
  prepareLibraryDraftShutdown: (reason: LibraryDraftShutdownPreview['reason']) =>
    ipcRenderer.invoke(
      UNIFIED_LIBRARY_DRAFT_SHUTDOWN_CHANNEL,
      reason,
    ) as Promise<LibraryDraftShutdownPreview>,
  resolveLibraryDraftShutdown: (decision: 'save' | 'discard' | 'cancel') =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_DRAFT_RESOLVE_CHANNEL, decision) as Promise<{
      mayContinue: boolean;
    }>,
  getProjectLibraryUsage: (key: LibraryItemKey) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_PROJECT_USAGE_CHANNEL, key) as Promise<
      LibraryResult<ProjectLibraryUsage>
    >,
  previewProjectLibraryDelete: (key: LibraryItemKey) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_PROJECT_DELETE_PREVIEW_CHANNEL, key) as Promise<
      LibraryResult<ProjectLibraryDeletePreview>
    >,
  deleteProjectLibraryItem: (key: LibraryItemKey, confirmationToken: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_PROJECT_DELETE_CHANNEL, {
      key,
      confirmationToken,
    }) as Promise<LibraryResult<ProjectMutationReceipt>>,
  copyLibraryTransferToUser: (source: LibraryTransferSourceReference, parentId: string) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_TRANSFER_TO_USER_CHANNEL, { source, parentId }) as Promise<
      LibraryResult<LibraryMutationReceipt>
    >,
  importLibraryInstrument: (parentId: string) =>
    ipcRenderer.invoke(
      UNIFIED_LIBRARY_IMPORT_INSTRUMENT_CHANNEL,
      parentId,
    ) as Promise<LibraryResult<LibraryMutationReceipt> | null>,
  exportLibraryInstrument: (key: LibraryItemKey) =>
    ipcRenderer.invoke(
      UNIFIED_LIBRARY_EXPORT_INSTRUMENT_CHANNEL,
      key,
    ) as Promise<LibraryResult<true> | null>,
  selectLibraryImportFiles: () =>
    ipcRenderer.invoke(
      UNIFIED_LIBRARY_IMPORT_SELECT_CHANNEL,
    ) as Promise<LibraryResult<ManualLibraryImportPreview> | null>,
  selectLibraryImportDirectory: () =>
    ipcRenderer.invoke(
      UNIFIED_LIBRARY_IMPORT_DIRECTORY_CHANNEL,
    ) as Promise<LibraryResult<ManualLibraryImportPreview> | null>,
  executeLibraryImport: (request: ManualLibraryImportExecutionRequest) =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_IMPORT_EXECUTE_CHANNEL, request) as Promise<
      LibraryResult<ManualLibraryImportResult>
    >,
  exportCurrentLibrary: (libraryType: LibraryType) =>
    ipcRenderer.invoke(
      UNIFIED_LIBRARY_EXPORT_CURRENT_CHANNEL,
      libraryType,
    ) as Promise<LibraryResult<true> | null>,
  exportAllLibraries: () =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_EXPORT_ALL_CHANNEL) as Promise<LibraryResult<true> | null>,
  retryLibraryRecovery: () =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_RECOVERY_RETRY_CHANNEL) as Promise<
      LibraryResult<LibraryServiceSnapshot>
    >,
  restoreLibraryBackup: () =>
    ipcRenderer.invoke(
      UNIFIED_LIBRARY_RECOVERY_RESTORE_CHANNEL,
    ) as Promise<LibraryResult<LibraryServiceSnapshot> | null>,
  createFreshLibraryDatabase: () =>
    ipcRenderer.invoke(UNIFIED_LIBRARY_RECOVERY_FRESH_CHANNEL) as Promise<
      LibraryResult<LibraryServiceSnapshot>
    >,
  onLibraryEditorSessionChanged: (callback: (session: LibraryEditorSessionSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) => {
      if (isLibraryEditorSessionSnapshot(payload)) callback(payload);
    };
    ipcRenderer.on(UNIFIED_LIBRARY_EDITOR_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(UNIFIED_LIBRARY_EDITOR_CHANGED_CHANNEL, handler);
    };
  },
  onLibraryContextChanged: (callback: (context: LibraryContextSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, context: LibraryContextSnapshot) =>
      callback(context);
    ipcRenderer.on(UNIFIED_LIBRARY_CONTEXT_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(UNIFIED_LIBRARY_CONTEXT_CHANGED_CHANNEL, handler);
    };
  },
  onLibraryServiceSnapshot: (callback: (snapshot: LibraryServiceSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, snapshot: unknown) => {
      if (isLibraryServiceSnapshot(snapshot)) callback(snapshot);
    };
    ipcRenderer.on(UNIFIED_LIBRARY_SNAPSHOT_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(UNIFIED_LIBRARY_SNAPSHOT_CHANGED_CHANNEL, handler);
    };
  },
  onLibraryChanged: (callback: (event: LibraryChangedEvent) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) => {
      if (isLibraryChangedEvent(payload)) callback(payload);
    };
    ipcRenderer.on(UNIFIED_LIBRARY_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(UNIFIED_LIBRARY_CHANGED_CHANNEL, handler);
    };
  },

  // Code Repository
  getCodeRepositorySnapshot: () =>
    invokeCodeRepository(CODE_REPOSITORY_GET_SNAPSHOT_CHANNEL, isCodeRepositorySnapshot),
  getCodeRepositoryStatus: () => invokeCodeRepositoryStatus(),
  commitCodeRepositoryDraft: (request: CodeRepositoryCommitDraftRequest) =>
    invokeCodeRepository(CODE_REPOSITORY_COMMIT_DRAFT_CHANNEL, isCodeRepositorySnapshot, request),
  createCodeRepositoryGroup: (request: CodeRepositoryCreateGroupRequest) =>
    invokeCodeRepository(CODE_REPOSITORY_CREATE_GROUP_CHANNEL, isCodeRepositorySnapshot, request),
  createCodeRepositorySnippet: (request: CodeRepositoryCreateSnippetRequest) =>
    invokeCodeRepository(CODE_REPOSITORY_CREATE_SNIPPET_CHANNEL, isCodeRepositorySnapshot, request),
  moveCodeRepositoryNode: (request: CodeRepositoryMoveNodeRequest) =>
    invokeCodeRepository(CODE_REPOSITORY_MOVE_NODE_CHANNEL, isCodeRepositorySnapshot, request),
  updateCodeRepositoryNode: (request: CodeRepositoryUpdateNodeRequest) =>
    invokeCodeRepository(CODE_REPOSITORY_UPDATE_NODE_CHANNEL, isCodeRepositorySnapshot, request),
  deleteCodeRepositoryNode: (request: CodeRepositoryDeleteNodeRequest) =>
    invokeCodeRepository(CODE_REPOSITORY_DELETE_NODE_CHANNEL, isCodeRepositorySnapshot, request),
  importCodeRepositoryFile: (request: CodeRepositoryImportFileRequest) =>
    ipcRenderer.invoke(CODE_REPOSITORY_IMPORT_FILE_CHANNEL, request).then(
      (value: unknown) => {
        if (value === null) return null;
        return isCodeRepositoryResult(value, isCodeRepositoryImportResult)
          ? value
          : invalidCodeRepositoryResponse<CodeRepositoryImportResult>(
              'Invalid response from the Code Repository service.',
            );
      },
      () =>
        invalidCodeRepositoryResponse<CodeRepositoryImportResult>(
          'Unable to reach the Code Repository service.',
        ),
    ),
  exportCodeRepositoryXml: () =>
    ipcRenderer.invoke(CODE_REPOSITORY_EXPORT_XML_CHANNEL).then(
      (value: unknown) => {
        if (value === null) return null;
        return isCodeRepositoryResult(value, isCodeRepositoryExportFileResult)
          ? value
          : invalidCodeRepositoryResponse<CodeRepositoryExportFileResult>(
              'Invalid response from the Code Repository service.',
            );
      },
      () =>
        invalidCodeRepositoryResponse<CodeRepositoryExportFileResult>(
          'Unable to reach the Code Repository service.',
        ),
    ),
  retryCodeRepository: () =>
    invokeCodeRepository(CODE_REPOSITORY_RETRY_CHANNEL, isCodeRepositoryStatus),
  onCodeRepositoryChanged: (callback: (event: CodeRepositoryChangedEvent) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, value: unknown) => {
      if (isCodeRepositoryChangedEvent(value)) callback(value);
    };
    ipcRenderer.on(CODE_REPOSITORY_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(CODE_REPOSITORY_CHANGED_CHANNEL, handler);
    };
  },

  // File operations
  openFile: () => ipcRenderer.invoke('open-file'),
  openFilePath: (filePath: string) => ipcRenderer.invoke('open-file-path', filePath),
  newFile: () => ipcRenderer.invoke('new-file'),
  openBsbFileSelector: (currentValue?: string) =>
    ipcRenderer.invoke('open-bsb-file-selector', currentValue),
  setBsbFileSelectorPath: (filePath: string) =>
    ipcRenderer.invoke('set-bsb-file-selector-path', filePath),
  copyBsbFileSelectorToMediaFolder: (currentValue?: string) =>
    ipcRenderer.invoke('copy-bsb-file-selector-to-media-folder', currentValue),
  setRecentFiles: (files: string[]) =>
    ipcRenderer.invoke('set-recent-files', files) as Promise<string[]>,
  saveFile: () => ipcRenderer.invoke('save-file'),
  saveFileAs: () => ipcRenderer.invoke('save-file-as'),
  startMidiImport: () => ipcRenderer.invoke('start-midi-import') as Promise<MidiImportStartResult>,
  commitMidiImport: (token: string, settings: MidiImportSettings[]) =>
    ipcRenderer.invoke('commit-midi-import', token, settings) as Promise<MidiImportCommitResult>,
  cancelMidiImport: (token: string) =>
    ipcRenderer.invoke('cancel-midi-import', token) as Promise<void>,

  // Project document
  getProjectDocument: () =>
    ipcRenderer.invoke('get-project-document') as Promise<ProjectEditorSnapshot | null>,
  previewClipPlacement: (request: ClipPlacementPreviewRequest) =>
    ipcRenderer.invoke('preview-clip-placement', request) as Promise<ClipPlacementPreviewResponse>,
  updateProjectDocument: (patch: ProjectDocumentPatch) =>
    ipcRenderer.invoke('update-project-document', patch) as Promise<ProjectEditorSnapshot | null>,
  focusEffectEditor: (request: EffectEditorRequest) =>
    ipcRenderer.invoke('focus-effect-editor', request) as Promise<boolean>,
  openEffectEditor: (request: EffectEditorRequest) =>
    ipcRenderer.invoke('open-effect-editor', request) as Promise<void>,
  openEffectInterface: (request: EffectEditorRequest) =>
    ipcRenderer.invoke('open-effect-interface', request) as Promise<void>,
  openTrackInstrumentEditor: (request: TrackInstrumentEditorRequest) =>
    ipcRenderer.invoke('open-track-instrument-editor', request) as Promise<void>,
  focusTrackInstrumentEditor: (request: TrackInstrumentEditorRequest) =>
    ipcRenderer.invoke('focus-track-instrument-editor', request) as Promise<boolean>,
  showTrackInstrumentCsoundOutput: (request: TrackInstrumentEditorRequest) =>
    ipcRenderer.invoke('show-track-instrument-csound-output', request) as Promise<boolean>,
  getTrackInstrumentEditorDocument: (request: TrackInstrumentEditorRequest) =>
    ipcRenderer.invoke(
      'get-track-instrument-editor-document',
      request,
    ) as Promise<TrackInstrumentEditorSnapshot | null>,
  updateTrackInstrumentEditorDocument: (request: TrackInstrumentEditorPatchRequest) =>
    ipcRenderer.invoke(
      'update-track-instrument-editor-document',
      request,
    ) as Promise<TrackInstrumentEditorPatchResult>,
  getTrackInstrumentRuntimeStatus: async (
    request: TrackInstrumentEditorRequest,
  ): Promise<TrackInstrumentRuntimeStatus | null> => {
    const status = await ipcRenderer.invoke(TRACK_INSTRUMENT_RUNTIME_STATUS_QUERY_CHANNEL, request);
    return isTrackInstrumentRuntimeStatus(status) ? status : null;
  },
  subscribeTrackInstrumentRuntimeStatus: async (
    request: TrackInstrumentEditorRequest,
    callback: (status: TrackInstrumentRuntimeStatus) => void,
  ): Promise<{
    status: TrackInstrumentRuntimeStatus;
    unsubscribe: () => Promise<void>;
  } | null> => {
    const handler = (_event: Electron.IpcRendererEvent, raw: unknown) => {
      if (isTrackInstrumentRuntimeStatus(raw)) callback(raw);
    };
    ipcRenderer.on(TRACK_INSTRUMENT_RUNTIME_STATUS_CHANGED_CHANNEL, handler);

    let status: TrackInstrumentRuntimeStatus | null = null;
    try {
      const response: unknown = await ipcRenderer.invoke(
        TRACK_INSTRUMENT_RUNTIME_STATUS_SUBSCRIBE_CHANNEL,
        request,
      );
      if (!isTrackInstrumentRuntimeStatus(response)) {
        ipcRenderer.removeListener(TRACK_INSTRUMENT_RUNTIME_STATUS_CHANGED_CHANNEL, handler);
        return null;
      }
      status = response;
    } catch (error) {
      ipcRenderer.removeListener(TRACK_INSTRUMENT_RUNTIME_STATUS_CHANGED_CHANNEL, handler);
      throw error;
    }

    let active = true;
    const unsubscribe = async (): Promise<void> => {
      if (!active) return;
      active = false;
      ipcRenderer.removeListener(TRACK_INSTRUMENT_RUNTIME_STATUS_CHANGED_CHANNEL, handler);
      try {
        await ipcRenderer.invoke(TRACK_INSTRUMENT_RUNTIME_STATUS_UNSUBSCRIBE_CHANNEL, request);
      } catch {
        // The renderer listener is already removed when the host is closing.
      }
    };
    return { status, unsubscribe };
  },
  getEffectEditorDocument: (request: EffectEditorRequest) =>
    ipcRenderer.invoke(
      'get-effect-editor-document',
      request,
    ) as Promise<EffectEditorSnapshot | null>,
  updateEffectEditorDocument: (request: EffectEditorPatchRequest) =>
    ipcRenderer.invoke(
      'update-effect-editor-document',
      request,
    ) as Promise<EffectEditorSnapshot | null>,
  commitProjectDocumentPatches: (
    patches: ProjectDocumentPatch[],
    metadata?: ProjectDocumentCommitMetadata,
  ) =>
    ipcRenderer.invoke(
      'commit-project-document-patches',
      patches,
      metadata,
    ) as Promise<ProjectDocumentCommitReceipt>,

  // Project History
  syncHistoryAvailability: (projection: FocusedHistoryAvailability) =>
    ipcRenderer.send(PROJECT_HISTORY_AVAILABILITY_CHANNEL, projection),
  commitProjectHistory: (request: ProjectHistoryCommitRequest): Promise<ProjectHistoryResponse> =>
    ipcRenderer.invoke(PROJECT_HISTORY_COMMIT_CHANNEL, request) as Promise<ProjectHistoryResponse>,
  undoProjectHistory: (request: ProjectHistoryUndoRequest): Promise<ProjectHistoryResponse> =>
    ipcRenderer.invoke(PROJECT_HISTORY_UNDO_CHANNEL, request) as Promise<ProjectHistoryResponse>,
  redoProjectHistory: (request: ProjectHistoryRedoRequest): Promise<ProjectHistoryResponse> =>
    ipcRenderer.invoke(PROJECT_HISTORY_REDO_CHANNEL, request) as Promise<ProjectHistoryResponse>,
  readProjectHistory: (request?: ProjectHistoryReadRequest): Promise<ProjectHistoryReadResponse> =>
    ipcRenderer.invoke(
      PROJECT_HISTORY_READ_CHANNEL,
      request,
    ) as Promise<ProjectHistoryReadResponse>,
  readProjectHistoryEntries: (
    request?: ProjectHistoryReadRequest,
  ): Promise<ProjectHistoryEntriesResponse> =>
    ipcRenderer.invoke(
      PROJECT_HISTORY_ENTRIES_CHANNEL,
      request,
    ) as Promise<ProjectHistoryEntriesResponse>,
  registerHistoryParticipant: (
    request: RegisterHistoryParticipantRequest,
  ): Promise<RegisterHistoryParticipantResponse> =>
    ipcRenderer.invoke(
      PROJECT_HISTORY_REGISTER_PARTICIPANT_CHANNEL,
      request,
    ) as Promise<RegisterHistoryParticipantResponse>,
  unregisterHistoryParticipant: (
    request: UnregisterHistoryParticipantRequest,
  ): Promise<ProjectHistoryControlResponse> =>
    ipcRenderer.invoke(
      PROJECT_HISTORY_UNREGISTER_PARTICIPANT_CHANNEL,
      request,
    ) as Promise<ProjectHistoryControlResponse>,
  acknowledgeHistoryBoundary: (
    ack: PrepareHistoryBoundaryAck,
  ): Promise<ProjectHistoryControlResponse> =>
    ipcRenderer.invoke(
      PROJECT_HISTORY_BOUNDARY_ACK_CHANNEL,
      ack,
    ) as Promise<ProjectHistoryControlResponse>,
  cancelOversizeProposal: (
    request: CancelOversizeProposalRequest,
  ): Promise<ProjectHistoryControlResponse> =>
    ipcRenderer.invoke(
      PROJECT_HISTORY_CANCEL_OVERSIZE_CHANNEL,
      request,
    ) as Promise<ProjectHistoryControlResponse>,

  // Spec 092: visible-only BlueX7 effective-value readback. The main
  // process fails closed for stale sessions, stopped playback, and missing
  // owners; results are disposable display state and never mutate project
  // snapshots.
  getBlueX7EffectiveValues: (
    request: BlueX7EffectiveValuesRequest,
  ): Promise<BlueX7EffectiveValuesResult> =>
    ipcRenderer.invoke('blue-x7-effective-values', request) as Promise<BlueX7EffectiveValuesResult>,
  getAudioFileMetadata: (filePath: string, owner?: ProjectAudioOwner) =>
    ipcRenderer.invoke(
      'get-audio-file-metadata',
      filePath,
      ...(owner === undefined ? [] : [owner]),
    ) as Promise<(AudioFileMetadata & { mediaIdentity?: string }) | null>,
  readAudioFileBytes: (filePath: string, owner?: ProjectAudioOwner, expectedIdentity?: string) =>
    ipcRenderer.invoke(
      'read-audio-file-bytes',
      filePath,
      ...(expectedIdentity !== undefined
        ? [owner, expectedIdentity]
        : owner === undefined
          ? []
          : [owner]),
    ) as Promise<ArrayBuffer | null>,
  readAuthorizedAudioFileBytes: (filePath: string) =>
    ipcRenderer.invoke('read-authorized-audio-file-bytes', filePath) as Promise<ArrayBuffer | null>,
  getScoreObjectEditorDocument: (request: ScoreObjectEditorRequest) =>
    ipcRenderer.invoke(
      'get-score-object-editor-document',
      request,
    ) as Promise<ScoreObjectEditorDocumentSnapshot | null>,
  selectScoreObjectAudioFile: (request?: { currentPath?: string }) =>
    ipcRenderer.invoke(
      'select-score-object-audio-file',
      request,
    ) as Promise<AudioFileSelectionResult>,
  editAudioClipMedia: (
    request: import('../shared/audio-clip-media-edit').AudioClipMediaEditRequest,
  ) =>
    ipcRenderer.invoke('edit-audio-clip-media', request) as Promise<
      import('../shared/audio-clip-media-edit').AudioClipMediaEditResult
    >,
  saveFrozenSoundObjectCopy: (request: { frozenWaveFileName: string }) =>
    ipcRenderer.invoke(
      'save-frozen-sound-object-copy',
      request,
    ) as Promise<FrozenSoundObjectSaveCopyResult>,
  getNamedChainNames: () => ipcRenderer.invoke('get-named-chain-names') as Promise<string[]>,
  getNamedChain: (name: string) =>
    ipcRenderer.invoke('get-named-chain', name) as Promise<NoteProcessorChainSnapshot | null>,
  testScoreObject: (request: ScoreObjectEditorRequest) =>
    ipcRenderer.invoke('test-score-object', request) as Promise<ScoreObjectTestResult>,
  testExternalSoundObject: (request: ScoreObjectEditorRequest) =>
    ipcRenderer.invoke('test-external-sound-object', request) as Promise<ScoreObjectTestResult>,
  testJavascriptSoundObject: (request: ScoreObjectEditorRequest) =>
    ipcRenderer.invoke('test-javascript-sound-object', request) as Promise<ScoreObjectTestResult>,
  testPythonInstrument: (request: { code: string; assignmentId?: string }) =>
    ipcRenderer.invoke('test-python-instrument', request) as Promise<{
      ok: boolean;
      output: string;
      error?: string;
    }>,
  openReplConsole: (request: ReplConsoleOpenRequest) =>
    ipcRenderer.invoke(REPL_CONSOLE_OPEN_CHANNEL, request) as Promise<ReplConsoleOpenResult>,
  evaluateReplConsole: (request: ReplConsoleEvaluateRequest) =>
    ipcRenderer.invoke(
      REPL_CONSOLE_EVALUATE_CHANNEL,
      request,
    ) as Promise<ReplConsoleEvaluateResult>,
  reinitializeReplConsole: (request: ReplConsoleReinitializeRequest) =>
    ipcRenderer.invoke(
      REPL_CONSOLE_REINITIALIZE_CHANNEL,
      request,
    ) as Promise<ReplConsoleReinitializeResult>,
  closeReplConsole: (request: ReplConsoleCloseRequest) =>
    ipcRenderer.invoke(REPL_CONSOLE_CLOSE_CHANNEL, request) as Promise<ReplConsoleCloseResult>,
  reinitializeClojureRuntime: () =>
    ipcRenderer.invoke('java-runtime:reinitialize') as Promise<{ ok: boolean; error?: string }>,
  reinitializeJythonRuntime: () =>
    ipcRenderer.invoke('java-runtime:reinitialize-jython') as Promise<{
      ok: boolean;
      error?: string;
    }>,
  reinitializeJavaScriptRuntime: () =>
    ipcRenderer.invoke(
      JAVASCRIPT_RUNTIME_REINITIALIZE_CHANNEL,
    ) as Promise<ScriptRuntimeReinitializeResult>,
  getNestedPolyObjectSnapshot: (location: ScoreObjectLocationRef) =>
    ipcRenderer.invoke(
      'get-nested-poly-object-snapshot',
      location,
    ) as Promise<PolyObjectLayerGroupSnapshot | null>,
  sendBsbRealtimeControlUpdate: (update: BsbRealtimeControlUpdate) =>
    ipcRenderer.invoke('send-bsb-realtime-control-update', update) as Promise<void>,
  sendMixerRealtimeLevelUpdate: (
    update: import('../shared/project-editor').MixerRealtimeLevelUpdate,
  ) =>
    ipcRenderer.invoke('send-mixer-realtime-level-update', update) as Promise<
      import('../shared/project-editor').MixerRealtimeLevelResult
    >,
  sendMixerRealtimePanUpdate: (update: import('../shared/project-editor').MixerRealtimePanUpdate) =>
    ipcRenderer.invoke('send-mixer-realtime-pan-update', update) as Promise<
      import('../shared/project-editor').MixerRealtimePanResult
    >,
  sendMixerRealtimeSendUpdate: (
    update: import('../shared/project-editor').MixerRealtimeSendUpdate,
  ) =>
    ipcRenderer.invoke('send-mixer-realtime-send-update', update) as Promise<
      import('../shared/project-editor').MixerRealtimeLevelResult
    >,
  sendEffectRealtimeUpdate: (update: import('../shared/project-editor').EffectRealtimeUpdate) =>
    ipcRenderer.invoke('send-effect-realtime-update', update) as Promise<void>,

  // Clipboard
  readClipboardText: () => ipcRenderer.invoke('clipboard:read-text') as Promise<string>,
  writeClipboardText: (text: string) =>
    ipcRenderer.invoke('clipboard:write-text', text) as Promise<void>,

  // Playback
  togglePlay: () => ipcRenderer.invoke('toggle-play'),
  restartPlayback: () => ipcRenderer.invoke('restart-playback') as Promise<boolean>,
  stopPlayback: () => ipcRenderer.invoke('stop-playback'),
  controlRuntimeScore: (request: RuntimeScoreControlRequest) =>
    ipcRenderer.invoke(
      RUNTIME_SCORE_CONTROL_CHANNEL,
      request,
    ) as Promise<RuntimeScoreControlResult>,
  syncFollowPlaybackState: (enabled: boolean) =>
    ipcRenderer.send('sync-follow-playback-state', enabled),
  syncAuditionScoreObjectAvailability: (canAudition: boolean) =>
    ipcRenderer.send('sync-audition-score-object-availability', canAudition),
  auditionScoreObjects: (objectIds: string[] | { librarySessionId: string }) =>
    ipcRenderer.invoke('audition-score-objects', objectIds) as Promise<boolean>,

  // Project info
  getProjectInfo: () => ipcRenderer.invoke('get-project-info'),

  // SoundFont Viewer
  getPathForFile: (file: File) => webUtils.getPathForFile(file),
  selectSoundFontFile: () =>
    ipcRenderer.invoke(SOUND_FONT_FILE_SELECT_CHANNEL) as Promise<string | null>,
  inspectSoundFont: (filePath: string) =>
    ipcRenderer.invoke(SOUND_FONT_INSPECT_CHANNEL, filePath) as Promise<SoundFontInfo>,

  // File Manager (SPEC 076)
  getFileManagerRoots: () =>
    ipcRenderer.invoke(FILE_MANAGER_GET_ROOTS_CHANNEL) as Promise<FileManagerRootSnapshot[]>,
  listFileManagerDirectory: (request: { path: string }) =>
    ipcRenderer.invoke(
      FILE_MANAGER_LIST_DIRECTORY_CHANNEL,
      request,
    ) as Promise<FileManagerDirectoryResult>,
  validateFileManagerDirectory: (request: { path: string }) =>
    ipcRenderer.invoke(
      FILE_MANAGER_VALIDATE_DIRECTORY_CHANNEL,
      request,
    ) as Promise<FileManagerValidateDirectoryResult>,
  commitAudioFileDrop: async (
    intent: CommitAudioFileDropIntent,
  ): Promise<CommitAudioFileDropResult> => {
    const rejected: CommitAudioFileDropResult = {
      status: 'rejected',
      code: 'untrusted-source',
      message: 'Choose one audio file to drop on Score.',
    };
    try {
      const { source, ...target } = intent;
      if (Object.keys(source).length !== 2) return rejected;
      const sourcePath =
        source.kind === 'external-os' && Object.hasOwn(source, 'file')
          ? webUtils.getPathForFile(source.file)
          : source.kind === 'file-manager' && Object.hasOwn(source, 'path')
            ? source.path
            : undefined;
      const request = { ...target, sourceKind: source.kind, sourcePath };
      if (isCommitAudioFileDropRequest(request)) {
        return ipcRenderer.invoke(
          COMMIT_AUDIO_FILE_DROP_CHANNEL,
          request,
        ) as Promise<CommitAudioFileDropResult>;
      }
    } catch {
      // Electron throws when the external source is not a File.
    }
    return rejected;
  },
  importAudioClip: async (intent: AudioClipImportIntent): Promise<AudioClipImportResult> => {
    const rejected: AudioClipImportResult = {
      status: 'rejected',
      message: 'Choose one audio file and a valid Clips bin.',
    };
    try {
      const source = intent?.source;
      let request: unknown = intent;
      if (source?.kind === 'external-os') {
        if (Object.keys(source).length !== 2 || !Object.hasOwn(source, 'file')) return rejected;
        request = {
          ...intent,
          source: { kind: source.kind, path: webUtils.getPathForFile(source.file) },
        };
      }
      if (isAudioClipImportRequest(request)) {
        return ipcRenderer.invoke(
          IMPORT_AUDIO_CLIP_CHANNEL,
          request,
        ) as Promise<AudioClipImportResult>;
      }
    } catch {
      // Electron throws when the external source is not a File.
    }
    return rejected;
  },

  // About
  getAppMetadata: () => ipcRenderer.invoke(APP_METADATA_GET_CHANNEL) as Promise<AppMetadata>,
  closeAboutWindow: () => ipcRenderer.invoke(ABOUT_WINDOW_CLOSE_CHANNEL) as Promise<boolean>,

  // CSD generation
  generateCsdToScreen: () => ipcRenderer.invoke('generate-csd-to-screen'),
  generateRealtimeCsdToScreen: () => ipcRenderer.invoke('generate-realtime-csd-to-screen'),
  generateCsdToDisk: () => ipcRenderer.invoke('generate-csd-to-disk'),

  // UDO import/export
  importBlueUdo: () => ipcRenderer.invoke('import-blue-udo'),
  importCsoundUdo: () => ipcRenderer.invoke('import-csound-udo'),
  exportBlueUdo: (xmlText: string) => ipcRenderer.invoke('export-blue-udo', xmlText),
  exportCsoundUdo: (codeText: string, udoName: string) =>
    ipcRenderer.invoke('export-csound-udo', codeText, udoName),
  importArrangementInstrument: () =>
    ipcRenderer.invoke('import-arrangement-instrument') as Promise<string | null>,
  exportArrangementInstrument: (assignmentId: string) =>
    ipcRenderer.invoke('export-arrangement-instrument', assignmentId) as Promise<void>,
  importPresetFile: () => ipcRenderer.invoke('import-preset-file') as Promise<string | null>,
  exportPresetFile: (xmlText: string, presetName: string) =>
    ipcRenderer.invoke('export-preset-file', xmlText, presetName) as Promise<void>,
  exportScoreObject: (xmlText: string, objectName: string) =>
    ipcRenderer.invoke(
      'export-score-object',
      xmlText,
      objectName,
    ) as Promise<ScoreObjectExportResult>,
  importScoreObject: () =>
    ipcRenderer.invoke('import-score-object') as Promise<ScoreObjectImportResult | null>,
  readScoreObjectXml: (target: ScoreObjectEditorTargetSnapshot) =>
    ipcRenderer.invoke('read-score-object-xml', target) as Promise<string | null>,

  // Csound RC
  readCsoundRC: () =>
    ipcRenderer.invoke('read-csoundrc') as Promise<{ filePath: string; content: string }>,
  writeCsoundRC: (text: string) =>
    ipcRenderer.invoke('write-csoundrc', text) as Promise<{ success: boolean; filePath: string }>,

  // Event listeners
  onProjectLoaded: (callback: (info: ProjectLoadedPayload) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, info: unknown) =>
      callback(info as ProjectLoadedPayload);
    ipcRenderer.on('project-loaded', handler);
    return () => {
      ipcRenderer.removeListener('project-loaded', handler);
    };
  },
  onProjectClosed: (callback: () => void) => {
    const handler = () => callback();
    ipcRenderer.on('project-closed', handler);
    return () => {
      ipcRenderer.removeListener('project-closed', handler);
    };
  },
  onPlaybackStatus: (callback: (status: unknown) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, status: unknown) => callback(status);
    ipcRenderer.on('playback-status', handler);
    return () => {
      ipcRenderer.removeListener('playback-status', handler);
    };
  },
  requestClipPlayback: (request: ClipPlaybackRequest): Promise<ClipPlaybackResult> =>
    ipcRenderer.invoke(CLIP_PLAYBACK_REQUEST, request),
  requestSharedPlayback: (request: SharedPlaybackIntent): Promise<ClipPlaybackResult> =>
    ipcRenderer.invoke(SHARED_PLAYBACK_INTENT, request),
  getSharedPlaybackStatus: (): Promise<SharedPlaybackStatus> =>
    ipcRenderer.invoke(SHARED_PLAYBACK_READ),
  getLiveOrchestraStatus: async (): Promise<LiveOrchestraStatusSnapshot | null> => {
    const value: unknown = await ipcRenderer.invoke(LIVE_ORCHESTRA_READ);
    return isLiveOrchestraStatusSnapshot(value) ? value : null;
  },
  onLiveOrchestraStatus: (callback: (snapshot: LiveOrchestraStatusSnapshot | null) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, value: unknown) => {
      if (value === null || isLiveOrchestraStatusSnapshot(value)) callback(value);
    };
    ipcRenderer.on(LIVE_ORCHESTRA_STATUS, handler);
    return () => {
      ipcRenderer.removeListener(LIVE_ORCHESTRA_STATUS, handler);
    };
  },
  applyLiveOrchestra: async (
    request: LiveOrchestraApplyRequest,
  ): Promise<LiveOrchestraApplyResult> => {
    const value: unknown = await ipcRenderer.invoke(LIVE_ORCHESTRA_APPLY, request);
    if (isLiveOrchestraApplyResult(value)) return value;
    throw new Error('Apply to Audio returned an invalid response.');
  },
  onSharedPlaybackStatus: (callback: (status: SharedPlaybackStatus) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, status: SharedPlaybackStatus) =>
      callback(status);
    ipcRenderer.on(SHARED_PLAYBACK_STATUS, handler);
    return () => ipcRenderer.removeListener(SHARED_PLAYBACK_STATUS, handler);
  },
  getClipPlaybackStatus: async (): Promise<ClipPlaybackStatus> => {
    const status: unknown = await ipcRenderer.invoke(CLIP_PLAYBACK_READ);
    if (!isClipPlaybackStatus(status)) {
      throw new Error('Invalid clip playback status payload');
    }
    return status;
  },
  readClipEligibility: async (
    request: ClipEligibilityRequest,
    requestId: string,
  ): Promise<ClipEligibilityResult> => {
    const result: unknown = await ipcRenderer.invoke(CLIP_ELIGIBILITY_READ, request, requestId);
    if (!isClipEligibilityResult(result, request)) {
      throw new Error('Invalid clip eligibility result payload');
    }
    return result;
  },
  cancelClipEligibility: (requestId: string): Promise<void> =>
    ipcRenderer.invoke(CLIP_ELIGIBILITY_CANCEL, requestId),
  onClipPlaybackStatus: (callback: (status: ClipPlaybackStatus) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, status: unknown) => {
      if (isClipPlaybackStatus(status)) callback(status);
    };
    ipcRenderer.on(CLIP_PLAYBACK_STATUS, handler);
    return () => {
      ipcRenderer.removeListener(CLIP_PLAYBACK_STATUS, handler);
    };
  },
  onRuntimeScoreStatus: (callback: (status: RuntimeScorePlaybackStatus) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, status: RuntimeScorePlaybackStatus) =>
      callback(status);
    ipcRenderer.on(RUNTIME_SCORE_STATUS_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(RUNTIME_SCORE_STATUS_CHANNEL, handler);
    };
  },
  onPlaybackClock: (callback: (clock: PlaybackClockSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, clock: unknown) =>
      callback(clock as PlaybackClockSnapshot);
    ipcRenderer.on('playback-clock', handler);
    return () => {
      ipcRenderer.removeListener('playback-clock', handler);
    };
  },
  onPlaybackError: (
    callback: (error: string, layoutDiagnostic?: AudioLayoutDiagnostic) => void,
  ) => {
    const handler = (_event: Electron.IpcRendererEvent, error: unknown) => {
      if (isAudioLayoutErrorPayload(error)) {
        callback(error.message, error.layoutDiagnostic);
      } else if (typeof error === 'string') {
        callback(error);
      } else {
        callback('Playback failed');
      }
    };
    ipcRenderer.on('playback-error', handler);
    return () => {
      ipcRenderer.removeListener('playback-error', handler);
    };
  },
  onMeterBindingMap: (callback: (map: MeterBindingMapPayload) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, map: unknown) =>
      callback(map as MeterBindingMapPayload);
    ipcRenderer.on('meter-binding-map', handler);
    return () => {
      ipcRenderer.removeListener('meter-binding-map', handler);
    };
  },
  onMeterFrame: (callback: (frame: MeterFramePayload) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, frame: unknown) =>
      callback(frame as MeterFramePayload);
    ipcRenderer.on('meter-frame', handler);
    return () => {
      ipcRenderer.removeListener('meter-frame', handler);
    };
  },
  onMeterReset: (callback: () => void) => {
    const handler = () => callback();
    ipcRenderer.on('meter-reset', handler);
    return () => {
      ipcRenderer.removeListener('meter-reset', handler);
    };
  },
  onNativeMenuCommand: (callback: (command: NativeMenuCommand) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, command: unknown) =>
      callback(command as NativeMenuCommand);
    ipcRenderer.on('native-menu-command', handler);
    return () => {
      ipcRenderer.removeListener('native-menu-command', handler);
    };
  },
  onSaveComplete: (callback: (info: unknown) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, info: unknown) => callback(info);
    ipcRenderer.on('save-complete', handler);
    return () => {
      ipcRenderer.removeListener('save-complete', handler);
    };
  },
  onSaveError: (callback: (error: string) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, error: unknown) =>
      callback(error as string);
    ipcRenderer.on('save-error', handler);
    return () => {
      ipcRenderer.removeListener('save-error', handler);
    };
  },

  onEngineOutput: (callback: (payload: EngineOutputPayload) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      callback(payload as EngineOutputPayload);
    ipcRenderer.on('engine-output', handler);
    return () => {
      ipcRenderer.removeListener('engine-output', handler);
    };
  },
  onEngineOutputSelect: (callback: (payload: { tabName: string }) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      callback(payload as { tabName: string });
    ipcRenderer.on('engine-output-select', handler);
    return () => {
      ipcRenderer.removeListener('engine-output-select', handler);
    };
  },
  onEngineOutputReset: (callback: (payload: { tabName: string }) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      callback(payload as { tabName: string });
    ipcRenderer.on('engine-output-reset', handler);
    return () => {
      ipcRenderer.removeListener('engine-output-reset', handler);
    };
  },
  onGeneratedCsd: (callback: (csdText: string) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, csdText: unknown) =>
      callback(csdText as string);
    ipcRenderer.on('generated-csd', handler);
    return () => {
      ipcRenderer.removeListener('generated-csd', handler);
    };
  },
  onGeneratedCsdError: (
    callback: (error: string, layoutDiagnostic?: AudioLayoutDiagnostic) => void,
  ) => {
    const handler = (_event: Electron.IpcRendererEvent, error: unknown) => {
      if (isAudioLayoutErrorPayload(error)) {
        callback(error.message, error.layoutDiagnostic);
      } else if (typeof error === 'string') {
        callback(error);
      } else {
        callback('CSD generation failed');
      }
    };
    ipcRenderer.on('generated-csd-error', handler);
    return () => {
      ipcRenderer.removeListener('generated-csd-error', handler);
    };
  },
  onEngineRecoveryStatus: (callback: (status: EngineRecoveryStatus) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, raw: unknown) => {
      const decoded = decodeEngineRecoveryStatus(raw);
      if (decoded) {
        callback(decoded);
      }
    };
    ipcRenderer.on(ENGINE_RECOVERY_STATUS_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(ENGINE_RECOVERY_STATUS_CHANNEL, handler);
    };
  },

  // Blue Live
  sendBlueLiveAllNotesOff: (sessionId: number) =>
    ipcRenderer.invoke('blue-live:all-notes-off', sessionId),
  auditionPianoRoll: (request: PianoRollAuditionRequest) =>
    ipcRenderer.invoke('project:audition-piano-roll', request),
  triggerBlueLiveNote: (request: BlueLiveNoteTriggerRequest) =>
    ipcRenderer.invoke('blue-live:trigger-note', request) as Promise<BlueLiveNoteTriggerResult>,
  setBlueLiveRepeat: (armed: boolean, fence: ProjectInputFence) =>
    ipcRenderer.invoke('blue-live:set-repeat', armed, fence) as Promise<{
      ok: boolean;
      message?: string;
    }>,
  triggerBlueLiveObjects: (request: LegacyBlueLiveTriggerRequest, fence?: ProjectInputFence) =>
    ipcRenderer.invoke(
      'blue-live:trigger-objects',
      request,
      fence,
    ) as Promise<LegacyBlueLiveTriggerResult>,
  getBlueLiveStatus: async () =>
    decodeBlueLiveStatusSnapshot(await ipcRenderer.invoke('blue-live:get-status')),
  onBlueLiveStatus: (callback: (snapshot: BlueLiveStatusSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, snapshot: unknown) => {
      if (isBlueLiveStatusSnapshot(snapshot)) callback(snapshot);
    };
    ipcRenderer.on('blue-live-status', handler);
    return () => {
      ipcRenderer.removeListener('blue-live-status', handler);
    };
  },

  // Settings
  openSettingsWindow: () => ipcRenderer.invoke('settings:open'),
  onSettingsCloseRequest: (callback: () => void) => {
    const handler = () => callback();
    ipcRenderer.on(SETTINGS_CLOSE_REQUEST_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(SETTINGS_CLOSE_REQUEST_CHANNEL, handler);
    };
  },
  confirmSettingsClose: () =>
    ipcRenderer.invoke(SETTINGS_CONFIRM_CLOSE_CHANNEL) as Promise<SettingsClosePromptResponse>,
  resolveSettingsClose: (resolution: SettingsCloseResolution) => {
    ipcRenderer.send(SETTINGS_CLOSE_RESPONSE_CHANNEL, resolution);
  },
  getProgramSettings: () =>
    ipcRenderer.invoke('program-settings:get') as Promise<ProgramSettingsSnapshot>,
  saveProgramSettings: (snapshot: ProgramSettingsSnapshot, saveProjectAudioLifetime?: boolean) =>
    ipcRenderer.invoke(
      'program-settings:save',
      snapshot,
      saveProjectAudioLifetime,
    ) as Promise<ProgramSettingsSaveResult>,
  resetProgramSettingsPanel: (panel: ProgramSettingsPanelId) =>
    ipcRenderer.invoke('program-settings:reset-panel', panel) as Promise<ProgramSettingsSnapshot>,
  getProgramSettingsUsageMatrix: () =>
    ipcRenderer.invoke('program-settings:usage-matrix') as Promise<UsageParityMatrixEntry[]>,
  syncLegacyRendererSettings: (snapshot: LegacyRendererSettingsSnapshot) =>
    ipcRenderer.invoke(
      'program-settings:sync-legacy-renderer-settings',
      snapshot,
    ) as Promise<ProgramSettingsSnapshot>,
  updatePlaybackPreferences: (patch: PlaybackPreferencePatch) =>
    ipcRenderer.invoke(
      'program-settings:update-playback-preferences',
      patch,
    ) as Promise<ProgramSettingsSaveResult>,
  probeEngineRuntime: (request?: EngineProbeRequest) =>
    ipcRenderer.invoke('engine-runtime:probe', request) as Promise<EngineProbeResult>,
  queryCsoundIo: (request?: CsoundIoQueryRequest) =>
    ipcRenderer.invoke('engine-runtime:query-csound-io', request) as Promise<CsoundIoQueryResult>,
  openCsoundManual: (request: OpenCsoundManualRequest) =>
    ipcRenderer.invoke(CSOUND_MANUAL_OPEN_CHANNEL, request) as Promise<OpenCsoundManualResult>,

  // OSC Control
  getOscServerSnapshot: () =>
    ipcRenderer.invoke(OSC_CONTROL_GET_SNAPSHOT_CHANNEL) as Promise<OscServerRuntimeSnapshot>,
  onOscServerSnapshot: (callback: (snapshot: OscServerRuntimeSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, snapshot: unknown) => {
      if (isOscServerRuntimeSnapshot(snapshot)) callback(snapshot);
    };
    ipcRenderer.on(OSC_CONTROL_SNAPSHOT_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(OSC_CONTROL_SNAPSHOT_CHANGED_CHANNEL, handler);
    };
  },
  onOscCommand: (callback: (event: OscCommandEvent) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, event: unknown) => {
      if (isOscCommandEvent(event)) callback(event);
    };
    ipcRenderer.on(OSC_CONTROL_COMMAND_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(OSC_CONTROL_COMMAND_CHANNEL, handler);
    };
  },

  // MCP Server
  getMcpServerStatus: async (): Promise<McpServerStatus> => {
    const status = await ipcRenderer.invoke(MCP_SERVER_GET_STATUS_CHANNEL);
    if (!isMcpServerStatus(status)) {
      throw new Error('Invalid MCP server status payload.');
    }
    return status;
  },
  onMcpServerStatus: (callback: (status: McpServerStatus) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, status: unknown) => {
      if (isMcpServerStatus(status)) callback(status);
    };
    ipcRenderer.on(MCP_SERVER_STATUS_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(MCP_SERVER_STATUS_CHANGED_CHANNEL, handler);
    };
  },
  copyMcpCredential: async (): Promise<McpCopyResult> => {
    const result = await ipcRenderer.invoke(MCP_SERVER_COPY_CREDENTIAL_CHANNEL);
    return isMcpCopyResult(result)
      ? result
      : { ok: false, code: 'MCP_UNAVAILABLE', message: 'Invalid MCP copy response.' };
  },
  copyMcpClientConfig: async (target: McpClientConfigTarget): Promise<McpCopyResult> => {
    if (!isMcpClientConfigTarget(target)) {
      return { ok: false, code: 'MCP_UNAVAILABLE', message: 'Unsupported MCP client target.' };
    }
    const result = await ipcRenderer.invoke(MCP_SERVER_COPY_CLIENT_CONFIG_CHANNEL, target);
    return isMcpCopyResult(result)
      ? result
      : { ok: false, code: 'MCP_UNAVAILABLE', message: 'Invalid MCP copy response.' };
  },
  rotateMcpCredential: async (): Promise<McpRotateResult> => {
    const result = await ipcRenderer.invoke(MCP_SERVER_ROTATE_CREDENTIAL_CHANNEL);
    return isMcpRotateResult(result)
      ? result
      : {
          ok: false,
          code: 'ROTATION_FAILED',
          message: 'Invalid MCP credential rotation response.',
        };
  },

  // Window Layout
  getWindowLayout: () =>
    ipcRenderer.invoke('window-layout:get') as Promise<WindowLayoutSettingsSnapshot>,
  updateWindowLayout: (request: WindowLayoutUpdateRequest) =>
    ipcRenderer.invoke('window-layout:update', request) as Promise<WindowLayoutSettingsSnapshot>,
  resetWindows: () =>
    ipcRenderer.invoke('window-layout:reset') as Promise<WindowLayoutSettingsSnapshot>,
  getDisplayWorkAreas: () =>
    ipcRenderer.invoke(WINDOW_LAYOUT_DISPLAY_WORK_AREAS_CHANNEL) as Promise<DisplayWorkArea[]>,
  onWindowLayoutReset: (callback: () => void) => {
    const handler = () => callback();
    ipcRenderer.on(WINDOW_LAYOUT_RESET_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(WINDOW_LAYOUT_RESET_CHANNEL, handler);
    };
  },

  // Workbench windows (Float/Dock parity, SPEC 055)
  registerWorkbenchWindow: (request: WorkbenchWindowRegisterRequest) =>
    ipcRenderer.invoke(
      WORKBENCH_WINDOW_REGISTER_CHANNEL,
      request,
    ) as Promise<WorkbenchWindowRegisterResponse>,
  updateWorkbenchOwnership: (update: WorkbenchWindowOwnershipUpdate) =>
    ipcRenderer.send(WORKBENCH_WINDOW_UPDATE_OWNERSHIP_CHANNEL, update),
  revealWorkbenchPanel: (request: WorkbenchRevealPanelRequest) =>
    ipcRenderer.invoke(
      WORKBENCH_WINDOW_REVEAL_PANEL_CHANNEL,
      request,
    ) as Promise<WorkbenchRevealPanelResult>,
  requestWorkbenchWindowClose: (request: WorkbenchWindowCloseRequest) =>
    ipcRenderer.invoke(
      WORKBENCH_WINDOW_REQUEST_CLOSE_CHANNEL,
      request,
    ) as Promise<WorkbenchWindowCloseResult>,
  dockFloatingGroup: (request: DockFloatingGroupRequest) =>
    ipcRenderer.invoke(
      WORKBENCH_WINDOW_DOCK_GROUP_CHANNEL,
      request,
    ) as Promise<DockFloatingGroupResult>,
  onProjectDocumentUpdated: (callback: (event: ProjectDocumentUpdatedEvent) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) =>
      isProjectDocumentUpdatedEvent<ProjectEditorSnapshot>(payload) && callback(payload);
    ipcRenderer.on(PROJECT_DOCUMENT_UPDATED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(PROJECT_DOCUMENT_UPDATED_CHANNEL, handler);
    };
  },
  onPrepareHistoryBoundary: (callback: (event: PrepareHistoryBoundaryEvent) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) => {
      if (isPrepareHistoryBoundaryEvent(payload)) callback(payload);
    };
    ipcRenderer.on(PROJECT_HISTORY_BOUNDARY_PREPARE_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(PROJECT_HISTORY_BOUNDARY_PREPARE_CHANNEL, handler);
    };
  },
  onReleaseHistoryBoundary: (callback: (event: ReleaseHistoryBoundaryEvent) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) => {
      if (isReleaseHistoryBoundaryEvent(payload)) callback(payload);
    };
    ipcRenderer.on(PROJECT_HISTORY_BOUNDARY_RELEASE_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(PROJECT_HISTORY_BOUNDARY_RELEASE_CHANNEL, handler);
    };
  },
  onProjectRuntimeOutcome: (callback: (event: ProjectRuntimeOutcomeEvent) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, payload: unknown) => {
      if (isProjectRuntimeOutcomeEvent(payload)) callback(payload);
    };
    ipcRenderer.on(PROJECT_RUNTIME_OUTCOME_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(PROJECT_RUNTIME_OUTCOME_CHANNEL, handler);
    };
  },
  // Evaluate Code
  evaluateCode: (request: import('../shared/project-performance').EvaluateCodeRequest) =>
    ipcRenderer.invoke('engine:evaluate-code', request),

  // Missing Audio Assets
  chooseMissingAudioReplacement: (request: MissingAudioAssetsChooseRequest) =>
    ipcRenderer.invoke('missing-audio-assets:choose-replacement', request) as Promise<
      string | null
    >,
  resolveMissingAudioAssets: (request: MissingAudioAssetsResolveRequest) =>
    ipcRenderer.invoke(
      'missing-audio-assets:resolve',
      request,
    ) as Promise<MissingAudioAssetsResolveResult>,
  dismissMissingAudioAssets: (request: MissingAudioAssetsDismissRequest) =>
    ipcRenderer.invoke('missing-audio-assets:dismiss', request) as Promise<{ ok: boolean }>,

  // Render / Freeze
  renderToDisk: (request: RenderToDiskRequest) =>
    ipcRenderer.invoke('render-to-disk', request) as Promise<RenderOperationResult>,
  freezeScoreObjects: (request: FreezeScoreObjectsRequest) =>
    ipcRenderer.invoke('freeze-score-objects', request) as Promise<FreezeOperationResult>,
  cancelRenderOperation: (request: CancelRenderOperationRequest) =>
    ipcRenderer.invoke('cancel-render-operation', request) as Promise<boolean>,
  onRenderOperationStatus: (callback: (status: RenderOperationStatus) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, status: unknown) => {
      if (isRenderOperationStatus(status)) callback(status);
    };
    ipcRenderer.on(RENDER_OPERATION_STATUS_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(RENDER_OPERATION_STATUS_CHANNEL, handler);
    };
  },
  onFreezeItemStatus: (callback: (item: FreezeItemStatus) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, item: unknown) => {
      if (isFreezeItemStatus(item)) callback(item);
    };
    ipcRenderer.on(FREEZE_ITEM_STATUS_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(FREEZE_ITEM_STATUS_CHANNEL, handler);
    };
  },

  // Audio File Player
  openAudioFile: () => ipcRenderer.invoke('open-audio-file') as Promise<string | null>,
  authorizeAudioFile: (filePath: string) =>
    ipcRenderer.invoke('authorize-audio-file', filePath) as Promise<boolean>,
  getAudioFileStat: (filePath: string) =>
    ipcRenderer.invoke('get-audio-file-stat', filePath) as Promise<{
      size: number;
      mtime: number;
    } | null>,

  // MIDI Input (SPEC 058)
  initializeMidiInputService: () =>
    ipcRenderer.invoke(
      MIDI_INPUT_INITIALIZE_CHANNEL,
    ) as Promise<MidiInputServiceInitialization | null>,
  reportMidiInputServiceSnapshot: (snapshot: MidiInputServiceSnapshot) =>
    ipcRenderer.send(MIDI_INPUT_REPORT_SNAPSHOT_CHANNEL, snapshot),
  acknowledgeMidiInputCommand: (ack: MidiInputCommandAck) =>
    ipcRenderer.send(MIDI_INPUT_COMMAND_ACK_CHANNEL, ack),
  onMidiInputServiceCommand: (callback: (command: MidiInputServiceCommand) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, command: unknown) =>
      callback(command as MidiInputServiceCommand);
    ipcRenderer.on(MIDI_INPUT_SERVICE_COMMAND_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(MIDI_INPUT_SERVICE_COMMAND_CHANNEL, handler);
    };
  },
  getMidiInputServiceSnapshot: () =>
    ipcRenderer.invoke(MIDI_INPUT_GET_SNAPSHOT_CHANNEL) as Promise<MidiInputServiceSnapshot | null>,
  requestMidiInputRescan: () =>
    ipcRenderer.invoke(MIDI_INPUT_REQUEST_RESCAN_CHANNEL) as Promise<{
      accepted: boolean;
      message?: string;
    }>,
  onMidiInputServiceSnapshot: (callback: (snapshot: MidiInputServiceSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, snapshot: unknown) =>
      callback(snapshot as MidiInputServiceSnapshot);
    ipcRenderer.on(MIDI_INPUT_SNAPSHOT_CHANGED_CHANNEL, handler);
    return () => {
      ipcRenderer.removeListener(MIDI_INPUT_SNAPSHOT_CHANGED_CHANNEL, handler);
    };
  },

  // BlueX7 Yamaha SysEx Import (SPEC 081)
  selectBlueX7SysexFile: async () =>
    validateBlueX7SysexReadResult(await ipcRenderer.invoke('blue-x7:import-sysex')),

  // BlueShare (SPEC 117)
  openBlueShare: async () =>
    validateBlueShareResult(await ipcRenderer.invoke(BLUESHARE_CHANNELS.OPEN), isOpenDialogResult),
  getBlueShareAccount: async (contextId: string) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.GET_ACCOUNT, contextId),
      isAccountSessionSnapshot,
    ),
  signInBlueShare: async (
    contextId: string,
    requestId: string,
    email: string,
    password: string,
    rememberMe?: boolean,
  ) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(
        BLUESHARE_CHANNELS.SIGN_IN,
        contextId,
        requestId,
        email,
        password,
        ...(rememberMe === undefined ? [] : [rememberMe]),
      ),
      isAccountSessionSnapshot,
    ),
  signOutBlueShare: async (contextId: string, requestId: string) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.SIGN_OUT, contextId, requestId),
      isSignOutResult,
    ),
  getBlueShareCategories: async (contextId: string, requestId: string, kind: ResourceKind) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.GET_CATEGORIES, contextId, requestId, kind),
      (v): v is readonly Category[] => isCategoryList(v, kind),
    ),
  listBlueShareResources: async (
    contextId: string,
    requestId: string,
    kind: ResourceKind,
    categoryId?: number | null,
    beforeId?: number | null,
  ) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(
        BLUESHARE_CHANNELS.LIST_RESOURCES,
        contextId,
        requestId,
        kind,
        categoryId ?? null,
        beforeId ?? null,
      ),
      (v): v is ResourcePage => isResourcePage(v, kind, categoryId ?? null, beforeId ?? null),
    ),
  getBlueShareLatest: async (contextId: string, requestId: string, kind: ResourceKind) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.GET_LATEST, contextId, requestId, kind),
      (v): v is LatestResult => isLatestResult(v, kind),
    ),
  getBlueShareResource: async (contextId: string, requestId: string, key: ResourceKey) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.GET_RESOURCE, contextId, requestId, key),
      (v): v is ResourceSummary => isResourceSummary(v, key.kind) && v.id === key.id,
    ),
  importBlueShareResource: async (contextId: string, requestId: string, key: ResourceKey) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.IMPORT_RESOURCE, contextId, requestId, key),
      isLibraryMutationReceipt,
    ),
  prepareBlueSharePublish: async (
    contextId: string,
    requestId: string,
    itemKey: { scope: 'user'; libraryType: ResourceKind; nodeId: string },
    expectedRevision: number,
  ) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(
        BLUESHARE_CHANNELS.PREPARE_PUBLISH,
        contextId,
        requestId,
        itemKey,
        expectedRevision,
      ),
      isPublishSourceSeed,
    ),
  resetBlueSharePublish: async (contextId: string, requestId: string) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.RESET_PUBLISH, contextId, requestId),
      isResetPublishResult,
    ),
  publishBlueShareResource: async (
    contextId: string,
    requestId: string,
    sourceToken: string,
    categoryId: number,
    description: string | null,
  ) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(
        BLUESHARE_CHANNELS.PUBLISH_RESOURCE,
        contextId,
        requestId,
        sourceToken,
        categoryId,
        description,
      ),
      (v): v is ResourceSummary => isResourceSummary(v),
    ),
  listBlueShareMine: async (
    contextId: string,
    requestId: string,
    kind: ResourceKind,
    beforeId?: number | null,
  ) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(
        BLUESHARE_CHANNELS.LIST_MINE,
        contextId,
        requestId,
        kind,
        beforeId ?? null,
      ),
      (v): v is ResourcePage => isResourcePage(v, kind, null, beforeId ?? null),
    ),
  removeBlueShareResource: async (contextId: string, requestId: string, key: ResourceKey) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.REMOVE_RESOURCE, contextId, requestId, key),
      isRemoveResourceResult,
    ),
  openBlueShareWebsite: async (contextId: string, purpose: BlueShareWebsitePurpose) =>
    validateBlueShareResult(
      await ipcRenderer.invoke(BLUESHARE_CHANNELS.OPEN_WEBSITE, contextId, purpose),
      isOpenWebsiteResult,
    ),
  closeBlueShare: (contextId: string) =>
    ipcRenderer.invoke(BLUESHARE_CHANNELS.CLOSE, contextId) as Promise<void>,
  onBlueShareAccountChanged: (callback: (snapshot: AccountSessionSnapshot) => void) => {
    const handler = (_event: Electron.IpcRendererEvent, snapshot: unknown) => {
      if (isAccountSessionSnapshot(snapshot)) {
        callback(snapshot);
      }
    };
    ipcRenderer.on(BLUESHARE_CHANNELS.ACCOUNT_CHANGED, handler);
    return () => {
      ipcRenderer.removeListener(BLUESHARE_CHANNELS.ACCOUNT_CHANGED, handler);
    };
  },
});
