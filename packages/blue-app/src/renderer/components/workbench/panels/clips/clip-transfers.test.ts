import { describe, expect, it, vi } from 'vite-plus/test';
import { ClipTransferGesture, clipTransferFamily, BLUE_CLIPS_DRAG_MIME } from './clip-transfers';

function host() {
  return Object.assign(new EventTarget(), { closed: false }) as unknown as Window;
}

const context = { documentId: 'project', sessionId: 1, revision: 2 };
const scene = { kind: 'scene' as const, sceneId: 'one' };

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
    const clear = vi.fn();
    gesture.watch(receiver, clear);
    source.dispatchEvent(new Event('blur'));
    expect(gesture.claim(data, context)).toMatchObject({ source: scene });
    gesture.end(id);
    expect(gesture.claim(data, context)).toBeNull();
    expect(clear).toHaveBeenCalledOnce();
  });

  it('loses authority on source closure, receiver closure, Escape or project replacement', () => {
    const gesture = new ClipTransferGesture();
    const source = host(),
      receiver = host();
    for (const abort of [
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
