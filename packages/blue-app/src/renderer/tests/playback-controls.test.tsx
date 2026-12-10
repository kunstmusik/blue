// @vitest-environment jsdom

import React from 'react';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { toast } from 'sonner';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createEmptyProjectEditorSnapshot } from '../../shared/project-editor';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';
import type { RuntimeScorePlaybackStatus } from '../../shared/runtime-score-playback';
import PlaybackControls from '../components/menu-bar/PlaybackControls';
import ToolbarDisplays from '../components/menu-bar/ToolbarDisplays';
import { buildPlayheadDisplayState } from '../components/menu-bar/toolbar-formatters';
import { TimeBase } from '../../shared/time-base';
import { useLiveTimePointerBeats } from '../components/workbench/panels/score/use-live-time-pointer-beats';
import { __testResetPlaybackSessionWatermark, usePlaybackStore } from '../stores/playback-store';
import { useProjectStore } from '../stores/project-store';

function renderControls(): { container: HTMLDivElement; root: Root } {
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);
  act(() => root.render(<PlaybackControls />));
  return { container, root };
}

beforeEach(() => {
  useProjectStore.getState().clearProject();
  usePlaybackStore.getState().reset();
  __testResetPlaybackSessionWatermark();
});

afterEach(() => {
  document.body.innerHTML = '';
  vi.unstubAllGlobals();
});

describe('PlaybackControls project availability', () => {
  it('enables Play for a loaded project that has not been saved yet', () => {
    const snapshot = createEmptyProjectEditorSnapshot();
    useProjectStore.getState().setProjectInfo({
      ...snapshot,
      filePath: null,
      loaded: true,
    });

    const { container, root } = renderControls();
    const play = container.querySelector('button[title="Play"]') as HTMLButtonElement | null;

    expect(useProjectStore.getState().loaded).toBe(true);
    expect(useProjectStore.getState().filePath).toBeNull();
    expect(play?.disabled).toBe(false);

    act(() => root.unmount());
  });

  it('exposes platform-specific shortcut in Follow Playback title and reflects aria-pressed state', () => {
    const isMac =
      typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/.test(navigator.platform);
    const expectedShortcut = isMac ? 'Command+Shift+F' : 'Control+Shift+F';

    usePlaybackStore.setState({ followPlayback: false });
    const { container, root } = renderControls();

    const button = container.querySelector(
      'button[title*="Follow playback"]',
    ) as HTMLButtonElement | null;
    expect(button).not.toBeNull();
    expect(button?.getAttribute('title')).toBe(`Follow playback off (${expectedShortcut})`);
    expect(button?.getAttribute('aria-label')).toBe(`Follow playback off (${expectedShortcut})`);
    expect(button?.getAttribute('aria-pressed')).toBe('false');

    act(() => {
      usePlaybackStore.setState({ followPlayback: true });
    });

    expect(button?.getAttribute('title')).toBe(`Follow playback on (${expectedShortcut})`);
    expect(button?.getAttribute('aria-pressed')).toBe('true');

    act(() => root.unmount());
  });
});

