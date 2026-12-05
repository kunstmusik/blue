export const CLIP_PLAYBACK_REQUEST = 'clips:playback';
export const CLIP_PLAYBACK_READ = 'clips:read-playback';
export const CLIP_PLAYBACK_STATUS = 'clips:playback-status';

export type ClipPlaybackRequest = {
  documentId: string;
  sessionId: number;
  revision: number;
  sceneId: string;
} & (
  | { type: 'launch-scene' }
  | { type: 'launch-clip' | 'stop-clip' | 'cancel-launch'; clipId: string }
);

export type ClipPlaybackResult = { ok: true } | { ok: false; reason: string };

export interface ClipPlaybackStatus {
  documentId: string | null;
  sequence: number;
  playingClipIds: readonly string[];
  queuedClipIds?: readonly string[];
  error?: string;
}

export function isClipPlaybackRequest(input: unknown): input is ClipPlaybackRequest {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return false;
  const record = input as Record<string, unknown>;
  const id = (value: unknown) => typeof value === 'string' && value.trim().length > 0;
  const index = (value: unknown) =>
    typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
  if (
    !id(record.documentId) ||
    !id(record.sceneId) ||
    !index(record.sessionId) ||
    !index(record.revision)
  )
    return false;
  return record.type === 'launch-scene'
    ? Object.keys(record).length === 5
    : (record.type === 'launch-clip' ||
        record.type === 'stop-clip' ||
        record.type === 'cancel-launch') &&
        id(record.clipId) &&
        Object.keys(record).length === 6;
}
