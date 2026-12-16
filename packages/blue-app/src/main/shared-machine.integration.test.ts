import {
  BSBKnob,
  GenericInstrument,
  Instance,
  TimePosition,
  PolyObject,
  Machine,
  TrackLayerGroup,
  TimeDuration,
  TimeBehavior,
} from '@blue/data';
import { tmpdir } from 'node:os';
import { mkdtemp, rm, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { it, expect, vi } from 'vite-plus/test';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import { performanceHost, skipNative } from './project-performance-test-support';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';
vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

for (const startup of ['power', 'play'] as const)
  it.skipIf(skipNative)(
    'plays edited Score Machines on the ' + startup + '-first shared host',
    async () => {
      const dir = await mkdtemp(join(tmpdir(), 'blue-machine-'));
      setSettingsFilePathForTesting(join(dir, 'settings.json'));
      clearSettingsCache();
      vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
      const { data } = createProjectPerformanceFixture();
      const track = data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup;
      const machine = new Machine();
      machine.setOutputMode('SCORE');
      machine.setScoreMode('CSOUND_SCORE');
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setSubjectiveDuration(TimeDuration.beats(4));
      machine.setNoteText('i1 0 1 300 0.025');
      machine.getBlueSynthBuilder().setInstrumentText('this is inactive and invalid');
      track[0]!.splice(0, 1, machine);
      const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
        g.layers.flatMap((l) => l.items),
      )[0]!.editorTarget!.selectionId;
      const host = performanceHost(dir, 'renderOnPlay', data);
      const { shared, project } = host;
      try {
        if (startup === 'power') await host.power();
        expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
        expect(shared.status().inputReady).toBe(true);
        const before = (await shared.observe())!;
        machine.setNoteText('i1 3 0.5 350 0.025');
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        const after = (await shared.observe())!;
        expect(after.appliedRevision, JSON.stringify(shared.status())).toBeGreaterThan(
          before.appliedRevision,
        );
        machine.setNoteText('f1 0 256 10 1');
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        expect((await shared.observe())!.appliedRevision).toBe(after.appliedRevision);
        machine.setNoteText('i1 0 1 330 0.025');
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        const result = await shared.audition(42, {
          ...shared.status().fence!,
          callerId: 'editor',
          attemptId: 1,
          operation: 'start',
          target: { timelineIds: [id] },
        });
        expect(result, result.reason).toMatchObject({ disposition: 'accepted' });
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
for (const mode of ['AUDIO', 'BOTH'] as const)
  it.skipIf(skipNative)(
    'stages ' + mode + ' Machine changes and retains the last accepted body on failure',
    async () => {
      const dir = await mkdtemp(join(tmpdir(), 'blue-machine-private-'));
      setSettingsFilePathForTesting(join(dir, 'settings.json'));
      clearSettingsCache();
      vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
      const { data } = createProjectPerformanceFixture({ kind: 'zero-track' });
      const machine = new Machine();
      machine.setOutputMode(mode);
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setSubjectiveDuration(TimeDuration.beats(4));
      machine.setScoreMode('CSOUND_SCORE');
      machine.setNoteText('i<MACHINE_ID> 0 1\ni1 1 1 220 0.01\ni<MACHINE_ID> 2 1');
      const body = (hz: number) => 'aTone oscili 0.005,' + hz + '\nouts aTone,aTone';
      machine.getBlueSynthBuilder().setInstrumentText(body(440));
      (data.getScore()[0] as import('@blue/data').PolyObject)[0]!.splice(0, 1, machine);
      const target = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
        g.layers.flatMap((l) => l.items),
      )[0]!.editorTarget!;
      const host = performanceHost(dir, 'alwaysOn', data);
      const { shared, project } = host;
      const change = async (source: string) => {
        machine.getBlueSynthBuilder().setInstrumentText(source);
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
      };
      const apply = (attemptId: number) =>
        shared.applyMachine({
          ...shared.status().fence!,
          callerId: 'window',
          attemptId,
          target,
          expectedSourceRevision: project.read().revision,
        });
      try {
        await host.power();
        expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
        await change('not a valid Csound instrument');
        expect(shared.status().machineApplications?.[target.selectionId]?.state).toBe('pending');
        const preview = await shared.audition(42, {
          ...shared.status().fence!,
          callerId: 'window',
          attemptId: 1,
          operation: 'start',
          target: { timelineIds: [target.selectionId] },
        });
        expect(preview, preview.reason).toMatchObject({ disposition: 'accepted' });
        expect(await apply(1)).toMatchObject({ disposition: 'rejected' });
        expect(shared.status().audition?.sounding).toBeDefined();
        await change(body(660));
        const next = await apply(2);
        expect(next, next.reason).toMatchObject({ disposition: 'accepted' });
        expect(shared.status().machineApplications?.[target.selectionId]?.state).toBe('applied');
        expect(await shared.play()).toBe(true);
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
  'updates the sounding private level without adopting typed code or restarting its envelope',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-machine-stem-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    const master = join(dir, 'machine.bluemast');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
    const { data } = createProjectPerformanceFixture({ kind: 'zero-track' });
    const machine = new Machine();
    machine.setOutputMode('AUDIO');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(8));
    const knob = new BSBKnob();
    knob.id = 'machine-knob';
    knob.objectName = 'gain';
    knob.value = 0.25;
    const instrument = machine.getBlueSynthBuilder();
    instrument.getGraphicInterface().getRootGroup().addChild(knob);
    const parameter = instrument.getParameters()[0]!;
    parameter.setUniqueId('machine-gain');
    instrument.setInstrumentText('aPhase line 0, 4, 1\naGain = <gain>\nouts aGain, aPhase');
    const layer = (data.getScore()[0] as PolyObject)[0]!;
    layer.splice(0, 1, machine);
    const host = performanceHost(dir, 'alwaysOn', data);
    const { project, shared } = host;
    const capture = async () => {
      const start = Number((await shared.observe())!.frame) + 256;
      await vi.waitFor(
        async () => expect(Number((await shared.observe())!.frame)).toBeGreaterThan(start + 1024),
        { timeout: 3000 },
      );
      return start;
    };
    try {
      let early = 0,
        late = 0;
      try {
        await host.power();
        expect(await shared.play()).toBe(true);
        early = await capture();
        instrument.setInstrumentText('invalid draft that must not affect sending a preset');
        expect(instrument.updateWidgetValue('gain', 0.75)).toBe(true);
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        late = await capture();
        expect(host.start).toHaveBeenCalledTimes(1);
      } finally {
        await host.dispose();
      }
      const pcm = await readFile(master);
      expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
      const sample = (frame: number, channel: number) =>
        pcm.readDoubleLE(16 + 16 * frame + 8 * channel);
      expect(sample(early, 0)).toBeCloseTo(0.25, 5);
      expect(sample(late, 0)).toBeCloseTo(0.75, 5);
      expect(sample(late, 1) - sample(early, 1)).toBeCloseTo((late - early) / (48000 * 4), 4);
    } finally {
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  30000,
);
it.skipIf(skipNative)(
  'preserves independent phase and attack count for overlapping linked Machines on two Tracks',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-linked-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    const master = join(dir, 'linked.bluemast');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
    const { data } = createProjectPerformanceFixture();
    data.getMixer().setEnabled(false);
    for (const assignment of data.getArrangement().getArrangement())
      (assignment.instr as GenericInstrument).setText('aTone oscili 0.005,220\nouts aTone,aTone');
    const tracks = data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup;
    tracks.newLayerAt(1);
    const machine = new Machine();
    machine.setOutputMode('AUDIO');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine
      .getBlueSynthBuilder()
      .setInstrumentText('aPhase line 0, 2, 1\naLevel = 0.125\nouts aLevel,aPhase');
    const libraryId = data.getSoundObjectLibrary().addObject(machine);
    tracks.forEach((track, index) => {
      const instr = new GenericInstrument();
      instr.setText('aTone oscili 0.005,330\nouts aTone,aTone');
      track.setInstrument(instr);
      const instance = new Instance();
      instance.setSoundObject(machine);
      instance.setLibraryId(libraryId);
      instance.setTimeBehavior(TimeBehavior.NONE);
      instance.setStartTime(TimePosition.beats(index));
      instance.setSubjectiveDuration(TimeDuration.beats(4));
      track.splice(0, track.length, instance);
    });
    const ids = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
      g.layers.flatMap((l) => l.items.map((i) => i.editorTarget!.selectionId)),
    );
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared } = host;
    try {
      try {
        await host.power();
        expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
        await vi.waitFor(async () => expect((await shared.observe())!.beat).toBeGreaterThan(1.5), {
          timeout: 4000,
        });
        await shared.stop();
        const res = await shared.audition(42, {
          ...shared.status().fence!,
          callerId: 'window',
          attemptId: 1,
          operation: 'start',
          target: { timelineIds: ids },
        });
        expect(res, res.reason).toMatchObject({ disposition: 'accepted' });
        await vi.waitFor(() => expect(shared.status().audition?.sounding).toBeUndefined(), {
          timeout: 6000,
        });
        expect(host.start).toHaveBeenCalledTimes(1);
      } finally {
        await host.dispose();
      }
      const pcm = await readFile(master);
      let previous = 0;
      const attacks: number[] = [];
      for (let f = 0; f < (pcm.length - 16) / 16; f++) {
        const voices = Math.round(pcm.readDoubleLE(16 + 16 * f) * 8);
        if (voices > previous) attacks.push(f);
        previous = voices;
      }
      expect(attacks).toHaveLength(4);
      for (const i of [0, 2]) {
        const start = attacks[i]!,
          next = attacks[i + 1]!;
        expect(Math.abs(next - start - 24000)).toBeLessThanOrEqual(64);
        expect(pcm.readDoubleLE(16 + 16 * (next + 512))).toBeCloseTo(0.25, 6);
        expect(pcm.readDoubleLE(24 + 16 * (next + 512))).toBeCloseTo(
          (next - start + 1024) / 96000,
          3,
        );
      }
    } finally {
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  30000,
);
