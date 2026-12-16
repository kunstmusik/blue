import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';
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
