import {
  TimePosition,
  TimeDuration,
  PianoRoll,
  CurveType,
  JavaScriptObject,
  Machine,
  TrackLayerGroup,
} from '@blue/data';
import { tmpdir } from 'node:os';
import { readFile, mkdtemp, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { it, expect, vi } from 'vite-plus/test';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import { performanceHost, skipNative } from './project-performance-test-support';
import { createDeferred } from './project-history-test-support';
import {
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updateProjectAudioLifetime,
} from './program-settings-store';
vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

for (const lifetime of ['alwaysOn', 'renderOnPlay'] as const)
  it.skipIf(skipNative)(
    'auditions and returns on one ' + lifetime + ' device',
    async () => {
      const dir = await mkdtemp(join(tmpdir(), 'blue-audition-'));
      setSettingsFilePathForTesting(join(dir, 'settings.json'));
      clearSettingsCache();
      vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
      const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
      const ids = createScoreDocumentSnapshot(data)
        .layerGroups.flatMap((g) =>
          g.layers.flatMap((l) => l.items.map((i) => i.editorTarget?.selectionId)),
        )
        .filter((id): id is string => !!id);
      expect(ids.length).toBe(2);
      const xml = data.saveToString();
      const host = performanceHost(dir, lifetime, data);
      const { shared } = host;
      try {
        shared.syncProject();
        if (lifetime === 'alwaysOn') {
          await host.power();
          expect(await shared.play()).toBe(true);
        }
        const request = (attemptId: number, timelineIds: string[]) =>
          shared.audition(42, {
            ...shared.status().fence!,
            callerId: 'window',
            attemptId,
            operation: 'start',
            target: { timelineIds },
          });
        const result = await request(1, ids);
        expect(result, result.reason).toMatchObject({ disposition: 'accepted' });
        const run = shared.status().audition?.sounding;
        expect(run).toBeDefined();
        const missing = await request(2, ['missing']);
        expect(missing.disposition).toBe('rejected');
        expect(shared.status().audition?.sounding?.runToken).toBe(run?.runToken);
        const replaced = await request(3, ids);
        expect(replaced, replaced.reason).toMatchObject({ disposition: 'accepted' });
        if (lifetime === 'alwaysOn') {
          for (let i = 4; i <= 103; i++) {
            await vi.waitFor(() => expect(shared['coordinator'].snapshot().inputUses).toBe(1), {
              timeout: 1500,
              interval: 10,
            });
            const next = await request(i, ids);
            expect(next, 'Replacement ' + i + ': ' + next.reason).toMatchObject({
              disposition: 'accepted',
            });
          }
        }
        expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
        await vi.waitFor(() => expect(shared['coordinator'].snapshot().inputUses).toBe(0), {
          timeout: 3000,
        });
        expect(shared.status().audition?.sounding).toBeUndefined();
        expect(await shared.stop()).toBe(true);
        expect(host.start).toHaveBeenCalledTimes(1);
        expect(data.saveToString()).toBe(xml);
      } finally {
        await host.dispose();
        vi.unstubAllEnvs();
        clearSettingsCache();
        await rm(dir, { recursive: true, force: true });
      }
    },
    90000,
  );

it.skipIf(skipNative)(
  'keeps managed input across Clip takeover, Stop and natural completion',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-audition-live-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data, sceneId, clipId } = createProjectPerformanceFixture();
    data.getClips().launchQuantization = 'None';
    const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
      g.layers.flatMap((l) => l.items),
    )[0]!.editorTarget!.selectionId;
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared } = host;
    try {
      await host.power();
      const input = shared.performance!;
      expect(
        await input.submit(
          [
            {
              liveObjectId: 'held',
              instrument: 2,
              startSeconds: 0,
              durationSeconds: -1,
              pfields: [200, 0.0625],
            },
          ],
          2n,
        ),
      ).toEqual({ ok: true });
      expect(await shared.play()).toBe(true);
      expect(
        await shared.command({
          ...shared.status().fence!,
          type: 'launch',
          sceneId: sceneId!,
          clipId: clipId!,
        }),
      ).toMatchObject({ ok: true });
      await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('clip'), {
        timeout: 3000,
      });
      for (let i = 1; i <= 2; i++) {
        const reply = await shared.audition(42, {
          ...shared.status().fence!,
          callerId: 'window',
          attemptId: i,
          operation: 'start',
          target: { timelineIds: [id] },
        });
        expect(reply, reply.reason).toMatchObject({ disposition: 'accepted' });
        if (i === 1) expect(await shared.stop()).toBe(true);
        await vi.waitFor(() => expect(shared.status().audition?.sounding).toBeUndefined(), {
          timeout: 5000,
        });
        expect(input.active).toBe(true);
        expect(shared.status().tracks[0]?.source).not.toBe('clip');
      }
      expect(await shared.play()).toBe(true);
      expect(await input.release(2n)).toEqual({ ok: true });
      expect(host.start).toHaveBeenCalledTimes(1);
    } finally {
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  30000,
);
it.skipIf(skipNative)(
  'auditions a muted variable-tempo selection cold without evaluating an unrelated script',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-clock-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
    const track = (
      data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup
    )[0]!;
    const other = new JavaScriptObject();
    other.setJavaScriptCode('throw new Error("unrelated script executed")');
    track.push(other);
    track.setMuted(true);
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.setTempoPoint(0, 0, 120, CurveType.LINEAR);
    tempo.setTempoPoint(1, 8, 160, CurveType.CONSTANT);
    const ids = createScoreDocumentSnapshot(data)
      .layerGroups.flatMap((g) =>
        g.layers.flatMap((l) => l.items.map((i) => i.editorTarget!.selectionId)),
      )
      .slice(0, 2);
    const host = performanceHost(dir, 'renderOnPlay', data);
    const { shared } = host;
    try {
      const script = vi.spyOn(JavaScriptObject.prototype, 'generateForCSDAsync');
      shared.syncProject();
      const result = await shared.audition(42, {
        ...shared.status().fence!,
        callerId: 'window',
        attemptId: 1,
        operation: 'start',
        target: { timelineIds: ids },
      });
      expect(result, result.reason).toMatchObject({ disposition: 'accepted' });
      expect(script).not.toHaveBeenCalled();
      expect(shared.status().audition?.sounding).toBeDefined();
      expect(await shared.stop()).toBe(true);
      await vi.waitFor(() => expect(shared.status().readiness).toBe('off'), { timeout: 3000 });
      expect(host.start).toHaveBeenCalledTimes(1);
    } finally {
      vi.restoreAllMocks();
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  30000,
);
it.skipIf(skipNative)(
  'takes over a paused Score, preserves four beats of spacing and returns to an edited anchor',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-paused-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    const master = join(dir, 'paused.bluemast');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
    const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
    const track = (
      data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup
    )[0]!;
    const first = (track[1] as PianoRoll).deepCopy();
    first.setStartTime(TimePosition.beats(0));
    track.splice(0, 1, first);
    // Isolate the two selected attacks from any already-releasing project notes.
    data.getScore().trackLayerMuteSoloMode = 'event';
    data.setRenderStartTime(2);
    track.setMuted(true);
    const ids = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
      g.layers.flatMap((l) => l.items.map((i) => i.editorTarget!.selectionId)),
    );
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared, project } = host;
    try {
      try {
        await host.power();
        expect(await shared.play()).toBe(true);
        expect(await shared.command({ ...shared.status().fence!, type: 'pause' })).toEqual({
          ok: true,
        });
        const result = await shared.audition(42, {
          ...shared.status().fence!,
          callerId: 'window',
          attemptId: 1,
          operation: 'start',
          target: { timelineIds: ids },
        });
        expect(result, result.reason).toMatchObject({ disposition: 'accepted' });
        const run = shared.status().audition?.sounding?.runToken;
        expect(run).toBeDefined();
        data.setRenderStartTime(1);
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        expect(shared.status().audition?.sounding?.runToken).toBe(run);
        await vi.waitFor(() => expect(shared.status().audition?.sounding).toBeUndefined(), {
          timeout: 7000,
        });
        expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
        expect((await shared.observe())!.beat).toBeGreaterThanOrEqual(1);
        expect(host.start).toHaveBeenCalledTimes(1);
        expect(track.isMuted()).toBe(true);
      } finally {
        await host.dispose();
      }
      const pcm = await readFile(master);
      const attacks: number[] = [];
      let last = -10000;
      for (let frame = 0; frame < (pcm.length - 16) / 16; frame++) {
        if (Math.abs(pcm.readDoubleLE(16 + frame * 16)) < 0.001) continue;
        if (frame - last > 4096) attacks.push(frame);
        last = frame;
      }
      expect(attacks).toHaveLength(2);
      expect(
        Math.abs(attacks[1]! - attacks[0]! - 96000),
        JSON.stringify(attacks),
      ).toBeLessThanOrEqual(64);
    } finally {
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  30000,
);

