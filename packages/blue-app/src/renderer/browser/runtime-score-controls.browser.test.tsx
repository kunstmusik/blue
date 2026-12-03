import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { page, userEvent } from 'vite-plus/test/browser';
import type { RuntimeScorePlaybackStatus } from '../../shared/runtime-score-playback';
import { createEmptyProjectEditorSnapshot } from '../../shared/project-editor';
import { useKeyboardShortcuts } from '../hooks/use-keyboard-shortcuts';
import MainToolbar from '../components/menu-bar/MainToolbar';
import { __testResetPlaybackSessionWatermark, usePlaybackStore } from '../stores/playback-store';
import { useProjectStore } from '../stores/project-store';
import '../styles/index.css';

beforeEach(() => {
  usePlaybackStore.getState().reset();
  useProjectStore.getState().clearProject();
  __testResetPlaybackSessionWatermark();
});

afterEach(() => {
  usePlaybackStore.getState().reset();
  useProjectStore.getState().clearProject();
  __testResetPlaybackSessionWatermark();
  document.body.innerHTML = '';
  vi.unstubAllGlobals();
});

it('displays Runtime Score transport, diagnostics, Pause/Resume, and Rewind seek within the default desktop viewport', async () => {
  const mount = document.createElement('div');
  document.body.appendChild(mount);
  const root = createRoot(mount);
  const control = vi.fn().mockResolvedValue({ status: 'applied' });
  const commitProjectDocumentPatches = vi.fn().mockImplementation(async () => ({
    revision: 1,
    sessionId: useProjectStore.getState().sessionId,
    changed: false,
    patchAccepted: [true],
  }));
  vi.stubGlobal('blueAPI', {
    controlRuntimeScore: control,
    commitProjectDocumentPatches,
  });
  const snapshot = {
    path: 'runtime',
    sessionId: 1,
    sequence: 1,
    transport: 'playing',
    positionBeat: 4.125,
    positionSeconds: 2.0625,
    requestedRevision: 12,
    acceptedRevision: 11,
    appliedRevision: 11,
    diagnostic: { kind: 'pending', reason: 'Preparing the updated PianoRoll.' },
  } as const satisfies RuntimeScorePlaybackStatus;
  try {
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      loaded: true,
    });
    usePlaybackStore.getState().acceptRuntimeScoreStatus(snapshot);
    act(() => root.render(<MainToolbar />));

    const status = page.getByRole('status');
    await expect.element(status).toBeVisible();
    expect(status.element().textContent).toContain('Revision 11 applied');
    expect(status.element().textContent).toContain('Revision 12 requested');
    expect(status.element().textContent).toContain('Preparing the updated PianoRoll.');
    expect(status.element().getAttribute('data-runtime-state')).toBe('pending');
    expect(mount.querySelector('header')!.scrollWidth).toBeLessThanOrEqual(1280);

    const pause = page.getByRole('button', { name: 'Pause playback', exact: true });
    const bounds = pause.element().getBoundingClientRect();
    expect(bounds.width).toBeGreaterThanOrEqual(24);
    expect(bounds.height).toBeGreaterThanOrEqual(24);
    (pause.element() as HTMLElement).focus();
    await userEvent.keyboard('{Enter}');
    expect(control).toHaveBeenCalledWith({ sessionId: 1, type: 'pause' });
    await expect.element(pause).toHaveAttribute('aria-disabled', 'true');
    expect(document.activeElement).toBe(pause.element());

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        ...snapshot,
        sequence: 2,
        transport: 'paused',
        diagnostic: {
          kind: 'failed',
          reason: 'The orchestra or startup dependencies changed. Stop and play to apply them.',
        },
      }),
    );
    expect(status.element().textContent).toContain('Stop and play to apply them.');
    expect(status.element().getAttribute('data-runtime-state')).toBe('failed');
    expect(mount.querySelector('header')!.scrollWidth).toBeLessThanOrEqual(1280);

    const resume = page.getByRole('button', { name: 'Resume playback', exact: true });
    await expect.element(resume).toBeVisible();
    await resume.click();
    expect(control).toHaveBeenLastCalledWith({ sessionId: 1, type: 'resume' });

    const rewind = page.getByRole('button', { name: 'Rewind to Start', exact: true });
    control.mockResolvedValueOnce({ status: 'rejected', reason: 'Seek out of range.' });
    await act(async () => {
      await rewind.click();
      await useProjectStore.getState().flushPendingPatches();
    });
    expect(control).toHaveBeenLastCalledWith({
      sessionId: 1,
      type: 'seek',
      positionBeat: 0,
    });
    expect(status.element().textContent).toContain('Seek out of range.');

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        path: 'static',
        sessionId: 2,
        sequence: 3,
        reason: 'The selected Csound build does not support tracked voices.',
      }),
    );
    await expect.element(page.getByRole('button', { name: 'Stop playback' })).toBeVisible();
    expect(mount.querySelector('[data-runtime-state]')).toBeNull();
    expect(mount.innerText).not.toContain('Standard Score');
    expect(mount.innerText).not.toContain(
      'The selected Csound build does not support tracked voices.',
    );
  } finally {
    act(() => root.unmount());
    mount.remove();
    usePlaybackStore.getState().reset();
    useProjectStore.getState().clearProject();
    __testResetPlaybackSessionWatermark();
    vi.unstubAllGlobals();
  }
});

