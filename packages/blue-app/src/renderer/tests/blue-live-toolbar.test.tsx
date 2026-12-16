// @vitest-environment jsdom

import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import MainToolbar from '../components/menu-bar/MainToolbar';
import { useBlueLiveStore } from '../stores/blue-live-store';
import { useProjectStore } from '../stores/project-store';
import { createEmptyProjectEditorSnapshot } from '../../shared/project-editor';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';

vi.mock('../components/menu-bar/ToolbarDisplays', () => ({ default: () => null }));
vi.mock('../components/menu-bar/PlaybackControls', () => ({
  default: ({ children }: { children: React.ReactNode }) => children,
}));

const fence = {
  documentId: 'blue-live-toolbar',
  sessionId: 12,
  documentRevision: 0,
  generation: '1',
  runToken: '0',
  appliedRevision: '0',
};
const cold: SharedPlaybackStatus = {
  sequence: '1',
  available: true,
  fence,
  desired: 'renderOnPlay',
  effective: 'renderOnPlay',
  readiness: 'off',
  transport: 'stopped',
  scoreParticipating: false,
  tracks: [],
};
let container: HTMLDivElement;
let root: Root;
let publish: (status: SharedPlaybackStatus) => void;
const request = vi.fn();
const allNotesOff = vi.fn();
const flush = vi.fn();
const originalFlush = useProjectStore.getState().flushPendingPatches;

beforeEach(() => {
  useBlueLiveStore.getState().reset();
  useBlueLiveStore.setState({ sequence: undefined });
  useProjectStore.getState().setProjectInfo({
    ...createEmptyProjectEditorSnapshot(),
    documentId: fence.documentId,
    sessionId: fence.sessionId,
    loaded: true,
  });
  useProjectStore.setState({ flushPendingPatches: flush });
  flush.mockReset().mockResolvedValue(undefined);
  request.mockReset().mockResolvedValue({ ok: true });
  allNotesOff.mockReset().mockResolvedValue({ ok: true });
  Object.assign(window, {
    blueAPI: {
      getSharedPlaybackStatus: vi.fn().mockResolvedValue(cold),
      onSharedPlaybackStatus: vi.fn((listener) => {
        publish = listener;
        return () => {};
      }),
      requestSharedPlayback: request,
      sendBlueLiveAllNotesOff: allNotesOff,
    },
  });
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  useProjectStore.setState({ flushPendingPatches: originalFlush });
  delete (window as unknown as { blueAPI?: unknown }).blueAPI;
});

async function renderToolbar() {
  await act(async () => root.render(<MainToolbar />));
  return container.querySelector<HTMLButtonElement>('button[aria-label="Project Audio"]')!;
}

describe('Project Audio and Blue Live toolbar', () => {
  it('uses a single Power control with All Notes Off available for the projected Live session', async () => {
    const power = await renderToolbar();
    expect(container.querySelectorAll('button[aria-label="Project Audio"]')).toHaveLength(1);
    expect(container.querySelectorAll('button')).toHaveLength(2);
    expect(container.textContent).not.toContain('Recompile');
    expect(power.getAttribute('aria-pressed')).toBe('false');
    const panic = Array.from(container.querySelectorAll('button')).find(
      (button) => button.textContent === 'All Notes Off',
    )!;
    expect(panic.disabled).toBe(true);

    act(() => {
      publish({
        ...cold,
        sequence: '3',
        readiness: 'ready',
        powerHeld: true,
        liveOnly: true,
        inputReady: true,
      });
      publish({ ...cold, sequence: '2', inputReady: false });
    });
    expect(power.getAttribute('aria-pressed')).toBe('true');
    expect(container.querySelector('[role="status"]')?.textContent).toMatch(/ready for Live only/i);
    expect(panic.disabled).toBe(false);
    act(() => panic.click());
    expect(allNotesOff).toHaveBeenCalledExactlyOnceWith(Number(fence.generation));
  });

  it('uses the observed audio generation when attaching to an already ready project', async () => {
    vi.mocked(window.blueAPI.getSharedPlaybackStatus).mockResolvedValueOnce({
      ...cold,
      readiness: 'ready',
      inputReady: true,
      sequence: '50',
      fence: { ...fence, generation: '27' },
    });
    await renderToolbar();
    const panic = Array.from(container.querySelectorAll('button')).find(
      (button) => button.textContent === 'All Notes Off',
    )!;
    expect(panic.disabled).toBe(false);
    act(() => panic.click());
    expect(allNotesOff).toHaveBeenCalledExactlyOnceWith(27);
  });

  it('cancels preparing audio and ignores a late startup failure', async () => {
    const power = await renderToolbar();
    const starting = Promise.withResolvers<{ ok: false; reason: string }>();
    request.mockReturnValueOnce(starting.promise);
    act(() => power.focus());
    await act(async () => power.click());
    expect(flush).toHaveBeenCalledOnce();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'audio-on' });
    act(() => publish({ ...cold, sequence: '2', readiness: 'preparing' }));
    expect(power.getAttribute('aria-pressed')).toBe('true');
    expect(container.querySelector('[role="status"]')?.textContent).toBe('Preparing project audio');

    await act(async () => power.click());
    expect(request).toHaveBeenLastCalledWith({ ...fence, type: 'audio-off' });
    await act(async () => starting.resolve({ ok: false, reason: 'obsolete start' }));
    act(() => publish({ ...cold, sequence: '3' }));
    expect(power.getAttribute('aria-pressed')).toBe('false');
    expect(document.activeElement).toBe(power);
    expect(container.textContent).not.toContain('obsolete start');
  });

  it('blocks Power on when pending edits fail to commit', async () => {
    const power = await renderToolbar();
    flush.mockRejectedValueOnce(new Error('edit rejected'));
    await act(async () => power.click());
    expect(request).not.toHaveBeenCalled();
    expect(power.getAttribute('aria-disabled')).toBeNull();
  });
});
