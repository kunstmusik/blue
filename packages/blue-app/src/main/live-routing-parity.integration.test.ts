import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';
import {
  BlueData,
  Channel,
  Effect,
  GenericInstrument,
  GenericScore,
  Send,
  type Mixer,
  type PolyObject,
  TimeBehavior,
  TimeDuration,
  UDOStyle,
} from '@blue/data';
import {
  buildSharedPlaybackReference,
  decodeWavFile,
  type PerformedTimelineAction,
} from '@blue/data/test-support';
import { vi, it, expect } from 'vite-plus/test';
import { reconcileMixerWithArrangement } from '../shared/project-editor';
import type { MixerPatch } from '../shared/project-editor/contract';
import {
  assignScoreObjectId,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { session } from './live-routing-test-support';
import { updateProjectAudioLifetime } from './program-settings-store';

vi.mock('electron', () => ({ app: { getPath: () => tmpdir() }, BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

function testProject(rate: string) {
  const data = new BlueData();
  const props = data.getProjectProperties();
  props.sampleRate = props.diskSampleRate = rate;
  props.ksmps = props.diskKsmps = '64';
  props.channels = props.diskChannels = '2';
  props.zeroDbFS = props.diskZeroDbFS = '1';
  props.useZeroDbFS = props.diskUseZeroDbFS = true;
  for (const id of ['1', '2']) {
    const source = new GenericInstrument();
    source.setText('aSig oscili 0.05, p4\nblueMixerOut aSig, aSig * 0.5');
    data.getArrangement().addInstrumentWithId(source, id);
  }
  data.getMixer().setEnabled(true);
  data.getMixer().setPanningEnabled(false);
  reconcileMixerWithArrangement(data);

  data.getMixer().getChannels()[0]!.setLevel(-6);
  const notes = new GenericScore();
  notes.setTimeBehavior(TimeBehavior.NONE);
  notes.setScoreText('i1 0 4 220\ni2 0 4 330');
  notes.setSubjectiveDuration(TimeDuration.beats(4));
  (data.getScore()[0] as PolyObject)[0]!.push(notes);
  data.setRenderEndTime(10);
  return data;
}

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'nulls the entire Room performance against one independently generated stock disk CSD',
  async () => {
    const data = testProject('48000');
    // A nearly full width still mixes a small amount of each asymmetric input
    // into the opposite lane. Rounding this to unity breaks the null test.
    data.getMixer().setPanningEnabled(true);
    data.getMixer().getMaster().setStereoPanMode('stereoPan');
    data.getMixer().getMaster().setPanWidth(0.9999);
    const {
      shared,
      bridge,
      project,
      history,
      ctx,
      request,
      master,
      dir,
      dispose,
      diagnostics,
      mixerIssue,
    } = await session(data, '2', { capture: true });
    const original = data.deepCopy('history');
    const snapshots: Mixer[] = [];
    const log = join(dir, 'edits.jsonl');
    vi.stubEnv('BLUE_LIVE_MIXER_EDITS_PATH', log);
    const mixer = () => project.read().data!.getMixer();
    const records = async () =>
      !existsSync(log)
        ? []
        : (await readFile(log, 'utf8'))
            .split('\n')
            .filter(Boolean)
            .map((s) => JSON.parse(s));
    const commit = async (patch: MixerPatch) => {
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Edit Mixer', [{ mixer: patch }]),
          )
        ).status,
      ).toBe('committed');
      await confirm();
    };
    const confirm = async () => {
      snapshots.push(mixer().deepCopy('history') as Mixer);
      await vi.waitFor(
        async () =>
          expect(
            (await records()).filter((r) => r.outcome === 'applied'),
            mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
          ).toHaveLength(snapshots.length),
        { timeout: 4000, interval: 10 },
      );
    };
    try {
      updateProjectAudioLifetime('renderOnPlay');
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      expect(bridge.getClient()!.supportsLiveMixerRouting()).toBe(true);
      const first = (await shared.observe())!;
      const origin = first.records.find(
        ({ result }) => result.kind === 'play' && result.code === 'applied',
      )!.result.effective!.frame;
      await commit({ type: 'addSubChannel', name: 'Room' });
      const channelId = getMixerChannelSnapshotId(mixer().getSubChannels()[0]!);
      const effect = new Effect();
      effect.setName('Wet Room');
      effect.setStyle(UDOStyle.CLASSIC);
      effect.setCode(
        'aWet1 delay ain1, 0.125\naWet2 delay ain2, 0.125\naout1 = ain1 * 0.125 + aWet1\naout2 = ain2 * 0.125 + aWet2',
      );
      await commit({
        type: 'addEffectFromLibrary',
        channelId,
        chain: 'pre',
        libraryEffectId: '__new__',
        effectXml: effect.saveAsXML().toXml(),
      });
      for (const id of ['1', '2'])
        await commit({ type: 'addSend', channelId: id, chain: 'post', sendChannel: 'Room' });
      const id = getMixerEntrySnapshotId(mixer().getChannels()[1]!.getPostEffects()[0]!);
      await commit({
        type: 'updateSend',
        channelId: '2',
        chain: 'post',
        entryId: id,
        patch: { level: 0.25 },
      });
      const drumSend = getMixerEntrySnapshotId(mixer().getChannels()[0]!.getPostEffects()[0]!);
      for (const patch of [{ level: 0 }, { level: 0.5 }, { enabled: false }, { enabled: true }]) {
        await commit({
          type: 'updateSend',
          channelId: '1',
          chain: 'post',
          entryId: drumSend,
          patch,
        });
      }
      const disabledSend = snapshots.length - 2;
      const removedSend = snapshots.length;
      await commit({ type: 'removeChainEntry', channelId: '2', chain: 'post', entryId: id });
      const effectId = getMixerEntrySnapshotId(mixer().getSubChannels()[0]!.getPreEffects()[0]!);
      for (const enabled of [false, true]) {
        await commit({
          type: 'updateEffect',
          channelId,
          chain: 'pre',
          entryId: effectId,
          patch: { enabled },
        });
      }
      const bypassEnd = snapshots.length;
      await commit({ type: 'removeSubChannel', channelId });
      expect(mixer().getSubChannels()).toHaveLength(0);
      expect((await history.undo(ctx.nextUndoRequest(...request()))).status).toBe('committed');
      await confirm();
      expect(mixer().getSubChannels()).toHaveLength(1);
      const endFrame = 48000 * 5;
      await vi.waitFor(async () => expect((await shared.observe())!.beat).toBeGreaterThan(5), {
        timeout: 10000,
      });
      await bridge.stopEngine(false);
      const bytes = await readFile(master);
      expect(bytes.subarray(0, 8).toString()).toBe('BLUEMAST');
      const length = (Number(origin) + endFrame) * 2;
      expect(bytes.length).toBeGreaterThanOrEqual(16 + length * 8);
      const native = Float64Array.from({ length }, (_, i) => bytes.readDoubleLE(16 + i * 8));
      const actions = (await records())
        .filter((r) => r.outcome === 'applied')
        .map((r, i) => ({
          kind: 'mixer' as const,
          frame: Number(BigInt(r.sampleFrame) - origin),
          order: r.order,
          mixer: snapshots[i]!,
        }));
      expect(actions.at(-1)!.frame).toBeLessThan(4 * 48000);
      const render = async (actions: PerformedTimelineAction[], name: string) => {
        const reference = buildSharedPlaybackReference(
          original,
          { initialBeat: 0, scoreParticipating: true, endFrame, actions },
          undefined,
          Number(origin),
        );
        // Deliberately reset the disk processor when re-enabling the insert to prove history matters.
        const disk =
          name === 'lost-state'
            ? reference.csdText.replace(
                'if kRefReady0 == 0 then',
                `if kRefReady0 == 0 || kRefFrame == ${Number(origin) + actions[bypassEnd - 1]!.frame} then`,
              )
            : reference.csdText;
        await writeFile(join(dir, name + '.csd'), disk);
        await promisify(execFile)(
          'csound',
          ['-d', '-m0', '--format=wav:double', '-o', name + '.wav', name + '.csd'],
          { cwd: dir, env: { ...process.env, CSOUND7RC: '' } },
        );
        const wav = decodeWavFile(join(dir, name + '.wav'));
        expect(wav.samples.length).toBeGreaterThanOrEqual(length);
        return native.findIndex((v, i) => v !== wav.samples[i]);
      };
      expect(await render(actions, 'performed'), 'first unequal interleaved sample').toBe(-1);
      expect(
        native.slice((Number(origin) + 4 * 48000) * 2).some((v) => v !== 0),
        'wet tail after dry sources stop',
      ).toBe(true);
      expect(native.slice(-128).every((v) => v === 0)).toBe(true);
      // A no-op bypass must fail even when wet/dry levels are close.
      const firstBypass = (Number(origin) + actions[bypassEnd - 2]!.frame) * 2;
      const removal = (Number(origin) + actions[bypassEnd]!.frame) * 2;
      for (const index of [disabledSend, removedSend, bypassEnd]) {
        const boundary = (Number(origin) + actions[index]!.frame) * 2;
        for (const lane of [0, 1]) {
          expect(native[boundary + lane]).toBeCloseTo(native[boundary - 2 + lane]!, 14);
        }
      }
      expect(await render(actions.slice(0, bypassEnd), 'ignored-removal')).toBeGreaterThanOrEqual(
        removal,
      );
      expect(
        await render(
          [...actions.slice(0, bypassEnd - 2), ...actions.slice(bypassEnd)],
          'ignored-bypass',
        ),
      ).toBeGreaterThanOrEqual(firstBypass);
      const late = actions.map((a, i) => (i === 2 ? { ...a, frame: a.frame + 64 } : a));
      const firstWet = (Number(origin) + actions[2]!.frame) * 2;
      const difference = await render(late, 'late');
      expect(difference).toBeGreaterThanOrEqual(firstWet);
      expect(difference).toBeLessThan(firstWet + 128);
      // Independently change authored decisions. The normal engine path never reads these copies.
      const mutate = (change: (mix: Mixer) => void) =>
        actions.map((a, i) => {
          const mix = a.mixer.deepCopy('history') as Mixer;
          if (i >= 2) change(mix);
          return { ...a, mixer: mix };
        });
      const dry = mutate((mix) =>
        (mix.getChannels()[0]!.getPostEffects()[0] as Send).setSendChannel('Master'),
      );
      expect(
        await render([...actions.slice(0, 2), dry[2]!, ...actions.slice(3)], 'temporary-master'),
      ).toBeGreaterThanOrEqual(firstWet);
      const pre = mutate((mix) => {
        const source = mix.getChannels()[0]!;
        source.getPreEffects().push(source.getPostEffects().pop()!);
      });
      expect(await render(pre, 'wrong-tap')).toBeGreaterThanOrEqual(firstWet);
      expect(await render(actions, 'lost-state')).toBeGreaterThanOrEqual(firstWet);
    } finally {
      await dispose();
    }
  },
  30000,
);

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'attenuates the dry mix and both FX1 Post Sends after inserting and bypassing effects at 44.1 kHz',
  async () => {
    const data = testProject('44100');
    data.setRenderEndTime(2);
    data.setLoopRendering(true);
    const selectionId = assignScoreObjectId((data.getScore()[0] as PolyObject)[0]![0]!);
    const bus = new Channel();
    bus.setName('FX1');
    bus.setOutChannel('Master');
    const wet = new Effect();
    wet.setCode('aout1 = ain1 * 0.25\naout2 = ain2 * 0.25');
    wet.setStyle(UDOStyle.CLASSIC);
    bus.getPreEffects().push(wet);
    data.getMixer().getSubChannels().push(bus);
    for (const strip of data.getMixer().getChannels()) {
      const send = new Send();
      send.setSendChannel('FX1');
      send.setLevel(0.5);
      strip.getPostEffects().push(send);
    }
    const channelId = getMixerChannelSnapshotId(bus);
    const entryId = getMixerEntrySnapshotId(wet);
    const {
      shared,
      bridge,
      master,
      ctx,
      request,
      history,
      dispose,
      reconciliation,
      diagnostics,
      mixerIssue,
    } = await session(data, '2', { capture: true, bindControls: true });
    const commit = async (patch: MixerPatch) =>
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Edit Mixer', [{ mixer: patch }]),
          )
        ).status,
      ).toBe('committed');
    const status = async () => {
      const reply = await bridge.getClient()!.getMixerRoutingStatus();
      if (!reply.ok) throw Error(reply.message);
      return reply.status;
    };
    const waitForRevision = (revision: bigint) =>
      vi.waitFor(
        async () =>
          expect(
            (await status()).audibleRevision,
            mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
          ).toBe(revision),
        { interval: 5, timeout: 4000 },
      );
    const window = async () => {
      const start = Number((await status()).frame!) + 2048;
      await vi.waitFor(
        async () => expect(Number((await status()).frame!)).toBeGreaterThan(start + 4096),
        { interval: 20, timeout: 2000 },
      );
      return start;
    };
    const preview = async (ownerKey: string, value: number) =>
      expect(
        await reconciliation.previewChannelValue({ ownerKey, parameterId: 'level', value }),
      ).toMatchObject({ status: 'applied' });
    try {
      updateProjectAudioLifetime('alwaysOn');
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const insert = new Effect();
      insert.setName('FX1 delay');
      insert.setStyle(UDOStyle.CLASSIC);
      insert.setCode('aout1 delay ain1, .005\naout2 delay ain2, .005');
      await commit({
        type: 'addEffectFromLibrary',
        channelId,
        chain: 'pre',
        libraryEffectId: '__new__',
        effectXml: insert.saveAsXML().toXml(),
      });
      await waitForRevision(1n);
      await commit({
        type: 'updateEffect',
        channelId,
        chain: 'pre',
        entryId,
        patch: { enabled: false },
      });
      await waitForRevision(2n);
      // Remove and restore a return that existed at startup, including a
      // bypassed startup insert and the delay added during this session.
      await commit({ type: 'removeSubChannel', channelId });
      await waitForRevision(3n);
      expect((await history.undo(ctx.nextUndoRequest(...request()))).status).toBe('committed');
      await waitForRevision(4n);
      await commit({
        type: 'updateEffect',
        channelId,
        chain: 'pre',
        entryId,
        patch: { enabled: true },
      });
      await waitForRevision(5n);
      const loud = await window();
      await preview('1', -96);
      await preview('2', -96);
      const previewed = await window();
      for (const id of ['1', '2'])
        await commit({ type: 'updateChannel', channelId: id, patch: { level: -96 } });
      const quiet = await window();
      const before = (await shared.observe())!;
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Edit Score notes', [
            {
              score: {
                type: 'updateTypeSpecificEditor',
                target: {
                  selectionId,
                  selectedObjectType: 'GenericScore',
                  editorObjectType: 'GenericScore',
                  ownerKind: 'timeline',
                  displayContext: 'timeline',
                  supportsTimeBehavior: true,
                  supportsRepeatPoint: true,
                  supportsNoteProcessorChain: true,
                  location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
                },
                patch: { text: 'i1 0 4 440\ni2 0 4 550' },
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await vi.waitFor(
        async () => {
          const observed = (await shared.observe())!;
          expect(observed.runToken).toBe(before.runToken);
          expect(observed.appliedRevision).toBeGreaterThan(before.appliedRevision);
          expect(observed.pass).toBeGreaterThan(before.pass);
        },
        { timeout: 4500 },
      );
      const wrapped = await window();
      await commit({ type: 'updateChannel', channelId: '2', patch: { level: 0 } });
      const restored = await window();
      await preview('master', -96);
      const silent = await window();
      await bridge.stopEngine(false);
      const bytes = await readFile(master);
      const peak = (start: number) => {
        let max = 0;
        for (let i = start * 2; i < (start + 4096) * 2; i++)
          max = Math.max(max, Math.abs(bytes.readDoubleLE(16 + i * 8)));
        return max;
      };
      expect(peak(loud)).toBeGreaterThan(0.01);
      expect(peak(previewed)).toBeLessThan(0.00001);
      expect(peak(quiet)).toBeLessThan(0.00001);
      expect(peak(wrapped)).toBeLessThan(0.00001);
      expect(peak(restored)).toBeGreaterThan(0.01);
      expect(peak(silent)).toBeLessThan(0.00001);
    } finally {
      await dispose();
    }
  },
  20000,
);

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'keeps startup mixer automation current through Score edits, Undo and Redo in one disk render',
  async () => {
    const data = testProject('48000');
    const level = data.getMixer().getMaster().getLevelParameter();
    level.setAutomationEnabled(true);
    level.setPoints([
      { time: 0, value: -12 },
      { time: 12, value: -12 },
    ]);
    const parameterId = level.getUniqueId();
    const { shared, bridge, project, history, ctx, request, master, dir, dispose, diagnostics } =
      await session(data, '2', { capture: true, bindControls: true });
    try {
      updateProjectAudioLifetime('renderOnPlay');
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const started = (await shared.observe())!;
      const origin = started.records.find(
        ({ result }) => result.kind === 'play' && result.code === 'applied',
      )!.result.effective!.frame;
      const original = project.read().data!.historyCopy();
      const actions: PerformedTimelineAction[] = [];
      const revisions = new Map<bigint, BlueData>();
      let expectedRevision = started.appliedRevision;
      const record = async () => {
        await shared.whenEditsSettled();
        const current = (await shared.observe())!;
        expect(current.appliedRevision, shared.status().reason).toBeGreaterThan(expectedRevision);
        expectedRevision = current.appliedRevision;
        const publication = current.records.find(
          ({ result }) =>
            result.kind === 'publish' &&
            result.code === 'applied' &&
            result.revision === expectedRevision,
        )!.result;
        revisions.set(expectedRevision, project.read().data!.historyCopy());
        actions.push({
          kind: 'revision',
          revision: expectedRevision,
          frame: Number(publication.effective!.frame - origin),
          order: publication.effective!.order,
        });
        await vi.waitFor(async () =>
          expect((await shared.observe())!.frame).toBeGreaterThan(
            publication.effective!.frame + 8000n,
          ),
        );
      };
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Change Master Automation', [
            {
              score: {
                type: 'setAutomationPoints',
                parameterId,
                points: [
                  { time: 0, value: -12 },
                  { time: 0.0001, value: -3 },
                  { time: 12, value: -3 },
                ],
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await record();
      expect(await history.undo(ctx.nextUndoRequest(...request()))).toMatchObject({
        status: 'committed',
      });
      await record();
      expect(await history.redo(ctx.nextRedoRequest(...request()))).toMatchObject({
        status: 'committed',
      });
      await record();
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Extend Score and Mixer Tail', [
            {
              transport: { renderEndTime: 11 },
              mixer: { type: 'updateExtraRenderTime', value: 2 },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await record();
      expect(shared.playbackProject(project.read().data!).getMixer().getExtraRenderTime()).toBe(2);
      const endFrame = 4 * 48000;
      expect(actions.at(-1)!.frame).toBeLessThan(endFrame);
      await vi.waitFor(
        async () =>
          expect((await shared.observe())!.frame).toBeGreaterThan(origin + BigInt(endFrame)),
        { timeout: 5000 },
      );
      await bridge.stopEngine(false);
      const bytes = await readFile(master);
      const length = (Number(origin) + endFrame) * 2;
      expect(bytes.length).toBeGreaterThanOrEqual(16 + length * 8);
      const reference = buildSharedPlaybackReference(
        original,
        { initialBeat: 0, scoreParticipating: true, endFrame, actions, revisions },
        undefined,
        Number(origin),
      );
      await writeFile(join(dir, 'automation.csd'), reference.csdText);
      await promisify(execFile)(
        'csound',
        ['-d', '-m0', '--format=wav:double', '-o', 'automation.wav', 'automation.csd'],
        { cwd: dir, env: { ...process.env, CSOUND7RC: '' } },
      );
      const expected = decodeWavFile(join(dir, 'automation.wav')).samples;
      const native = Float64Array.from({ length }, (_, index) =>
        bytes.readDoubleLE(16 + index * 8),
      );
      expect(
        native.findIndex((sample, index) => sample !== expected[index]),
        'first unequal interleaved sample',
      ).toBe(-1);
    } finally {
      await dispose();
    }
  },
  20000,
);
