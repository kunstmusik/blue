import type { TrackRef } from '../../../../../shared/project-editor';
import type { LibraryDragDescriptor } from '../../../../../shared/unified-library';
import { BLUE_FILE_MANAGER_DRAG_MIME } from '../../../../../shared/file-manager';
import {
  BLUE_LIBRARY_DRAG_MIME,
  readLibraryDragDescriptor,
} from '../../../libraries/library-drag-drop';
import type { ClipsContext } from './clip-commands';

export const BLUE_CLIPS_DRAG_MIME = 'application/x-blue-clips-transfer';

export type ClipTransferSource =
  | { kind: 'bin'; sceneId: string; track: TrackRef; clipId: string }
  | { kind: 'scene'; sceneId: string }
  | { kind: 'library'; descriptor: LibraryDragDescriptor };

interface DragRecord {
  id: string;
  source: ClipTransferSource;
  context: ClipsContext;
  host: Window;
}

interface LibraryDragFeedback {
  id: string;
  context: ClipsContext;
  announce: (message: string) => void;
  reported: boolean;
}

export function clipTransferFamily(data: Pick<DataTransfer, 'types'>) {
  const sources = [
    [BLUE_CLIPS_DRAG_MIME, 'authoring'],
    [BLUE_LIBRARY_DRAG_MIME, 'library'],
    [BLUE_FILE_MANAGER_DRAG_MIME, 'file-manager'],
    ['Files', 'native-audio'],
  ] as const;
  const matches = sources.filter(([type]) => data.types.includes(type));
  return matches.length > 1 ? 'mixed' : (matches[0]?.[1] ?? null);
}

export function isClipCopyGesture(event: Pick<MouseEvent, 'altKey' | 'ctrlKey'>, platform: string) {
  return /Mac|iPhone|iPad|iPod/.test(platform) ? event.altKey : event.ctrlKey;
}

function sameContext(a: ClipsContext, b: ClipsContext) {
  return a.documentId === b.documentId && a.sessionId === b.sessionId && a.revision === b.revision;
}

/** Docked and popout documents share one renderer and one native authoring gesture. */
export class ClipTransferGesture {
  private record: DragRecord | null = null;
  private readonly hosts = new Map<Window, () => void>();
  private readonly feedback = new Set<() => void>();
  private libraryFeedback: LibraryDragFeedback | null = null;
  private lastClaimedLibraryDragId: string | null = null;
  private readonly claimedData = new WeakSet<DataTransfer>();

  start(
    data: DataTransfer,
    source: ClipTransferSource,
    context: ClipsContext,
    host: Window,
    announce?: LibraryDragFeedback['announce'],
  ) {
    this.cancel();
    if (this.libraryFeedback) this.clearLibraryResult(this.libraryFeedback.id);
    const id = source.kind === 'library' ? source.descriptor.dragSessionId : crypto.randomUUID();
    this.record = { id, source, context, host };
    this.attach(host);
    if (source.kind === 'library') {
      if (announce) this.libraryFeedback = { id, context, announce, reported: false };
    } else {
      data.effectAllowed = 'copyMove';
      data.setData(BLUE_CLIPS_DRAG_MIME, JSON.stringify({ version: 1, kind: source.kind, id }));
    }
    return id;
  }

  inspect(data: DataTransfer, context: ClipsContext, protectedData = false) {
    const record = this.record;
    if (!record || record.host.closed || !sameContext(record.context, context)) return null;
    const family = clipTransferFamily(data);
    if (family !== (record.source.kind === 'library' ? 'library' : 'authoring')) return null;
    const raw = data.getData(family === 'library' ? BLUE_LIBRARY_DRAG_MIME : BLUE_CLIPS_DRAG_MIME);
    if (protectedData && !raw) return record;
    if (record.source.kind === 'library') {
      const descriptor = readLibraryDragDescriptor(data);
      return descriptor?.dragSessionId === record.id &&
        descriptor.libraryType === record.source.descriptor.libraryType &&
        descriptor.sourceScope === record.source.descriptor.sourceScope
        ? record
        : null;
    }
    return raw === JSON.stringify({ version: 1, kind: record.source.kind, id: record.id })
      ? record
      : null;
  }

  claim(data: DataTransfer, context: ClipsContext) {
    const record = this.inspect(data, context);
    if (record) {
      this.claimedData.add(data);
      if (record.source.kind === 'library') this.lastClaimedLibraryDragId = record.id;
      this.clearGesture();
    }
    return record;
  }

  claimExternal(data: DataTransfer) {
    if (this.claimedData.has(data)) return false;
    this.claimedData.add(data);
    this.cancel();
    return true;
  }

  wasLibraryDragClaimed(id: string) {
    return this.lastClaimedLibraryDragId === id;
  }

  /** The receiving Clips panel reports the eventual result to the initiating surface. */
  reportLibraryResult(id: string, message: string) {
    const status = this.libraryFeedback;
    if (status?.id !== id || status.reported) return;
    status.reported = true;
    status.announce(message);
  }

  rejectLibraryDrop(data: DataTransfer, message: string) {
    const record = this.record;
    if (record?.source.kind !== 'library' || !data.types.includes(BLUE_LIBRARY_DRAG_MIME)) return;
    this.claimedData.add(data);
    this.reportLibraryResult(record.id, message);
    this.clearGesture();
    return record.id;
  }

  clearLibraryResult(id: string) {
    const status = this.libraryFeedback;
    if (status?.id !== id) return;
    this.libraryFeedback = null;
    status.announce('');
  }

  finishLibraryDrag(id: string, cancelled: boolean) {
    if (this.record?.id === id) {
      if (cancelled) this.cancel();
      else this.clearGesture();
    }
    return (
      this.wasLibraryDragClaimed(id) ||
      (this.libraryFeedback?.id === id && this.libraryFeedback.reported)
    );
  }

  wasClaimed(data: DataTransfer) {
    return this.claimedData.has(data);
  }

  unwatch(clear: () => void) {
    this.feedback.delete(clear);
    if (!this.record && this.feedback.size === 0) this.cancel();
  }

  watch(host: Window, clear: () => void) {
    this.attach(host);
    this.feedback.add(clear);
  }

  end(id: string) {
    if (id === this.record?.id) this.cancel();
  }

  invalidate(context: ClipsContext | null) {
    if (!context || (this.record && !sameContext(this.record.context, context))) this.cancel();
    const status = this.libraryFeedback;
    if (
      status &&
      (!context ||
        status.context.documentId !== context.documentId ||
        status.context.sessionId !== context.sessionId)
    )
      this.clearLibraryResult(status.id);
  }

  cancel = () => {
    if (this.record?.source.kind === 'library')
      this.reportLibraryResult(this.record.id, 'Drag cancelled');
    this.clearGesture();
  };

  private clearGesture() {
    this.record = null;
    for (const release of this.hosts.values()) release();
    this.hosts.clear();
    for (const clear of this.feedback) clear();
    this.feedback.clear();
  }

  private attach(host: Window) {
    if (this.hosts.has(host)) return;
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || (!this.record && this.feedback.size === 0)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      this.cancel();
    };
    host.addEventListener('beforeunload', this.cancel);
    host.addEventListener('pagehide', this.cancel);
    host.addEventListener('keydown', escape, true);
    this.hosts.set(host, () => {
      host.removeEventListener('beforeunload', this.cancel);
      host.removeEventListener('pagehide', this.cancel);
      host.removeEventListener('keydown', escape, true);
    });
  }
}

export const clipTransferGesture = new ClipTransferGesture();
