import { execFile } from 'node:child_process';
import { mkdir, mkdtemp, rm, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';
import {
  BlueSynthBuilder,
  GenericInstrument,
  GenericScore,
  Instance,
  JavaScriptInstrument,
  JavaScriptObject,
  PianoNote,
  type PianoRoll,
  PolyObject,
  ScoreTrack,
  TimeBehavior,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  type BlueData,
} from '@blue/data';
import { decodeWavFile } from '@blue/data/test-support';
import type { ProjectPerformanceReceipt } from '@blue/engine-client';
import { afterEach, beforeEach, it, expect, vi } from 'vite-plus/test';
import {
  createScoreDocumentSnapshot,
  type BlueLiveNoteTriggerRequest,
  type ProjectDocumentPatch,
} from '../shared/project-editor';
import type { PianoRollAuditionRequest } from '../shared/project-performance';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { BlueLiveTriggerController } from './blue-live-trigger-controller';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';
import { PianoRollAuditions, resolveRollNotes } from './piano-roll-audition';
import { ProjectHistory } from './project-history';
import { ProjectMidiInput } from './project-midi-input';
import { MockHistoryContext } from './project-history-test-support';
import { diskScoreTime, performanceHost, skipNative } from './project-performance-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));
const engine = process.env.BLUE_ENGINE_PATH;
let directory: string;
beforeEach(async () => {
  directory = await mkdtemp(join(tmpdir(), 'project-input-'));
  setSettingsFilePathForTesting(join(directory, 'settings.json'));
  clearSettingsCache();
  vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
});
afterEach(async () => {
  vi.unstubAllEnvs();
  clearSettingsCache();
  await rm(directory, { force: true, recursive: true });
});

// Use the generated disk orchestra with an independently authored score. Keep the
// leading silence and all samples through the fixed comparison end, including tails.
async function compareLiveMaster(csd: string, path: string, rate: number, origin: number) {
  const time = (offset: number) => diskScoreTime(origin + rate * offset, rate);
  const reference = csd.replace(
    /<CsScore>[\s\S]*?<\/CsScore>/,
    `<CsScore>
i1.125 ${time(0)} 0.25 220 0.0625
i2 ${time(0)} 0.5 277 0.0625
i1.25 ${time(0.25)} 0.375 330 0.03125
f0 ${time(0.75)}
e
</CsScore>`,
  );
  const source = join(directory, 'reference.csd');
  const output = join(directory, 'reference.wav');
  await writeFile(source, reference);
  await promisify(execFile)('csound', ['-d', '-m0', '--format=wav:double', '-o', output, source], {
    cwd: directory,
  });
  const disk = await decodeWavFile(output);
  const pcm = await readFile(path);
  expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
  expect(pcm.readUInt32LE(8)).toBe(rate);
  expect(pcm.readUInt32LE(12)).toBe(2);
  expect(disk.samples.some((v) => v !== 0)).toBe(true);
  const count = (origin + Math.ceil(rate * 0.72)) * 2;
  expect((pcm.length - 16) / 8).toBeGreaterThanOrEqual(count);
  expect(disk.samples.length).toBeGreaterThanOrEqual(count);
  for (let i = 0; i < count; i++) {
    const actual = pcm.readDoubleLE(16 + 8 * i);
    const expected = disk.samples[i];
    if (actual !== expected)
      throw new Error(
        `Master sample ${i} at ${rate} Hz: expected ${expected}, got ${actual} (origin ${origin})`,
      );
  }
}

for (const lifetime of ['alwaysOn', 'renderOnPlay'] as const) {
  for (const scenario of ['zero-track', 'shared', 'stock-only', 'automatic'] as const) {
    const automatic = scenario === 'automatic';
    const kind = automatic ? 'shared' : scenario;
    it.skipIf(!engine && process.env.BLUE_REQUIRE_SHARED_PLAYBACK_TESTS !== '1')(
      `plays ${scenario} Live cells on one ${lifetime} project host`,
      async () => {
        if (!engine) throw new Error('Set BLUE_ENGINE_PATH');
        const { data, sceneId, clipId, settings } = createProjectPerformanceFixture({
          kind,
          sampleRate: lifetime === 'alwaysOn' ? 44100 : 48000,
        });
        if (kind === 'stock-only') {
          // Live-only startup must run both numeric and named helpers exactly once.
          for (const id of ['3', 'Pad']) {
            const synth = new BlueSynthBuilder();
            synth.setGlobalOrc(`chn_k "helper-${id}", 3`);
            synth.setInstrumentText('aSignal init 0');
            synth.setAlwaysOnInstrumentText(
              `iCount chnget "helper-${id}"\nchnset iCount + 1, "helper-${id}"`,
            );
            data.getArrangement().addInstrumentWithId(synth, id);
          }
        }
        const master = join(directory, 'master.bluemast');
        const compare = kind === 'zero-track' && process.env.BLUE_COMPARE_SHARED_PCM === '1';
        if (compare) vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
        const disk = compare ? data.toDiskCSD() : '';
        data.getClips().launchQuantization = 'None';
        const saved = data.saveToString();
        const { bridge, start, project, media, shared } = performanceHost(
          directory,
          lifetime,
          data,
        );
        const broken = createProjectPerformanceFixture({
          kind,
          sampleRate: settings.sampleRate,
        }).data;
        broken.getLiveData().getLiveObjectBins().getLiveObject(1, 3)!.setEnabled(true);
        let canonical = broken;
        const controller = new BlueLiveTriggerController({
          getCanonicalProject: () => canonical,
          getProjectSessionId: () => project.read().sessionId,
          getDocumentRevision: () => project.read().revision,
          getBlueLiveSession: () => shared.performance,
          getJavaScriptSession: () => null,
          getJavaRuntimeSessionManager: () => null,
          getCurrentFilePath: () => null,
        });
        try {
          shared.syncProject();
          if (lifetime === 'renderOnPlay') expect(shared.status().readiness).toBe('off');
          if (automatic) expect(await shared.play()).toBe(true);
          else {
            const powered = await shared.command({ ...shared.status().fence!, type: 'audio-on' });
            expect(powered, JSON.stringify(shared.status())).toEqual({ ok: true });
          }
          const input = shared.performance;
          expect(input?.isRunning(), JSON.stringify(shared.status())).toBe(true);
          expect(await bridge.getChannels(['performance-startup-count'])).toEqual({
            ok: true,
            values: [1],
          });
          expect(shared.status().liveOnly).toBe(kind === 'stock-only');
          if (kind === 'stock-only') {
            expect(shared.status().transport).toBe('stopped');
            await vi.waitFor(async () =>
              expect(await bridge.getChannels(['helper-3', 'helper-Pad'])).toEqual({
                ok: true,
                values: [1, 1],
              }),
            );
            expect(await shared.play()).toBe(false);
            expect(
              await shared.command({ ...shared.status().fence!, type: 'join-score' }),
            ).toMatchObject({ ok: false, reason: expect.stringContaining('Live-only') });
          }
          const client = bridge.getClient()!;
          const receipts: ProjectPerformanceReceipt[] = [];
          const read = client.readProjectInputReceipts.bind(client);
          vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
            const result = await read(...args);
            if (result.ok) receipts.push(...result.receipts);
            return result;
          });
          if (scenario === 'shared') {
            expect(await shared.play()).toBe(true);
            const launch = await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              sceneId: sceneId!,
              clipId: clipId!,
            });
            expect(launch).toEqual({ ok: true });
            await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('clip'), {
              timeout: 3000,
            });
          }
          expect(
            await controller.trigger({ mode: 'selected', liveObjectId: 'performance-invalid' }),
          ).toMatchObject({ ok: false });
          expect(await controller.trigger({ mode: 'enabled' })).toMatchObject({ ok: false });
          expect(input!.active).toBe(false);
          canonical = data;
          expect(await controller.trigger({ mode: 'enabled' })).toMatchObject({
            ok: true,
            noteCount: 3,
          });
          expect(input!.active).toBe(true);
          expect(await shared.yieldForExclusive('audition')).toBe(false);
          if (scenario === 'shared') {
            await vi.waitFor(() =>
              expect(
                receipts.filter((r) => r.disposition === 'started').length,
              ).toBeGreaterThanOrEqual(2),
            );
            expect(shared.status().tracks[0]?.source).toBe('clip');
            expect(await shared.command({ ...shared.status().fence!, type: 'return-all' })).toEqual(
              { ok: true },
            );
            await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('score'));
          }
          if (automatic) {
            expect(await shared.stop()).toBe(true);
            expect(input!.active).toBe(true);
          }
          await vi.waitFor(() => expect(input!.active).toBe(false), { timeout: 4000 });
          const starts = receipts.filter((r) => r.disposition === 'started');
          expect(
            starts,
            JSON.stringify(receipts, (_, v) => (typeof v === 'bigint' ? String(v) : v)),
          ).toHaveLength(3);
          const origin = Number(starts[0]!.frame);
          expect(starts.map((r) => Number(r.frame) - origin)).toEqual([
            0,
            0,
            Math.round((settings.sampleRate * 0.25) / 64) * 64,
          ]);
          expect(new Set(starts.map((r) => r.token)).size).toBe(3);
          expect(receipts.filter((r) => r.disposition === 'finished')).toHaveLength(3);
          if (compare)
            await vi.waitFor(async () =>
              expect(Number((await shared.observe())?.frame)).toBeGreaterThan(
                origin + settings.sampleRate * 0.75,
              ),
            );
          if (scenario === 'shared') expect(await shared.stop()).toBe(true);
          if (automatic && lifetime === 'renderOnPlay') {
            await vi.waitFor(() => expect(shared.status().readiness).toBe('off'), {
              timeout: 3000,
            });
            expect(input!.isRunning()).toBe(false);
          } else {
            expect(shared.performance).toBe(input);
            if (kind === 'shared')
              expect(
                await controller.trigger({ mode: 'selected', liveObjectId: 'performance-first' }),
              ).toMatchObject({ ok: true, noteCount: 2 });
          }
          expect(data.saveToString()).toBe(saved);
          expect(start).toHaveBeenCalledOnce();
          expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
            ok: true,
          });
          expect(input!.isRunning()).toBe(false);
          if (compare) await compareLiveMaster(disk, master, settings.sampleRate, origin);
        } finally {
          await shared.dispose();
          await bridge.stopEngine(false);
          await media.dispose();
        }
      },
      30000,
    );
  }
}

