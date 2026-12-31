import { existsSync } from 'node:fs';
import { mkdtemp, open, readFile, rename, rm, stat, utimes, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  AudioClip,
  BlueData,
  copyClipItem,
  Effect,
  GenericInstrument,
  GenericScore,
  LiveObject,
  Machine,
  TimeBehavior,
  TimeDuration,
  TimePosition,
  ScoreTrack,
  TrackLayerGroup,
  type PolyObject,
} from '@blue/data';
import {
  EngineClient,
  PROJECT_EVALUATE_FEATURE,
  PROJECT_INPUT_FEATURE,
  type RuntimeScoreSharedCandidate,
  type RuntimeScoreSharedSnapshot,
} from '@blue/engine-client';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';

import {
  createSharedPlaybackProject,
  createSharedPlaybackStemWav,
} from '../../../blue-data/src/test-support/shared-playback-project';
import { decodeWavFile } from '../../../blue-data/src/test-support/csd-render-fixtures';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { makeProjectAudioHost, parkedProjectAudio } from '../test-support/project-audio';
import {
  createDefaultProgramSettings,
  type ProjectAudioLifetime,
} from '../shared/program-settings';
import {
  RENDER_OPERATION_STATUS_CHANNEL,
  type RenderOperationStatus,
} from '../shared/render-freeze-contract';
import { BlueLiveTriggerController } from './blue-live-trigger-controller';
import * as clipPlayback from './clip-playback';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { useFixedMixerPeer } from './fixed-mixer-test-support';
import { ProjectHistory } from './project-history';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
import {
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updateProjectAudioLifetime,
} from './program-settings-store';
import { ProjectSession } from './project-session';
import { createRenderFreezeCoordinator } from './render-freeze-coordinator';
import { qualifySharedPlaybackOrchestra } from './runtime-score-candidate';
import { SharedProjectPlayback } from './shared-project-playback';
import {
  assignScoreObjectId,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
  reconcileMixerWithArrangement,
  type ScoreObjectEditorTargetSnapshot,
} from '../shared/project-editor';
import { transferProjectEditorIdentities } from '../shared/project-editor/identity';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: { showSaveDialog: vi.fn() },
  shell: { showItemInFolder: vi.fn() },
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const sidecar = process.env.BLUE_ENGINE_PATH;
const oldSidecar = process.env.BLUE_OLD_ENGINE_PATH;
const requireStock = process.env.BLUE_REQUIRE_SHARED_PLAYBACK_TESTS === '1';
const requireOld = process.env.BLUE_REQUIRE_LEGACY_ENGINE_TESTS === '1';
const lifetimes = ['renderOnPlay', 'alwaysOn'] as const;
const nullOptions = ['-+rtaudio=null', '-odac', '-d', '-m0'];
const window = {
  isDestroyed: () => false,
  webContents: { isDestroyed: () => false, send: vi.fn() },
} as never;

let directory: string;
beforeEach(async () => {
  directory = await mkdtemp(join(tmpdir(), 'blue-shared-compatibility-'));
  setSettingsFilePathForTesting(join(directory, 'settings.json'));
  clearSettingsCache();
  vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
});
afterEach(async () => {
  vi.unstubAllEnvs();
  clearSettingsCache();
  await rm(directory, { force: true, recursive: true });
});

function runtime(enginePath: string) {
  return new EngineRuntimeService({
    isPackaged: false,
    repoRoot: root,
    resourcesPath: root,
    getSettingsEnginePath: () => enginePath,
    getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
  });
}

function installed(path: string | undefined, label: string): string {
  if (!(path && existsSync(path))) throw new Error(`Set ${label} to the installed engine binary.`);
  return path;
}

function roundTripFixture() {
  return BlueData.loadFromString(createSharedPlaybackProject().data.saveToString());
}

function harness(
  data: BlueData,
  bridge: EngineBridge | null,
  service: EngineRuntimeService | null,
  enabled: () => boolean,
  registerRuntimePerformance?: ConstructorParameters<
    typeof SharedProjectPlayback
  >[0]['registerRuntimePerformance'],
  preparationOptions: Pick<
    ConstructorParameters<typeof SharedProjectPlayback>[0],
    'sampleDirectory' | 'prepareLiveOnly' | 'prepareStockScore' | 'restartStockLoop'
  > = {},
) {
  const filename = join(directory, 'compatibility.blue');
  const project = new ProjectSession();
  project.replace(data, filename);
  const preparation = new ClipStretchPreparation({
    executeCsound: (request, hooks) => {
      if (!service) throw new Error('Unexpected media preparation.');
      return service.executeCsound(request, hooks);
    },
  });
  const shared = new SharedProjectPlayback({
    enabled,
    registerRuntimePerformance,
    ...preparationOptions,
    readProject: () => project.read(),
    bridge: () => bridge,
    projectDirectory: () => directory,
    engineOptions: () => [...nullOptions],
    prepareMedia: preparation,
    notify: () => {},
  });
  const selectLifetime = async (lifetime: ProjectAudioLifetime) => {
    const selected = await shared.command({
      ...shared.status().fence!,
      type: 'set-lifetime',
      lifetime,
    });
    expect(selected).toEqual({ ok: true });
    expect(shared.status().desired).toBe(lifetime);
  };
  const startOrdinaryScore = async () => {
    if (!bridge) throw new Error('The test requires an ordinary Score bridge.');
    const render = data.toRealtimePlaybackCSD();
    const playback = await bridge.playCSD(render.csdText, render.parameters, undefined, directory, [
      ...nullOptions,
    ]);
    expect(playback, playback.errorMessage).toMatchObject({ ok: true });
    expect(bridge.hasRuntimeScorePlayback()).toBe(false);
    await bridge.stopEngine(false);
  };
  return {
    filename,
    project,
    shared,
    preparation,
    selectLifetime,
    startOrdinaryScore,
    async dispose() {
      await shared.dispose();
      await bridge?.stopEngine(false);
      await preparation.dispose();
    },
  };
}

function fixtureStem(data: BlueData, groupId: string, trackId: string) {
  const groupIndex = data
    .getScore()
    .findIndex((group) => group instanceof TrackLayerGroup && group.getUniqueId() === groupId);
  const group = data.getScore()[groupIndex] as TrackLayerGroup;
  const layerIndex = group.findIndex((track) => track.getUniqueId() === trackId);
  const track = group[layerIndex]!;
  const clip = track[0] as AudioClip;
  return { groupIndex, group, layerIndex, track, clip };
}

it('leaves the global lifetime unchanged when the toolbar is unavailable', async () => {
  const app = harness(roundTripFixture(), null, null, () => false);
  try {
    const status = app.shared.status();
    expect(status.available).toBe(false);
    expect(
      await app.shared.command({ ...status.fence!, type: 'set-lifetime', lifetime: 'alwaysOn' }),
    ).toMatchObject({ ok: false, reason: /unavailable/i });
    expect(app.shared.status().desired).toBe(status.desired);
  } finally {
    await app.dispose();
  }
});

it('never reruns an active Machine through the whole Score fallback after generation fails', async () => {
  updateProjectAudioLifetime('renderOnPlay');
  const { data } = createProjectPerformanceFixture({ kind: 'zero-track' });
  const machine = new Machine();
  machine.setOutputMode('SCORE');
  machine.setScoreMode('SCRIPT');
  machine.setLanguageType('JAVASCRIPT');
  machine.setCode('throw new Error("generator failed");');
  (data.getScore()[0] as PolyObject)[0]!.splice(0, 1, machine);
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const start = vi.spyOn(bridge, 'startSharedPlayback');
  const prepareStockScore = vi.fn(async (snapshot: BlueData) => snapshot.toRealtimePlaybackCSD());
  const app = harness(data, bridge, null, () => true, undefined, { prepareStockScore });
  try {
    expect(await app.shared.play()).toBeFalsy();
    expect(app.shared.status().reason).toContain('generator failed');
    expect(prepareStockScore).not.toHaveBeenCalled();
    expect(start).not.toHaveBeenCalled();
  } finally {
    await app.dispose();
  }
});

it('skips Score preparation for an edit superseded during the engine read', async () => {
  const data = new BlueData();
  data.setRenderEndTime(12);
  const revisionsPrepared: number[] = [];
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const host = makeProjectAudioHost(parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n));
  const read = host.read.getMockImplementation()!;
  const publish = vi.fn(async (candidate: RuntimeScoreSharedCandidate) => {
    const observed = await read();
    host.patch({ appliedRevision: candidate.revision, acceptedRevision: candidate.revision });
    return {
      kind: 'publish' as const,
      identity: candidate.revision,
      code: 'applied' as const,
      runToken: observed.runToken,
      revision: candidate.revision,
      targetCommandId: 0n,
      reason: 'none' as const,
      members: [],
    };
  });
  vi.spyOn(bridge, 'startSharedPlayback').mockResolvedValue({ ...host, publish });
  const app = harness(data, bridge, null, () => true, undefined, {
    sampleDirectory: (snapshot) => {
      revisionsPrepared.push(snapshot.getRenderStartTime());
      return null;
    },
  });
  const enteredRead = createDeferred<void>();
  const finishRead = createDeferred<void>();
  try {
    expect(await app.shared.play(), app.shared.status().reason).toBe(true);
    expect(revisionsPrepared).toEqual([0]);
    host.read.mockImplementationOnce(async () => {
      enteredRead.resolve();
      await finishRead.promise;
      return read();
    });
    const editStart = (beat: number) => {
      const updated = data.deepCopy('history');
      updated.setRenderStartTime(beat);
      app.project.publishCommittedDocument(updated);
      app.shared.onProjectEdit();
    };
    editStart(2);
    await enteredRead.promise;
    editStart(4);
    finishRead.resolve();
    await app.shared.whenEditsSettled();

    expect(revisionsPrepared).toEqual([0, 4]);
    expect(publish).toHaveBeenCalledOnce();
    expect(app.shared.status().reason).toBeUndefined();
  } finally {
    finishRead.resolve();
    await app.dispose();
  }
});

