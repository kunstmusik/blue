import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';
import { registerHistoryEditorSettlement } from '../lib/history-scope-router';
import { useKeyboardShortcuts } from '../hooks/use-keyboard-shortcuts';
import PlaybackControls from '../components/menu-bar/PlaybackControls';
import { HostDocumentContext } from '../hooks/use-host-document';
import { usePlaybackStore } from '../stores/playback-store';
import { useProjectStore } from '../stores/project-store';

let roots: Root[] = [];
let mount: HTMLDivElement | undefined;
let frame: HTMLIFrameElement | undefined;

afterEach(async () => {
  await act(async () => {
    for (const root of roots) root.unmount();
  });
  roots = [];
  mount?.remove();
  frame?.remove();
  usePlaybackStore.getState().reset();
  useProjectStore.getState().clearProject();
  vi.unstubAllGlobals();
});

it('shows independent audition preparation and takeover in each host document', async () => {
  const identity = { documentId: 'shared-preview', sessionId: 4 };
  const requestSharedPlayback = vi.fn().mockResolvedValue({ ok: true });
  vi.stubGlobal('blueAPI', { requestSharedPlayback });
  useProjectStore.setState({ ...identity, loaded: true });
  mount = document.createElement('div');
  document.body.appendChild(mount);
  frame = document.createElement('iframe');
  frame.style.width = '800px';
  frame.style.height = '180px';
  document.body.appendChild(frame);
  const hostDocument = frame.contentDocument!;
  const detached = hostDocument.createElement('div');
  hostDocument.body.appendChild(detached);
  await act(async () => {
    for (const container of [mount!, detached]) {
      const root = createRoot(container);
      roots.push(root);
      root.render(
        <HostDocumentContext.Provider value={container.ownerDocument}>
          <PlaybackControls />
        </HostDocumentContext.Provider>,
      );
    }
  });

  const pending = {
    requestId: '1',
    attemptId: 1,
    callerId: 'detached',
    target: { timelineIds: ['phrase'] },
  };
  const status: SharedPlaybackStatus = {
    sequence: '1',
    available: true,
    fence: {
      ...identity,
      documentRevision: 1,
      generation: '1',
      runToken: '2',
      appliedRevision: '1',
    },
    desired: 'alwaysOn',
    effective: 'alwaysOn',
    readiness: 'ready',
    transport: 'playing',
    scoreParticipating: true,
    positionBeat: 8,
    tracks: [],
    audition: { available: true, pending },
  };
  const publish = usePlaybackStore.getState().acceptSharedPlaybackStatus;
  await act(async () => publish(status));
  for (const container of [mount, detached]) {
    expect(container.textContent).toContain('Preparing audition');
    expect(container.querySelector('[aria-label="Pause playback"]')).toBeTruthy();
    expect(container.querySelector('[aria-label="Play project"]')).toBeNull();
  }

  const sounding = { ...pending, runToken: '3', positionBeat: 1 };
  await act(async () =>
    publish({
      ...status,
      sequence: '2',
      audition: { available: true, sounding },
    }),
  );
  for (const container of [mount, detached]) {
    expect(container.textContent).toContain('Auditioning');
    expect(container.textContent).not.toContain('Preparing audition');
    expect(container.querySelector('[aria-label="Pause playback"]')).toBeNull();
    expect(container.querySelector('[aria-label="Stop playback"]')).toBeTruthy();
  }
  await act(async () =>
    detached.querySelector<HTMLButtonElement>('[aria-label="Play project"]')?.click(),
  );
  expect(requestSharedPlayback).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ type: 'join-score', ...identity }),
  );
});

it('starts the project when Play project is pressed during a separate render', async () => {
  const restartPlayback = vi.fn().mockResolvedValue(true);
  const stopPlayback = vi.fn();
  vi.stubGlobal('blueAPI', { restartPlayback, stopPlayback });
  useProjectStore.setState({ documentId: 'exclusive-preview', sessionId: 5, loaded: true });
  usePlaybackStore.getState().setStatus({ status: 'playing', auditioning: true });
  mount = document.createElement('div');
  document.body.appendChild(mount);
  const root = createRoot(mount);
  roots.push(root);
  await act(async () => root.render(<PlaybackControls />));
  const button = mount.querySelector<HTMLButtonElement>('[aria-label="Play project"]')!;
  await act(async () => button.click());
  expect(restartPlayback).toHaveBeenCalledOnce();
  expect(stopPlayback).not.toHaveBeenCalled();
  expect(usePlaybackStore.getState()).toMatchObject({ isPlaying: true, isAuditioning: false });
});

it('honors Stop while Play project waits for an exclusive audition edit to flush', async () => {
  const restartPlayback = vi.fn().mockResolvedValue(true);
  const stopPlayback = vi.fn().mockResolvedValue(undefined);
  const togglePlay = vi.fn();
  vi.stubGlobal('blueAPI', { restartPlayback, stopPlayback, togglePlay });
  const pending = Promise.withResolvers<void>();
  const flush = vi
    .spyOn(useProjectStore.getState(), 'flushPendingPatches')
    .mockReturnValueOnce(pending.promise);
  try {
    useProjectStore.setState({ documentId: 'stopping-preview', sessionId: 6, loaded: true });
    usePlaybackStore.getState().setStatus({ status: 'playing', auditioning: true });
    mount = document.createElement('div');
    document.body.appendChild(mount);
    const root = createRoot(mount);
    roots.push(root);
    await act(async () => root.render(<PlaybackControls />));
    const play = mount.querySelector<HTMLButtonElement>('[aria-label="Play project"]')!;
    const stop = mount.querySelector<HTMLButtonElement>('[aria-label="Stop playback"]')!;
    await act(async () => play.click());
    expect(flush).toHaveBeenCalledOnce();
    await act(async () => stop.click());
    await act(async () => pending.resolve());
    expect(stopPlayback).toHaveBeenCalledOnce();
    expect(restartPlayback).not.toHaveBeenCalled();
    expect(togglePlay).not.toHaveBeenCalled();
    expect(usePlaybackStore.getState().status).toBe('stopping');
  } finally {
    flush.mockRestore();
  }
});

