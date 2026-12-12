import { describe, expect, it, vi } from 'vite-plus/test';
import {
  BLUE_LIBRARY_DRAG_MIME,
  readLibraryDragDescriptor,
  writeLibraryDragDescriptor,
} from '../../../libraries/library-drag-drop';
import { ClipTransferGesture, clipTransferFamily, BLUE_CLIPS_DRAG_MIME } from './clip-transfers';

function host() {
  return Object.assign(new EventTarget(), { closed: false }) as unknown as Window;
}

const context = { documentId: 'project', sessionId: 1, revision: 2 };
const scene = { kind: 'scene' as const, sceneId: 'one' };
const descriptor = {
  dragSessionId: 'library-drag',
  libraryType: 'soundObject' as const,
  sourceScope: 'projectShared' as const,
};
const library = { kind: 'library' as const, descriptor };

function transfer() {
  const data = new Map<string, string>();
  return {
    get types() {
      return [...data.keys()];
    },
    getData: (type: string) => data.get(type) ?? '',
    setData: (type: string, value: string) => data.set(type, value),
  } as DataTransfer;
}

describe('workbench transfer gestures', () => {
  it('classifies protected types and rejects conflicting families and plain text', () => {
    expect(clipTransferFamily({ types: [BLUE_CLIPS_DRAG_MIME] })).toBe('authoring');
    expect(clipTransferFamily({ types: ['Files', BLUE_CLIPS_DRAG_MIME] })).toBe('mixed');
    expect(clipTransferFamily({ types: ['text/plain'] })).toBeNull();
  });

  it('claims a drop across hosts once, including after leaving and blurring the source', () => {
    const gesture = new ClipTransferGesture();
    const source = host(),
      receiver = host(),
      data = transfer();
    const id = gesture.start(data, scene, context, source);
    expect(data.effectAllowed).toBe('copyMove');
    const clear = vi.fn();
    gesture.watch(receiver, clear);
    source.dispatchEvent(new Event('blur'));
    expect(gesture.claim(data, context)).toMatchObject({ source: scene });
    gesture.end(id);
    expect(gesture.claim(data, context)).toBeNull();
    expect(clear).toHaveBeenCalledOnce();
  });

  it('uses the recorded Library source for protected hover and requires an exact descriptor to claim', () => {
    const gesture = new ClipTransferGesture();
    const data = transfer();
    const protectedData = {
      types: [BLUE_LIBRARY_DRAG_MIME],
      getData: () => '',
    } as unknown as DataTransfer;
    gesture.start(data, library, context, host());
    expect(gesture.inspect(protectedData, context, true)?.source).toEqual(library);
    expect(gesture.claim(protectedData, context)).toBeNull();

    for (const mismatched of [
      { ...descriptor, dragSessionId: 'another-drag' },
      { ...descriptor, libraryType: 'instrument' },
      { ...descriptor, sourceScope: 'user' },
      { ...descriptor, sourceScope: undefined },
    ]) {
      data.setData(BLUE_LIBRARY_DRAG_MIME, JSON.stringify(mismatched));
      expect(readLibraryDragDescriptor(data)).not.toBeNull();
      expect(gesture.claim(data, context)).toBeNull();
    }
    for (const raw of [
      JSON.stringify({ ...descriptor, libraryType: 'unknown' }),
      JSON.stringify({ ...descriptor, sourceScope: 'external' }),
      JSON.stringify({ ...descriptor, rawXml: '<soundObject/>' }),
      JSON.stringify({ ...descriptor, dragSessionId: '' }),
      '{malformed',
      'null',
    ]) {
      data.setData(BLUE_LIBRARY_DRAG_MIME, raw);
      expect(readLibraryDragDescriptor(data)).toBeNull();
      expect(gesture.inspect(data, context, true)).toBeNull();
      expect(gesture.claim(data, context)).toBeNull();
    }
    writeLibraryDragDescriptor(data, descriptor);
    expect(gesture.claim(data, context)?.source).toEqual(library);
  });

  it('keeps claimed feedback through dragend and revision change and ignores superseded results', () => {
    const gesture = new ClipTransferGesture();
    const data = transfer();
    const announce = vi.fn();
    const sourceHost = host();
    writeLibraryDragDescriptor(data, descriptor);
    const id = gesture.start(data, library, context, sourceHost, announce);
    expect(gesture.claim(data, context)).not.toBeNull();
    expect(gesture.finishLibraryDrag(id, true)).toBe(true);
    gesture.invalidate({ ...context, revision: context.revision + 1 });
    expect(announce).not.toHaveBeenCalled();
    gesture.reportLibraryResult(id, 'Linked Phrase in Clips.');
    gesture.reportLibraryResult(id, 'Moved Phrase');
    expect(announce.mock.calls).toEqual([['Linked Phrase in Clips.']]);

    gesture.start(transfer(), scene, context, sourceHost);
    gesture.reportLibraryResult(id, 'Late failure');
    expect(announce.mock.calls).toEqual([['Linked Phrase in Clips.'], ['']]);
  });

  it('reports rejection before claim and cancels a different unclaimed Library drag', () => {
    const gesture = new ClipTransferGesture();
    const sourceHost = host();
    const data = transfer();
    const rejected = vi.fn();
    const id = gesture.start(data, library, context, sourceHost, rejected);
    data.setData(BLUE_LIBRARY_DRAG_MIME, '{malformed');
    gesture.rejectLibraryDrop(data, 'The dragged item is unavailable.');
    expect(gesture.wasClaimed(data)).toBe(true);
    expect(gesture.wasLibraryDragClaimed(id)).toBe(false);
    expect(gesture.finishLibraryDrag(id, true)).toBe(true);
    expect(rejected.mock.calls).toEqual([['The dragged item is unavailable.']]);

    const cancelled = vi.fn();
    const nextSource = { ...library, descriptor: { ...descriptor, dragSessionId: 'next' } };
    gesture.start(transfer(), nextSource, context, sourceHost, cancelled);
    sourceHost.dispatchEvent(new Event('pagehide'));
    expect(cancelled.mock.calls).toEqual([['Drag cancelled']]);
    expect(rejected.mock.calls).toEqual([['The dragged item is unavailable.'], ['']]);
  });

  it('loses authority on source closure, receiver closure, Escape or project replacement', () => {
    const gesture = new ClipTransferGesture();
    const source = host(),
      receiver = host();
    for (const abort of [
      () => source.dispatchEvent(new Event('beforeunload')),
      () => receiver.dispatchEvent(new Event('beforeunload')),
      () => source.dispatchEvent(new Event('pagehide')),
      () => receiver.dispatchEvent(new Event('pagehide')),
      () =>
        receiver.dispatchEvent(
          Object.assign(new Event('keydown', { cancelable: true }), { key: 'Escape' }),
        ),
      () => gesture.invalidate({ ...context, sessionId: 2 }),
    ]) {
      const data = transfer();
      gesture.start(data, scene, context, source);
      gesture.watch(receiver, () => {});
      abort();
      expect(gesture.claim(data, context)).toBeNull();
    }
  });
});
