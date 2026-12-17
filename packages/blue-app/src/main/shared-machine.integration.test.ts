import {
  BSBFileSelector,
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
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { tmpdir } from 'node:os';
import { mkdtemp, rm, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { it, expect, vi } from 'vite-plus/test';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import type { MachineEditorPatch } from '../shared/project-editor/contract';
import { performanceHost, skipNative } from './project-performance-test-support';
import { ProjectHistory } from './project-history';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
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

for (const start of ['audition', 'play', 'power'] as const)
  it.skipIf(skipNative)(
    'binds private tables on ' + start + ' and pins the installed bank through Apply',
    async () => {
      const dir = await mkdtemp(join(tmpdir(), 'blue-table-'));
      setSettingsFilePathForTesting(join(dir, 'settings.json'));
      clearSettingsCache();
      vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
      const { data } = createProjectPerformanceFixture();
      const track = data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup;
      const machine = new Machine();
      machine.setOutputMode('AUDIO');
      machine.setName('partikkel');
      machine.getBlueSynthBuilder().setName('ajmparticle');
      machine.setSubjectiveDuration(TimeDuration.beats(8));
      const instrument = machine.getBlueSynthBuilder();
      instrument.setGlobalOrc('giWave_<INSTR_ID> ftgen 0,0,1024,10,1');
      instrument.setInstrumentText(
        [
          'giCopy ftgen 0,0,1024,-24,giWave_<INSTR_ID>,-1,1',
          'tableiw 0, 1, giCopy',
          'aWave oscili 0.01,330,giCopy',
          'outs aWave,aWave',
        ].join('\n'),
      );
      track[0]!.splice(0, 1, machine);
      const target = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
        g.layers.flatMap((l) => l.items),
      )[0]!.editorTarget!;
      const host = performanceHost(dir, 'renderOnPlay', data);
      const { shared, project } = host;
      const apply = async (attemptId: number) => {
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        return shared.applyMachine({
          ...shared.status().fence!,
          callerId: 'window',
          attemptId,
          target,
          expectedSourceRevision: project.read().revision,
        });
      };
      try {
        shared.syncProject();
        if (start === 'power') await host.power();
        if (start !== 'audition') expect(await shared.play(), shared.status().reason).toBe(true);
        const audition = (attemptId: number) =>
          shared.audition(42, {
            ...shared.status().fence!,
            callerId: 'window',
            attemptId,
            operation: 'start',
            target: { timelineIds: [target.selectionId] },
          });
        const superseded = start === 'audition' ? audition(1) : undefined;
        const preview = await audition(2);
        if (superseded) expect(await superseded).toMatchObject({ disposition: 'superseded' });
        expect(preview, preview.reason).toMatchObject({ disposition: 'accepted' });
        instrument.setInstrumentText(instrument.getInstrumentText().replace('330', '440'));
        const accepted = await apply(2);
        expect(accepted, accepted.reason).toMatchObject({ disposition: 'accepted' });
        instrument.setGlobalOrc('giWave_<INSTR_ID> ftgen 0,0,1024,10,1,0.2');
        expect(await apply(3)).toMatchObject({
          disposition: 'rejected',
          reason: expect.stringMatching(/reopen project audio.*partikkel/i),
        });
        expect(shared.status().audition?.sounding).toBeDefined();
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
  'wraps a playing Machine to zero after a batched ruler gesture',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-machine-loop-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture();
    const track = data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup;
    const machine = new Machine();
    machine.setOutputMode('AUDIO');
    machine.getBlueSynthBuilder().setInstrumentText('aTone oscili 0.01,330\nouts aTone,aTone');
    machine.setSubjectiveDuration(TimeDuration.beats(13.390625));
    track[0]!.splice(0, 1, machine);
    data.setRenderStartTime(0);
    data.setRenderEndTime(-1);
    data.setLoopRendering(true);
    const host = performanceHost(dir, 'alwaysOn', data);
    const { project, shared } = host;
    try {
      await host.power();
      expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
      const history = new ProjectHistory({
        session: project,
        publishUpdated: () => shared.onProjectEdit(),
      });
      const editor = new MockHistoryContext('ruler');
      const { documentId, revision } = project.read();
      const result = await history.commit(
        editor.nextCommitRequest(
          documentId!,
          revision,
          'Select Render Range',
          [2, 1, 0].map((renderStartTime) => ({
            transport: { renderStartTime, renderEndTime: 3 },
          })),
          { gestureId: 'ruler', phase: 'begin' },
        ),
      );
      expect(result.status).toBe('committed');
      await shared.whenEditsSettled();
      expect(project.read().data!.getRenderStartTime()).toBe(0);
      for (let pass = 0; pass < 2; pass++) {
        await vi.waitFor(async () => expect((await shared.observe())!.beat).toBeGreaterThan(2), {
          timeout: 5000,
        });
        await vi.waitFor(async () => expect((await shared.observe())!.beat).toBeLessThan(1), {
          timeout: 5000,
        });
      }
      expect(host.start).toHaveBeenCalledTimes(1);
    } finally {
      await host.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  25000,
);

function monoPcmWave(rate: number, frames: number, value: number): Buffer {
  const buffer = Buffer.from(buildWavBytes(1, rate, 16, frames));
  buffer.fill(Buffer.from([value & 0xff, (value >> 8) & 0xff]), 44);
  return buffer;
}

it.skipIf(skipNative)(
  'loads a changed Machine sample for future attacks without applying a pending instrument draft',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-machine-sample-'));
    const master = join(dir, 'master.bluemast');
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
    try {
      const { data, settings } = createProjectPerformanceFixture({ kind: 'zero-track' });
      await Promise.all([
        writeFile(join(dir, 'sample-a.wav'), monoPcmWave(settings.sampleRate, 64, 8192)),
        writeFile(join(dir, 'sample-b.wav'), monoPcmWave(settings.sampleRate, 128, -16384)),
      ]);
      const machine = new Machine();
      machine.setName('Sample reader');
      machine.setOutputMode('BOTH');
      machine.setScoreMode('CSOUND_SCORE');
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setSubjectiveDuration(TimeDuration.beats(8));
      machine.setNoteText('i<MACHINE_ID> 0 7\ni<MACHINE_ID> 4 2');
      const instrument = machine.getBlueSynthBuilder();
      const file = new BSBFileSelector();
      file.id = 'sample-file';
      file.objectName = 'filename';
      file.fileName = 'sample-a.wav';
      file.stringChannelEnabled = false;
      instrument.getGraphicInterface().getRootGroup().addChild(file);
      instrument.setGlobalOrc('giSample ftgen 0,0,0,-1,"<filename>",0,0,1');
      instrument.setInstrumentText(
        'kLevel table 0, giSample\naLevel upsamp kLevel\nouts aLevel,aLevel',
      );
      const layer = (data.getScore()[0] as PolyObject)[0]!;
      layer.splice(0, layer.length, machine);
      const target =
        createScoreDocumentSnapshot(data).layerGroups[0]!.layers[0]!.items[0]!.editorTarget!;
      const widgetId = file.id;
      const host = performanceHost(dir, 'alwaysOn', data);
      const { project, shared } = host;
      const history = new ProjectHistory({
        session: project,
        publishUpdated: () => shared.onProjectEdit(),
      });
      const editor = new MockHistoryContext('machine-sample');
      const edit = async (label: string, patch: MachineEditorPatch) => {
        const { documentId, revision } = project.read();
        const result = await history.commit(
          editor.nextCommitRequest(documentId!, revision, label, [
            { score: { type: 'updateTypeSpecificEditor', target, patch: { machine: patch } } },
          ]),
        );
        expect(result.status, 'reason' in result ? result.reason : undefined).toBe('committed');
        await shared.whenEditsSettled();
      };
      try {
        await host.power();
        expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
        await vi.waitFor(async () => expect((await shared.observe())!.beat).toBeGreaterThan(0.5));
        await edit('Edit Machine instrument', {
          type: 'setInstrument',
          field: 'instrumentText',
          value: 'not a valid Csound instrument',
        });
        await edit('Choose Machine sample', {
          type: 'bsbInterface',
          patch: {
            type: 'updateWidgetProperties',
            widgetId,
            properties: { fileName: 'sample-b.wav' },
          },
        });
        expect(shared.status().machineApplications?.[target.selectionId]?.state).toBe('pending');
        await vi.waitFor(async () => expect((await shared.observe())!.beat).toBeGreaterThan(6.5), {
          timeout: 5000,
        });
        expect(host.start).toHaveBeenCalledTimes(1);
      } finally {
        await host.dispose();
      }
      const pcm = await readFile(master);
      expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
      const levelAt = (frame: number) => pcm.readDoubleLE(16 + frame * 16);
      const frames = (pcm.length - 16) / 16;
      let onset = 0;
      while (onset < frames && levelAt(onset) === 0) onset++;
      expect(frames - onset).toBeGreaterThan(settings.sampleRate * 3.1);
      expect(levelAt(onset + settings.sampleRate)).toBeCloseTo(0.25, 6);
      expect(levelAt(onset + settings.sampleRate * 2.25)).toBeCloseTo(-0.25, 6);
      expect(levelAt(onset + settings.sampleRate * 3.125)).toBeCloseTo(0.25, 6);
    } finally {
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  15000,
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
it.skipIf(skipNative).each([
  {
    title: 'updates a held Machine without applying typed code or restarting its envelope',
    invalidScore: false,
  },
  { title: 'updates a held Machine while an unrelated Score edit is rejected', invalidScore: true },
  {
    title: 'replaces a held Machine curve at its current phase and returns to manual control',
    invalidScore: false,
    automated: true,
  },
  {
    title: 'updates a held Machine curve independently of an invalid Score edit',
    invalidScore: true,
    automated: true,
  },
])(
  '$title',
  async (scenario) => {
    const { invalidScore } = scenario;
    const automated = 'automated' in scenario && scenario.automated;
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
    if (automated) {
      parameter.setAutomationEnabled(true);
      parameter.setPoints([
        { time: 0, value: 0.25 },
        { time: 1, value: 0.25 },
      ]);
    }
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
        manual = 0,
        late = 0;
      try {
        await host.power();
        expect(await shared.play()).toBe(true);
        early = await capture();
        const before = (await shared.observe())!;
        if (invalidScore) {
          const broken = new Machine();
          broken.setName('Invalid Score Machine');
          broken.setOutputMode('SCORE');
          broken.setScoreMode('CSOUND_SCORE');
          broken.setSubjectiveDuration(TimeDuration.beats(4));
          broken.setNoteText('f1 0 256 10 1');
          layer.push(broken);
        }
        instrument.setInstrumentText('invalid draft that must not affect sending a preset');
        if (automated)
          parameter.setPoints([
            { time: 0, value: 0.5 },
            { time: 1, value: 1 },
          ]);
        else expect(instrument.updateWidgetValue('gain', 0.75)).toBe(true);
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        const after = (await shared.observe())!;
        expect(after.runToken).toBe(before.runToken);
        if (invalidScore) {
          expect(shared.status().reason).toContain('Invalid Score Machine');
          expect(shared.status().reason).toContain('Unsupported score statement: f1 0 256 10 1');
          expect(after.appliedRevision).toBe(before.appliedRevision);
        } else {
          expect(after.appliedRevision).toBeGreaterThan(before.appliedRevision);
        }
        late = await capture();
        if (automated) {
          parameter.setAutomationEnabled(false);
          expect(instrument.updateWidgetValue('gain', 0.875)).toBe(true);
          project.recordMutation({ changed: true });
          shared.onProjectEdit();
          await shared.whenEditsSettled();
          manual = await capture();
        }
        expect(host.start).toHaveBeenCalledTimes(1);
      } finally {
        await host.dispose();
      }
      const pcm = await readFile(master);
      expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
      const sample = (frame: number, channel: number) =>
        pcm.readDoubleLE(16 + 16 * frame + 8 * channel);
      expect(sample(early, 0)).toBeCloseTo(0.25, 5);
      if (automated) {
        expect(sample(late, 0)).toBeCloseTo(0.5 + 0.5 * sample(late, 1), 3);
        expect(sample(manual, 0)).toBeCloseTo(0.875, 5);
        expect(sample(manual, 1) - sample(early, 1)).toBeCloseTo((manual - early) / (48000 * 4), 4);
      } else expect(sample(late, 0)).toBeCloseTo(0.75, 5);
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
it.skipIf(skipNative)(
  'applies a new sound only to the next attack of an already sounding audition',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-apply-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    const master = join(dir, 'apply.bluemast');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
    const { data } = createProjectPerformanceFixture({ kind: 'zero-track' });
    const layer = (data.getScore()[0] as PolyObject)[0]!;
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(8));
    machine.setNoteText('i<MACHINE_ID> 0 8\ni<MACHINE_ID> 4 3');
    const body = (level: number) => 'aLevel = ' + level + '\nouts aLevel,aLevel';
    machine.getBlueSynthBuilder().setInstrumentText(body(0.125));
    layer.splice(0, 1, machine);
    const target =
      createScoreDocumentSnapshot(data).layerGroups[0]!.layers[0]!.items[0]!.editorTarget!;
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared, project } = host;
    try {
      try {
        await host.power();
        const preview = await shared.audition(42, {
          ...shared.status().fence!,
          callerId: 'window',
          attemptId: 1,
          operation: 'start',
          target: { timelineIds: [target.selectionId] },
        });
        expect(preview, preview.reason).toMatchObject({ disposition: 'accepted' });
        machine.getBlueSynthBuilder().setInstrumentText(body(0.25));
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        const applied = await shared.applyMachine({
          ...shared.status().fence!,
          callerId: 'window',
          attemptId: 2,
          target,
          expectedSourceRevision: project.read().revision,
        });
        expect(applied, applied.reason).toMatchObject({ disposition: 'accepted' });
        expect(shared.status().audition?.sounding).toBeDefined();
        await vi.waitFor(() => expect(shared.status().audition?.sounding).toBeUndefined(), {
          timeout: 7000,
        });
        expect(host.start).toHaveBeenCalledTimes(1);
      } finally {
        await host.dispose();
      }
      const pcm = await readFile(master);
      const level = (frame: number) => pcm.readDoubleLE(16 + frame * 16);
      let onset = 0;
      while (onset < (pcm.length - 16) / 16 && level(onset) === 0) onset++;
      expect(level(onset + 48000)).toBeCloseTo(0.125, 6);
      expect(level(onset + 100000)).toBeCloseTo(0.375, 6);
      expect(level(onset + 174000)).toBeCloseTo(0.125, 6);
    } finally {
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  30000,
);

it.skipIf(skipNative)(
  'applies a Machine on its Track without active occurrences and reports a delayed adoption',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-apply-parked-track-'));
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture();
    data.getMixer().setEnabled(false);
    const body = (frequency: number) => 'aTone oscili 0.005,' + frequency + '\nouts aTone,aTone';
    for (const assignment of data.getArrangement().getArrangement())
      (assignment.instr as GenericInstrument).setText(body(220));
    const tracks = data
      .getScore()
      .find((group) => group instanceof TrackLayerGroup) as TrackLayerGroup;
    const track = tracks[0]!;
    const trackInstrument = new GenericInstrument();
    trackInstrument.setText(body(330));
    track.setInstrument(trackInstrument);
    const machine = new Machine();
    machine.setOutputMode('AUDIO');
    machine.setStartTime(TimePosition.beats(20));
    machine.setSubjectiveDuration(TimeDuration.beats(2));
    machine.getBlueSynthBuilder().setInstrumentText(body(440));
    track.splice(0, 1, machine);
    const target = createScoreDocumentSnapshot(data).layerGroups.flatMap((group) =>
      group.layers.flatMap((layer) => layer.items),
    )[0]!.editorTarget!;
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared, project } = host;
    const adopted = createDeferred<void>();
    const resume = createDeferred<void>();
    try {
      await host.power();
      const graph = shared['graph']!;
      expect(graph.prepared.privateMachinePlan).toBeUndefined();
      const targetRoute = graph.keys.trackTargets?.get(track.getUniqueId());
      expect(targetRoute).toBeGreaterThan(0);
      const transport = graph.handle.audition!;
      const send = transport.sendSharedTransaction.bind(transport);
      const commands = vi
        .spyOn(transport, 'sendSharedTransaction')
        .mockImplementation(async (command, current) => {
          const result = await send(command, current);
          if ('action' in command && command.action === 'adopt') {
            adopted.resolve();
            await resume.promise;
          }
          return result;
        });
      const edit = (frequency: number) => {
        machine.getBlueSynthBuilder().setInstrumentText(body(frequency));
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        return project.read().revision;
      };
      const appliedRevision = edit(550);
      await shared.whenEditsSettled();
      const result = shared.applyMachine({
        ...shared.status().fence!,
        callerId: 'editor',
        attemptId: 1,
        target,
        expectedSourceRevision: appliedRevision,
      });
      await adopted.promise;
      const authoredRevision = edit(660);
      resume.resolve();
      expect(await result).toMatchObject({ disposition: 'accepted' });
      await shared.whenEditsSettled();
      expect(shared.status().machineApplications?.[target.selectionId]).toMatchObject({
        state: 'pending',
        acceptedRevision: appliedRevision,
        authoredRevision,
      });
      expect(commands.mock.calls[0]![0]).toMatchObject({
        purpose: 'apply',
        machines: { definitions: [{ routeTarget: targetRoute }] },
      });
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