for (const lifetime of ['alwaysOn', 'renderOnPlay'] as const) {
  it.skipIf(skipNative)(
    `keeps 100 overlapping performance cycles independent under ${lifetime}`,
    async () => {
      const { data } = createProjectPerformanceFixture({ kind: 'shared', sampleRate: 44100 });
      const host = performanceHost(directory, lifetime, data);
      try {
        await host.power();
        const input = host.shared.performance!;
        const client = host.bridge.getClient()!;
        const receipts: ProjectPerformanceReceipt[] = [];
        const read = client.readProjectInputReceipts.bind(client);
        vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
          const result = await read(...args);
          if (result.ok) receipts.push(...result.receipts);
          return result;
        });
        const note = {
          liveObjectId: 'held',
          instrument: 1.125,
          startSeconds: 0,
          durationSeconds: -1,
          pfields: [220, 0.001],
        };
        const wait = async (check: () => void) =>
          vi.waitFor(
            async () => {
              await input.poll();
              check();
            },
            { timeout: 4000, interval: 10 },
          );
        for (let group = 0; group < 5; group++) {
          const a = Array.from({ length: 20 }, () => ({ ...note }));
          const before = receipts.length;
          expect(await input.submit(a, 2n)).toEqual({ ok: true });
          expect(await input.submit(a, 3n)).toEqual({ ok: true });
          const count = (disposition: string) =>
            receipts.slice(before).filter((r) => r.disposition === disposition).length;
          await wait(() => expect(count('started')).toBe(40));
          expect(await input.release(2n)).toEqual({ ok: true });
          await wait(() => expect(count('finished')).toBe(20));
          expect(input.active).toBe(true);
          const delayed = input.submit([{ ...note, startSeconds: 10 }], 4n);
          expect(await input.panic()).toEqual({ ok: true });
          await delayed;
          await wait(() => expect(input.active).toBe(false));
          expect(count('started')).toBe(40);
          expect(count('finished')).toBe(40);
        }
        expect(
          new Set(receipts.filter((r) => r.disposition === 'started').map((r) => r.token)).size,
        ).toBe(200);
        expect(host.start).toHaveBeenCalledOnce();
        host.project.replace(data.deepCopy(), join(directory, 'next.blue'));
        host.shared.syncProject();
        expect((await input.submit([note], 2n)).ok).toBe(false);
      } finally {
        await host.dispose();
      }
    },
    30000,
  );
}

