/**
 * Shared File Manager contracts (SPEC 076).
 *
 * Pure, browser-safe types and helpers used by the Electron main filesystem
 * service, the preload bridge, and the renderer File Manager panel. No Node
 * built-ins; host paths are opaque strings here and are only interpreted by
 * the main process.
 */
import type { ClipCellExpected, ProjectDocumentCommitReceipt, TrackRef } from './project-editor';

// ─── IPC channels ───

export const FILE_MANAGER_GET_ROOTS_CHANNEL = 'file-manager:get-roots';
export const FILE_MANAGER_LIST_DIRECTORY_CHANNEL = 'file-manager:list-directory';
export const FILE_MANAGER_VALIDATE_DIRECTORY_CHANNEL = 'file-manager:validate-directory';
export const COMMIT_AUDIO_FILE_DROP_CHANNEL = 'commit-audio-file-drop';
export const AUDIO_CLIP_DROP_CHANNEL = 'clips:native-file-drop';
export const IMPORT_AUDIO_CLIP_CHANNEL = 'clips:import-audio-file';

// ─── Roots ───

export type FileManagerRootKind = 'static' | 'favorite';

export interface FileManagerRootSnapshot {
  id: string;
  path: string;
  label: string;
  kind: FileManagerRootKind;
  available: boolean;
  isDirectory: boolean;
  diagnostic?: string;
}

// ─── Directory listings ───

export type FileManagerNodeKind = 'file' | 'directory';

export interface FileManagerNodeSnapshot {
  id: string;
  path: string;
  name: string;
  kind: FileManagerNodeKind;
  parentPath: string;
  isSymlink: boolean;
  canExpand: boolean;
}

export interface FileManagerDirectorySnapshot {
  directoryPath: string;
  children: FileManagerNodeSnapshot[];
  loadedAt: number;
  /** Directory-level diagnostic when one or more children were omitted. */
  diagnostic?: string;
}

export type FileManagerDirectoryErrorCode =
  | 'not-found'
  | 'not-directory'
  | 'permission-denied'
  | 'read-failed'
  | 'symlink-cycle';

export type FileManagerDirectoryResult =
  | { status: 'ok'; snapshot: FileManagerDirectorySnapshot }
  | {
      status: 'error';
      directoryPath: string;
      code: FileManagerDirectoryErrorCode;
      message: string;
    };

export interface FileManagerValidateDirectoryResult {
  ok: boolean;
  normalizedPath?: string;
  message?: string;
}

// ─── Context action eligibility ───

export type FileManagerAction = 'refresh-folder' | 'add-to-favorites' | 'remove-from-favorites';

export interface FileManagerActionState {
  refreshFolder: boolean;
  addToFavorites: boolean;
  removeFromFavorites: boolean;
}

export interface FileManagerActionNodeInfo {
  nodeKind: FileManagerNodeKind;
  /** Root kind when the node is one of the panel roots; null for ordinary nodes. */
  rootKind: FileManagerRootKind | null;
}

const NO_ACTIONS: FileManagerActionState = {
  refreshFolder: false,
  addToFavorites: false,
  removeFromFavorites: false,
};

/**
 * Java Blue action matrix (FileNode.getActions), with the intentional cleanup
 * that regular files expose no File Manager actions.
 */
export function getFileManagerActionState(info: FileManagerActionNodeInfo): FileManagerActionState {
  if (info.nodeKind !== 'directory') return NO_ACTIONS;
  switch (info.rootKind) {
    case 'static':
      return { refreshFolder: true, addToFavorites: false, removeFromFavorites: false };
    case 'favorite':
      return { refreshFolder: true, addToFavorites: false, removeFromFavorites: true };
    default:
      return { refreshFolder: true, addToFavorites: true, removeFromFavorites: false };
  }
}

// ─── Favorite settings normalization ───

/**
 * Normalizes the persisted favorite list: non-string and blank values are
 * discarded and exact duplicates removed. Host path validation (absolute
 * form, existence, case rules) is main-owned.
 */
export function normalizeFileManagerFavorites(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const result: string[] = [];
  for (const entry of value) {
    if (typeof entry !== 'string') continue;
    const trimmed = entry.trim();
    if (trimmed.length === 0 || seen.has(trimmed)) continue;
    seen.add(trimmed);
    result.push(trimmed);
  }
  return result;
}

// ─── Root labels normalization ───

/**
 * Normalizes custom root labels (SPEC 076). Non-string, blank, and empty
 * values are discarded. Keyed by root path identity.
 */
export function normalizeFileManagerRootLabels(value: unknown): Record<string, string> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {};
  const result: Record<string, string> = {};
  for (const [key, val] of Object.entries(value)) {
    if (typeof key !== 'string' || typeof val !== 'string') continue;
    const trimmedKey = key.trim();
    const trimmedVal = val.trim();
    if (trimmedKey.length === 0 || trimmedVal.length === 0) continue;
    result[trimmedKey] = trimmedVal;
  }
  return result;
}

// ─── Drag payload ───

export const BLUE_FILE_MANAGER_DRAG_MIME = 'application/x-blue-file-manager-file';

export interface FileManagerDragPayload {
  version: 1;
  kind: 'file';
  path: string;
  name: string;
}

export function serializeFileManagerDragPayload(payload: FileManagerDragPayload): string {
  return JSON.stringify(payload);
}

export function parseFileManagerDragPayload(
  raw: string | null | undefined,
): FileManagerDragPayload | null {
  if (!raw) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (typeof parsed !== 'object' || parsed === null) return null;
  const candidate = parsed as Partial<FileManagerDragPayload>;
  if (
    candidate.version !== 1 ||
    candidate.kind !== 'file' ||
    typeof candidate.path !== 'string' ||
    candidate.path.length === 0 ||
    typeof candidate.name !== 'string'
  ) {
    return null;
  }
  return { version: 1, kind: 'file', path: candidate.path, name: candidate.name };
}