it('keeps Stop available when Play supersedes an audition waiting for a local editor', async () => {
  const stopPlayback = vi.fn().mockResolvedValue(undefined);
  const togglePlay = vi.fn().mockResolvedValue(true);
  const requestScoreObjectAudition = vi.fn();
  vi.stubGlobal('blueAPI', { stopPlayback, togglePlay, requestScoreObjectAudition });
  useProjectStore.setState({ documentId: 'local-preview', sessionId: 6, loaded: true });
  const editor = Promise.withResolvers<void>();
  const patches = Promise.withResolvers<void>();
  const unregister = registerHistoryEditorSettlement(document, () => editor.promise);
  const flush = vi
    .spyOn(useProjectStore.getState(), 'flushPendingPatches')
    .mockReturnValueOnce(patches.promise);
  try {
    mount = document.createElement('div');
    document.body.appendChild(mount);
    const root = createRoot(mount);
    roots.push(root);
    const audition = usePlaybackStore.getState().auditionScoreObjects(['note']);
    await act(async () => root.render(<PlaybackControls />));
    const play = mount.querySelector<HTMLButtonElement>('[aria-label="Play"]')!;
    const stop = mount.querySelector<HTMLButtonElement>('[aria-label="Stop playback"]')!;
    expect(stop.disabled).toBe(false);
    await act(async () => play.click());
    expect(flush).toHaveBeenCalledOnce();
    expect(stop.disabled).toBe(false);
    await act(async () => stop.click());
    await act(async () => {
      editor.resolve();
      patches.resolve();
      await audition;
    });
    expect(stopPlayback).toHaveBeenCalledOnce();
    expect(togglePlay).not.toHaveBeenCalled();
    expect(requestScoreObjectAudition).not.toHaveBeenCalled();
    expect(stop.disabled).toBe(true);
  } finally {
    unregister();
    editor.resolve();
    patches.resolve();
    flush.mockRestore();
  }
});

function TransportWithShortcuts() {
  useKeyboardShortcuts();
  return <PlaybackControls />;
}

it.each(['toolbar', 'Space'] as const)(
  'cancels %s Play when Stop wins during a pending audition from idle',
  async (action) => {
    const stopPlayback = vi.fn().mockResolvedValue(undefined);
    const togglePlay = vi.fn().mockResolvedValue(true);
    vi.stubGlobal('blueAPI', { stopPlayback, togglePlay });
    const identity = { documentId: 'pending-preview', sessionId: 6 };
    useProjectStore.setState({ ...identity, filePath: 'pending.blue', loaded: true });
    const status: SharedPlaybackStatus = {
      sequence: '1',
      available: true,
      fence: {
        ...identity,
        documentRevision: 1,
        generation: '1',
        runToken: '0',
        appliedRevision: '1',
      },
      desired: 'alwaysOn',
      effective: 'alwaysOn',
      readiness: 'ready',
      transport: 'stopped',
      scoreParticipating: false,
      positionBeat: 0,
      tracks: [],
      audition: {
        available: true,
        pending: {
          requestId: '1',
          attemptId: 1,
          callerId: 'editor',
          target: { timelineIds: ['note'] },
        },
      },
    };
    usePlaybackStore.getState().acceptSharedPlaybackStatus(status);
    const pending = Promise.withResolvers<void>();
    const flush = vi
      .spyOn(useProjectStore.getState(), 'flushPendingPatches')
      .mockReturnValueOnce(pending.promise);
    try {
      mount = document.createElement('div');
      document.body.appendChild(mount);
      const root = createRoot(mount);
      roots.push(root);
      await act(async () => root.render(<TransportWithShortcuts />));
      const play = mount.querySelector<HTMLButtonElement>('[aria-label="Play"]')!;
      const stop = mount.querySelector<HTMLButtonElement>('[aria-label="Stop playback"]')!;
      expect(play.disabled).toBe(false);
      expect(stop.disabled).toBe(false);
      await act(async () => {
        if (action === 'toolbar') play.click();
        else
          document.body.dispatchEvent(
            new KeyboardEvent('keydown', { code: 'Space', bubbles: true }),
          );
      });
      expect(flush).toHaveBeenCalledOnce();
      await act(async () => stop.click());
      await act(async () =>
        usePlaybackStore.getState().acceptSharedPlaybackStatus({
          ...status,
          sequence: '2',
          audition: { available: true },
        }),
      );
      await act(async () => pending.resolve());
      expect(stopPlayback).toHaveBeenCalledOnce();
      expect(togglePlay).not.toHaveBeenCalled();
      expect(usePlaybackStore.getState().isPlaying).toBe(false);
      await act(async () => play.click());
      expect(togglePlay).toHaveBeenCalledOnce();
    } finally {
      flush.mockRestore();
    }
  },
);