it.each(lifetimes)(
  'only requires participating recordings when playing in %s',
  async (lifetime) => {
    const data = roundTripFixture();
    const group = data.getScore().find((group) => group instanceof TrackLayerGroup)!;
    const included = group.newLayerAt(group.length);
    const excluded = group.newLayerAt(group.length);
    excluded.setMuted(true);
    data.getScore().trackLayerMuteSoloMode = 'event';
    data.setRenderStartTime(4);
    data.setRenderEndTime(12);
    const context = data.getScore().getTimeContext();
    const put = (track: ScoreTrack, name: string, beat: number, synced = true) => {
      const clip = new AudioClip();
      clip.setAudioFile(join(directory, name));
      clip.setStartTime(TimePosition.beats(beat));
      clip.setAudioDuration(2);
      if (synced) {
        clip.editTiming(context, { kind: 'fitBeats', beats: 2, startSeconds: 0, endSeconds: 2 });
      } else {
        clip.editTiming(context, { kind: 'excerpt', startSeconds: 0, endSeconds: 2 });
      }
      track.push(clip);
    };
    put(included, 'after-window.wav', 12, false);
    put(excluded, 'unavailable-muted.wav', 6);
    put(included, 'earlier.wav', 0, false);
    put(included, 'spanning.wav', 3, false);
    await writeFile(join(directory, 'spanning.wav'), createSharedPlaybackStemWav());

    const bridge = new EngineBridge(window, 'unused-sidecar');
    const owner = { sessionId: 1n, generation: 1n };
    const parked: RuntimeScoreSharedSnapshot = {
      ...parkedProjectAudio(owner, 1n),
      retainedClips: [],
      retirementThroughCommandId: 0n,
    };
    const host = makeProjectAudioHost(parked);
    const publish = vi.fn(async (candidate: RuntimeScoreSharedCandidate) => {
      host.patch({ appliedRevision: candidate.revision, acceptedRevision: candidate.revision });
      return {
        kind: 'publish' as const,
        identity: candidate.revision,
        code: 'applied' as const,
        runToken: 1n,
        revision: candidate.revision,
        targetCommandId: 0n,
        reason: 'none' as const,
        members: [],
      };
    });
    let initial: RuntimeScoreSharedCandidate | undefined;
    vi.spyOn(bridge, 'startSharedPlayback').mockImplementation(async ({ startup }) => {
      initial = await startup.prepare(parked, owner);
      host.patch({ acceptedRevision: initial.revision, appliedRevision: initial.revision });
      return { ...host, publish };
    });
    const app = harness(data, bridge, null, () => true);
    try {
      await app.selectLifetime(lifetime);
      expect(await app.shared.play(), app.shared.status().reason).toBe(true);
      expect(initial?.readerEntries).toHaveLength(1);
      expect(
        initial?.events.find(({ key }) => key === initial?.readerEntries?.[0]?.eventKey),
      ).toMatchObject({ startBeat: 3, endBeat: 7 });

      const seek = (positionBeat = 0) =>
        app.shared.command({
          ...app.shared.status().fence!,
          type: 'seek',
          positionBeat,
        });
      expect(await seek()).toMatchObject({ ok: false, reason: /earlier\.wav/ });
      expect(publish).not.toHaveBeenCalled();
      expect(host.control.mock.calls.map(([command]) => command.kind)).toEqual(['play']);
      expect(app.shared.status().transport).toBe('playing');

      const enteredReaderRead = createDeferred<void>();
      const finishReaderRead = createDeferred<void>();
      const read = host.read.getMockImplementation()!;
      // Seek first reads the transport, then reader preparation reads its window.
      host.read.mockImplementationOnce(read).mockImplementationOnce(async () => {
        enteredReaderRead.resolve();
        await finishReaderRead.promise;
        return read();
      });
      const superseded = seek();
      expect(
        await Promise.race([
          enteredReaderRead.promise.then(() => true),
          superseded.then(() => false),
        ]),
      ).toBe(true);
      try {
        expect(await seek(5)).toEqual({ ok: true });
      } finally {
        finishReaderRead.resolve();
      }
      expect(await superseded).toMatchObject({ ok: false, reason: /playback changed/i });
      expect(publish).not.toHaveBeenCalled();

      await writeFile(join(directory, 'earlier.wav'), createSharedPlaybackStemWav());
      const publicationStarted = createDeferred<void>();
      const finishPublication = createDeferred<void>();
      const applyRevision = publish.getMockImplementation()!;
      publish.mockImplementationOnce(async (candidate) => {
        publicationStarted.resolve();
        await finishPublication.promise;
        return applyRevision(candidate);
      });
      const earlier = seek();
      const reachedPublication = await Promise.race([
        publicationStarted.promise.then(() => true),
        earlier.then(() => false),
      ]);
      expect(reachedPublication).toBe(true);
      try {
        expect(await seek(5)).toEqual({ ok: true });
      } finally {
        finishPublication.resolve();
      }
      expect(await earlier).toMatchObject({ ok: false, reason: /playback changed/i });
      expect(host.control.mock.calls.map(([command]) => command.kind)).toEqual([
        'play',
        'seek',
        'seek',
      ]);

      // The admitted reader revision remains available after the seek is superseded.
      await app.shared.observe();
      expect(await seek()).toEqual({ ok: true });
      expect(publish).toHaveBeenCalledOnce();
      const [revision] = publish.mock.calls[0]!;
      expect(revision.readerEntries).toHaveLength(2);
      expect(host.control.mock.calls.at(-1)?.[0]).toMatchObject({
        kind: 'seek',
        positionBeat: 0,
        requiredAppliedRevision: revision.revision,
      });

      // A Clips-first run can join Score at the current beat even after the
      // configured end used when Play starts from rest.
      host.patch({ scoreParticipating: false, beat: 13 });
      await app.shared.observe();
      const joinScore = () =>
        app.shared.command({ ...app.shared.status().fence!, type: 'join-score' });
      expect(await joinScore()).toMatchObject({ ok: false, reason: /after-window\.wav/ });
      expect(publish).toHaveBeenCalledOnce();
      expect(host.control.mock.calls.at(-1)?.[0].kind).toBe('seek');

      await writeFile(join(directory, 'after-window.wav'), createSharedPlaybackStemWav());
      expect(await joinScore()).toEqual({ ok: true });
      expect(publish).toHaveBeenCalledTimes(2);
      const [openRevision] = publish.mock.calls[1]!;
      expect(openRevision.readerEntries).toHaveLength(3);
      expect(host.control.mock.calls.at(-1)?.[0]).toMatchObject({
        kind: 'join-score',
        requiredAppliedRevision: openRevision.revision,
      });
    } finally {
      await app.dispose();
    }
  },
);

it('releases an unadopted graph if runtime registration fails and allows a fresh Play', async () => {
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const first = makeProjectAudioHost(parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n));
  const second = makeProjectAudioHost(parkedProjectAudio({ sessionId: 2n, generation: 2n }, 1n));
  const start = vi
    .spyOn(bridge, 'startSharedPlayback')
    .mockResolvedValueOnce({ ...first, publish: vi.fn() })
    .mockResolvedValueOnce({ ...second, publish: vi.fn() });
  const register = vi
    .fn(() => () => {})
    .mockImplementationOnce(() => {
      throw new Error('Cannot register controls');
    });
  const app = harness(new BlueData(), bridge, null, () => true, register);
  try {
    expect(await app.shared.play()).toBeNull();
    expect(first.dispose).toHaveBeenCalledOnce();
    expect(app.shared.standaloneClipsConflict()).toBeUndefined();
    expect(await app.shared.play()).toBe(true);
    expect(start).toHaveBeenCalledTimes(2);
  } finally {
    await app.dispose();
  }
  expect(first.dispose).toHaveBeenCalledOnce();
  expect(second.dispose).toHaveBeenCalledOnce();
});

it.each(['superseded revision', 'registration failure', 'audio off'] as const)(
  'pins prepared media and gates replacement after a failed close during %s',
  async (stage) => {
    const stemPath = join(directory, 'stem.wav');
    await writeFile(stemPath, createSharedPlaybackStemWav());
    const fixture = createSharedPlaybackProject({ stemPath });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    const { clip } = fixtureStem(data, fixture.groupId, fixture.stemTrackId!);
    clip.editTiming(data.getScore().getTimeContext(), {
      kind: 'fitBpm',
      startSeconds: 0,
      endSeconds: 12,
      mode: 'repitch',
      bpm: 120,
    });
    const capture = join(directory, 'master.wav');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', capture);
    const bridge = new EngineBridge(window, 'unused-sidecar');
    const first = makeProjectAudioHost(parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n));
    const second = makeProjectAudioHost(parkedProjectAudio({ sessionId: 2n, generation: 2n }, 2n));
    const unregister = vi.fn();
    const register = vi.fn(() => unregister);
    if (stage === 'registration failure') {
      register.mockImplementationOnce(() => {
        throw new Error('Cannot register controls');
      });
    }
    const app = harness(data, bridge, null, () => true, register);
    const release = vi.fn();
    const material = { path: stemPath, channels: 2 as const, sampleRate: 48000, frames: 576000 };
    vi.spyOn(app.preparation, 'prepare')
      .mockResolvedValueOnce({ ...material, release })
      .mockResolvedValue({ ...material, release: vi.fn() });
    const start = vi
      .spyOn(bridge, 'startSharedPlayback')
      .mockImplementationOnce(async () => {
        if (stage === 'superseded revision') app.project.recordMutation({ changed: true });
        return { ...first, publish: vi.fn() };
      })
      .mockResolvedValue({ ...second, publish: vi.fn() });
    first.dispose.mockRejectedValueOnce(new Error('Device busy'));
    const closed = createDeferred<void>();
    first.dispose.mockReturnValueOnce(closed.promise);
    const power = (type: 'audio-on' | 'audio-off') =>
      app.shared.command({ ...app.shared.status().fence!, type });
    try {
      app.shared.syncProject();
      if (stage === 'audio off') {
        expect(await power('audio-on')).toEqual({ ok: true });
        expect(await power('audio-off')).toMatchObject({ ok: false });
        expect(unregister).toHaveBeenCalledOnce();
      } else if (stage === 'registration failure') {
        const launch = await app.shared.command(
          {
            ...app.shared.status().fence!,
            type: 'launch',
            sceneId: fixture.sceneId,
            clipId: fixture.bassFillClipId,
          },
          true,
        );
        expect(launch).toMatchObject({ ok: false, reason: 'Device busy' });
        expect(launch).not.toHaveProperty('standaloneRetry');
      } else {
        expect(await power('audio-on')).toMatchObject({ ok: false, reason: 'Device busy' });
      }
      expect(start).toHaveBeenCalledOnce();
      expect(app.shared.standaloneClipsConflict()).toBe('Device busy');
      expect(release).not.toHaveBeenCalled();
      expect(existsSync(capture + '.actions.json')).toBe(false);
      const retry = power(stage === 'registration failure' ? 'audio-off' : 'audio-on');
      await vi.waitFor(() => expect(first.dispose).toHaveBeenCalledTimes(2));
      expect(app.shared.standaloneClipsConflict()).toBeDefined();
      expect(start).toHaveBeenCalledOnce();
      expect(release).not.toHaveBeenCalled();
      closed.resolve();
      expect(await retry).toEqual({ ok: true });
      if (stage === 'registration failure') {
        expect(app.shared.standaloneClipsConflict()).toBeUndefined();
        expect(await app.shared.play()).toBe(true);
      }
      expect(start).toHaveBeenCalledTimes(2);
      expect(release).toHaveBeenCalledOnce();
      expect(existsSync(capture + '.actions.json')).toBe(stage === 'audio off');
      expect(unregister).toHaveBeenCalledTimes(stage === 'audio off' ? 1 : 0);
    } finally {
      closed.resolve();
      await app.dispose();
    }
  },
);

it('keeps runtime controls on the parked Always On graph and retires them with Audio Off', async () => {
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const host = makeProjectAudioHost(parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n));
  vi.spyOn(bridge, 'startSharedPlayback').mockResolvedValue({ ...host, publish: vi.fn() });
  let current: (() => boolean) | undefined;
  const release = vi.fn();
  const register = vi.fn<
    NonNullable<
      ConstructorParameters<typeof SharedProjectPlayback>[0]['registerRuntimePerformance']
    >
  >((_data, _render, _bridge, isCurrent) => {
    current = isCurrent;
    return release;
  });
  const data = new BlueData();
  data.getMixer().setEnabled(true);
  const app = harness(data, bridge, null, () => true, register);
  try {
    await app.selectLifetime('alwaysOn');
    expect(await app.shared.play()).toBe(true);
    expect(register).toHaveBeenCalledOnce();
    expect(current?.()).toBe(true);
    expect(await app.shared.stop()).toBe(true);
    expect(app.shared.status().readiness).toBe('ready');
    expect(current?.()).toBe(true);
    expect(release).not.toHaveBeenCalled();
    expect(await app.shared.play()).toBe(true);
    expect(register).toHaveBeenCalledOnce();
    expect(await app.shared.command({ ...app.shared.status().fence!, type: 'audio-off' })).toEqual({
      ok: true,
    });
    expect(current?.()).toBe(false);
    expect(release).toHaveBeenCalledOnce();
  } finally {
    await app.dispose();
  }
});

it.each(lifetimes)('releases a failed Play attempt according to %s lifetime', async (lifetime) => {
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const host = makeProjectAudioHost(parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n));
  vi.spyOn(bridge, 'startSharedPlayback').mockResolvedValue({ ...host, publish: vi.fn() });
  const app = harness(new BlueData(), bridge, null, () => true);
  try {
    app.shared.syncProject();
    await app.selectLifetime(lifetime);
    host.control.mockImplementationOnce(async (command) => ({
      kind: command.kind,
      identity: command.commandId,
      code: 'reserved',
      runToken: 0n,
      revision: 1n,
      targetCommandId: 0n,
      reason: 'none',
      members: [],
    }));
    vi.useFakeTimers();
    const failedPlay = expect(app.shared.play()).rejects.toThrow(/did not confirm/);
    await vi.advanceTimersByTimeAsync(1100);
    await failedPlay;
    expect(app.shared.status().readiness).toBe(lifetime === 'renderOnPlay' ? 'off' : 'ready');
    expect(host.dispose).toHaveBeenCalledTimes(lifetime === 'renderOnPlay' ? 1 : 0);
  } finally {
    vi.useRealTimers();
    await app.dispose();
  }
});