// ─── Shared Csound audio-source allowlist ───

/**
 * Capability-derived from the local Csound 7.0 sound-file format list and
 * libsndfile 1.2.2 major containers (research.md). Headerless `.raw` and
 * browser-only containers (.m4a/.mp4/.webm/.opus) are intentionally excluded
 * until the packaged Csound source path is verified for them.
 */
export const CSOUND_AUDIO_SOURCE_EXTENSIONS: readonly string[] = [
  'wav',
  'wave',
  'aif',
  'aiff',
  'aifc',
  'au',
  'paf',
  'svx',
  'nist',
  'voc',
  'ircam',
  'w64',
  'wavex',
  'sd2',
  'flac',
  'caf',
  'wve',
  'ogg',
  'oga',
  'mpc2k',
  'rf64',
  'mp3',
  'mp2',
  'mpeg',
];

/** Case-insensitive final-suffix check; dot-prefixed names never match. */
export function isCsoundAudioSourcePath(filePath: string): boolean {
  const dotIndex = filePath.lastIndexOf('.');
  if (dotIndex <= 0 || dotIndex === filePath.length - 1) return false;
  const suffix = filePath.slice(dotIndex + 1).toLowerCase();
  return CSOUND_AUDIO_SOURCE_EXTENSIONS.includes(suffix);
}

// ─── Audio file drop commit contract ───

export type AudioDropSourceKind = 'file-manager' | 'external-os';

export interface CommitAudioFileDropRequest {
  sourcePath: string;
  sourceKind: AudioDropSourceKind;
  track: TrackRef;
  startBeats: number;
}

export type CommitAudioFileDropIntent = Omit<
  CommitAudioFileDropRequest,
  'sourcePath' | 'sourceKind'
> & {
  source: NativeOrListedAudioDrop;
};

export type NativeOrListedAudioDrop =
  | { kind: 'file-manager'; path: string }
  | { kind: 'external-os'; file: File };

export type AudioDropRejectionCode =
  | 'no-project'
  | 'stale-project'
  | 'not-a-file'
  | 'untrusted-source'
  | 'unsupported-extension'
  | 'unreadable'
  | 'invalid-location'
  | 'copy-failed';

export type CommitAudioFileDropResult =
  | {
      status: 'created';
      objectName: string;
      storedPath: string;
      copiedToMedia: boolean;
      receipt: ProjectDocumentCommitReceipt;
    }
  | {
      status: 'rejected';
      code: AudioDropRejectionCode;
      message: string;
    };

export interface AudioClipImportTarget {
  documentId: string;
  sceneId: string;
  track: TrackRef;
  expected: ClipCellExpected;
}

export type AudioClipImportRequest = AudioClipImportTarget & {
  source: { kind: 'picker' } | { kind: AudioDropSourceKind; path: string };
};

export type AudioClipImportIntent = AudioClipImportTarget & {
  source: { kind: 'picker' } | NativeOrListedAudioDrop;
};

export type AudioClipImportResult =
  | { status: 'created'; clipId: string; receipt: ProjectDocumentCommitReceipt }
  | { status: 'cancelled' }
  | { status: 'stale'; message: string }
  | { status: 'rejected'; message: string };

const record = (entry: unknown): entry is Record<string, unknown> =>
  typeof entry === 'object' && entry !== null && !Array.isArray(entry);
const keys = (entry: Record<string, unknown>, allowed: string[]) =>
  Object.keys(entry).length === allowed.length &&
  Object.keys(entry).every((key) => allowed.includes(key));
const text = (entry: unknown): entry is string =>
  typeof entry === 'string' && entry.trim().length !== 0 && !entry.includes('\0');
const revision = (entry: unknown) =>
  typeof entry === 'number' && Number.isSafeInteger(entry) && entry >= 0;

function isAudioDropTrackRef(track: unknown): track is TrackRef {
  return (
    record(track) &&
    keys(track, ['rootGroupId', 'trackId', 'projectSessionId', 'projectRevision']) &&
    text(track.rootGroupId) &&
    text(track.trackId) &&
    revision(track.projectSessionId) &&
    revision(track.projectRevision)
  );
}

export function isCommitAudioFileDropRequest(value: unknown): value is CommitAudioFileDropRequest {
  return (
    record(value) &&
    keys(value, ['sourceKind', 'sourcePath', 'track', 'startBeats']) &&
    (value.sourceKind === 'file-manager' || value.sourceKind === 'external-os') &&
    text(value.sourcePath) &&
    isAudioDropTrackRef(value.track) &&
    typeof value.startBeats === 'number'
  );
}

export function isAudioClipImportRequest(value: unknown): value is AudioClipImportRequest {
  if (!record(value) || !keys(value, ['documentId', 'sceneId', 'track', 'expected', 'source']))
    return false;
  const { documentId, sceneId, track, expected, source } = value;
  return (
    text(documentId) &&
    text(sceneId) &&
    isAudioDropTrackRef(track) &&
    record(expected) &&
    (expected.kind === 'clip'
      ? keys(expected, ['kind', 'clipId']) && text(expected.clipId)
      : keys(expected, ['kind']) && (expected.kind === 'keep' || expected.kind === 'stop')) &&
    record(source) &&
    (source.kind === 'picker'
      ? keys(source, ['kind'])
      : keys(source, ['kind', 'path']) &&
        (source.kind === 'file-manager' || source.kind === 'external-os') &&
        text(source.path))
  );
}