describe('Runtime Score controls', () => {
  it('shows Pause and Resume from applied transport, ignoring stale status and completing cleanly', async () => {
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      loaded: true,
    });
    usePlaybackStore.getState().setStatus({ status: 'playing' });
    const request = vi.fn().mockResolvedValue({ status: 'applied' });
    vi.stubGlobal('blueAPI', { controlRuntimeScore: request });

    const { container, root } = renderControls();
    const status = {
      path: 'runtime',
      sessionId: 10,
      sequence: 41,
      transport: 'playing',
      positionBeat: 4,
      positionSeconds: 2,
      requestedRevision: 2,
      acceptedRevision: 2,
      appliedRevision: 2,
    } as const satisfies RuntimeScorePlaybackStatus;

    const button = (name: string) =>
      container.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`);
    const primary = button('Play');
    const stop = button('Stop playback');
    expect(primary?.disabled).toBe(true);
    expect(button('Pause playback')).toBeNull();
    act(() => usePlaybackStore.getState().acceptRuntimeScoreStatus(status));
    expect(button('Pause playback')).toBe(primary);
    expect(button('Stop playback')).toBe(stop);
    await act(async () => button('Pause playback')?.click());
    expect(request).toHaveBeenCalledWith({ type: 'pause', sessionId: 10 });
    expect(button('Resume playback')).toBeNull();
    expect(button('Pause playback')?.getAttribute('aria-disabled')).toBe('true');
    await act(async () => button('Pause playback')?.click());
    expect(request).toHaveBeenCalledOnce();

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        ...status,
        sequence: 43,
        transport: 'paused',
      }),
    );
    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        ...status,
        sequence: 42,
      }),
    );
    expect(button('Resume playback')?.hasAttribute('aria-disabled')).toBe(false);
    expect(button('Resume playback')).toBe(primary);
    expect(button('Stop playback')).toBe(stop);

    await act(async () => button('Resume playback')?.click());
    expect(request).toHaveBeenLastCalledWith({ type: 'resume', sessionId: 10 });
    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        ...status,
        sequence: 44,
        transport: 'completed',
      }),
    );
    expect(button('Play')).toBe(primary);
    expect(button('Play')?.disabled).toBe(false);
    expect(button('Resume playback')).toBeNull();

    act(() => root.unmount());
  });

  it('uses applied project beats and seconds while a different tempo is authored', () => {
    const { transport } = createEmptyProjectEditorSnapshot();
    const displayed = buildPlayheadDisplayState(
      { ...transport, renderStartTime: 12 },
      {
        status: 'playing',
        hasClock: false,
        elapsedSeconds: 200,
        source: 'idle-anchor',
        appliedPosition: { beat: 7, seconds: 3.5 },
      },
      { syncPrimaryFormat: TimeBase.BEATS, syncSecondaryFormat: TimeBase.TIME },
    );
    expect(displayed).toMatchObject({
      displayBeat: 7,
      displaySeconds: 3.5,
      source: 'engine-authority',
    });
  });

  it('keeps the standard transport available without a fallback status card', () => {
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      loaded: true,
    });
    usePlaybackStore.getState().setStatus({ status: 'playing' });
    usePlaybackStore.getState().acceptRuntimeScoreStatus({
      path: 'static',
      sequence: 51,
      sessionId: 11,
      reason: 'Runtime Score is qualified at 48 kHz with 64-frame blocks.',
    });
    const { container, root } = renderControls();
    expect(container.querySelector('button[aria-label="Stop playback"]')).not.toBeNull();
    expect(container.querySelector('button[aria-label="Pause playback"]')).toBeNull();
    expect(container.querySelector('[data-runtime-state]')).toBeNull();
    expect(container.textContent).not.toContain('Standard Score');
    expect(container.textContent).not.toContain(
      'Runtime Score is qualified at 48 kHz with 64-frame blocks.',
    );
    act(() => root.unmount());
  });

  it('routes Rewind to Start through explicit Runtime Score seek without a Score revision change (T051)', async () => {
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      loaded: true,
    });
    const request = vi.fn().mockResolvedValue({ status: 'applied' });
    vi.stubGlobal('blueAPI', {
      controlRuntimeScore: request,
      commitProjectDocumentPatches: vi.fn().mockImplementation(async () => ({
        revision: 1,
        sessionId: useProjectStore.getState().sessionId,
        changed: false,
        patchAccepted: [true],
      })),
    });
    usePlaybackStore.getState().acceptRuntimeScoreStatus({
      path: 'runtime',
      sessionId: 12,
      sequence: 60,
      transport: 'playing',
      positionBeat: 10,
      positionSeconds: 5,
      requestedRevision: 1,
      acceptedRevision: 1,
      appliedRevision: 1,
    });

    const { container, root } = renderControls();
    const rewind = container.querySelector(
      'button[aria-label="Rewind to Start"]',
    ) as HTMLButtonElement | null;
    expect(rewind?.disabled).toBe(false);

    await act(async () => {
      rewind?.click();
      await useProjectStore.getState().flushPendingPatches();
    });
    expect(request).toHaveBeenCalledWith({ type: 'seek', sessionId: 12, positionBeat: 0 });
    act(() => root.unmount());
  });

  it('renders distinguishable applied/requested revisions and pending/failed/unavailable diagnostics without truncation clipping (T052)', () => {
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      loaded: true,
    });
    const base = {
      path: 'runtime',
      sessionId: 13,
      sequence: 70,
      transport: 'playing',
      positionBeat: 4,
      positionSeconds: 2,
      requestedRevision: 12,
      acceptedRevision: 11,
      appliedRevision: 11,
    } as const;

    const { container, root } = renderControls();
    const statusEl = () => container.querySelector('[role="status"]') as HTMLElement | null;

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        ...base,
        diagnostic: { kind: 'pending', reason: 'Preparing the updated PianoRoll.' },
      }),
    );
    expect(statusEl()?.getAttribute('data-runtime-state')).toBe('pending');
    expect(statusEl()?.className).not.toContain('max-w-44');
    expect(statusEl()?.className).not.toContain('truncate');
    expect(statusEl()?.textContent).toContain('Revision 11 applied');
    expect(statusEl()?.textContent).toContain('Revision 12 requested');
    expect(statusEl()?.textContent).toContain('Preparing the updated PianoRoll.');

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        ...base,
        sequence: 71,
        diagnostic: {
          kind: 'failed',
          reason: 'The orchestra or startup dependencies changed. Stop and play to apply them.',
        },
      }),
    );
    expect(statusEl()?.getAttribute('data-runtime-state')).toBe('failed');
    expect(statusEl()?.textContent).toContain('Failed');
    expect(statusEl()?.textContent).toContain('Stop and play to apply them.');

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        ...base,
        sequence: 72,
        diagnostic: {
          kind: 'unavailable',
          reason: 'Runtime Score is unavailable for this playback session.',
        },
      }),
    );
    expect(statusEl()?.getAttribute('data-runtime-state')).toBe('unavailable');
    expect(statusEl()?.textContent).toContain('Unavailable');
    expect(statusEl()?.textContent).toContain(
      'Runtime Score is unavailable for this playback session.',
    );

    act(() => root.unmount());
  });

  it('releases the ToolbarDisplays playhead when Runtime Score playback reaches completed (T053)', () => {
    const snapshot = createEmptyProjectEditorSnapshot();
    useProjectStore.getState().setProjectInfo({
      ...snapshot,
      loaded: true,
      transport: {
        ...snapshot.transport,
        renderStartTime: 2,
        tempoMap: {
          enabled: false,
          visible: false,
          points: [{ beat: 0, tempo: 120, curveType: 'constant' }],
        },
      },
    });
    const container = document.createElement('div');
    document.body.appendChild(container);
    const root = createRoot(container);
    act(() => root.render(<ToolbarDisplays />));

    const playheadText = () =>
      container.querySelector('.toolbar-display-main--playhead')?.textContent ?? '';
    const secondaryText = () =>
      container.querySelector('.toolbar-display-secondary--playhead')?.textContent ?? '';

    expect(playheadText()).toBe('2.00');

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        path: 'runtime',
        sessionId: 14,
        sequence: 80,
        transport: 'playing',
        positionBeat: 8,
        positionSeconds: 4,
        requestedRevision: 1,
        acceptedRevision: 1,
        appliedRevision: 1,
      }),
    );
    expect(playheadText()).toBe('8.00');
    expect(secondaryText()).toContain('0:04.000');

    act(() =>
      usePlaybackStore.getState().acceptRuntimeScoreStatus({
        path: 'runtime',
        sessionId: 14,
        sequence: 81,
        transport: 'completed',
        positionBeat: 12,
        positionSeconds: 6,
        requestedRevision: 1,
        acceptedRevision: 1,
        appliedRevision: 1,
      }),
    );
    expect(playheadText()).toBe('2.00');

    act(() => root.unmount());
  });
});

it('uses the same applied shared beat in the toolbar and Score across seeks, pauses, and disablement', async () => {
  const snapshot = createEmptyProjectEditorSnapshot();
  useProjectStore.getState().setProjectInfo({
    ...snapshot,
    loaded: true,
    documentId: 'shared-score',
    sessionId: 7,
    transport: {
      ...snapshot.transport,
      renderStartTime: 12,
      tempoMap: {
        enabled: true,
        visible: true,
        points: [
          { beat: 0, tempo: 60, curveType: 'constant' },
          { beat: 4, tempo: 120, curveType: 'constant' },
        ],
      },
    },
  });
  const running: SharedPlaybackStatus = {
    sequence: '1',
    available: true,
    fence: {
      documentId: 'shared-score',
      sessionId: 7,
      documentRevision: 0,
      generation: '1',
      runToken: '1',
      appliedRevision: '1',
    },
    saved: true,
    override: null,
    desired: 'alwaysOn',
    effective: 'alwaysOn',
    readiness: 'ready',
    transport: 'playing',
    scoreParticipating: false,
    positionBeat: 14,
    bpm: 60,
    sampleRate: 48000,
    tracks: [],
  };
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);
  function ScorePointer() {
    return <output data-score-pointer>{useLiveTimePointerBeats()}</output>;
  }

  const request = vi.fn().mockResolvedValue({ ok: false, reason: 'Track state changed.' });
  vi.stubGlobal('blueAPI', { requestSharedPlayback: request });
  const showError = vi.spyOn(toast, 'error').mockReturnValue('');
  const accept = usePlaybackStore.getState().acceptSharedPlaybackStatus;
  try {
    act(() =>
      root.render(
        <>
          <PlaybackControls />
          <ToolbarDisplays />
          <ScorePointer />
        </>,
      ),
    );
    const beat = () => container.querySelector('.toolbar-display-main--playhead')?.textContent;
    const time = () => container.querySelector('.toolbar-display-secondary--playhead')?.textContent;
    const pointer = () => container.querySelector('[data-score-pointer]')?.textContent;

    act(() => accept(running));
    expect(beat()).toBe('14.00');
    expect(time()).toContain('0:09.000');
    expect(pointer()).toBe('14');
    expect(usePlaybackStore.getState().clock).toBeNull();

    await act(async () => usePlaybackStore.getState().togglePlay());
    expect(request).toHaveBeenCalledWith({ ...running.fence, type: 'join-score' });
    expect(showError).toHaveBeenCalledWith('Could not join Score', {
      description: 'Track state changed.',
    });
    await act(async () =>
      container.querySelector<HTMLButtonElement>('[aria-label="Pause playback"]')?.click(),
    );
    expect(request).toHaveBeenLastCalledWith({ ...running.fence, type: 'pause' });

    act(() => accept({ ...running, sequence: '2', transport: 'paused', positionBeat: 6 }));
    expect(beat()).toBe('6.00');
    expect(time()).toContain('0:05.000');
    expect(pointer()).toBe('6');
    expect(container.querySelector('[aria-label="Resume playback"]')).not.toBeNull();

    act(() => {
      accept({ ...running, sequence: '3', available: false });
      accept(running);
    });
    expect(beat()).toBe('12.00');
    expect(pointer()).toBe('');
    expect(container.querySelector('[aria-label="Pause playback"]')).toBeNull();
    expect(usePlaybackStore.getState().sharedPlaybackStatus?.available).toBe(false);
  } finally {
    act(() => root.unmount());
    showError.mockRestore();
  }
});