// Both sequenced voices use the left Master channel. The audition instrument
// uses the right channel with a pitch decoder chosen by its authored template.
const rollProbeFields = [1, 3, 4, 5, 6];
const rollProbeChannels = rollProbeFields.map((field) => `roll-p${field}`);
function configureRollProbe(data: BlueData, pitchEncoding: 'frequency' | 'pch' | 'midi') {
  const arrangement = data.getArrangement();
  const sequence = arrangement.getInstrumentById('1') as GenericInstrument;
  sequence.setText('aTone oscili p5, p4\nblueMixerOut aTone, 0 * aTone');
  const roll = arrangement.getInstrumentById('2') as GenericInstrument;
  const globals = data.getGlobalOrcSco();
  globals.setGlobalOrc(
    [globals.getGlobalOrc(), ...rollProbeChannels.map((channel) => `chn_k "${channel}", 3`)].join(
      '\n',
    ),
  );
  const decode = { frequency: 'p4', pch: 'cpspch(8 + (p4 - 8) / 10)', midi: 'cpsmidinn(p4)' };
  roll.setText(
    [
      ...rollProbeFields.map((field) => `chnset p${field}, "roll-p${field}"`),
      'xtratim 0.0625',
      'aEnvelope linsegr 1, 0.0625, 0',
      `aTone oscili p5 * p6 / 32 * aEnvelope, ${decode[pitchEncoding]}`,
      'blueMixerOut 0 * aTone, aTone',
    ].join('\n'),
  );
  const group = data.getScore().find((group) => group instanceof TrackLayerGroup)!;
  const track = new ScoreTrack();
  track.setUniqueId('performance-score-control');
  const control = group[0]!.shift() as GenericScore;
  control.setScoreText('i1.125 0 120 220 0.125');
  control.setSubjectiveDuration(TimeDuration.beats(120));
  track.push(control);
  group.push(track);
  data.setRenderEndTime(120);
  return group[0]!.getUniqueId();
}

function assertRollTone(
  pcm: Buffer,
  from: number,
  to: number,
  rate: number,
  frequency: number,
  amplitude: number,
) {
  const crossings: number[] = [];
  let peak = 0;
  const sample = (frame: number) => pcm.readDoubleLE(24 + frame * 16);
  for (let frame = from; frame < to; frame++) {
    const before = sample(frame - 1);
    const value = sample(frame);
    peak = Math.max(peak, Math.abs(value));
    if (before <= 0 && value > 0) crossings.push(frame - 1 - before / (value - before));
  }
  expect(crossings.length).toBeGreaterThan(2);
  const measured = ((crossings.length - 1) * rate) / (crossings.at(-1)! - crossings[0]!);
  expect(Math.abs(measured - frequency)).toBeLessThan(0.2);
  expect(Math.abs(peak - amplitude)).toBeLessThan(amplitude * 0.01);
}

function componentAmplitude(
  pcm: Buffer,
  from: number,
  to: number,
  rate: number,
  frequency: number,
  channel: 0 | 1 = 0,
): number {
  let sine = 0;
  let cosine = 0;
  for (let frame = from; frame < to; frame++) {
    const phase = ((frame - from) * 2 * Math.PI * frequency) / rate;
    const value = pcm.readDoubleLE(16 + channel * 8 + frame * 16);
    sine += value * Math.sin(phase);
    cosine += value * Math.cos(phase);
  }
  return (2 * Math.hypot(sine, cosine)) / (to - from);
}

it.skipIf(skipNative)(
  'starts a shared Piano Roll with a JavaScript Track instrument and no scripted placements',
  async () => {
    const { data, roll } = createProjectPerformanceFixture({ kind: 'zero-track' });
    const instrument = new JavaScriptInstrument();
    instrument.setGlobalOrc('chn_k "track-frequency", 3');
    instrument.setText('instrument = \'chnset p4, "track-frequency"\';');
    const track = new ScoreTrack();
    track.setInstrument(instrument);
    track.push(roll);
    const group = new TrackLayerGroup();
    group.push(track);
    data.getScore().push(group);

    const host = performanceHost(directory, 'renderOnPlay', data);
    try {
      host.shared.syncProject();
      expect(await host.shared.play(), host.shared.status().reason).toBe(true);
      await vi.waitFor(
        async () =>
          expect(await host.bridge.getChannels(['track-frequency'])).toEqual({
            ok: true,
            values: [300],
          }),
        { timeout: 3000 },
      );
      expect(host.start).toHaveBeenCalledOnce();
    } finally {
      await host.dispose();
    }
  },
  10000,
);