it.skipIf(skipNative).each(['cancel', 'play'] as const)(
  'handles %s during cold audition without opening an empty device',
  async (action) => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-cancel-cold-audition-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture();
    const group = data.getScore().find((row) => row instanceof TrackLayerGroup) as TrackLayerGroup;
    const machine = new Machine();
    machine.setOutputMode('AUDIO');
    machine.setSubjectiveDuration(TimeDuration.beats(8));
    const instrument = machine.getBlueSynthBuilder();
    instrument.setGlobalOrc('giWave_<INSTR_ID> ftgen 0,0,1024,10,1');
    instrument.setInstrumentText('aWave oscili 0.01,330,giWave_<INSTR_ID>\nouts aWave,aWave');
    group[0]!.splice(0, 1, machine);
    const target = createScoreDocumentSnapshot(data).layerGroups.flatMap((row) =>
      row.layers.flatMap((layer) => layer.items),
    )[0]!.editorTarget!;
    const host = performanceHost(dir, 'renderOnPlay', data);
    const { shared } = host;
    const probing = createDeferred<void>();
    const resume = createDeferred<void>();
    vi.spyOn(host.bridge, 'probeMixerMeteringSupport').mockImplementationOnce(async () => {
      probing.resolve();
      await resume.promise;
      return false;
    });
    try {
      shared.syncProject();
      const fence = shared.status().fence!;
      const audition = shared.audition(42, {
        ...fence,
        callerId: 'editor',
        attemptId: 1,
        operation: 'start',
        target: { timelineIds: [target.selectionId] },
      });
      await probing.promise;
      if (action === 'cancel') {
        expect(
          await shared.audition(42, {
            ...fence,
            callerId: 'editor',
            attemptId: 2,
            operation: 'cancel',
            targetAttemptId: 1,
          }),
        ).toMatchObject({ disposition: 'cancelled' });
        resume.resolve();
        await expect(audition).resolves.toMatchObject({ disposition: 'superseded' });
        expect(host.start).not.toHaveBeenCalled();
        expect(shared.status()).toMatchObject({ readiness: 'off', reason: undefined });
      } else {
        const playing = shared.play();
        resume.resolve();
        await expect(audition).resolves.toMatchObject({ disposition: 'superseded' });
        expect(await playing, shared.status().reason).toBe(true);
        expect(host.start).toHaveBeenCalledOnce();
        expect(host.start.mock.calls[0]![0].csd).toMatch(/ftgen .*1024.*10/);
      }
    } finally {
      resume.resolve();
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
);

it.skipIf(skipNative)(
  'keeps an adopted preview across a concurrent edit and cancels only its matching owner',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-audition-old-revision-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
    const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((group) =>
      group.layers.flatMap((layer) => layer.items),
    )[0]!.editorTarget!.selectionId;
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared, project } = host;
    const adoption = createDeferred<void>();
    const release = createDeferred<void>();
    try {
      await host.power();
      const transport = shared['graph']!.handle.audition!;
      const send = transport.sendSharedTransaction.bind(transport);
      vi.spyOn(transport, 'sendSharedTransaction').mockImplementation(async (stage, current) => {
        const receipt = await send(stage, current);
        if ('action' in stage && stage.action === 'adopt') {
          adoption.resolve();
          await release.promise;
        }
        return receipt;
      });
      const fence = shared.status().fence!;
      const pending = shared.audition(42, {
        ...fence,
        callerId: 'editor',
        attemptId: 1,
        operation: 'start',
        target: { timelineIds: [id] },
      });
      await adoption.promise;
      project.recordMutation({ changed: true });
      release.resolve();
      await expect(pending).resolves.toMatchObject({ disposition: 'accepted' });
      expect(shared.status().audition?.sounding).toMatchObject({
        attemptId: 1,
        callerId: 'editor',
      });
      const cancel = (sender: number, targetAttemptId: number) =>
        shared.audition(sender, {
          ...shared.status().fence!,
          callerId: 'editor',
          attemptId: 2,
          operation: 'cancel',
          targetAttemptId,
        });
      await expect(cancel(43, 1)).resolves.toMatchObject({ disposition: 'superseded' });
      await expect(cancel(42, 3)).resolves.toMatchObject({ disposition: 'superseded' });
      expect(shared.status().audition?.sounding?.attemptId).toBe(1);
      await expect(cancel(42, 1)).resolves.toMatchObject({ disposition: 'cancelled' });
      expect(shared.status().audition?.sounding).toBeUndefined();
    } finally {
      release.resolve();
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
);

it.skipIf(skipNative)(
  'returns from a cold audition with the project loop already installed',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-audition-loop-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
    data.setLoopRendering(true);
    data.setRenderEndTime(0.5);
    const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((group) =>
      group.layers.flatMap((layer) => layer.items),
    )[0]!.editorTarget!.selectionId;
    const host = performanceHost(dir, 'renderOnPlay', data);
    const { shared } = host;
    try {
      shared.syncProject();
      const audition = await shared.audition(42, {
        ...shared.status().fence!,
        callerId: 'editor',
        attemptId: 1,
        operation: 'start',
        target: { timelineIds: [id] },
      });
      expect(audition, audition.reason).toMatchObject({ disposition: 'accepted' });
      expect(await shared.play(), shared.status().reason).toBe(true);
      await vi.waitFor(
        async () => {
          const snapshot = await shared.observe();
          expect(snapshot?.transport).toBe('playing');
          expect(snapshot?.pass).toBeGreaterThan(0n);
        },
        { timeout: 3000 },
      );
      expect(host.start).toHaveBeenCalledOnce();
    } finally {
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
);

it.skipIf(skipNative)(
  'hides a sounding audition as soon as Audio Off fences even a failed close',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-detached-audition-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
    const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((group) =>
      group.layers.flatMap((layer) => layer.items),
    )[0]!.editorTarget!.selectionId;
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared } = host;
    const closing = createDeferred<void>();
    const finish = createDeferred<void>();
    try {
      await host.power();
      const handle = shared['graph']!.handle;
      vi.spyOn(handle, 'dispose').mockImplementationOnce(async () => {
        closing.resolve();
        await finish.promise;
        throw new Error('Device refused close.');
      });
      const audition = await shared.audition(42, {
        ...shared.status().fence!,
        callerId: 'editor',
        attemptId: 1,
        operation: 'start',
        target: { timelineIds: [id] },
      });
      expect(audition, audition.reason).toMatchObject({ disposition: 'accepted' });
      expect(shared.status().audition?.sounding?.attemptId).toBe(1);
      const off = shared.command({ ...shared.status().fence!, type: 'audio-off' });
      await closing.promise;
      expect(shared.status().audition?.sounding).toBeUndefined();
      finish.resolve();
      await expect(off).resolves.toMatchObject({ ok: false });
      expect(shared.status().audition?.sounding).toBeUndefined();
      await host.power();
      expect(shared.status().audition?.sounding).toBeUndefined();
    } finally {
      finish.resolve();
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
);

it.skipIf(skipNative)(
  'keeps a new Always On generation on the full Score while an old audition unwinds',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-audition-generation-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture();
    const group = data.getScore().find((row) => row instanceof TrackLayerGroup) as TrackLayerGroup;
    const machine = new Machine();
    machine.setOutputMode('AUDIO');
    machine.setSubjectiveDuration(TimeDuration.beats(8));
    const instrument = machine.getBlueSynthBuilder();
    instrument.setGlobalOrc('giWave_<INSTR_ID> ftgen 0,0,1024,10,1');
    instrument.setInstrumentText('aWave oscili 0.01,330,giWave_<INSTR_ID>\nouts aWave,aWave');
    group[0]!.push(machine);
    const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((group) =>
      group.layers.flatMap((layer) => layer.items),
    )[0]!.editorTarget!.selectionId;
    const host = performanceHost(dir, 'renderOnPlay', data);
    const { shared } = host;
    const probing = createDeferred<void>();
    const resume = createDeferred<void>();
    vi.spyOn(host.bridge, 'probeMixerMeteringSupport').mockImplementationOnce(async () => {
      probing.resolve();
      await resume.promise;
      return false;
    });
    const audition = (attemptId: number) =>
      shared.audition(42, {
        ...shared.status().fence!,
        callerId: 'editor',
        attemptId,
        operation: 'start',
        target: { timelineIds: [id] },
      });
    try {
      shared.syncProject();
      const generation = shared.status().fence!.generation;
      const old = audition(1);
      await probing.promise;
      updateProjectAudioLifetime('alwaysOn');
      const output = shared.outputChanged();
      expect(shared.status().fence!.generation).not.toBe(generation);
      expect(shared.status().readiness).toBe('preparing');
      const current = audition(2);
      resume.resolve();
      await output;
      await expect(old).resolves.toMatchObject({ disposition: 'superseded' });
      await expect(current).resolves.toMatchObject({ disposition: 'accepted' });
      expect(host.start).toHaveBeenCalledOnce();
      expect(host.start.mock.calls[0]![0].csd).toMatch(/ftgen .*1024.*10/);
      expect(await shared.play(), shared.status().reason).toBe(true);
    } finally {
      resume.resolve();
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
);

it.skipIf(skipNative).each(['play', 'stop'] as const)(
  'settles %s before handling a matching cancellation of the sounding preview',
  async (action) => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-settle-preview-cancel-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
    const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((group) =>
      group.layers.flatMap((layer) => layer.items),
    )[0]!.editorTarget!.selectionId;
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared } = host;
    const delivered = createDeferred<void>();
    const resume = createDeferred<void>();
    try {
      await host.power();
      const fence = shared.status().fence!;
      const audition = await shared.audition(42, {
        ...fence,
        callerId: 'editor',
        attemptId: 1,
        operation: 'start',
        target: { timelineIds: [id] },
      });
      expect(audition, audition.reason).toMatchObject({ disposition: 'accepted' });

      const transport = shared['graph']!.handle.audition!;
      const send = transport.sendSharedTransaction.bind(transport);
      const commands = vi
        .spyOn(transport, 'sendSharedTransaction')
        .mockImplementationOnce(async (command, canSend) => {
          expect(command).toMatchObject({
            action: action === 'play' ? 'return-project' : 'stop-preview',
          });
          expect(canSend?.()).toBe(true);
          delivered.resolve();
          await resume.promise;
          return send(command);
        });
      const leaving = shared[action]();
      await delivered.promise;
      const intent = shared['auditions'].currentTransportIntent;
      const cancellation = shared.audition(42, {
        ...fence,
        callerId: 'editor',
        attemptId: 2,
        operation: 'cancel',
        targetAttemptId: 1,
      });
      expect(shared['auditions'].currentTransportIntent).toBe(intent);
      resume.resolve();

      expect(await leaving).toBe(true);
      await expect(cancellation).resolves.toMatchObject({ disposition: 'superseded' });
      expect(commands).toHaveBeenCalledOnce();
      expect(shared.status().audition?.sounding).toBeUndefined();
      expect((await shared.observe())?.transport).toBe(action === 'play' ? 'playing' : 'stopped');
    } finally {
      resume.resolve();
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
);

it.skipIf(skipNative)(
  'stops the admitted Score run when Play has advanced native time but its reply is delayed',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-stop-delayed-play-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared } = host;
    const delivered = createDeferred<void>();
    const resume = createDeferred<void>();
    try {
      await host.power();
      const audio = shared['coordinator']['host']!;
      const before = await audio.read();
      const send = audio.control.bind(audio);
      const control = vi.spyOn(audio, 'control').mockImplementation(async (command) => {
        const reply = await send(command);
        if (command.kind === 'play') {
          delivered.resolve();
          await resume.promise;
        }
        return reply;
      });
      const playing = shared.play();
      await delivered.promise;
      await vi.waitFor(async () => expect((await audio.read()).transport).toBe('playing'));
      const admitted = await audio.read();
      expect(admitted.runToken).not.toBe(before.runToken);
      expect(shared['coordinator'].snapshot().native?.runToken).toBe(before.runToken);
      const stopped = shared.stop();
      // Let Stop reach the blocked coordinator before delivering Play's reply.
      await new Promise<void>((resolve) => setImmediate(resolve));
      resume.resolve();
      const [started, didStop] = await Promise.all([playing, stopped]);
      expect(didStop).toBe(true);
      expect(control).toHaveBeenCalledWith(
        expect.objectContaining({ kind: 'stop', runToken: admitted.runToken }),
      );
      expect((await audio.read()).transport).toBe('stopped');
      expect(started).toBe(false);
    } finally {
      resume.resolve();
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
);
