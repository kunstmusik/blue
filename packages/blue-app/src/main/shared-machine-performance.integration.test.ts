import {
  BSBKnob,
  GenericInstrument,
  Instance,
  Machine,
  TrackLayerGroup,
  TimeBehavior,
  TimeDuration,
} from '@blue/data';
import { tmpdir } from 'node:os';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { it, expect, vi } from 'vite-plus/test';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import { performanceHost, skipNative } from './project-performance-test-support';
import { BlueLiveTriggerController } from './blue-live-trigger-controller';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';
vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

for (const mode of ['SCORE', 'AUDIO', 'BOTH'] as const)
  it.skipIf(skipNative)(
    'keeps ' + mode + ' Live notes independent of Clip and audition sequencing',
    async () => {
      const dir = await mkdtemp(join(tmpdir(), 'blue-machine-performance-'));
      setSettingsFilePathForTesting(join(dir, 'settings.json'));
      clearSettingsCache();
      vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
      const { data, sceneId, clipId, trackId, groupId } = createProjectPerformanceFixture();
      data.getMixer().setEnabled(false);
      for (const assignment of data.getArrangement().getArrangement())
        (assignment.instr as GenericInstrument).setText('aTone oscili 0.005,220\nouts aTone,aTone');
      const track = data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup;
      const instrument = new GenericInstrument();
      instrument.setText('aTone oscili 0.005,330\nouts aTone,aTone');
      track[0]!.setInstrument(instrument);
      const machine = new Machine();
      machine.setOutputMode(mode);
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setSubjectiveDuration(TimeDuration.beats(4));
      machine.setScoreMode('CSOUND_SCORE');
      machine.setNoteText(mode === 'BOTH' ? 'i<MACHINE_ID> 0 4' : 'i1 0 4 220 0.01');
      machine.getBlueSynthBuilder().setInstrumentText('aTone oscili 0.005,440\nouts aTone,aTone');
      const live = data.getLiveData().getLiveObjectBins().getLiveObject(0, 2)!;
      live.setSoundObject(machine.deepCopy());
      const clip = new Instance();
      clip.setSoundObject(machine);
      clip.setLibraryId(data.getSoundObjectLibrary().addObject(machine));
      clip.setSubjectiveDuration(TimeDuration.beats(4));
      clip.setTimeBehavior(TimeBehavior.NONE);
      data.getClips().launchQuantization = 'None';
      data.getClips().setCell(sceneId!, {
        kind: 'clip',
        id: clipId!,
        groupId: groupId!,
        trackId: trackId!,
        mode: 'loop',
        item: clip,
      });
      const id = createScoreDocumentSnapshot(data).layerGroups.flatMap((g) =>
        g.layers.flatMap((l) => l.items),
      )[0]!.editorTarget!.selectionId;
      const host = performanceHost(dir, 'alwaysOn', data);
      const { shared, project } = host;
      const controller = new BlueLiveTriggerController({
        getCanonicalProject: () => data,
        getProjectSessionId: () => project.read().sessionId,
        getDocumentRevision: () => project.read().revision,
        getBlueLiveSession: () => shared.performance,
        getJavaScriptSession: () => null,
        getJavaRuntimeSessionManager: () => null,
        getCurrentFilePath: () => null,
      });
      try {
        await host.power();
        const launch = await shared.command({
          ...shared.status().fence!,
          type: 'launch',
          sceneId: sceneId!,
          clipId: clipId!,
        });
        expect(launch, JSON.stringify(launch)).toEqual({ ok: true });
        await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('clip'), {
          timeout: 3000,
        });
        const trigger = await controller.trigger({
          mode: 'selected',
          liveObjectId: live.getUniqueId(),
        });
        expect(trigger, JSON.stringify(trigger)).toMatchObject({ ok: true, noteCount: 1 });
        const preview = await shared.audition(42, {
          ...shared.status().fence!,
          callerId: 'window',
          attemptId: 1,
          operation: 'start',
          target: { timelineIds: [id] },
        });
        expect(preview, preview.reason).toMatchObject({ disposition: 'accepted' });
        expect(shared.performance!.active).toBe(true);
        await vi.waitFor(() => expect(shared.status().tracks[0]?.source).not.toBe('clip'));
        expect(host.start).toHaveBeenCalledTimes(1);
      } finally {
        controller.closeGate();
        await host.dispose();
        vi.unstubAllEnvs();
        clearSettingsCache();
        await rm(dir, { recursive: true, force: true });
      }
    },
    30000,
  );

