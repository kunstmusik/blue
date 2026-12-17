import { describe, expect, it, vi } from 'vite-plus/test';
import { OscCommandRouter } from '../services/osc-command-router';
import type { OscCommandEvent } from '../../shared/osc-control';

function event(commandId: OscCommandEvent['commandId'], sequence = 1): OscCommandEvent {
  return {
    sequence,
    commandId,
    receivedAddress: '/test',
    receivedAt: new Date().toISOString(),
  };
}

function makeRouter(options: { loaded?: boolean; running?: boolean } = {}) {
  const calls: string[] = [];
  const project = {
    loaded: options.loaded ?? true,
    flushPendingPatches: vi.fn(async () => {
      calls.push('flush');
    }),
    rewindToStart: vi.fn(() => {
      calls.push('rewind');
    }),
    navigateToNextMarker: vi.fn(() => {
      calls.push('next');
    }),
    navigateToPreviousMarker: vi.fn(() => {
      calls.push('previous');
    }),
  };
  const playback = {
    playAfterEdits: vi.fn(async () => {
      calls.push('play');
    }),
    stop: vi.fn(async () => {
      calls.push('stop');
    }),
  };
  const blueLive = { running: options.running ?? false };
  const api = {
    toggleProjectAudio: vi.fn(async () => {
      calls.push('audio-toggle');
    }),
    sendBlueLiveAllNotesOff: vi.fn(async () => {
      calls.push('live-all-notes-off');
    }),
  };
  const onError = vi.fn();
  return {
    calls,
    project,
    playback,
    blueLive,
    api,
    onError,
    router: new OscCommandRouter({
      getProject: () => project,
      getPlayback: () => playback,
      getBlueLive: () => blueLive,
      blueLiveApi: api,
      onError,
    }),
  };
}

describe('OscCommandRouter', () => {
  it('serializes score range changes before fresh playback', async () => {
    const harness = makeRouter();
    await Promise.all([
      harness.router.dispatch(event('score.rewind', 1)),
      harness.router.dispatch(event('score.play', 2)),
    ]);

    expect(harness.calls).toEqual(['rewind', 'flush', 'play']);
    expect(harness.playback.playAfterEdits).toHaveBeenCalledExactlyOnceWith('fresh');
  });

  it('stops regular playback even with no project but no-ops project-dependent score commands', async () => {
    const harness = makeRouter({ loaded: false });
    await harness.router.dispatch(event('score.stop'));
    await harness.router.dispatch(event('score.markerNext'));
    await harness.router.dispatch(event('score.play'));

    expect(harness.playback.stop).toHaveBeenCalledOnce();
    expect(harness.project.navigateToNextMarker).not.toHaveBeenCalled();
    expect(harness.playback.playAfterEdits).not.toHaveBeenCalled();
  });

  it('routes both marker directions through their canonical actions and flushes each patch', async () => {
    const harness = makeRouter();
    await harness.router.dispatch(event('score.markerNext', 1));
    await harness.router.dispatch(event('score.markerPrevious', 2));

    expect(harness.project.navigateToNextMarker).toHaveBeenCalledOnce();
    expect(harness.project.navigateToPreviousMarker).toHaveBeenCalledOnce();
    expect(harness.project.flushPendingPatches).toHaveBeenCalledTimes(2);
  });

  it('routes all retained Blue Live commands under their preconditions', async () => {
    const harness = makeRouter({ loaded: true, running: true });
    await harness.router.dispatch(event('blueLive.onOff', 1));
    await harness.router.dispatch(event('blueLive.allNotesOff', 3));

    expect(harness.api.toggleProjectAudio).toHaveBeenCalledOnce();
    expect(harness.api.sendBlueLiveAllNotesOff).toHaveBeenCalledOnce();
  });

  it('does not toggle Project Audio without a project or send notes while stopped', async () => {
    const harness = makeRouter({ loaded: false, running: false });
    await harness.router.dispatch(event('blueLive.onOff', 1));
    await harness.router.dispatch(event('blueLive.allNotesOff', 3));

    expect(harness.api.toggleProjectAudio).not.toHaveBeenCalled();
    expect(harness.api.sendBlueLiveAllNotesOff).not.toHaveBeenCalled();
  });

  it('interrupts Play immediately and waits for cleanup before the next Play', async () => {
    const { router, playback } = makeRouter();
    const entered = Promise.withResolvers<void>();
    const releasePlay = Promise.withResolvers<void>();
    const releaseStop = Promise.withResolvers<void>();
    playback.playAfterEdits.mockImplementationOnce(async () => {
      entered.resolve();
      await releasePlay.promise;
    });
    playback.stop.mockReturnValueOnce(releaseStop.promise);
    const first = router.dispatch(event('score.play'));
    await entered.promise;
    const stop = router.dispatch(event('score.stop', 2));
    expect(playback.stop).toHaveBeenCalledOnce();
    const next = router.dispatch(event('score.play', 3));
    releasePlay.resolve();
    await Promise.resolve();
    expect(playback.playAfterEdits).toHaveBeenCalledOnce();
    releaseStop.resolve();
    await Promise.all([first, stop, next]);
    expect(playback.playAfterEdits).toHaveBeenCalledTimes(2);
  });

  it('drops only plays queued before Stop and keeps marker changes ordered', async () => {
    const { router, calls } = makeRouter();
    await Promise.all([
      router.dispatch(event('score.rewind')),
      router.dispatch(event('score.play', 2)),
      router.dispatch(event('score.markerNext', 3)),
      router.dispatch(event('score.stop', 4)),
      router.dispatch(event('score.play', 5)),
    ]);
    expect(calls).toEqual(['rewind', 'flush', 'next', 'flush', 'stop', 'play']);
  });

  it('catches one command failure and continues processing later commands', async () => {
    const harness = makeRouter();
    harness.playback.playAfterEdits.mockRejectedValueOnce(new Error('engine unavailable'));

    await harness.router.dispatch(event('score.play', 1));
    await harness.router.dispatch(event('score.stop', 2));

    expect(harness.onError).toHaveBeenCalledOnce();
    expect(harness.playback.stop).toHaveBeenCalledOnce();
  });
});