it('keeps startup errors distinct from incompatible Score preparation', async () => {
  updateProjectAudioLifetime('renderOnPlay');
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const prepareLiveOnly = vi.fn();
  const app = harness(new BlueData(), bridge, null, () => true, undefined, {
    sampleDirectory: () => {
      throw new Error('Sample directory failed');
    },
    prepareLiveOnly,
  });
  try {
    app.shared.syncProject();
    expect(
      await app.shared.command({ ...app.shared.status().fence!, type: 'audio-on' }),
    ).toMatchObject({ ok: false, reason: expect.stringContaining('Sample directory failed') });
    expect(prepareLiveOnly).not.toHaveBeenCalled();
  } finally {
    await app.dispose();
  }
});

it('allows only the exact generated Live-only startup notes, once each', () => {
  const helper = 'i6\t0.0\t-1';
  const qualify = (notes: string[], liveOnlyAlwaysOnNotes?: string[]) =>
    qualifySharedPlaybackOrchestra({
      csdText: `<CsInstruments>instr 6\nendin</CsInstruments><CsScore>f 0 z\n${notes.join('\n')}\ne</CsScore>`,
      liveOnlyAlwaysOnNotes,
    });
  expect(() => qualify([helper], [helper])).not.toThrow();
  expect(() => qualify([helper])).toThrow(/Global Score/);
  expect(() => qualify([], [helper])).toThrow(/missing its startup note/);
  for (const extra of [helper, 'i7 0 -1', 'i"Pad_alwaysOn" 0 -1', 'i6 1 2']) {
    expect(() => qualify([helper, extra], [helper])).toThrow(/Global Score/);
  }
});

it('retires a Live-only host when a partial peer cannot accept managed input', async () => {
  updateProjectAudioLifetime('renderOnPlay');
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const owner = { sessionId: 1n, generation: 1n };
  const host = { ...makeProjectAudioHost(parkedProjectAudio(owner, 1n)), publish: vi.fn() };
  vi.spyOn(bridge, 'startSharedPlayback').mockResolvedValue(host);
  const { data } = createProjectPerformanceFixture({ kind: 'stock-only', sampleRate: 44100 });
  const app = harness(data, bridge, null, () => true);
  try {
    app.shared.syncProject();
    expect(
      await app.shared.command({ ...app.shared.status().fence!, type: 'audio-on' }),
    ).toMatchObject({ ok: false, reason: expect.stringContaining('cannot play Blue Live input') });
    expect(host.dispose).toHaveBeenCalledOnce();
    expect(app.shared.status().inputReady).toBe(false);
  } finally {
    await app.dispose();
  }
});

it.each(lifetimes)('disposes a late startup after Power off in %s', async (lifetime) => {
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const owner = { sessionId: 1n, generation: 1n };
  const host = { ...makeProjectAudioHost(parkedProjectAudio(owner, 1n)), publish: vi.fn() };
  const lateStart = createDeferred<typeof host>();
  const start = vi.spyOn(bridge, 'startSharedPlayback').mockReturnValue(lateStart.promise);
  const app = harness(new BlueData(), bridge, null, () => true);
  try {
    app.shared.syncProject();
    await app.selectLifetime(lifetime);
    const old = app.shared.status().fence!;
    const power = app.shared.command({ ...old, type: 'audio-on' });
    await vi.waitFor(() => expect(start).toHaveBeenCalledOnce());
    expect(app.shared.status()).toMatchObject({ readiness: 'preparing', inputReady: false });
    const off = app.shared.command({ ...app.shared.status().fence!, type: 'audio-off' });
    expect(app.shared.status().fence!.generation).not.toBe(old.generation);
    expect(host.dispose).not.toHaveBeenCalled();
    lateStart.resolve(host);
    await expect(power).resolves.toMatchObject({ ok: false });
    await expect(off).resolves.toEqual({ ok: true });
    expect(host.dispose).toHaveBeenCalledOnce();
    expect(app.shared.performance).toBeNull();
    expect(app.shared.status()).toMatchObject({ readiness: 'off', inputReady: false });
    expect(start).toHaveBeenCalledOnce();
  } finally {
    lateStart.resolve(host);
    await app.dispose();
  }
});

it.each(['natural completion', 'Stop during Play', 'Stop during replacement'])(
  'restarts a short looping Csound Score only on natural completion (%s)',
  async (scenario) => {
    const bridge = new EngineBridge(window, 'unused-sidecar');
    const host = makeProjectAudioHost(parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n));
    vi.spyOn(bridge, 'startSharedPlayback').mockResolvedValue({ ...host, publish: vi.fn() });
    const { data } = createProjectPerformanceFixture({ kind: 'stock-only' });
    data.getGlobalOrcSco().setGlobalSco('i1 0 1 220 0.03125');
    data.setRenderEndTime(1);
    data.setLoopRendering(true);
    const restartStockLoop = vi.fn();
    const app = harness(data, bridge, null, () => true, undefined, {
      prepareStockScore: async (snapshot) => snapshot.toRealtimePlaybackCSD(),
      restartStockLoop,
    });
    const blocked = createDeferred<void>();
    const resume = createDeferred<void>();
    const apply = host.control.getMockImplementation()!;
    host.control.mockImplementationOnce(async (command) => {
      const result = await apply(command);
      host.patch({ transport: 'completed', scoreParticipating: false });
      if (scenario === 'Stop during Play') {
        blocked.resolve();
        await resume.promise;
      }
      return result;
    });
    const coordinator = app.shared['coordinator'];
    const replace = coordinator.replaceCompletedHost.bind(coordinator);
    if (scenario === 'Stop during replacement') {
      vi.spyOn(coordinator, 'replaceCompletedHost').mockImplementationOnce(async (...args) => {
        const replaced = await replace(...args);
        blocked.resolve();
        await resume.promise;
        return replaced;
      });
    }
    try {
      const playing = app.shared.play();
      if (scenario !== 'natural completion') {
        await blocked.promise;
        const stopping = app.shared.stop();
        resume.resolve();
        await stopping;
      }
      await playing;
      await new Promise<void>((resolve) => setImmediate(resolve));
      expect(host.control).toHaveBeenCalledWith(expect.objectContaining({ kind: 'play' }));
      expect(host.dispose).toHaveBeenCalledOnce();
      expect(restartStockLoop).toHaveBeenCalledTimes(scenario === 'natural completion' ? 1 : 0);
    } finally {
      resume.resolve();
      await app.dispose();
    }
  },
);

it('releases cold project audio when the Score Play command loses its revision fence', async () => {
  const bridge = new EngineBridge(window, 'unused-sidecar');
  const parked = parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n);
  const host = makeProjectAudioHost(parked);
  host.read
    .mockResolvedValueOnce(parked)
    .mockResolvedValueOnce(parked)
    .mockResolvedValueOnce({ ...parked, appliedRevision: 2n });
  vi.spyOn(bridge, 'startSharedPlayback').mockResolvedValue({ ...host, publish: vi.fn() });
  const app = harness(new BlueData(), bridge, null, () => true);
  try {
    await expect(app.shared.play()).rejects.toThrow(/applied revision changed/);
    expect(app.shared.status().readiness).toBe('off');
    expect(host.control).not.toHaveBeenCalled();
    expect(host.dispose).toHaveBeenCalledOnce();
  } finally {
    await app.dispose();
  }
});

it.each(['fixture-bass', 'fixture-drums'])(
  'releases a failed cold launch after a no-op Stop on %s',
  async (trackId) => {
    const bridge = new EngineBridge(window, 'unused-sidecar');
    const owner = { sessionId: 1n, generation: 1n };
    const parked = {
      ...parkedProjectAudio(owner, 1n),
      retainedClips: [],
      retirementThroughCommandId: 0n,
    };
    const host = makeProjectAudioHost(parked);
    const reserved = createDeferred<void>();
    host.control.mockImplementationOnce(async (command) => {
      reserved.resolve();
      return {
        kind: command.kind,
        identity: command.commandId,
        code: 'reserved',
        runToken: 0n,
        revision: 1n,
        targetCommandId: command.commandId,
        reason: 'none',
        members: [],
      };
    });
    vi.spyOn(bridge, 'startSharedPlayback').mockImplementation(async ({ startup }) => {
      const candidate = await startup.prepare(parked, owner);
      host.patch({
        acceptedRevision: candidate.revision,
        appliedRevision: candidate.revision,
        tracks: candidate.trackKeys.map((trackKey) => ({ trackKey, source: { kind: 'score' } })),
      });
      return { ...host, publish: vi.fn() };
    });
    const app = harness(roundTripFixture(), bridge, null, () => true);
    try {
      app.shared.syncProject();
      vi.useFakeTimers();
      const launch = app.shared.command({
        ...app.shared.status().fence!,
        type: 'launch',
        sceneId: 'fixture-scene',
        clipId: 'fixture-bass-fill',
      });
      expect(await Promise.race([reserved.promise.then(() => 'reserved'), launch])).toBe(
        'reserved',
      );
      expect(
        await app.shared.command({ ...app.shared.status().fence!, type: 'stop-track', trackId }),
      ).toEqual({ ok: true });
      await vi.advanceTimersByTimeAsync(1100);
      expect(await launch).toMatchObject({ ok: false, reason: /did not confirm/ });
      expect(app.shared.status().readiness).toBe('off');
      expect(host.dispose).toHaveBeenCalledOnce();
    } finally {
      vi.useRealTimers();
      await app.dispose();
    }
  },
);

it.each(['late preparation', 'an unwritable trace'] as const)(
  'preserves quantized Clip outcomes with %s',
  async (scenario) => {
    const missesCrossing = scenario === 'late preparation';
    const bridge = new EngineBridge(window, 'unused-sidecar');
    const owner = { sessionId: 1n, generation: 1n };
    const parked = {
      ...parkedProjectAudio(owner, 1n),
      retainedClips: [],
      retirementThroughCommandId: 0n,
    };
    const host = makeProjectAudioHost(parked);
    const publish = vi.fn(async (candidate: RuntimeScoreSharedCandidate) => {
      host.patch({ acceptedRevision: candidate.revision, appliedRevision: candidate.revision });
      return {
        identity: candidate.revision,
        kind: 'publish' as const,
        code: 'ready' as const,
        runToken: 1n,
        revision: candidate.revision,
        targetCommandId: 0n,
        reason: 'none' as const,
        members: [],
      };
    });
    const trace = missesCrossing
      ? join(directory, 'launch.jsonl')
      : join(directory, 'missing', 'launch.jsonl');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_LAUNCH_TRACE_PATH', trace);
    vi.spyOn(bridge, 'startSharedPlayback').mockImplementation(async ({ startup }) => {
      const candidate = await startup.prepare(parked, owner);
      host.patch({
        acceptedRevision: candidate.revision,
        appliedRevision: candidate.revision,
        tracks: candidate.trackKeys.map((trackKey) => ({ trackKey, source: { kind: 'score' } })),
      });
      return { ...host, publish };
    });
    const control = host.control.getMockImplementation()!;
    host.control.mockImplementation(async (command) => {
      const result = await control(command);
      if (command.kind !== 'reserve' && command.kind !== 'ready') return result;
      const pending = {
        ...result,
        code: command.kind === 'reserve' ? ('reserved' as const) : ('ready' as const),
        crossing: { frame: 256n, pass: 0n, beat: 1 },
      };
      host.patch({ results: [pending] });
      return pending;
    });
    const data = roundTripFixture();
    data.getClips().launchQuantization = '1/4';
    const app = harness(data, bridge, null, () => true);
    const prepare = clipPlayback.prepareProjectClips;
    const preparation = vi
      .spyOn(clipPlayback, 'prepareProjectClips')
      .mockImplementationOnce(async (...args) => {
        const prepared = await prepare(...args);
        if (missesCrossing) host.patch({ frame: 320n });
        return prepared;
      });
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      app.shared.syncProject();
      expect(await app.shared.play(), app.shared.status().reason).toBe(true);
      host.patch({ frame: 192n });
      const result = await app.shared.command({
        ...app.shared.status().fence!,
        type: 'launch',
        sceneId: 'fixture-scene',
        clipId: 'fixture-bass-fill',
      });
      const commands = host.control.mock.calls.map(([command]) => command.kind);
      if (!missesCrossing) {
        expect(result).toEqual({ ok: true });
        expect(publish).toHaveBeenCalledOnce();
        expect(commands).toEqual(['play', 'reserve', 'ready']);
        expect(warn).toHaveBeenCalledWith(
          'Unable to write shared playback launch trace.',
          expect.objectContaining({ code: 'ENOENT' }),
        );
        return;
      }
      expect(result).toMatchObject({
        ok: false,
        reason: 'The reserved playback boundary passed before the source was ready.',
      });
      expect(publish).not.toHaveBeenCalled();
      expect(commands).toEqual(['play', 'reserve', 'cancel']);
      expect(
        app.shared.status().tracks.find(({ trackId }) => trackId === 'fixture-bass')?.source,
      ).toBe('score');
      const record = JSON.parse(await readFile(trace, 'utf8'));
      expect(record).toMatchObject({
        schemaVersion: 1,
        grid: 'beat',
        accepted: false,
        milestones: [
          { stage: 'start', observedFrame: '192' },
          { stage: 'reserve-response', crossingFrame: '256', result: 'reserved' },
          { stage: 'reserve-confirmed', observedFrame: '192', crossingFrame: '256' },
          { stage: 'prepare-start' },
          { stage: 'prepare-end' },
          { stage: 'dequeued' },
          { stage: 'pre-publish', observedFrame: '320', crossingFrame: '256' },
        ],
      });
    } finally {
      warn.mockRestore();
      preparation.mockRestore();
      await app.dispose();
    }
  },
);