it.skipIf(skipNative)(
  'plays a roll added during a scripted Score and replays with fixed BSB helpers still running',
  async () => {
    const { data, roll } = createProjectPerformanceFixture({ kind: 'zero-track' });
    const phrase = new JavaScriptObject();
    phrase.setJavaScriptCode('score = "i1 0 1 220 0.125";');
    phrase.setTimeBehavior(TimeBehavior.NONE);
    (data.getScore()[0] as PolyObject)[0]!.splice(0, 1, phrase);
    data.setLoopRendering(true);
    // A named source keeps this on the original instrument layout.
    for (const id of ['3', 'Pad']) {
      const synth = new BlueSynthBuilder();
      synth.setGlobalOrc(`chn_k "helper-${id}", 3`);
      synth.setInstrumentText('aSignal init 0');
      synth.setAlwaysOnInstrumentText(
        `iCount chnget "helper-${id}"\nchnset iCount + 1, "helper-${id}"`,
      );
      data.getArrangement().addInstrumentWithId(synth, id);
    }
    const target = data.getArrangement().getInstrumentById('2') as GenericInstrument;
    target.setGlobalOrc('chn_k "roll-starts", 3');
    target.setText(
      'iCount chnget "roll-starts"\nchnset iCount + 1, "roll-starts"\n' + target.getText(),
    );
    const host = performanceHost(directory, 'renderOnPlay', data);
    const { shared, project, bridge } = host;
    const publish = async (revision: BlueData) => {
      project.publishCommittedDocument(revision);
      shared.onProjectEdit();
      await shared.whenEditsSettled();
    };
    const waitForStarts = (expected: number) =>
      vi.waitFor(
        async () => {
          expect(await bridge.getChannels(['helper-3', 'helper-Pad', 'roll-starts'])).toEqual({
            ok: true,
            values: [1, 1, expected],
          });
        },
        { timeout: 3500 },
      );
    try {
      shared.syncProject();
      expect(await shared.play(), JSON.stringify(shared.status())).toBe(true);
      await host.power();
      await waitForStarts(0);
      const owner = (await shared.observe())!.owner;
      const empty = data.deepCopy('history');
      roll.setStartTime(TimePosition.beats(3));
      const notes = roll.getNotes();
      roll.setNotes([]);
      (empty.getScore()[0] as PolyObject)[0]!.push(roll);
      await publish(empty);
      const revised = empty.deepCopy('history');
      const inserted = (revised.getScore()[0] as PolyObject)[0]!.at(-1) as PianoRoll;
      inserted.setNotes(notes);
      await publish(revised);
      await waitForStarts(1);
      expect(await shared.stop()).toBe(true);
      expect(shared.status()).toMatchObject({
        liveOnly: false,
        inputReady: true,
        transport: 'stopped',
      });
      const replay = revised.deepCopy('history');
      replay.setRenderStartTime(3);
      await publish(replay);
      expect(await shared.play()).toBe(true);
      await waitForStarts(2);
      expect((await shared.observe())!.owner).toEqual(owner);
      expect(host.start).toHaveBeenCalledOnce();
    } finally {
      await host.dispose();
    }
  },
  15000,
);

it.skipIf(skipNative)(
  'powers on and replays a JavaScript Score with held Live input on the same engine',
  async () => {
    const { data, settings } = createProjectPerformanceFixture({ kind: 'zero-track' });
    const layer = (data.getScore()[0] as PolyObject)[0]!;
    const setup = new JavaScriptObject();
    setup.setName('Score setup');
    // The phrase precedes the setup object in the layer and its render range.
    // Its script can only resolve scoreFrequency through the on-load pass.
    setup.setStartTime(TimePosition.beats(settings.renderEndBeat + 1));
    setup.setOnLoadProcessable(true);
    setup.setJavaScriptCode('globalThis.scoreFrequency = 300;');
    const phrase = new JavaScriptObject();
    phrase.setName('Generated phrase');
    phrase.setTimeBehavior(TimeBehavior.NONE);
    phrase.setSubjectiveDuration(TimeDuration.beats(4));
    phrase.setJavaScriptCode('score = "i1 0.5 3 " + scoreFrequency + " 0.125";');
    layer.splice(0, layer.length, phrase, setup);
    data.setRenderStartTime(0.125);

    const globals = data.getGlobalOrcSco();
    globals.setGlobalOrc(globals.getGlobalOrc() + '\nchn_k "scripted-note-starts", 3');
    const orchestra = data.getArrangement();
    (orchestra.getInstrumentById('1') as GenericInstrument).setText(
      [
        'iStarts chnget "scripted-note-starts"',
        'chnset iStarts + 1, "scripted-note-starts"',
        'aTone oscili p5, p4',
        'outs aTone, 0 * aTone',
      ].join('\n'),
    );
    (orchestra.getInstrumentById('2') as GenericInstrument).setText(
      'aTone oscili p5, p4\nouts 0 * aTone, aTone',
    );

    const master = join(directory, 'javascript-master.bluemast');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
    const original = data.saveToString();
    const host = performanceHost(directory, 'renderOnPlay', data);
    const { shared, bridge } = host;
    const rate = settings.sampleRate;
    const readFrame = async () => Number((await shared.observe())?.frame);
    const captureWindow = async () => {
      const from = await readFrame();
      const to = from + rate / 10;
      await vi.waitFor(async () => expect(await readFrame()).toBeGreaterThan(to), {
        timeout: 3000,
      });
      return { from, to };
    };
    const waitForNoteStarts = (count: number) =>
      vi.waitFor(
        async () =>
          expect(await bridge.getChannels(['scripted-note-starts'])).toEqual({
            ok: true,
            values: [count],
          }),
        { timeout: 3000 },
      );

    try {
      await host.power();
      expect(shared.status()).toMatchObject({ liveOnly: false, transport: 'stopped' });
      const input = shared.performance!;
      const client = bridge.getClient();
      const owner = (await shared.observe())?.owner;
      expect(input.isRunning()).toBe(true);
      expect(owner).toBeDefined();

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
      // Allow the newly queued note to reach Csound before sampling the stopped transport.
      await captureWindow();
      const parked = await captureWindow();
      await waitForNoteStarts(0);

      const playing: Array<{ from: number; to: number }> = [];
      for (const count of [1, 2]) {
        expect(await shared.play()).toBe(true);
        await waitForNoteStarts(count);
        expect(shared.status().scoreParticipating).toBe(true);
        playing.push(await captureWindow());
        if (count === 2) {
          // Seeking before the prepared window refreshes readers, not the generated phrase.
          const onLoad = vi.spyOn(JavaScriptObject.prototype, 'processOnLoad');
          try {
            expect(
              await shared.command({ ...shared.status().fence!, type: 'seek', positionBeat: 0 }),
            ).toMatchObject({ ok: true });
            await waitForNoteStarts(3);
            playing.push(await captureWindow());
            expect(onLoad).not.toHaveBeenCalled();
          } finally {
            onLoad.mockRestore();
          }
        }
        expect(await shared.stop()).toBe(true);
        expect(shared.status().transport).toBe('stopped');
        expect(shared.performance).toBe(input);
        expect(bridge.getClient()).toBe(client);
        expect((await shared.observe())?.owner).toEqual(owner);
        expect(input.active).toBe(true);
      }
      expect(host.start).toHaveBeenCalledOnce();
      expect(data.saveToString()).toBe(original);
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
        ok: true,
      });
      const pcm = await readFile(master);
      expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
      expect(componentAmplitude(pcm, parked.from, parked.to, rate, 300)).toBeLessThan(0.0001);
      for (const { from, to } of playing)
        expect(componentAmplitude(pcm, from, to, rate, 300)).toBeCloseTo(0.125, 3);
      for (const { from, to } of [parked, ...playing])
        expect(componentAmplitude(pcm, from, to, rate, 200, 1)).toBeCloseTo(0.0625, 3);
    } finally {
      await host.dispose();
    }
  },
  20000,
);