function TransportWithShortcuts() {
  useKeyboardShortcuts();
  return <MainToolbar />;
}

it.each(['toolbar', 'Space', 'Stop'] as const)(
  'handles %s while a finite Score is draining',
  async (action) => {
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      filePath: '/music/tail.blue',
      loaded: true,
    });
    const drain = {
      path: 'runtime',
      sessionId: 1,
      sequence: 1,
      transport: 'draining',
      positionBeat: 8,
      positionSeconds: 4,
      requestedRevision: 1,
      acceptedRevision: 1,
      appliedRevision: 1,
    } as const;
    const restartPlayback = vi.fn().mockResolvedValue(true);
    const controlRuntimeScore = vi.fn().mockResolvedValue({ status: 'applied' });
    vi.stubGlobal('blueAPI', { restartPlayback, controlRuntimeScore });
    const mount = document.createElement('div');
    document.body.appendChild(mount);
    const root = createRoot(mount);
    try {
      usePlaybackStore.getState().acceptRuntimeScoreStatus(drain);
      act(() => root.render(<TransportWithShortcuts />));
      expect(mount.querySelector('header')!.scrollWidth).toBeLessThanOrEqual(1280);
      if (action === 'Stop') {
        await page.getByRole('button', { name: 'Stop playback', exact: true }).click();
        expect(controlRuntimeScore).toHaveBeenCalledExactlyOnceWith({ sessionId: 1, type: 'stop' });
        expect(restartPlayback).not.toHaveBeenCalled();
        return;
      }
      await act(async () => {
        if (action === 'Space') await userEvent.keyboard('[Space]');
        else await page.getByRole('button', { name: 'Play', exact: true }).click();
      });
      await vi.waitFor(() => expect(restartPlayback).toHaveBeenCalledTimes(1));
      expect(controlRuntimeScore).not.toHaveBeenCalled();
      act(() => {
        usePlaybackStore
          .getState()
          .acceptRuntimeScoreStatus({ ...drain, sessionId: 2, sequence: 2, transport: 'playing' });
        usePlaybackStore
          .getState()
          .acceptRuntimeScoreStatus({ ...drain, sequence: 3, transport: 'completed' });
      });
      expect(usePlaybackStore.getState()).toMatchObject({
        status: 'playing',
        runtimeScoreStatus: { sessionId: 2 },
      });
    } finally {
      act(() => root.unmount());
    }
  },
);