it.each([false, true])(
  'uses the current output after an exclusive session ends (Audio Off: %s)',
  async (turnAudioOff) => {
    const bridge = new EngineBridge(window, 'unused-sidecar');
    const first = makeProjectAudioHost(parkedProjectAudio({ sessionId: 1n, generation: 1n }, 1n));
    const second = makeProjectAudioHost(parkedProjectAudio({ sessionId: 2n, generation: 2n }, 1n));
    const start = vi
      .spyOn(bridge, 'startSharedPlayback')
      .mockResolvedValueOnce({ ...first, publish: vi.fn() })
      .mockResolvedValueOnce({ ...second, publish: vi.fn() });
    const app = harness(new BlueData(), bridge, null, () => true);
    try {
      await app.selectLifetime('alwaysOn');
      await vi.waitFor(() => expect(app.shared.status().readiness).toBe('ready'));
      expect(await app.shared.yieldForExclusive('audition')).toBe(true);
      expect(first.dispose).toHaveBeenCalledOnce();
      const parked = app.shared.status().fence!;
      const output = app.shared.outputChanged();
      expect(app.shared.status().fence!.generation).not.toBe(parked.generation);
      expect(start).toHaveBeenCalledOnce();
      expect(app.shared.status().readiness).toBe('off');
      if (turnAudioOff) {
        expect(
          await app.shared.command({ ...app.shared.status().fence!, type: 'audio-off' }),
        ).toEqual({ ok: true });
      }
      app.shared.exclusiveEnded('audition');
      await output;
      if (turnAudioOff) {
        expect(start).toHaveBeenCalledOnce();
        expect(app.shared.status().readiness).toBe('off');
      } else {
        await vi.waitFor(() => expect(app.shared.status().readiness).toBe('ready'));
        expect(start).toHaveBeenCalledTimes(2);
        expect(await app.shared.observe()).toMatchObject({ owner: { sessionId: 2n } });
      }
    } finally {
      await app.dispose();
    }
  },
);

it.runIf(Boolean(requireStock || sidecar)).each(['qualified', 'old-peer', 'mixer-off'])(
  'negotiates default routing only with an enabled mixer and a ready instance (%s)',
  async (mode) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    if (mode === 'old-peer') useFixedMixerPeer(service);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const data = roundTripFixture();
    data.getMixer().setEnabled(mode !== 'mixer-off');
    const app = harness(data, bridge, service, () => true);
    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      expect(Boolean(bridge.getLiveMixerCompileOptions().routing)).toBe(mode !== 'old-peer');
      expect(bridge.hasLiveMixerRouting()).toBe(false);
      expect(await app.shared.play()).toBe(true);
      expect(bridge.hasLiveMixerRouting()).toBe(mode === 'qualified');
    } finally {
      await app.dispose();
    }
    expect(bridge.hasLiveMixerRouting()).toBe(false);
  },
  20000,
);
it('does not negotiate live mixer revisions after the packaged app disables them', async () => {
  const service = runtime('unused-sidecar');
  const probe = vi.spyOn(service, 'probe');
  const bridge = new EngineBridge(window, undefined, undefined, undefined, 'realtime', service, {
    liveMixerEnabled: false,
  });
  expect(await bridge.probeLiveMixerRevisionSupport()).toBe(false);
  expect(probe).not.toHaveBeenCalled();
});

