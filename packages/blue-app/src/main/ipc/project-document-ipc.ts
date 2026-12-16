import {
  registerIpcTransaction,
  type IpcMainEventListener,
  type IpcMainInvokeHandler,
  type IpcMainLike,
} from './ipc-registration';
import { PROJECT_HISTORY_AVAILABILITY_CHANNEL } from '../../shared/project-history';
import {
  PROJECT_HISTORY_COMMIT_CHANNEL,
  PROJECT_HISTORY_UNDO_CHANNEL,
  PROJECT_HISTORY_REDO_CHANNEL,
  PROJECT_HISTORY_READ_CHANNEL,
  PROJECT_HISTORY_ENTRIES_CHANNEL,
  PROJECT_HISTORY_REGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_UNREGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_ACK_CHANNEL,
  PROJECT_HISTORY_CANCEL_OVERSIZE_CHANNEL,
} from '../../shared/project-history';
import { previewClipPlacement } from '@blue/data';
import type {
  ClipPlacementPreviewRequest,
  ClipPlacementPreviewResponse,
} from '../../shared/project-editor';
import type { ProjectSessionSnapshot } from '../project-session';

export const PROJECT_DOCUMENT_IPC_CHANNELS = [
  'get-project-document',
  'preview-clip-placement',
  'commit-project-document-patches',
  'blue-x7-effective-values',
  'update-project-document',
  'read-audio-file-bytes',
  'get-audio-file-metadata',
  'read-authorized-audio-file-bytes',
  'open-audio-file',
  'authorize-audio-file',
  'get-audio-file-stat',
  'get-score-object-editor-document',
  'read-score-object-xml',
  'select-score-object-audio-file',
  'edit-audio-clip-media',
  'save-frozen-sound-object-copy',
  'get-named-chain-names',
  'get-named-chain',
  'get-nested-poly-object-snapshot',
  'test-score-object',
  'test-external-sound-object',
  'test-javascript-sound-object',
  'test-python-instrument',
  'open-effect-editor',
  'open-effect-interface',
  'get-effect-editor-document',
  'update-effect-editor-document',
  'focus-effect-editor',
  'open-track-instrument-editor',
  'focus-track-instrument-editor',
  'show-track-instrument-csound-output',
  'get-track-instrument-editor-document',
  'update-track-instrument-editor-document',
  'track-instrument-editor:runtime-status:get',
  'track-instrument-editor:runtime-status:subscribe',
  'track-instrument-editor:runtime-status:unsubscribe',
  PROJECT_HISTORY_COMMIT_CHANNEL,
  PROJECT_HISTORY_UNDO_CHANNEL,
  PROJECT_HISTORY_REDO_CHANNEL,
  PROJECT_HISTORY_READ_CHANNEL,
  PROJECT_HISTORY_ENTRIES_CHANNEL,
  PROJECT_HISTORY_REGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_UNREGISTER_PARTICIPANT_CHANNEL,
  PROJECT_HISTORY_BOUNDARY_ACK_CHANNEL,
  PROJECT_HISTORY_CANCEL_OVERSIZE_CHANNEL,
] as const;

export const PROJECT_DOCUMENT_LISTENER_CHANNELS = [PROJECT_HISTORY_AVAILABILITY_CHANNEL] as const;

export type ProjectDocumentIpcChannel = (typeof PROJECT_DOCUMENT_IPC_CHANNELS)[number];
export type ProjectDocumentListenerChannel = (typeof PROJECT_DOCUMENT_LISTENER_CHANNELS)[number];

export interface ProjectDocumentIpcOptions {
  readonly ipcMain: IpcMainLike;
  readonly handlers: Readonly<Record<ProjectDocumentIpcChannel, IpcMainInvokeHandler>>;
  readonly listeners?: Readonly<Record<ProjectDocumentListenerChannel, IpcMainEventListener>>;
}

export function registerProjectDocumentIpc(options: ProjectDocumentIpcOptions): () => void {
  return registerIpcTransaction(options.ipcMain, 'project-document', (scope) => {
    for (const channel of PROJECT_DOCUMENT_IPC_CHANNELS) {
      scope.handle(channel, options.handlers[channel]);
    }
    for (const channel of PROJECT_DOCUMENT_LISTENER_CHANNELS) {
      const listener = options.listeners?.[channel];
      if (listener) scope.on(channel, listener);
    }
  });
}

const CLIP_PREVIEW_FIELDS = new Set([
  'documentId',
  'sessionId',
  'revision',
  'sceneId',
  'clipId',
  'startBeat',
  'durationBeats',
]);

export function getClipPlacementPreview(
  project: Readonly<ProjectSessionSnapshot>,
  input: unknown,
): ClipPlacementPreviewResponse {
  if (!input || typeof input !== 'object' || Array.isArray(input)) {
    return { ok: false, reason: 'Invalid placement preview request.' };
  }
  const request = input as Partial<ClipPlacementPreviewRequest>;
  if (
    Object.keys(request).some((key) => !CLIP_PREVIEW_FIELDS.has(key)) ||
    typeof request.documentId !== 'string' ||
    !request.documentId.trim() ||
    !Number.isSafeInteger(request.sessionId) ||
    !Number.isSafeInteger(request.revision) ||
    typeof request.sceneId !== 'string' ||
    !request.sceneId.trim() ||
    (request.clipId !== undefined &&
      (typeof request.clipId !== 'string' || !request.clipId.trim())) ||
    typeof request.startBeat !== 'number' ||
    !Number.isFinite(request.startBeat) ||
    request.startBeat < 0 ||
    (request.durationBeats !== undefined &&
      (typeof request.durationBeats !== 'number' ||
        !Number.isFinite(request.durationBeats) ||
        request.durationBeats <= 0))
  ) {
    return { ok: false, reason: 'Invalid placement preview request.' };
  }
  const { documentId, sessionId, revision, data } = project;
  if (
    !data ||
    documentId !== request.documentId ||
    sessionId !== request.sessionId ||
    revision !== request.revision
  ) {
    return { ok: false, reason: 'The project changed. Refresh the preview.' };
  }
  return {
    ok: true,
    documentId,
    sessionId,
    revision,
    preview: previewClipPlacement(data, {
      sceneId: request.sceneId,
      clipId: request.clipId,
      startBeat: request.startBeat,
      durationBeats: request.durationBeats,
    }),
  };
}