it.skipIf(skipNative)(
  'applies one control batch to a held Live Machine absent from sequenced playback',
  async () => {
    const dir = await mkdtemp(join(tmpdir(), 'blue-live-machine-controls-'));
    const master = join(dir, 'performance.bluemast');
    setSettingsFilePathForTesting(join(dir, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
    const { data } = createProjectPerformanceFixture({ kind: 'zero-track' });
    function makeMachine(name: string, body: string, level: number) {
      const machine = new Machine();
      machine.setName(name);
      machine.setOutputMode('AUDIO');
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setSubjectiveDuration(TimeDuration.beats(8));
      const instrument = machine.getBlueSynthBuilder();
      for (const [objectName, value] of [
        ['level', level],
        ['bias', 0.125],
      ] as const) {
        const knob = new BSBKnob();
        knob.id = objectName;
        knob.objectName = objectName;
        knob.value = value;
        instrument.getGraphicInterface().getRootGroup().addChild(knob);
        instrument.getParameters().at(-1)!.setUniqueId(objectName);
      }
      instrument.setInstrumentText(body);
      return { machine, instrument };
    }
    const { machine, instrument } = makeMachine(
      'Editable',
      'aLeft = <level>\naPhase line 0, 4, 1\naRight = aPhase + <bias>\nouts aLeft, aRight',
      0.25,
    );
    const unrelated = makeMachine(
      'Unrelated',
      'aLeft = <level>\naRight = 0\nouts aLeft, aRight',
      0.0625,
    );
    const bins = data.getLiveData().getLiveObjectBins();
    const editable = bins.getLiveObject(0, 2)!;
    const other = bins.getLiveObject(1, 0)!;
    editable.setSoundObject(machine);
    other.setSoundObject(unrelated.machine);
    const host = performanceHost(dir, 'alwaysOn', data);
    const { shared, project } = host;
    const controller = new BlueLiveTriggerController({
      getCanonicalProject: () => data,
      getProjectSessionId: () => project.read().sessionId,
      getDocumentRevision: () => project.read().revision,
      getBlueLiveSession: () => shared.performance,
      getJavaScriptSession: () => null,
      getJavaRuntimeSessionManager: () => null,
      getCurrentFilePath: () => null,
    });
    const capture = async () => {
      const start = Number((await shared.observe())!.frame) + 256;
      await vi.waitFor(
        async () => expect(Number((await shared.observe())!.frame)).toBeGreaterThan(start + 1024),
        { timeout: 3000 },
      );
      return start;
    };
    try {
      let early = 0;
      let late = 0;
      try {
        await host.power();
        for (const live of [editable, other]) {
          const result = await controller.trigger({
            mode: 'selected',
            liveObjectId: live.getUniqueId(),
          });
          expect(result, JSON.stringify(result)).toMatchObject({ ok: true, noteCount: 1 });
        }
        early = await capture();
        instrument.setInstrumentText('invalid draft still waiting for Apply');
        expect(instrument.updateWidgetValue('level', 0.75)).toBe(true);
        expect(instrument.updateWidgetValue('bias', 0.375)).toBe(true);
        project.recordMutation({ changed: true });
        shared.onProjectEdit();
        await shared.whenEditsSettled();
        late = await capture();
        expect(shared.performance?.active).toBe(true);
        expect(host.start).toHaveBeenCalledTimes(1);
      } finally {
        controller.closeGate();
        await host.dispose();
      }
      const pcm = await readFile(master);
      expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
      const sample = (frame: number, channel: number) =>
        pcm.readDoubleLE(16 + 16 * frame + 8 * channel);
      expect(sample(early, 0)).toBeCloseTo(0.3125, 5);
      expect(sample(late, 0)).toBeCloseTo(0.8125, 5);
      expect(sample(late, 1) - sample(early, 1)).toBeCloseTo(
        0.25 + (late - early) / (48000 * 4),
        4,
      );
      for (let frame = early; frame <= late; frame += 64) {
        const level = sample(frame, 0);
        const phase = sample(frame, 1) - (frame - early) / (48000 * 4);
        expect(phase).toBeCloseTo(sample(early, 1) + (level > 0.5 ? 0.25 : 0), 4);
      }
    } finally {
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(dir, { recursive: true, force: true });
    }
  },
  30000,
);
