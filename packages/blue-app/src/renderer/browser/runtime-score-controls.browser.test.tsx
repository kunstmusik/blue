import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import { toast, Toaster } from 'sonner';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { page, userEvent } from 'vite-plus/test/browser';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';
import type { RuntimeScorePlaybackStatus } from '../../shared/runtime-score-playback';
import { createEmptyProjectEditorSnapshot } from '../../shared/project-editor';
import { PROJECT_MESSAGES_TAB } from '../../shared/xml-diagnostics';
import { useKeyboardShortcuts } from '../hooks/use-keyboard-shortcuts';
import MainToolbar from '../components/menu-bar/MainToolbar';
import { rendererToastOptions } from '../lib/toast-styles';
import { useOutputStore } from '../stores/output-store';
import { __testResetPlaybackSessionWatermark, usePlaybackStore } from '../stores/playback-store';
import { useProjectStore } from '../stores/project-store';
import { useWorkbenchStore } from '../stores/workbench-store';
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

it('keeps the toolbar stable when shared audio is unavailable and exposes action details on demand', async () => {
  const mount = document.createElement('div');
  mount.style.width = '1280px';
  document.body.appendChild(mount);
  const root = createRoot(mount);
  const initial = {
    sequence: '1',
    available: true,
    fence: {
      documentId: 'audio-test',
      sessionId: 1,
      documentRevision: 0,
      generation: '0',
      runToken: '0',
      appliedRevision: '0',
    },
    desired: 'renderOnPlay',
    effective: 'renderOnPlay',
    readiness: 'off',
    transport: 'stopped',
    scoreParticipating: false,
    tracks: [],
  } as const satisfies SharedPlaybackStatus;
  const reason = 'This orchestra uses an opcode that needs separate playback. '.repeat(30);
  let publish: ((status: SharedPlaybackStatus) => void) | undefined;
  const request = vi.fn().mockResolvedValue({ ok: false, reason });
  vi.stubGlobal('blueAPI', {
    getSharedPlaybackStatus: async () => initial,
    onSharedPlaybackStatus: (listener: typeof publish) => {
      publish = listener;
      return () => {};
    },
    requestSharedPlayback: request,
  });
  const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
  const dismiss = vi.spyOn(toast, 'dismiss');
  useOutputStore.getState().resetTab(PROJECT_MESSAGES_TAB);
  try {
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      documentId: initial.fence.documentId,
      sessionId: initial.fence.sessionId,
      loaded: true,
    });
    act(() =>
      root.render(
        <>
          <TransportWithShortcuts />
          <Toaster toastOptions={rendererToastOptions} />
        </>,
      ),
    );
    const audioToggle = page.getByRole('button', { name: 'Project Audio', exact: true });
    await expect.element(audioToggle).toBeVisible();
    await expect.element(audioToggle).toHaveAttribute('aria-pressed', 'false');
    expect(audioToggle.element().querySelector('svg.lucide-power')).toBeVisible();
    const toolbar = mount.querySelector('header')!;
    const geometry = () => [toolbar.scrollWidth, toolbar.getBoundingClientRect().height];
    const before = geometry();
    act(() => publish?.({ ...initial, sequence: '2', readiness: 'failed', reason }));
    expect(geometry()).toEqual(before);
    expect(toolbar.scrollWidth).toBeLessThanOrEqual(1280);
    expect(toolbar).not.toHaveTextContent(reason.trim());
    expect(document.querySelector('[data-sonner-toast]')).toBeNull();
    expect(request).not.toHaveBeenCalled();

    act(() => {
      toast.error('Another Track could not launch', {
        action: { label: 'Show details', onClick: () => {} },
      });
    });
    await expect.element(page.getByText('Another Track could not launch')).toBeVisible();
    dismiss.mockClear();
    (audioToggle.element() as HTMLButtonElement).focus();
    await userEvent.keyboard('{Enter}');
    expect(request).toHaveBeenCalledExactlyOnceWith({ ...initial.fence, type: 'audio-on' });
    await expect.element(page.getByText('Could not turn on project audio')).toBeVisible();
    expect(dismiss).not.toHaveBeenCalled();
    expect(geometry()).toEqual(before);
    expect(document.activeElement).toBe(audioToggle.element());
    expect(open).not.toHaveBeenCalled();
    const showDetails = page
      .getByRole('listitem')
      .filter({ hasText: 'Could not turn on project audio' })
      .getByRole('button', { name: 'Show details' });
    await showDetails.click();
    expect(open).toHaveBeenCalledExactlyOnceWith('OutputTopComponent');
    expect(useOutputStore.getState().activeTabId).toBe(PROJECT_MESSAGES_TAB);
    expect(
      useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB]?.lines.map((line) => line.text),
    ).toContain(reason);
    expect(geometry()).toEqual(before);

    const superseded = Promise.withResolvers<{ ok: false; reason: string }>();
    request.mockReturnValueOnce(superseded.promise);
    await audioToggle.dblClick();
    expect(request).toHaveBeenCalledTimes(2);
    await expect.element(audioToggle).toHaveAttribute('aria-disabled', 'true');
    expect(document.activeElement).toBe(audioToggle.element());
    await userEvent.keyboard('{Enter}');
    expect(request).toHaveBeenCalledTimes(2);
    act(() => publish?.({ ...initial, sequence: '3', readiness: 'preparing' }));
    await expect.element(audioToggle).toHaveAttribute('aria-pressed', 'true');
    await expect
      .element(page.getByText('Preparing project audio', { exact: true }))
      .toBeInTheDocument();
    expect(geometry()).toEqual(before);
    const repeatedEnter = new KeyboardEvent('keydown', {
      key: 'Enter',
      repeat: true,
      bubbles: true,
      cancelable: true,
    });
    act(() => audioToggle.element().dispatchEvent(repeatedEnter));
    expect(repeatedEnter.defaultPrevented).toBe(true);
    act(() =>
      audioToggle.element().dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 2 })),
    );
    expect(request).toHaveBeenCalledTimes(2);
    const retirement = Promise.withResolvers<{ ok: true }>();
    request.mockReturnValueOnce(retirement.promise);
    await audioToggle.click();
    expect(request).toHaveBeenLastCalledWith({ ...initial.fence, type: 'audio-off' });
    await act(async () => superseded.resolve({ ok: false, reason: 'Obsolete audio request' }));
    await expect.element(audioToggle).toHaveAttribute('aria-disabled', 'true');
    expect(
      useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB]?.lines.map((line) => line.text),
    ).not.toContain('Obsolete audio request');
    await act(async () => retirement.resolve({ ok: true }));

    const active = { ...initial, sequence: '4', readiness: 'ready', transport: 'playing' } as const;
    act(() => publish?.(active));
    (audioToggle.element() as HTMLButtonElement).focus();
    const menu = page.getByRole('menu', { name: 'Project Audio mode' });
    await userEvent.keyboard('{Shift>}{F10}{/Shift}');
    await expect.element(menu).not.toBeInTheDocument();
    await userEvent.keyboard('{ContextMenu}');
    await expect.element(menu).not.toBeInTheDocument();
    await audioToggle.click({ button: 'right' });
    await expect
      .element(menu.getByRole('menuitemradio', { name: 'Render on Play' }))
      .toHaveAttribute('aria-checked', 'true');
    await userEvent.keyboard('{Escape}');
    await expect.element(menu).not.toBeInTheDocument();
    expect(request).toHaveBeenCalledTimes(3);

    request.mockResolvedValueOnce({ ok: true });
    await audioToggle.click({ button: 'right' });
    await menu.getByRole('menuitemradio', { name: 'Always On' }).click();
    expect(request).toHaveBeenCalledTimes(4);
    expect(request).toHaveBeenLastCalledWith({
      ...initial.fence,
      type: 'set-lifetime',
      lifetime: 'alwaysOn',
    });
    act(() => publish?.({ ...active, sequence: '5', desired: 'alwaysOn' }));
    await audioToggle.click({ button: 'right' });
    await expect
      .element(menu.getByRole('menuitemradio', { name: 'Always On' }))
      .toHaveAttribute('aria-checked', 'true');
    await expect.element(menu.getByText('Applies after Stop')).toBeVisible();
    await userEvent.keyboard('{Escape}');
    await expect.element(menu).not.toBeInTheDocument();

    request.mockResolvedValueOnce({ ok: true });
    (audioToggle.element() as HTMLButtonElement).focus();
    await userEvent.keyboard(' ');
    expect(request).toHaveBeenCalledTimes(5);
    expect(request).toHaveBeenLastCalledWith({ ...initial.fence, type: 'audio-off' });

    act(() =>
      usePlaybackStore.getState().acceptSharedPlaybackStatus({
        ...initial,
        sequence: '4',
        readiness: 'ready',
        transport: 'playing',
      }),
    );
    const supersededSeek = Promise.withResolvers<{ ok: false; reason: string }>();
    request.mockReturnValueOnce(supersededSeek.promise);
    void usePlaybackStore.getState().seekRuntimeScore(2);
    request.mockResolvedValueOnce({ ok: false, reason: 'Seek is outside the current score.' });
    await act(() => usePlaybackStore.getState().seekRuntimeScore(16));
    expect(request).toHaveBeenLastCalledWith({ ...initial.fence, type: 'seek', positionBeat: 16 });
    await expect.element(page.getByText('Could not seek playback')).toBeVisible();
    await expect.element(page.getByText('Seek is outside the current score.')).toBeVisible();
    expect(toolbar.querySelector('[data-runtime-state]')).toBeNull();
    await act(async () => supersededSeek.resolve({ ok: false, reason: 'Older seek failed.' }));
    await expect.element(page.getByText('Older seek failed.')).not.toBeInTheDocument();
  } finally {
    act(() => toast.dismiss());
    act(() => root.unmount());
    mount.remove();
    open.mockRestore();
    dismiss.mockRestore();
    useOutputStore.getState().resetTab(PROJECT_MESSAGES_TAB);
  }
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
