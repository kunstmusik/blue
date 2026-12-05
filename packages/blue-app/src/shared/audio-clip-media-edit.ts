import type {
  ProjectDocumentCommitReceipt,
  ScoreObjectEditorTargetSnapshot,
} from './project-editor';

/** The document fence and durable AudioClip address captured by the initiating editor. */
export type AudioClipMediaEditRequest =
  | { kind: 'cancel'; requestId: string }
  | {
      kind: 'relink' | 'normalize';
      requestId: string;
      documentId: string;
      sessionId: number;
      revision: number;
      selectionId: string;
      clips?: ScoreObjectEditorTargetSnapshot['clips'];
    };

export type AudioClipMediaEditResult =
  | { status: 'cancelled' }
  | { status: 'stale' | 'error'; message: string }
  | { status: 'settled'; receipt: ProjectDocumentCommitReceipt };

export function isAudioClipMediaEditRequest(input: unknown): input is AudioClipMediaEditRequest {
  if (typeof input !== 'object' || input === null || Array.isArray(input)) return false;
  const request = input as Partial<AudioClipMediaEditRequest>;
  if (!isId(request.requestId)) return false;
  if (request.kind === 'cancel') return true;
  if (request.kind !== 'relink' && request.kind !== 'normalize') return false;
  if (
    !isId(request.documentId) ||
    !Number.isSafeInteger(request.sessionId) ||
    !Number.isSafeInteger(request.revision) ||
    !isId(request.selectionId)
  )
    return false;
  const clips = request.clips;
  return (
    clips === undefined ||
    (typeof clips === 'object' &&
      clips !== null &&
      isId(clips.sceneId) &&
      isId(clips.groupId) &&
      isId(clips.trackId) &&
      clips.clipId === request.selectionId)
  );
}

function isId(value: unknown): value is string {
  return typeof value === 'string' && value.length <= 512 && value.trim().length > 0;
}