for (const lifetime of ['renderOnPlay', 'alwaysOn'] as const) {
  for (const pitchEncoding of ['frequency', 'pch', 'midi'] as const) {
    it.skipIf(skipNative)(
      `auditions ${pitchEncoding} on a running Clip and Score in ${lifetime}`,
      async () => {
        const { data, expected, roll, settings, groupId, clipId, sceneId } =
          createProjectPerformanceFixture({
            kind: 'tuned-roll',
            pitchEncoding,
          });
        data.getClips().launchQuantization = 'None';
        const trackId = configureRollProbe(data, pitchEncoding);
        roll.setStartTime(TimePosition.beats(100));
        if (pitchEncoding === 'frequency') {
          // This note overlaps the grabbed note in time, with its own pitch,
          // start, duration, field value and template.
          const companion = new PianoNote(roll.getNotes()[0]);
          companion.start = 0.25;
          companion.duration = 0.625;
          companion.scaleDegree = 0;
          companion.getFields()[0]!.setValue(0.125);
          companion.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP> 13');
          roll.addNote(companion);
        }
        const clip = data.getClips().getCell(sceneId!, groupId!, trackId);
        if (clip?.kind !== 'clip' || !(clip.item instanceof Instance))
          throw new Error('Expected a Clip with an authored sequence');
        const clipSequence = clip.item.getSoundObject() as GenericScore;
        clipSequence.setScoreText('i1.125 0 2 415 0.09375');
        const target = createScoreDocumentSnapshot(data)
          .layerGroups.flatMap((group) => group.layers)
          .flatMap((layer) => layer.items)
          .find((item) => item.editorTarget?.editorObjectType === 'PianoRoll')!.editorTarget!;
        const master = join(directory, 'roll-master.bluemast');
        vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
        const host = performanceHost(directory, lifetime, data);
        const { shared } = host;
        try {
          await host.power();
          expect(await shared.play()).toBe(true);
          expect(
            await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              clipId: clipId!,
              sceneId: sceneId!,
            }),
          ).toEqual({ ok: true });
          await vi.waitFor(() =>
            expect(shared.status().tracks).toEqual(
              expect.arrayContaining([
                expect.objectContaining({ trackId, source: 'clip' }),
                expect.objectContaining({ trackId: 'performance-score-control', source: 'score' }),
              ]),
            ),
          );
          const input = shared.performance!;
          const original = data.saveToString();
          const originalCsd = data.toDiskCSD();
          const handler = new PianoRollAuditions(input);
          const auditionOwner = input.allocateOwner();
          const client = host.bridge.getClient()!;
          const send = vi.spyOn(client, 'projectInputBatch');
          const receipts: ProjectPerformanceReceipt[] = [];
          const read = client.readProjectInputReceipts.bind(client);
          vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
            const result = await read(...args);
            if (result.ok) receipts.push(...result.receipts);
            return result;
          });
          const rate = settings.sampleRate;
          const when = (token: bigint, disposition: ProjectPerformanceReceipt['disposition']) =>
            vi.waitFor(
              async () => {
                await input.poll();
                const mark = receipts.find(
                  (r) => r.token === token && r.disposition === disposition,
                );
                expect(mark).toBeDefined();
                return Number(mark!.frame);
              },
              { interval: 5 },
            );
          const advanceTo = (frame: number) =>
            vi.waitFor(
              async () => expect(Number((await shared.observe())?.frame)).toBeGreaterThan(frame),
              {
                interval: 5,
              },
            );
          const plays: {
            start: number;
            end: number;
            finish: number;
            frequency: number;
            amplitude: number;
          }[] = [];
          const base = {
            target,
            sessionId: input.getStatus().sessionId,
            documentRevision: 0,
            inputEpoch: String(input.cancellationEpoch),
            octave: 8,
            scaleDegree: 3,
          };
          const current = () => true;
          const issue = (request: PianoRollAuditionRequest) =>
            handler.handle(auditionOwner, request, current, () => {
              if (request.type === 'end') throw new Error('End must not regenerate the note');
              return resolveRollNotes(data, request, input.targets);
            });
          const expectAttack = async (
            request: PianoRollAuditionRequest,
            fields: readonly [number, number, number],
            frequency: number,
          ) => {
            const result = await issue(request);
            expect(result, result.message).toEqual({ ok: true });
            const row = send.mock.calls.at(-1)![0].rows[0]!;
            expect(row).toMatchObject({
              instrument: 2,
              onsetFrames: 0n,
              duration: -1,
              pfields: fields,
            });
            const start = await when(row.token, 'started');
            expect(await host.bridge.getChannels(rollProbeChannels)).toEqual({
              ok: true,
              values: [2, -1, ...fields],
            });
            // Wait for a known number of audio frames, including time for the
            // previous preview's release tail during a pitch replacement.
            await advanceTo(start + rate / 8);
            return { token: row.token, start, frequency, amplitude: (fields[1] * fields[2]) / 32 };
          };
          const expectRelease = async ({
            token,
            ...tone
          }: Awaited<ReturnType<typeof expectAttack>>) => {
            const end = await when(token, 'released');
            const finish = await when(token, 'finished');
            expect(finish - end).toBeGreaterThanOrEqual(
              Math.floor(rate / 16 / settings.ksmps) * settings.ksmps,
            );
            plays.push({ ...tone, end, finish });
          };
          const equalTempered = (note: number) => 440 * 2 ** ((note - 69) / 12);
          const frequency = { frequency: 300, pch: equalTempered(63), midi: equalTempered(99) }[
            pitchEncoding
          ];
          const nextFrequency = {
            frequency: 350,
            pch: equalTempered(64),
            midi: equalTempered(100),
          }[pitchEncoding];
          const nextPitch = { frequency: 350, pch: 8.4, midi: 100 }[pitchEncoding];
          for (const gestureId of ['header', 'draw', 'body']) {
            const request = {
              ...base,
              gestureId,
              noteIndex: gestureId === 'body' ? 0 : undefined,
              sequence: 1,
              type: 'begin',
            } as const;
            let held = await expectAttack(
              request,
              gestureId === 'body' ? expected.authoredRollFields : expected.defaultRollFields,
              frequency,
            );
            if (gestureId === 'body') {
              const next = await expectAttack(
                { ...request, type: 'replace', sequence: 2, scaleDegree: 4 },
                [nextPitch, 0.0625, 29],
                nextFrequency,
              );
              await expectRelease(held);
              expect(plays.at(-1)!.end).toBeLessThanOrEqual(next.start);
              held = next;
            }
            expect(await issue({ ...request, type: 'end', sequence: 3 })).toEqual({ ok: true });
            await expectRelease(held);
          }
          const chordWindows: {
            from: number;
            to: number;
            tones: readonly (readonly [frequency: number, amplitude: number])[];
          }[] = [];
          if (pitchEncoding === 'frequency') {
            // Keep an independent audition on the same instrument and from
            // the same sender while the dragged selection changes and ends.
            const independent = {
              ...base,
              gestureId: 'independent',
              scaleDegree: 2,
              sequence: 1,
              type: 'begin',
            } as const;
            const unaffected = await expectAttack(independent, [250, 1, 17], 250);
            const chord = {
              ...base,
              gestureId: 'selected-chord',
              noteIndex: 0,
              companionIndices: [1],
              sequence: 1,
              type: 'begin',
            } as const;
            const playChord = async (
              request: PianoRollAuditionRequest,
              pitches: readonly [grabbed: number, companion: number],
            ) => {
              const result = await issue(request);
              expect(result, result.message).toEqual({ ok: true });
              const rows = send.mock.calls.at(-1)![0].rows;
              const fields = [
                [pitches[0], 0.0625, 29],
                [pitches[1], 0.125, 13],
              ] as const;
              expect(rows).toMatchObject(
                fields.map((pfields) => ({
                  instrument: 2,
                  onsetFrames: 0n,
                  duration: -1,
                  pfields,
                })),
              );
              const tokens = rows.map((row) => row.token);
              expect(new Set(tokens).size).toBe(2);
              const starts = await Promise.all(tokens.map((token) => when(token, 'started')));
              expect(starts[0]).toBe(starts[1]);
              const start = starts[0]!;
              await advanceTo(start + rate / 8);
              chordWindows.push({
                from: start + (2 * rate) / 25,
                to: start + (3 * rate) / 25,
                tones: [
                  [250, unaffected.amplitude],
                  ...fields.map(
                    ([pitch, gain, template]) => [pitch, (gain * template) / 32] as const,
                  ),
                ],
              });
              return { tokens, start };
            };
            const first = await playChord(chord, [300, 200]);
            const moved = await playChord(
              { ...chord, type: 'replace', sequence: 2, scaleDegree: 4 },
              [350, 225],
            );
            const replaced = await Promise.all(
              first.tokens.map((token) => when(token, 'released')),
            );
            expect(replaced[0]).toBe(replaced[1]);
            expect(replaced[0]).toBeLessThanOrEqual(moved.start);
            await Promise.all(first.tokens.map((token) => when(token, 'finished')));
            expect(
              await issue({
                ...base,
                gestureId: chord.gestureId,
                noteIndex: chord.noteIndex,
                type: 'end',
                sequence: 3,
              }),
            ).toEqual({ ok: true });
            const ended = await Promise.all(moved.tokens.map((token) => when(token, 'released')));
            expect(ended[0]).toBe(ended[1]);
            const finished = Math.max(
              ...(await Promise.all(moved.tokens.map((token) => when(token, 'finished')))),
            );
            await advanceTo(finished + rate / 16);
            expect(
              receipts.some(
                (mark) => mark.token === unaffected.token && mark.disposition === 'released',
              ),
            ).toBe(false);
            chordWindows.push({
              from: finished + 2 * settings.ksmps,
              to: finished + 2 * settings.ksmps + rate / 25,
              tones: [[250, unaffected.amplitude]],
            });
            expect(await issue({ ...independent, type: 'end', sequence: 2 })).toEqual({ ok: true });
            await expectRelease(unaffected);
          }
          await vi.waitFor(() => expect(input.active).toBe(false));
          expect(send).toHaveBeenCalledTimes(pitchEncoding === 'frequency' ? 7 : 4);
          for (const disposition of ['started', 'released', 'finished'])
            expect(receipts.filter((r) => r.disposition === disposition)).toHaveLength(
              pitchEncoding === 'frequency' ? 9 : 4,
            );
          expect(shared.status().tracks).toEqual(
            expect.arrayContaining([
              expect.objectContaining({ trackId, source: 'clip' }),
              expect.objectContaining({ trackId: 'performance-score-control', source: 'score' }),
            ]),
          );
          expect(shared.status().scoreParticipating).toBe(true);
          expect(data.saveToString()).toEqual(original);
          expect(data.toDiskCSD()).toEqual(originalCsd);
          await advanceTo(plays.at(-1)!.finish + 2 * settings.ksmps);
          expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
            ok: true,
          });
          expect(host.start).toHaveBeenCalledOnce();
          const pcm = await readFile(master);
          expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
          expect(pcm.readUInt32LE(8)).toBe(rate);
          expect(pcm.readUInt32LE(12)).toBe(2);
          for (const { start, end, frequency, amplitude } of plays) {
            const steadyWindow = Math.ceil(rate / 25);
            assertRollTone(pcm, end - steadyWindow, end, rate, frequency, amplitude);
            expect(end - steadyWindow).toBeGreaterThan(start);
            // Distinguish the concurrent Score and Clip by their left-channel tones.
            for (const sequencedPitch of [220, 415])
              expect(
                componentAmplitude(pcm, end - steadyWindow, end, rate, sequencedPitch),
              ).toBeGreaterThan(0.03);
          }
          for (const { from, to, tones } of chordWindows) {
            // Each 40 ms window contains whole cycles of the selected
            // probe frequencies, so the two preview tones and independent
            // note can be measured separately without filtering.
            for (const frequency of [200, 225, 250, 300, 350]) {
              const amplitude = tones.find(([pitch]) => pitch === frequency)?.[1] ?? 0;
              expect(
                Math.abs(componentAmplitude(pcm, from, to, rate, frequency, 1) - amplitude),
              ).toBeLessThan(0.001);
            }
            for (const sequencedPitch of [220, 415]) {
              expect(componentAmplitude(pcm, from, to, rate, sequencedPitch)).toBeGreaterThan(0.03);
            }
          }
          const last = plays.at(-1)!;
          // Observe both the release tail and the silence after its exact voice ends.
          let tailPeak = 0;
          for (
            let frame = last.end + settings.ksmps;
            frame < last.end + 4 * settings.ksmps;
            frame++
          )
            tailPeak = Math.max(tailPeak, Math.abs(pcm.readDoubleLE(24 + frame * 16)));
          expect(tailPeak).toBeGreaterThan(last.amplitude / 2);
          for (
            let frame = last.finish + settings.ksmps;
            frame < last.finish + 2 * settings.ksmps;
            frame++
          )
            expect(pcm.readDoubleLE(24 + frame * 16)).toBe(0);
          const captureRoot = process.env.BLUE_SHARED_TEST_CAPTURE_ROOT;
          if (captureRoot) {
            await mkdir(captureRoot, { recursive: true });
            const evidence = await mkdtemp(join(captureRoot, 'roll-audition-'));
            const record = {
              lifetime,
              pitchEncoding,
              settings,
              plays,
              chordWindows,
              receipts,
              engine: process.env.BLUE_ENGINE_PATH,
              library: process.env.CSOUND_LIBRARY_PATH,
              plugins: process.env.OPCODE7DIR64,
            };
            await Promise.all([
              writeFile(join(evidence, 'master.bluemast'), pcm),
              writeFile(join(evidence, 'normal.csd'), originalCsd),
              writeFile(
                join(evidence, 'events.json'),
                JSON.stringify(
                  record,
                  (_, value) => (typeof value === 'bigint' ? String(value) : value),
                  2,
                ),
              ),
            ]);
          }
        } finally {
          await host.dispose();
        }
      },
      20000,
    );
  }
  it.skipIf(skipNative)(
    `keeps activation ownership through Apply, disable, mixer edits and Undo in ${lifetime}`,
    async () => {
      const { data, groupId, trackId } = createProjectPerformanceFixture({ kind: 'tuned-roll' });
      const trackGroup = data.getScore().find((group) => group instanceof TrackLayerGroup)!;
      const startupTrack = new GenericInstrument();
      startupTrack.setText('aTone oscili p5, p4\nblueMixerOut aTone, aTone');
      trackGroup[0]!.setInstrument(startupTrack);
      const host = performanceHost(directory, lifetime, data);
      const { project, shared } = host;
      const history = new ProjectHistory({
        session: project,
        publishUpdated: () => {},
        reconciliation: new ProjectRuntimeReconciliation({
          onRuntimeScoreCommit: () => {
            shared.onProjectEdit();
          },
          onLiveOrchestraCommit: (commit) => shared.onOrchestraCommit(commit),
        }),
      });
      const context = new MockHistoryContext('input-test');
      const commit = async (label: string, patch: ProjectDocumentPatch) =>
        expect(
          (
            await history.commit(
              context.nextCommitRequest(
                project.read().documentId!,
                project.read().revision,
                label,
                [patch],
              ),
            )
          ).status,
        ).toBe('committed');
      try {
        await host.power();
        const input = shared.performance!;
        const note = {
          liveObjectId: 'held',
          instrument: 2,
          startSeconds: 0,
          durationSeconds: -1,
          pfields: [220, 0.001],
        };
        expect(await input.submit([note], 2n)).toEqual({ ok: true });
        const status = () => shared.readLiveOrchestra()!;
        const row = () => status().owners.find((t) => t.publicId === '2')!;
        await commit('Edit Instrument', {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: '2',
            patch: { text: 'aTone oscili p5, p4 * 2\nblueMixerOut aTone, aTone' },
          },
        });
        expect(
          shared.applyLiveOrchestra({
            documentId: status().documentId,
            generation: status().generation,
            owner: row().owner,
            expectedVersion: row().authored.version,
            correlation: 'held-note',
          }),
        ).toMatchObject({ status: 'accepted' });
        await vi.waitFor(() => expect(row().state).toBe('current'), { timeout: 3000 });
        await commit('Mute return', {
          mixer: { type: 'updateChannel', channelId: 'Performance Return', patch: { muted: true } },
        });
        await commit('Disable Instrument', {
          orchestra: { type: 'updateAssignment', assignmentId: '2', enabled: false },
        });
        await vi.waitFor(() => expect(row().accepted).toBeNull(), { timeout: 3000 });
        expect(await input.submit([note], 3n)).toMatchObject({
          ok: false,
          message: expect.stringContaining('instrument 2, which is unavailable'),
        });
        await history.undo(
          context.nextUndoRequest(project.read().documentId!, project.read().revision),
        );
        await vi.waitFor(() => expect(row().state).toBe('current'), { timeout: 3000 });
        // Undo can restore the Orchestra row before its dependent Score
        // publication is acknowledged. Start the second owner after both.
        await shared.whenEditsSettled();
        expect(await input.submit([note], 3n)).toEqual({ ok: true });
        expect(await input.release(2n)).toEqual({ ok: true });
        expect(input.active).toBe(true);
        expect(await input.release(3n)).toEqual({ ok: true });
        await vi.waitFor(() => expect(input.active).toBe(false));
        const trackRow = () => status().owners.find(({ owner }) => owner.kind === 'track')!;
        const embedded = input.targets.find((t) => t.kind === 'track' && t.trackId === trackId)!;
        expect(embedded).toBeDefined();
        expect(trackRow().state).toBe('current');
        const currentData = () => project.read().data!;
        const auditionNote = () => {
          const target = createScoreDocumentSnapshot(currentData())
            .layerGroups.flatMap((group) => group.layers)
            .flatMap((layer) => layer.items)
            .find((item) => item.editorTarget?.editorObjectType === 'PianoRoll')!.editorTarget!;
          return resolveRollNotes(
            currentData(),
            {
              type: 'begin',
              gestureId: 'track-audition',
              sequence: 1,
              sessionId: input.getStatus().sessionId,
              inputEpoch: String(input.cancellationEpoch),
              documentRevision: project.read().revision,
              target,
              octave: 8,
              scaleDegree: 3,
            },
            input.targets,
          )[0]!;
        };
        expect(auditionNote().instrument).toBe(embedded.runtimeInstrumentId);
        const midi = new ProjectMidiInput(input);
        const press: BlueLiveNoteTriggerRequest = {
          type: 'noteOn',
          midiNote: 60,
          velocity: 100,
          channel: 0,
          source: 'hardware',
          pressId: 1,
          inputEpoch: String(input.cancellationEpoch),
          liveSessionId: input.getStatus().sessionId,
          target: { kind: 'track', trackId: trackId! },
        };
        const sender = input.allocateOwner();
        expect(await midi.trigger(currentData(), sender, press, () => true)).toEqual({ ok: true });
        await commit('Clear Track Instrument', {
          score: {
            type: 'clearTrackInstrument',
            track: {
              rootGroupId: groupId!,
              trackId: trackId!,
              projectSessionId: project.read().sessionId,
              projectRevision: project.read().revision,
            },
          },
        });
        await vi.waitFor(
          () => expect(shared.status().appliedTargets).not.toContainEqual(embedded),
          {
            timeout: 3000,
          },
        );
        const submit = vi.spyOn(input, 'submit');
        expect(
          await midi.trigger(currentData(), sender, { ...press, pressId: 2 }, () => true),
        ).toEqual({
          ok: false,
          message: 'Unresolved MIDI target',
        });
        expect(submit).not.toHaveBeenCalled();
        expect(auditionNote().instrument).toBe(2);
        expect(
          await midi.trigger(currentData(), sender, { ...press, type: 'noteOff' }, () => true),
        ).toEqual({ ok: true });
        await vi.waitFor(() => expect(input.active).toBe(false));
        await history.undo(
          context.nextUndoRequest(project.read().documentId!, project.read().revision),
        );
        await vi.waitFor(() => expect(trackRow().state).toBe('current'), { timeout: 3000 });
        expect(shared.status().appliedTargets).toContainEqual(embedded);
        expect(auditionNote().instrument).toBe(embedded.runtimeInstrumentId);
        expect(host.start).toHaveBeenCalledOnce();
      } finally {
        await host.dispose();
      }
    },
    30000,
  );
}