it.runIf(Boolean(requireStock || sidecar))(
  'keeps both concurrent immediate launches on different Tracks',
  async () => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const fixture = createSharedPlaybackProject();
    const data = BlueData.loadFromString(fixture.data.saveToString());
    const scene = data.getClips().getScene(fixture.sceneId)!;
    const bass = scene.cells.find(({ trackId }) => trackId === fixture.bassTrackId);
    if (bass?.kind !== 'clip') throw new Error('Missing Bass Fill fixture');
    data.getClips().setCell(scene.id, {
      ...bass,
      id: 'drums-fill',
      trackId: fixture.drumsTrackId,
      item: copyClipItem(data, bass.item),
    });
    data.getClips().launchQuantization = 'None';
    const app = harness(data, bridge, service, () => true);
    try {
      expect(await app.shared.play()).toBe(true);
      await vi.waitFor(() => expect(app.shared.status().scoreParticipating).toBe(true));
      const fence = app.shared.status().fence!;
      const results = await Promise.all(
        [bass.id, 'drums-fill'].map((clipId) =>
          app.shared.command({ ...fence, type: 'launch', sceneId: scene.id, clipId }),
        ),
      );
      expect(results).toEqual([{ ok: true }, { ok: true }]);
      await vi.waitFor(() => {
        const tracks = app.shared.status().tracks;
        expect(tracks.map(({ clipId }) => clipId)).toEqual(
          expect.arrayContaining([bass.id, 'drums-fill']),
        );
        for (const clipId of [bass.id, 'drums-fill']) {
          const phase = tracks.find((track) => track.clipId === clipId)?.clipPhase;
          expect(phase).toBeDefined();
          expect(phase!.phaseFrames).toBeGreaterThanOrEqual(0);
          expect(phase!.phaseFrames).toBeLessThan(phase!.cycleFrames);
        }
      });
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar))(
  'keeps the launched mode while adopting content edits only for the playing loop',
  async () => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const { sceneId, groupId, bassTrackId, drumsTrackId } = createSharedPlaybackProject();
    const data = roundTripFixture();
    const candidates: RuntimeScoreSharedCandidate[] = [];
    const start = bridge.startSharedPlayback.bind(bridge);
    vi.spyOn(bridge, 'startSharedPlayback').mockImplementation(async (request) => {
      const handle = await start(request);
      const publish = handle.publish.bind(handle);
      return {
        ...handle,
        publish: async (candidate) => {
          candidates.push(candidate);
          return publish(candidate);
        },
      };
    });
    const configure = (project: BlueData, changed: boolean) => {
      const clips = project.getClips();
      clips.launchQuantization = 'None';
      for (const [trackId, pitch, initiallyLooping] of [
        [bassTrackId, 220, true],
        [drumsTrackId, 330, false],
      ] as const) {
        const item = new GenericScore();
        item.setTimeBehavior(TimeBehavior.NONE);
        item.setSubjectiveDuration(TimeDuration.beats(32));
        item.setScoreText(`i1 0 0.25 ${changed ? pitch * 2 : pitch} 0.125`);
        clips.setCell(sceneId, {
          kind: 'clip',
          groupId,
          trackId,
          id: trackId + '-clip',
          mode: initiallyLooping !== changed ? 'loop' : 'oneShot',
          item,
        });
      }
    };
    configure(data, false);
    const app = harness(data, bridge, service, () => true);
    const launch = () =>
      app.shared.command({ ...app.shared.status().fence!, type: 'launch', sceneId });
    try {
      app.shared.syncProject();
      expect(await app.shared.command({ ...app.shared.status().fence!, type: 'audio-on' })).toEqual(
        { ok: true },
      );
      expect(await app.shared.play(), app.shared.status().reason).toBe(true);
      expect(await launch()).toEqual({ ok: true });
      await vi.waitFor(() =>
        expect(app.shared.status().tracks.filter(({ source }) => source === 'clip')).toHaveLength(
          2,
        ),
      );
      const first = candidates.at(-1)!.clips!;
      const loop = first.find(({ loop }) => loop)!;
      const oneShot = first.find(({ loop }) => !loop)!;

      const edited = data.deepCopy('history');
      transferProjectEditorIdentities(data, edited);
      configure(edited, true);
      app.project.publishCommittedDocument(edited);
      app.shared.onProjectEdit();
      await app.shared.whenEditsSettled();
      expect(app.shared.status().reason).toBeUndefined();
      expect(candidates.length, JSON.stringify(app.shared.status())).toBe(2);
      const updated = candidates.at(-1)!.clips!;
      const updatedLoop = updated.find(({ instanceId }) => instanceId === loop.instanceId)!;
      expect(updatedLoop.loop).toBe(true);
      expect(updatedLoop.events[0]!.pfields[3]).toBe(440);
      expect(updated.find(({ instanceId }) => instanceId === oneShot.instanceId)).toEqual(oneShot);

      expect(await launch()).toEqual({ ok: true });
      const fresh = candidates
        .at(-1)!
        .clips!.filter(({ instanceId }) => first.every((clip) => clip.instanceId !== instanceId));
      expect(fresh).toHaveLength(2);
      expect(fresh.find(({ loop }) => loop)?.events[0]!.pfields[3]).toBe(660);
      expect(fresh.find(({ loop }) => !loop)?.events[0]!.pfields[3]).toBe(440);
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

function fixtureStemTarget(
  data: BlueData,
  groupId: string,
  trackId: string,
): ScoreObjectEditorTargetSnapshot {
  const { groupIndex, layerIndex, clip } = fixtureStem(data, groupId, trackId);
  return {
    selectionId: assignScoreObjectId(clip, 'aclp'),
    selectedObjectType: 'AudioClip',
    editorObjectType: 'AudioClip',
    ownerKind: 'timeline',
    displayContext: 'timeline',
    supportsTimeBehavior: false,
    supportsRepeatPoint: false,
    supportsNoteProcessorChain: false,
    location: {
      rootGroupIndex: groupIndex,
      rootGroupId: groupId,
      containerPath: [],
      layerIndex,
      objectIndex: 0,
      trackId,
      layerKind: 'track',
    },
  };
}

it.runIf(Boolean(requireStock || sidecar))(
  'defers a committed mixer effect during Clips playback with a fixed mixer peer and uses it after reopening audio',
  async () => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    useFixedMixerPeer(service);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const fixture = createSharedPlaybackProject();
    const data = BlueData.loadFromString(fixture.data.saveToString());
    data.getClips().launchQuantization = 'None';
    const effect = new Effect();
    effect.setName('Test attenuator');
    effect.setCode('aout1 = ain1 * 0.5\naout2 = ain2 * 0.5');
    const app = harness(data, bridge, service, () => true);
    const history = new ProjectHistory({
      session: app.project,
      publishUpdated: () => app.shared.onProjectEdit(),
    });
    history.checkpointSave();
    const start = vi.spyOn(bridge, 'startSharedPlayback');
    const context = new MockHistoryContext('deferred-mixer-effect');
    const { documentId, revision } = app.project.read();
    const addedEffect = () => {
      const entry = app.project.read().data!.getMixer().getMaster().getPreEffects()[0];
      return entry instanceof Effect ? entry : undefined;
    };
    const bass = () =>
      app.shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId);
    try {
      app.shared.syncProject();
      expect(
        await app.shared.command({
          ...app.shared.status().fence!,
          type: 'launch',
          sceneId: fixture.sceneId,
        }),
      ).toEqual({ ok: true });
      await vi.waitFor(() => expect(bass()?.source).toBe('clip'));
      expect(bridge.hasLiveMixerRouting()).toBe(false);
      const instanceId = bass()!.instanceId;
      const before = app.shared.status().fence!;
      const engineSession = bridge.getActiveSession();

      expect(
        await history.commit(
          context.nextCommitRequest(documentId!, revision, 'Add Mixer Effect', [
            {
              mixer: {
                type: 'addEffectFromLibrary',
                channelId: getMixerChannelSnapshotId(data.getMixer().getMaster()),
                chain: 'pre',
                libraryEffectId: 'test-attenuator',
                effectXml: effect.saveAsXML().toXml(),
                entryId: 'test-attenuator',
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      expect(addedEffect()?.getName()).toBe('Test attenuator');
      expect(getMixerEntrySnapshotId(addedEffect()!)).toBe('test-attenuator');
      expect(history.isDirty()).toBe(true);

      // Play waits for edit reconciliation before checking the compiled revision.
      expect(await app.shared.play()).toBe(false);
      expect(app.shared.status().reason).toBeUndefined();
      expect(app.shared.status()).toMatchObject({
        readiness: 'ready',
        transport: 'playing',
        fence: { runToken: before.runToken, appliedRevision: before.appliedRevision },
      });
      expect(bridge.getActiveSession()).toBe(engineSession);
      expect(bass()?.instanceId).toBe(instanceId);
      expect(start).toHaveBeenCalledTimes(1);
      const recovery = 'To use the edited Score, click Audio Off, then press Play.';
      expect(
        await app.shared.command({ ...app.shared.status().fence!, type: 'join-score' }),
      ).toEqual({ ok: false, reason: recovery });
      expect(app.shared.status().reason).toBe(recovery);

      expect(
        await history.undo(context.nextUndoRequest(documentId!, app.project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      expect(addedEffect()).toBeUndefined();
      expect(history.isDirty()).toBe(false);
      await vi.waitFor(() =>
        expect(app.shared.status().fence!.appliedRevision).not.toBe(before.appliedRevision),
      );
      expect(bass()?.instanceId).toBe(instanceId);

      expect(
        await history.redo(context.nextRedoRequest(documentId!, app.project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      expect(getMixerEntrySnapshotId(addedEffect()!)).toBe('test-attenuator');
      expect(await app.shared.play()).toBe(false);
      const current = app.project.read();
      expect(
        await history.commit(
          context.nextCommitRequest(documentId!, current.revision, 'Clear Bass Clip', [
            {
              clips: {
                type: 'clearCell',
                sceneId: fixture.sceneId,
                track: {
                  rootGroupId: fixture.groupId,
                  trackId: fixture.bassTrackId,
                  projectRevision: current.revision,
                  projectSessionId: current.sessionId,
                },
                expected: { kind: 'clip', clipId: fixture.bassFillClipId },
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await vi.waitFor(() => expect(bass()?.source).toBe('stopped'));
      expect(bridge.getActiveSession()).toBe(engineSession);
      expect(
        await app.shared.command({ ...app.shared.status().fence!, type: 'audio-off' }),
      ).toEqual({ ok: true });
      expect(await app.shared.play(), app.shared.status().reason).toBe(true);
      expect(bridge.getActiveSession()).not.toBe(engineSession);
      expect(start.mock.calls.at(-1)?.[0].csd.includes('aout1 = ain1 * 0.5')).toBe(true);
      expect(app.shared.status().reason).toBeUndefined();
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar)).each([false, true])(
  'shares one large Score PCM allocation with an unrelated Clip (duplicate Score Track: %s)',
  async (duplicate) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const stemPath = join(directory, 'large-stem.wav');
    const wav = createSharedPlaybackStemWav(48_000);
    const payloadBytes = 36 * 1024 * 1024;
    const header = new DataView(wav.buffer, wav.byteOffset, wav.byteLength);
    header.setUint32(4, payloadBytes + 36, true);
    header.setUint32(40, payloadBytes, true);
    const recording = await open(stemPath, 'w');
    try {
      await recording.writeFile(wav);
      await recording.truncate(payloadBytes + 44);
    } finally {
      await recording.close();
    }
    const fixture = createSharedPlaybackProject({ sampleRate: 48_000, stemPath });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    const { group, clip } = fixtureStem(data, fixture.groupId, fixture.stemTrackId!);
    clip.setAudioDuration(payloadBytes / (4 * 48_000));
    if (duplicate) {
      const second = new ScoreTrack();
      second.setName('Second Score reader');
      second.push(AudioClip.copyFrom(clip));
      group.push(second);
    }
    data.getClips().launchQuantization = 'None';
    reconcileMixerWithArrangement(data);
    const app = harness(data, bridge, service, () => true);
    try {
      expect(await app.shared.play(), app.shared.status().reason).toBe(true);
      await vi.waitFor(() => expect(app.shared.status().transport).toBe('playing'));
      const originalHost = bridge.getActiveSession();
      const unavailablePath = join(directory, 'unavailable-stem.wav');
      await rename(stemPath, unavailablePath);
      try {
        expect(
          await app.shared.command({
            ...app.shared.status().fence!,
            type: 'launch',
            sceneId: fixture.sceneId,
          }),
        ).toEqual({ ok: true });
      } finally {
        await rename(unavailablePath, stemPath);
      }
      const bass = () =>
        app.shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId);
      await vi.waitFor(() => expect(bass()?.source).toBe('clip'));
      const activeClip = bass();
      expect(bridge.getActiveSession()).toBe(originalHost);

      // Keep the exact filename, length, and apparent write time. The changed
      // samples need a different resident generation, which exceeds 256 MiB
      // while the original 144 MiB allocation is held by the current Score.
      const before = await stat(stemPath);
      const changed = await open(stemPath, 'r+');
      try {
        await changed.write(Buffer.from([1, 2]), 0, 2, 44);
      } finally {
        await changed.close();
      }
      await utimes(stemPath, before.atime, before.mtime);
      const history = new ProjectHistory({
        session: app.project,
        publishUpdated: () => app.shared.onProjectEdit(),
      });
      const context = new MockHistoryContext('score-media-identity');
      const current = app.project.read();
      const applied = app.shared.status().fence!.appliedRevision;
      expect(
        await history.commit(
          context.nextCommitRequest(
            current.documentId!,
            current.revision,
            'Rename Score recording',
            [
              {
                score: {
                  type: 'updateSharedProperties',
                  target: fixtureStemTarget(current.data!, fixture.groupId, fixture.stemTrackId!),
                  patch: { name: 'Updated original stem' },
                },
              },
            ],
          ),
        ),
      ).toMatchObject({ status: 'committed' });
      await vi.waitFor(
        () => expect(app.shared.status().reason).toMatch(/missing-binding|capacity/i),
        { timeout: 5000 },
      );
      expect(app.shared.status().fence!.appliedRevision).toBe(applied);
      expect(
        app.shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)
          ?.instanceId,
      ).toBe(activeClip?.instanceId);
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar)).each(['parked', 'rolling'] as const)(
  'reclaims replaced Score worker files in an Always On %s graph and after Undo',
  async (transport) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const stemPath = join(directory, 'prepared-stem.wav');
    await writeFile(stemPath, createSharedPlaybackStemWav(48_000));
    const fixture = createSharedPlaybackProject({ sampleRate: 48_000, stemPath });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    const { clip } = fixtureStem(data, fixture.groupId, fixture.stemTrackId!);
    clip.editTiming(data.getScore().getTimeContext(), {
      kind: 'fitBpm',
      startSeconds: 0,
      endSeconds: 12,
      mode: 'repitch',
      bpm: 120,
    });
    reconcileMixerWithArrangement(data);
    const firstEdit = createDeferred<void>();
    const allowFirstEdit = createDeferred<void>();
    const start = bridge.startSharedPlayback.bind(bridge);
    let gateNextPublish = true;
    vi.spyOn(bridge, 'startSharedPlayback').mockImplementation(async (request) => {
      const handle = await start(request);
      return {
        ...handle,
        publish: async (candidate) => {
          if (gateNextPublish) {
            gateNextPublish = false;
            firstEdit.resolve();
            await allowFirstEdit.promise;
          }
          return handle.publish(candidate);
        },
      };
    });
    const app = harness(data, bridge, service, () => true);
    const files: string[] = [];
    const prepare = app.preparation.prepare.bind(app.preparation);
    vi.spyOn(app.preparation, 'prepare').mockImplementation(async (...args) => {
      const lease = await prepare(...args);
      files.push(lease.path);
      return lease;
    });
    const history = new ProjectHistory({
      session: app.project,
      publishUpdated: () => app.shared.onProjectEdit(),
    });
    const context = new MockHistoryContext('score-media-retirement');
    const waitForRevision = async (before: string) => {
      await vi.waitFor(
        () => {
          expect(BigInt(app.shared.status().fence!.appliedRevision)).toBeGreaterThan(
            BigInt(before),
          );
        },
        { timeout: 5000 },
      );
    };
    try {
      await app.selectLifetime('alwaysOn');
      await vi.waitFor(() => expect(app.shared.status().readiness).toBe('ready'), {
        timeout: 5000,
      });
      if (transport === 'rolling') {
        expect(await app.shared.play()).toBe(true);
        await vi.waitFor(() => expect(app.shared.status().transport).toBe('playing'));
      }
      const host = bridge.getActiveSession();
      const run = app.shared.status().fence!.runToken;
      expect(files).toHaveLength(1);
      for (const gainDb of [-3, -6, -9]) {
        const oldPath = files.at(-1)!;
        const before = app.shared.status().fence!.appliedRevision;
        const current = app.project.read();
        const target = fixtureStemTarget(current.data!, fixture.groupId, fixture.stemTrackId!);
        expect(
          await history.commit(
            context.nextCommitRequest(
              current.documentId!,
              current.revision,
              'Change Score recording gain',
              [
                {
                  score: { type: 'updateTypeSpecificEditor', target, patch: { gainDb } },
                },
              ],
            ),
          ),
        ).toMatchObject({ status: 'committed' });
        if (gainDb === -3) {
          await firstEdit.promise;
          expect(app.shared.status().fence!.appliedRevision).toBe(before);
          expect((await app.shared.observe())?.retainedScoreReaders).toHaveLength(1);
          expect(files).toHaveLength(2);
          expect(files.every((file) => existsSync(file))).toBe(true);
          allowFirstEdit.resolve();
        }
        await waitForRevision(before);
        expect(files.at(-1)).not.toBe(oldPath);
        expect(existsSync(files.at(-1)!)).toBe(true);
        await vi.waitFor(() => expect(existsSync(oldPath)).toBe(false), { timeout: 4000 });
      }
      const lastPath = files.at(-1)!;
      const current = app.project.read();
      const target = fixtureStemTarget(current.data!, fixture.groupId, fixture.stemTrackId!);
      const revisionBeforeRemoval = app.shared.status().fence!.appliedRevision;
      expect(
        await history.commit(
          context.nextCommitRequest(
            current.documentId!,
            current.revision,
            'Remove Score recording',
            [
              {
                score: { type: 'removeScoreObjects', targets: [target] },
              },
            ],
          ),
        ),
      ).toMatchObject({ status: 'committed' });
      await waitForRevision(revisionBeforeRemoval);
      await vi.waitFor(() => expect(existsSync(lastPath)).toBe(false), { timeout: 4000 });
      const beforeUndo = app.shared.status().fence!.appliedRevision;
      expect(
        await history.undo(
          context.nextUndoRequest(current.documentId!, app.project.read().revision),
        ),
      ).toMatchObject({ status: 'committed' });
      await waitForRevision(beforeUndo);
      expect(files).toHaveLength(5);
      expect(existsSync(files.at(-1)!)).toBe(true);
      expect(files.slice(0, -1).every((path) => !existsSync(path))).toBe(true);
      expect(app.shared.status().fence!.runToken).toBe(run);
      expect(bridge.getActiveSession()).toBe(host);
    } finally {
      allowFirstEdit.resolve();
      await app.dispose();
    }
    expect(files.every((path) => !existsSync(path))).toBe(true);
  },
  20_000,
);

it('honors shared playback opt-out and leaves machine-local lifetime changes outside the project', async () => {
  const data = roundTripFixture();
  const engine = requireStock || sidecar ? installed(sidecar, 'BLUE_ENGINE_PATH') : null;
  const service = engine ? runtime(engine) : null;
  const bridge =
    engine && service
      ? new EngineBridge(window, engine, undefined, undefined, 'realtime', service)
      : null;
  const app = harness(data, bridge, service, () => false);
  const original = data.saveToString();
  const { documentId, revision } = app.project.read();
  try {
    for (const lifetime of lifetimes) {
      expect(updateProjectAudioLifetime(lifetime)).toMatchObject({
        ok: true,
      });
      app.shared.syncProject();
      expect(await app.shared.play()).toBeNull();
      expect(app.shared.status()).toMatchObject({
        available: false,
        transport: 'stopped',
        readiness: 'off',
      });
      if (bridge) await app.startOrdinaryScore();
    }
    expect(app.project.read()).toMatchObject({ documentId, revision });
    expect(data.saveToString()).toBe(original);
  } finally {
    await app.dispose();
  }
});

it.runIf(Boolean(requireOld || oldSidecar))(
  'declines an old sidecar through negotiation and still uses the same bridge for ordinary Score',
  async () => {
    const engine = installed(oldSidecar, 'BLUE_OLD_ENGINE_PATH');
    vi.stubEnv('BLUE_ENGINE_PATH', engine);
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const data = roundTripFixture();
    const app = harness(data, bridge, service, () => true);
    const original = data.saveToString();
    try {
      for (const lifetime of lifetimes) {
        await app.selectLifetime(lifetime);
        expect(await app.shared.play()).toBeNull();
        expect(app.shared.status().reason).toMatch(/does not support shared Score and Clips/);
        expect(bridge.supportsLiveOrchestra()).toBe(false);
        expect(bridge.supportsLiveOrchestraStructural()).toBe(false);
        expect(bridge.getActiveSession()).toBeNull();
        expect(
          await app.shared.command({ ...app.shared.status().fence!, type: 'audio-on' }),
        ).toMatchObject({
          ok: false,
        });
        expect(bridge.getActiveSession()).toBeNull();
        await app.startOrdinaryScore();
      }
      expect(data.saveToString()).toBe(original);
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar)).each([false, true])(
  'keeps shared Score when Project Input is absent (Evaluate capability: %s)',
  async (evaluate) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const getCapabilities = EngineClient.prototype.getCapabilities;
    const handshake = vi
      .spyOn(EngineClient.prototype, 'getCapabilities')
      .mockImplementation(async function (this: EngineClient) {
        const result = await getCapabilities.call(this);
        if (!result.capabilities) return result;
        const features = result.capabilities.features.filter(
          (feature) => feature !== PROJECT_INPUT_FEATURE && feature !== PROJECT_EVALUATE_FEATURE,
        );
        if (evaluate) features.push(PROJECT_EVALUATE_FEATURE);
        return { ...result, capabilities: { ...result.capabilities, features } };
      });
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const app = harness(roundTripFixture(), bridge, service, () => true);
    try {
      app.shared.syncProject();
      expect(await app.shared.command({ ...app.shared.status().fence!, type: 'audio-on' })).toEqual(
        { ok: true },
      );
      expect(app.shared.status()).toMatchObject({ readiness: 'ready', inputReady: false });
      expect(app.shared.performance).toBeNull();
      const session = bridge.getActiveSession();
      expect(session).toBeTruthy();
      expect(bridge.getClient()?.supportsProjectEvaluate()).toBe(evaluate);
      expect(await app.shared.play()).toBe(true);
      expect(bridge.getActiveSession()).toBe(session);
      expect(app.shared.status()).toMatchObject({ readiness: 'ready', transport: 'playing' });
    } finally {
      await app.dispose();
      handshake.mockRestore();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar))(
  'preserves a rolling warm graph on an exclusive request and rearms only after the parked device is released',
  async () => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const app = harness(roundTripFixture(), bridge, service, () => true);
    try {
      await app.selectLifetime('alwaysOn');
      await vi.waitFor(() =>
        expect(app.shared.status().readiness, app.shared.status().reason).toBe('ready'),
      );
      const first = bridge.getActiveSession();
      expect(first).toBeTruthy();
      expect(await app.shared.play()).toBe(true);
      await vi.waitFor(() => expect(app.shared.status().transport).toBe('playing'));
      expect(await app.shared.yieldForExclusive('audition')).toBe(false);
      expect(bridge.getActiveSession()).toBe(first);
      expect(await app.shared.stop()).toBe(true);
      await vi.waitFor(() => expect(app.shared.status().transport).toBe('stopped'));

      expect(await app.shared.yieldForExclusive('audition')).toBe(true);
      expect(bridge.getActiveSession()).toBeNull();
      expect(await app.shared.yieldForExclusive('audition')).toBe(false);
      const previousDocument = app.shared.status().fence!.documentId;
      app.project.replace(roundTripFixture(), app.filename);
      app.shared.syncProject();
      expect(app.shared.status().fence!.documentId).not.toBe(previousDocument);
      expect(app.shared.status().desired).toBe('alwaysOn');
      expect(app.shared.status().readiness).toBe('off');
      expect(bridge.getActiveSession()).toBeNull();
      app.shared.exclusiveEnded('audition');
      await vi.waitFor(() => expect(app.shared.status().readiness).toBe('ready'));
      expect(bridge.getActiveSession()).not.toBe(first);
      expect(app.shared.status().transport).toBe('stopped');
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar)).each(lifetimes)(
  'uses the realtime format independently of Disk settings in %s',
  async (lifetime) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const data = roundTripFixture();
    const settings = data.getProjectProperties();
    settings.diskSampleRate = '44100';
    const original = data.saveToString();
    const app = harness(data, bridge, service, () => true);
    const { documentId, revision } = app.project.read();
    try {
      await app.selectLifetime(lifetime);
      expect(await app.shared.play(), app.shared.status().reason).toBe(true);
      await vi.waitFor(() =>
        expect(app.shared.status()).toMatchObject({
          readiness: 'ready',
          transport: 'playing',
          sampleRate: 48000,
        }),
      );
      expect(await app.shared.observe()).toMatchObject({ sampleRate: 48000, ksmps: 64 });
      const active = bridge.getActiveSession();
      expect(active).toBeTruthy();

      expect(await app.shared.stop()).toBe(true);
      await vi.waitFor(() => expect(app.shared.status().transport).toBe('stopped'));
      if (lifetime === 'alwaysOn') expect(bridge.getActiveSession()).toBe(active);
      else await vi.waitFor(() => expect(bridge.getActiveSession()).toBeNull());
      expect(
        await app.shared.command({ ...app.shared.status().fence!, type: 'audio-off' }),
      ).toEqual({ ok: true });
      expect(bridge.getActiveSession()).toBeNull();
      expect(app.shared.status().readiness).toBe('off');
      expect(app.project.read()).toMatchObject({ documentId, revision });
      expect(settings.diskSampleRate).toBe('44100');
      expect(data.saveToString()).toBe(original);
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar))(
  'keeps a Score with independent Global Score events on the whole-CSD path in both lifetimes',
  async () => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const data = roundTripFixture();
    data.getGlobalOrcSco().setGlobalSco('i1 0 0.25 90 0.04');
    const app = harness(data, bridge, service, () => true);
    const original = data.saveToString();
    try {
      for (const lifetime of lifetimes) {
        await app.selectLifetime(lifetime);
        expect(await app.shared.play()).toBeNull();
        expect(app.shared.status().reason).toMatch(/global tempo statement/i);
        expect(bridge.getActiveSession()).toBeNull();
        expect(data.toRealtimePlaybackCSD().csdText).toContain('i1 0 0.25 90 0.04');
        await app.startOrdinaryScore();
      }
      expect(data.saveToString()).toBe(original);
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar)).each([
  [
    'autonomous instrument',
    'alwayson "Preview"\ninstr Preview\naSignal oscili 0.03, 233\nouts aSignal, aSignal\nendin',
    /alwayson/i,
  ],
  [
    'turnon startup instrument',
    'turnon 911\nchn_k "untracked-start", 2\ninstr 911\nchnset 1, "untracked-start"\naSignal oscili 0.03, 233\nouts aSignal, aSignal\nendin',
    /turnon/i,
  ],
  ['clock random seed', 'seed(0)', /fixed positive integer/i],
] as const)('declines a %s before starting a shared host', async (_label, orchestra, reason) => {
  const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
  const service = runtime(engine);
  const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
  const startShared = vi.spyOn(bridge, 'startSharedPlayback');
  const data = roundTripFixture();
  data.getGlobalOrcSco().setGlobalOrc(orchestra);
  const app = harness(data, bridge, service, () => true);
  try {
    for (const lifetime of lifetimes) {
      await app.selectLifetime(lifetime);
      if (lifetime === 'alwaysOn') {
        await vi.waitFor(() => expect(app.shared.status().readiness).toBe('failed'));
        expect(app.shared.status().transport).toBe('stopped');
        expect(bridge.getActiveSession()).toBeNull();
      }
      expect(await app.shared.play()).toBeNull();
      expect(app.shared.status().reason).toMatch(reason);
      expect(startShared).not.toHaveBeenCalled();
      await app.startOrdinaryScore();
    }
  } finally {
    await app.dispose();
  }
});

it.runIf(Boolean(requireStock || sidecar))('qualifies a fixed literal Csound seed', async () => {
  const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
  const service = runtime(engine);
  const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
  const data = roundTripFixture();
  data.getGlobalOrcSco().setGlobalOrc('seed(37)\n; alwayson "not authored"');
  const app = harness(data, bridge, service, () => true);
  try {
    expect(await app.shared.play()).toBe(true);
    await vi.waitFor(() => expect(app.shared.status().scoreParticipating).toBe(true));
  } finally {
    await app.dispose();
  }
});

it('offers a standalone retry only to the current failed launch on an idle project', async () => {
  const fixture = createSharedPlaybackProject();
  const data = BlueData.loadFromString(fixture.data.saveToString());
  const app = harness(data, null, null, () => true);
  try {
    app.shared.syncProject();
    const initial = app.shared.status().fence!;
    const request = {
      ...initial,
      type: 'launch' as const,
      sceneId: fixture.sceneId,
      clipId: fixture.bassFillClipId,
    };
    const clip = app.shared.command(request, true);
    const scene = app.shared.command(
      { ...app.shared.status().fence!, type: 'launch', sceneId: fixture.sceneId },
      true,
    );
    const [superseded, current] = await Promise.all([clip, scene]);
    expect(superseded).toMatchObject({ ok: false });
    expect(superseded).not.toHaveProperty('standaloneRetry');
    const status = app.shared.status();
    expect(status).toMatchObject({ readiness: 'failed', transport: 'stopped' });
    expect(status.fence!.trackIntents?.[fixture.bassTrackId]).toBeDefined();
    expect(status.fence!.trackIntents).not.toEqual(initial.trackIntents);
    expect(current).toMatchObject({
      ok: false,
      standaloneRetry: { status, trackIds: [fixture.bassTrackId] },
    });
    const stale = await app.shared.command(request, true);
    expect(stale).toMatchObject({ ok: false });
    expect(stale).not.toHaveProperty('standaloneRetry');
  } finally {
    await app.dispose();
  }
});

it.runIf(Boolean(requireStock || sidecar)).each(lifetimes)(
  'treats a standalone Track Stop as idle in %s',
  async (lifetime) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const app = harness(roundTripFixture(), bridge, service, () => true);
    try {
      await app.selectLifetime(lifetime);
      if (lifetime === 'alwaysOn') {
        await vi.waitFor(() => expect(app.shared.status().readiness).toBe('ready'));
      }
      const host = bridge.getActiveSession();
      const state = app.shared.status();
      for (let i = 0; i < 2; i++) {
        expect(
          await app.shared.command(
            { ...app.shared.status().fence!, type: 'stop-track', trackId: 'fixture-bass' },
            true,
          ),
        ).toEqual({ ok: true });
      }
      expect(app.shared.status()).toMatchObject({
        transport: 'stopped',
        readiness: state.readiness,
      });
      expect(app.shared.status().reason).toBeUndefined();
      expect(
        app.shared
          .status()
          .tracks.every((track) => track.source === 'score' && !track.pending && !track.issue),
      ).toBe(true);
      expect(bridge.getActiveSession()).toBe(host);
      expect(
        (await app.shared.observe())?.records.some(({ result }) => result.kind === 'reserve'),
      ).not.toBe(true);
      expect(await app.shared.play()).toBe(true);
    } finally {
      await app.dispose();
    }
  },
);

it.runIf(Boolean(requireStock || sidecar)).each(lifetimes)(
  'revalidates the latest authored revision before Play in %s',
  async (lifetime) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const parked = createDeferred<void>();
    const settleFirst = createDeferred<void>();
    let starts = 0;
    class BlockedBridge extends EngineBridge {
      override async startSharedPlayback(
        options: Parameters<EngineBridge['startSharedPlayback']>[0],
      ) {
        const host = await super.startSharedPlayback(options);
        if (++starts === 1) {
          expect((await host.read()).runToken).toBe(0n);
          parked.resolve();
          await settleFirst.promise;
        }
        return host;
      }
    }
    const bridge = new BlockedBridge(window, engine, undefined, undefined, 'realtime', service);
    const data = roundTripFixture();
    const app = harness(data, bridge, service, () => true);
    try {
      await app.selectLifetime(lifetime);
      const play = app.shared.play();
      await parked.promise;
      const revised = data.deepCopy('history');
      revised.setRenderStartTime(4);
      app.project.publishCommittedDocument(revised);
      app.shared.onProjectEdit();
      app.project.publishCommittedDocument(data);
      app.shared.onProjectEdit();
      settleFirst.resolve();
      expect(await play, app.shared.status().reason).toBe(true);
      expect(starts).toBe(2);
      const applied = await app.shared.observe();
      expect(applied?.appliedRevision).toBe(BigInt(app.project.read().revision) + 1n);
      expect(
        applied?.records.filter(
          ({ result }) => result.kind === 'play' && result.code === 'applied',
        ),
      ).toHaveLength(1);
    } finally {
      settleFirst.resolve();
      await app.dispose();
    }
  },
);

async function commitRenderStart(
  project: ProjectSession,
  shared: SharedProjectPlayback,
  positionBeat: number,
) {
  const history = new ProjectHistory({
    session: project,
    publishUpdated: () => shared.onProjectEdit(),
  });
  const context = new MockHistoryContext('score-ruler');
  const before = shared.status().fence!;
  const edit = context.nextCommitRequest(
    before.documentId,
    before.documentRevision,
    'Set Render Start Time',
    [{ transport: { renderStartTime: positionBeat, renderEndTime: -1 } }],
  );
  expect(await history.commit(edit)).toMatchObject({ status: 'committed' });
  return {
    ...before,
    documentRevision: project.read().revision,
    type: 'seek',
    positionBeat,
    fromRenderStart: true,
  } as const;
}

it.runIf(Boolean(requireStock || sidecar)).each(lifetimes)(
  'seeks from a newly committed render start without replacing the active run in %s',
  async (lifetime) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const data = roundTripFixture();
    if (lifetime === 'alwaysOn') data.setRenderEndTime(2);
    const { project, shared, selectLifetime, dispose } = harness(data, bridge, service, () => true);
    try {
      await selectLifetime(lifetime);
      expect(await shared.play(), shared.status().reason).toBe(true);
      expect(shared.status().transport).toBe('playing');
      const before = shared.status().fence!;
      const session = bridge.getActiveSession();
      const control = vi.spyOn(bridge.getClient()!, 'controlRuntimeScoreShared');

      const request = await commitRenderStart(project, shared, 4);
      const { positionBeat, documentRevision: revision } = request;

      // Dispatch once while the accepted document is still being reconciled.
      expect(await shared.command(request)).toEqual({ ok: true });
      await shared.whenEditsSettled();
      await vi.waitFor(() => {
        expect(shared.status().fence!.appliedRevision).toBe((BigInt(revision) + 1n).toString());
      });
      expect(shared.status().fence!.appliedRevision).not.toBe(before.appliedRevision);
      expect(shared.status().fence!.runToken).toBe(before.runToken);

      // Dispatch again with the original observed applied revision, after the
      // new revision is known to be installed.
      expect(await shared.command(request)).toEqual({ ok: true });
      await vi.waitFor(async () => {
        const observed = (await shared.observe())!;
        expect(observed.beat).toBeGreaterThanOrEqual(positionBeat);
        expect(
          observed.records.filter(
            ({ result }) => result.kind === 'seek' && result.code === 'applied',
          ),
        ).toHaveLength(2);
      });
      const seeks = control.mock.calls
        .map(([command]) => command)
        .filter(({ kind }) => kind === 'seek');
      expect(seeks).toHaveLength(2);
      if (lifetime === 'alwaysOn') expect(seeks[0]).toHaveProperty('clearBoundedEnd', true);
      else expect(seeks[0]).not.toHaveProperty('clearBoundedEnd');
      for (const command of seeks) {
        expect(command).toMatchObject({
          kind: 'seek',
          positionBeat,
          requiredAppliedRevision: BigInt(revision) + 1n,
          runToken: BigInt(before.runToken),
        });
      }
      expect(bridge.getActiveSession()).toBe(session);

      // A generic Seek still uses the exact observed revision. The render
      // start exception also requires the current authored target.
      expect(
        await shared.command({ ...before, documentRevision: revision, type: 'seek', positionBeat }),
      ).toMatchObject({ ok: false });
      expect(await shared.command({ ...request, positionBeat: positionBeat + 1 })).toMatchObject({
        ok: false,
      });
      expect(
        await shared.command({ ...request, documentRevision: before.documentRevision }),
      ).toMatchObject({
        ok: false,
      });
      expect(control.mock.calls.filter(([command]) => command.kind === 'seek')).toHaveLength(2);

      if (lifetime === 'alwaysOn') {
        expect(await shared.stop()).toBe(true);
        expect(await shared.play()).toBe(true);
        expect(bridge.getActiveSession()).toBe(session);
        expect(shared.status().fence!.runToken).not.toBe(before.runToken);
        expect(await shared.command(request)).toMatchObject({ ok: false });
        expect(control.mock.calls.filter(([command]) => command.kind === 'seek')).toHaveLength(2);
      }
    } finally {
      await dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar))(
  'preserves complete Csound Score playback and explains how to use the new render start',
  async () => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const { data } = createProjectPerformanceFixture({ kind: 'stock-only' });
    data.getGlobalOrcSco().setGlobalSco('i1 0 64 220 0.03125');
    data.setRenderEndTime(64);
    const prepareStockScore = vi.fn(async (snapshot: BlueData) => snapshot.toRealtimePlaybackCSD());
    const { project, shared, selectLifetime, dispose } = harness(
      data,
      bridge,
      service,
      () => true,
      undefined,
      { prepareStockScore },
    );
    try {
      await selectLifetime('renderOnPlay');
      expect(await shared.play(), shared.status().reason).toBe(true);
      expect(prepareStockScore).toHaveBeenCalledOnce();
      expect(shared.status()).toMatchObject({ transport: 'playing', inputReady: false });
      const before = shared.status().fence!;
      const session = bridge.getActiveSession();
      const control = vi.spyOn(bridge.getClient()!, 'controlRuntimeScoreShared');

      const request = await commitRenderStart(project, shared, 12);
      const { positionBeat } = request;
      expect(await shared.command(request)).toMatchObject({ ok: false, reason: /stop.*play/i });
      expect(project.read().data?.getRenderStartTime()).toBe(positionBeat);
      expect(shared.status().transport).toBe('playing');
      expect(shared.status().fence!.runToken).toBe(before.runToken);
      expect(bridge.getActiveSession()).toBe(session);
      expect(control.mock.calls.every(([command]) => command.kind !== 'seek')).toBe(true);
    } finally {
      await dispose();
    }
  },
  15_000,
);

it.runIf(Boolean(requireStock || sidecar))(
  'opens a fresh parked native owner for an applied output change',
  async () => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const app = harness(roundTripFixture(), bridge, service, () => true);
    try {
      await app.selectLifetime('alwaysOn');
      await vi.waitFor(() => expect(app.shared.status().readiness).toBe('ready'));
      const old = app.shared.status().fence!;
      const player = bridge.getActiveSession();
      await app.shared.outputChanged();
      await vi.waitFor(() => expect(app.shared.status().readiness).toBe('ready'));
      expect(app.shared.status().fence!.generation).not.toBe(old.generation);
      expect(app.shared.status().transport).toBe('stopped');
      expect(bridge.getActiveSession()).not.toBe(player);
      expect(await app.shared.command({ ...old, type: 'audio-off' })).toMatchObject({ ok: false });
      await app.selectLifetime('renderOnPlay');
      await app.shared.outputChanged();
      expect(app.shared.status().readiness).toBe('off');
      expect(bridge.getActiveSession()).toBeNull();
    } finally {
      await app.dispose();
    }
  },
);

it.runIf(Boolean(requireStock || sidecar)).each(['default', 'stdin', 'spaced file', 'joined file'])(
  'triggers a reopened zero-Track Set through project audio (legacy line input: %s)',
  async (lineInput) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    const instrument = new GenericInstrument();
    instrument.setText(
      'chnset p4, "compatibility-fired"\naTone oscili 0.05, p4\nouts aTone, aTone',
    );
    instrument.setGlobalOrc('chn_k "compatibility-fired", 3');
    data.getArrangement().addInstrument(instrument, '1');
    const live = data.getLiveData();
    live.setCommandLineEnabled(true);
    live.setCommandLineOverride(true);
    const lineFile = 'authored score notes.sco';
    const hasLineFile = lineInput.endsWith(' file');
    if (hasLineFile) await writeFile(join(directory, lineFile), 'i1 0 0.25 317\n');
    const lineOption =
      lineInput === 'stdin'
        ? '-L stdin'
        : hasLineFile
          ? `-L${lineInput === 'spaced file' ? ' ' : ''}"${lineFile}"`
          : undefined;
    live.setCommandLine([...nullOptions, ...(lineOption ? [lineOption] : [])].join(' '));
    const cell = new LiveObject();
    const phrase = new GenericScore();
    phrase.setScoreText('i1 0 0.25 293');
    cell.setSoundObject(phrase);
    cell.setEnabled(true);
    const bins = live.getLiveObjectBins();
    bins.setLiveObject(0, 0, cell);
    const saved = live.getLiveObjectSets().captureEnabledSet(bins, 'Saved legacy Set');
    cell.setEnabled(false);
    const filename = join(directory, 'legacy-set.blue');
    await writeFile(filename, data.saveToString());
    const reopened = BlueData.loadFromString(await readFile(filename, 'utf8'));
    expect(reopened.getScore().some((group) => group instanceof TrackLayerGroup)).toBe(false);
    const reopenedLive = reopened.getLiveData();
    const reopenedSets = reopenedLive.getLiveObjectSets();
    const reopenedBins = reopenedLive.getLiveObjectBins();
    expect(reopenedSets.getSets()[0]?.getLiveObjectIds()).toEqual(saved.getLiveObjectIds());
    expect(reopenedBins.getEnabledLiveObjectSet()).toEqual([]);
    expect(reopenedSets.applySet(0, reopenedBins)).toBe(true);
    expect(reopenedBins.getEnabledLiveObjectSet().map((item) => item.getUniqueId())).toEqual(
      saved.getLiveObjectIds(),
    );
    const before = reopened.saveToString();
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const startShared = vi.spyOn(bridge, 'startSharedPlayback');
    const app = harness(reopened, bridge, service, () => true);
    const output: string[] = [];
    bridge.setOutputCallback((text) => output.push(text));
    const trigger = new BlueLiveTriggerController({
      getCanonicalProject: () => reopened,
      getProjectSessionId: () => app.project.read().sessionId,
      getDocumentRevision: () => app.project.read().revision,
      getBlueLiveSession: () => app.shared.performance,
      getJavaScriptSession: () => null,
      getJavaRuntimeSessionManager: () => null,
      getCurrentFilePath: () => filename,
    });
    try {
      app.shared.syncProject();
      expect(
        await app.shared.command({ ...app.shared.status().fence!, type: 'audio-on' }),
      ).toMatchObject({
        ok: true,
      });
      await vi.waitFor(() =>
        expect(app.shared.status(), output.slice(-20).join('')).toMatchObject({
          readiness: 'ready',
          transport: 'stopped',
        }),
      );
      const audio = bridge.getActiveSession();
      expect(audio).toBeTruthy();
      expect(bridge.getClient()?.supportsProjectInput()).toBe(true);
      expect(startShared).toHaveBeenCalledOnce();
      const options = startShared.mock.calls[0]![0].engineOptions ?? [];
      expect(options).toEqual(expect.arrayContaining(nullOptions));
      expect(options.some((option) => option.startsWith('-L'))).toBe(false);
      expect(await bridge.getChannels(['compatibility-fired'])).toEqual({ ok: true, values: [0] });

      for (const lifetime of lifetimes) {
        await app.selectLifetime(lifetime);
        expect(app.shared.performance?.isRunning()).toBe(true);
        expect(bridge.getActiveSession()).toBe(audio);
        expect(app.shared.status().transport).toBe('stopped');
      }
      expect(await trigger.trigger({ mode: 'enabled' })).toMatchObject({
        ok: true,
        status: 'submitted',
        targetCount: 1,
        noteCount: 1,
      });
      await vi.waitFor(async () =>
        expect(
          await bridge.getChannels(['compatibility-fired']),
          output.slice(-20).join(''),
        ).toEqual({
          ok: true,
          values: [293],
        }),
      );
      expect(reopened.saveToString()).toBe(before);
      expect(await app.shared.performance?.panic()).toMatchObject({ ok: true });
      expect(
        await app.shared.command({ ...app.shared.status().fence!, type: 'audio-off' }),
      ).toMatchObject({
        ok: true,
      });
      expect(bridge.getActiveSession()).toBeNull();
    } finally {
      await app.dispose();
    }
  },
  15_000,
);

function gate() {
  let release!: () => void;
  const wait = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { wait, release };
}

it.runIf(Boolean(requireStock || sidecar)).each([
  { lifetime: 'renderOnPlay', full: false, expectedFrames: 192064 },
  { lifetime: 'alwaysOn', full: true, expectedFrames: 864000 },
] as const)(
  'waits for a deliberately paced disk render before Play handoff ($lifetime, full=$full)',
  async ({ lifetime, full, expectedFrames }) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const bridge = new EngineBridge(window, engine, undefined, undefined, 'realtime', service);
    const data = roundTripFixture();
    data.setRenderStartTime(16);
    data.setRenderEndTime(24);
    const props = data.getProjectProperties();
    props.diskAlwaysRenderEntireProject = full;
    props.askOnRender = false;
    props.fileName = join(directory, 'deliberately-paced.wav');
    const before = data.saveToString();
    const app = harness(data, bridge, service, () => true);
    const entered = gate();
    const resume = gate();
    const workerProducedOutput = gate();
    const reportFinished = gate();
    const execute = service.executeCsound.bind(service);
    const work = vi.spyOn(service, 'executeCsound').mockImplementation(async (request, hooks) => {
      entered.release();
      await resume.wait;
      const result = await execute(request, hooks);
      workerProducedOutput.release();
      await reportFinished.wait;
      return result;
    });
    const settings = createDefaultProgramSettings(process.platform);
    settings.diskRender.sampleFormat = 'FLOAT';
    const authorize = vi.fn((path: string) => existsSync(path));
    const playback = vi.fn();
    const coordinator = createRenderFreezeCoordinator({
      getCurrentData: () => data,
      getCurrentFilePath: () => app.filename,
      getCurrentProjectDirectory: () => directory,
      getCurrentProjectSessionId: () => app.project.read().sessionId,
      getCurrentProjectSessionDocumentId: () => app.project.read().documentId!,
      getCurrentProjectRevision: () => app.project.read().revision,
      getCurrentProjectDocument: () => null,
      getMainWindow: () => window,
      getEngineRuntimeService: () => service,
      getJavaScriptSession: () => null,
      getProjectHistory: () => {
        throw new Error('Disk playback is not a project edit.');
      },
      loadProgramSettings: () => settings,
      getConfiguredWorkDirectory: () => undefined,
      runProjectOnLoad: async () => null,
      transferProjectEditorIdentities: () => {},
      authorizeAudioFilePath: authorize,
      broadcastToWorkbenchWindows(channel, payload) {
        if (channel !== RENDER_OPERATION_STATUS_CHANNEL) return;
        const status = payload as RenderOperationStatus;
        if (status.phase === 'completed' && status.action === 'play') playback(status.outputPath);
      },
      rebuildApplicationMenuIfChanged: () => {},
    });
    let result: ReturnType<typeof coordinator.handleRenderToDisk> | undefined;
    try {
      await app.selectLifetime(lifetime);
      if (lifetime === 'alwaysOn') {
        await vi.waitFor(
          () => expect(app.shared.status().readiness, app.shared.status().reason).toBe('ready'),
          { timeout: 4000 },
        );
      } else {
        expect(
          await app.shared.command({ ...app.shared.status().fence!, type: 'audio-off' }),
        ).toEqual({ ok: true });
      }
      const parked = bridge.getActiveSession();
      // Cancel after a real worker has written audio but before the coordinator
      // receives its success. Retry against the same pre-existing destination.
      await writeFile(props.fileName, 'previous render');
      let stagedOutput = '';
      work.mockImplementationOnce(async (request, hooks) => {
        const completed = await execute(request, hooks);
        expect(completed.state).toBe('completed');
        stagedOutput = request.args[request.args.lastIndexOf('-o') + 1]!;
        expect(existsSync(stagedOutput)).toBe(true);
        expect(
          await coordinator.handleCancelRenderOperation({ operationId: request.operationId }),
        ).toBe(true);
        return completed;
      });
      expect(
        await coordinator.handleRenderToDisk('play', 'cancel-before-publication'),
      ).toMatchObject({
        ok: false,
        cancelled: true,
        outputPath: null,
      });
      expect(await readFile(props.fileName, 'utf8')).toBe('previous render');
      expect(existsSync(stagedOutput)).toBe(false);
      expect(authorize).not.toHaveBeenCalled();
      expect(playback).not.toHaveBeenCalled();
      expect(coordinator.isRenderOperationActive()).toBe(false);
      work.mockClear();
      result = coordinator.handleRenderToDisk('play', 'compatibility-render');
      await Promise.race([
        entered.wait,
        result.then((early) => {
          throw new Error(early.error ?? 'Render finished before the worker entered.');
        }),
      ]);
      expect(coordinator.isRenderOperationActive()).toBe(true);
      expect(await readFile(props.fileName, 'utf8')).toBe('previous render');
      expect(authorize).not.toHaveBeenCalled();
      expect(playback).not.toHaveBeenCalled();
      expect(bridge.getActiveSession()).toBe(parked);
      expect(app.shared.status().transport).toBe('stopped');
      resume.release();
      await Promise.race([
        workerProducedOutput.wait,
        result.then((early) => {
          throw new Error(early.error ?? 'Render completed before the worker response.');
        }),
      ]);
      const args = work.mock.calls[0]![0].args;
      expect(existsSync(args[args.lastIndexOf('-o') + 1]!)).toBe(true);
      expect(await readFile(props.fileName, 'utf8')).toBe('previous render');
      expect(authorize).not.toHaveBeenCalled();
      expect(playback).not.toHaveBeenCalled();
      let lateCancel: Promise<boolean> | undefined;
      authorize.mockImplementationOnce((file) => {
        expect(coordinator.isRenderOperationActive()).toBe(true);
        lateCancel = coordinator.handleCancelRenderOperation({
          operationId: 'compatibility-render',
        });
        return existsSync(file);
      });
      reportFinished.release();
      expect(await result).toMatchObject({ ok: true, outputPath: props.fileName });
      expect(await lateCancel).toBe(false);
      expect(work).toHaveBeenCalledTimes(1);
      expect(authorize).toHaveBeenCalledExactlyOnceWith(props.fileName);
      expect(playback).toHaveBeenCalledExactlyOnceWith(props.fileName);
      expect(coordinator.isRenderOperationActive()).toBe(false);
      expect(bridge.getActiveSession()).toBe(parked);
      const output = decodeWavFile(props.fileName);
      expect(output).toMatchObject({ sampleRate: 48000, channels: 2 });
      expect(output.samples.length / 2).toBe(expectedFrames);
      if (full)
        expect(output.samples.subarray(17 * 48000 * 2).some((sample) => sample !== 0)).toBe(true);
      await app.selectLifetime(full ? 'renderOnPlay' : 'alwaysOn');
      expect(app.shared.status().readiness).toBe('off');
      if (!full) {
        expect(
          await app.shared.command({ ...app.shared.status().fence!, type: 'audio-on' }),
        ).toEqual({ ok: true });
        expect(app.shared.status().readiness).toBe('ready');
      }
      expect(data.saveToString()).toBe(before);
    } finally {
      resume.release();
      reportFinished.release();
      await result?.catch(() => {});
      await app.dispose();
    }
  },
  20_000,
);

it.runIf(Boolean(requireStock || sidecar)).each(lifetimes)(
  'retires a late synth host fault and recovers %s playback after correction',
  async (lifetime) => {
    const engine = installed(sidecar, 'BLUE_ENGINE_PATH');
    const service = runtime(engine);
    const snapshots: RuntimeScoreSharedSnapshot[] = [];
    class FaultObservingBridge extends EngineBridge {
      override async startSharedPlayback(
        options: Parameters<EngineBridge['startSharedPlayback']>[0],
      ) {
        const host = await super.startSharedPlayback(options);
        return {
          ...host,
          read: async () => {
            const snapshot = await host.read();
            snapshots.push(snapshot);
            return snapshot;
          },
        };
      }
    }
    const bridge = new FaultObservingBridge(
      window,
      engine,
      undefined,
      undefined,
      'realtime',
      service,
    );
    const data = roundTripFixture();
    const instrument = new GenericInstrument();
    instrument.setText('aTone oscili 0.05, 293, 999999\nouts aTone, aTone');
    data.getArrangement().addInstrument(instrument, '47');
    const score = new GenericScore();
    score.setTimeBehavior(TimeBehavior.NONE);
    score.setScoreText('i47 1 0.25');
    (data.getScore()[0] as PolyObject)[0]!.push(score);
    const app = harness(data, bridge, service, () => true);
    try {
      app.shared.syncProject();
      await app.selectLifetime(lifetime);
      const generation = BigInt(app.shared.status().fence!.generation);
      expect(await app.shared.play()).toBe(true);
      const firstSession = bridge.getActiveSession();
      expect(firstSession).toBeTruthy();
      const play = snapshots
        .flatMap(({ results }) => results)
        .find(({ kind, code }) => kind === 'play' && code === 'applied');
      expect(play?.effective).toBeDefined();
      const failedFrame = play!.effective!.frame + 24_000n;
      await vi.waitFor(
        () => {
          expect(app.shared.status()).toMatchObject({
            readiness: 'failed',
            transport: 'stopped',
            fence: { generation: (generation + 1n).toString() },
            reason: expect.stringMatching(new RegExp(`frame ${failedFrame}.*Audio On.*Play`)),
          });
          expect(bridge.getActiveSession()).toBeNull();
        },
        { timeout: 5000 },
      );
      const faults = snapshots.filter(({ readiness }) => readiness === 'host-fault');
      expect(faults).toHaveLength(1);
      expect(faults[0]!.frame).toBe(failedFrame);
      expect(faults[0]!.results.some(({ reason }) => reason === 'host-fault')).toBe(false);

      const corrected = data.deepCopy('history');
      const correctedInstrument = corrected
        .getArrangement()
        .getInstrumentById('47') as GenericInstrument;
      correctedInstrument.setText('aTone oscili 0.05, 293\nouts aTone, aTone');
      app.project.publishCommittedDocument(corrected);
      app.shared.onProjectEdit();
      expect(await app.shared.play()).toBe(true);
      expect(bridge.getActiveSession()).toBeTruthy();
      expect(bridge.getActiveSession()).not.toBe(firstSession);
      const recoveredPlay = snapshots
        .at(-1)
        ?.results.find(({ kind, code }) => kind === 'play' && code === 'applied');
      expect(recoveredPlay?.effective).toBeDefined();
      await vi.waitFor(
        async () => {
          expect(app.shared.status()).toMatchObject({ readiness: 'ready', transport: 'playing' });
          expect((await app.shared.observe())?.frame).toBeGreaterThan(
            recoveredPlay!.effective!.frame + 24_000n,
          );
        },
        { timeout: 5000 },
      );
      expect(app.shared.status().reason).toBeUndefined();
      expect(await app.shared.stop()).toBe(true);
      await vi.waitFor(
        () =>
          expect(app.shared.status()).toMatchObject({
            readiness: lifetime === 'alwaysOn' ? 'ready' : 'off',
            transport: 'stopped',
          }),
        { timeout: 5000 },
      );
      expect(app.shared.status().reason).toBeUndefined();
    } finally {
      await app.dispose();
    }
  },
  20_000,
);
