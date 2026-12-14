/**
 * File Manager drag/drop helpers (SPEC 076).
 *
 * The File Manager regular-file row is a copy-only drag source using a
 * versioned custom MIME payload. The Track audio-layer target reads either
 * that payload or a single external OS file drop; both source classes
 * are revalidated by the main process before any project mutation. The
 * in-flight internal payload is mirrored across renderer windows so popout
 * targets can render a drag preview while Chromium protects drag data.
 */
import {
  BLUE_FILE_MANAGER_DRAG_MIME,
  isCsoundAudioSourcePath,
  parseFileManagerDragPayload,
  serializeFileManagerDragPayload,
  type NativeOrListedAudioDrop,
  type FileManagerDragPayload,
} from '../../../../../../shared/file-manager';
import { BLUE_LIBRARY_DRAG_MIME } from '../../../../libraries/library-drag-drop';

const FILE_MANAGER_DRAG_CHANNEL = 'blue-electron-file-manager-drag-v1';

type FileManagerDragMessage =
  | { type: 'start'; payload: FileManagerDragPayload }
  | { type: 'clear' };

let activeFileManagerDragPayload: FileManagerDragPayload | null = null;
let fileManagerDragChannel: BroadcastChannel | null = null;

function getFileManagerDragChannel(): BroadcastChannel | null {
  if (fileManagerDragChannel) return fileManagerDragChannel;
  if (typeof window === 'undefined' || typeof window.BroadcastChannel !== 'function') return null;

  fileManagerDragChannel = new window.BroadcastChannel(FILE_MANAGER_DRAG_CHANNEL);
  fileManagerDragChannel.addEventListener(
    'message',
    (event: MessageEvent<FileManagerDragMessage>) => {
      if (event.data.type === 'clear') {
        activeFileManagerDragPayload = null;
        return;
      }
      const payload = event.data.payload;
      if (
        payload.version === 1 &&
        payload.kind === 'file' &&
        typeof payload.path === 'string' &&
        typeof payload.name === 'string'
      ) {
        activeFileManagerDragPayload = payload;
      }
    },
  );
  return fileManagerDragChannel;
}

function broadcastFileManagerDragMessage(message: FileManagerDragMessage): void {
  getFileManagerDragChannel()?.postMessage(message);
}

export function getActiveFileManagerDragPayload(): FileManagerDragPayload | null {
  return activeFileManagerDragPayload;
}

export function clearActiveFileManagerDragPayload(): void {
  activeFileManagerDragPayload = null;
  broadcastFileManagerDragMessage({ type: 'clear' });
}

if (typeof window !== 'undefined') {
  getFileManagerDragChannel();
  window.addEventListener('dragend', () => {
    clearActiveFileManagerDragPayload();
  });
  window.addEventListener('drop', () => {
    clearActiveFileManagerDragPayload();
  });
}

/** Writes the versioned copy-only payload for a regular-file row drag start. */
export function writeFileManagerDragPayload(
  dataTransfer: DataTransfer,
  payload: FileManagerDragPayload,
): void {
  activeFileManagerDragPayload = payload;
  broadcastFileManagerDragMessage({ type: 'start', payload });
  dataTransfer.setData(BLUE_FILE_MANAGER_DRAG_MIME, serializeFileManagerDragPayload(payload));
  dataTransfer.setData('text/plain', payload.path);
  dataTransfer.effectAllowed = 'copy';
}

/** Audio drops accept a File Manager reference or one actual OS File. */
export function readAudioDropIntent(dataTransfer: DataTransfer): NativeOrListedAudioDrop | null {
  if (dataTransfer.types.includes(BLUE_FILE_MANAGER_DRAG_MIME)) {
    if (dataTransfer.types.includes('Files') || dataTransfer.files.length !== 0) return null;
    const raw = dataTransfer.getData(BLUE_FILE_MANAGER_DRAG_MIME);
    const payload =
      raw === '' ? getActiveFileManagerDragPayload() : parseFileManagerDragPayload(raw);
    return payload ? { kind: 'file-manager', path: payload.path } : null;
  }
  return dataTransfer.files.length === 1
    ? { kind: 'external-os', file: dataTransfer.files[0]! }
    : null;
}

/**
 * True when the DataTransfer could carry either supported source shape.
 * Unified-library drags carry text/plain too, so an explicit library payload
 * is excluded here to leave those drags to the score-timeline target.
 */
export function dataTransferMayCarryAudioDrop(dataTransfer: DataTransfer): boolean {
  if (dataTransfer.types.includes(BLUE_LIBRARY_DRAG_MIME)) return false;
  if (dataTransfer.files.length > 1) return false;
  return (
    dataTransfer.types.includes(BLUE_FILE_MANAGER_DRAG_MIME) || dataTransfer.types.includes('Files')
  );
}

/** True only when the current transfer resolves to one allowed audio source. */
export function dataTransferCanAcceptAudioDrop(dataTransfer: DataTransfer): boolean {
  if (!dataTransferMayCarryAudioDrop(dataTransfer)) return false;
  const source = readAudioDropIntent(dataTransfer);
  if (source) {
    return isCsoundAudioSourcePath(source.kind === 'file-manager' ? source.path : source.file.name);
  }
  // During dragover from external OS, dataTransfer.getData is inaccessible in Chromium,
  // but 'Files' type indicates a file drop is in progress.
  return (
    dataTransfer.files.length === 0 &&
    dataTransfer.types.includes('Files') &&
    !dataTransfer.types.includes(BLUE_FILE_MANAGER_DRAG_MIME)
  );
}
