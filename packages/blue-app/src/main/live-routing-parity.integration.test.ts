import { existsSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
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
  type PerformedTimelineAction,
} from '@blue/data/test-support';
import { vi, it, expect } from 'vite-plus/test';
import { assertExactRenderAudio } from '../../../blue-data/src/test-support/csd-render-fixtures';
import { createSharedPlaybackProject } from '../../../blue-data/src/test-support/shared-playback-project';
import { reconcileMixerWithArrangement } from '../shared/project-editor';
import type { MixerPatch } from '../shared/project-editor/contract';
import {
  assignScoreObjectId,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { renderStock, session } from './live-routing-test-support';
import { updateProjectAudioLifetime } from './program-settings-store';

vi.mock('electron', () => ({ app: { getPath: () => tmpdir() }, BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

async function readMaster(file: string, sampleRate: number, channels: number) {
  const bytes = await readFile(file);
  expect(bytes.subarray(0, 8).toString()).toBe('BLUEMAST');
  expect(bytes.readUInt32LE(8)).toBe(sampleRate);
  expect(bytes.readUInt32LE(12)).toBe(channels);
  expect((bytes.length - 16) % (channels * 8)).toBe(0);
  return {
    sampleRate,
    channels,
    samples: Float64Array.from({ length: (bytes.length - 16) / 8 }, (_, i) =>
      bytes.readDoubleLE(16 + i * 8),
    ),
  };
}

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

function appendReturn(data: BlueData, name: string, destination = 'Master') {
  const channel = new Channel();
  channel.setName(name);
  channel.setOutChannel(destination);
  data.getMixer().getSubChannels().push(channel);
  return channel;
}

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'nulls the entire Room performance against one independently generated stock disk CSD',
  async () => {
    const rate = 48_000;
    const endFrame = rate * 6;
    const data = testProject(String(rate));
    data.setRenderEndTime(6);
    for (const id of ['1', '2']) {
      const voice = data.getArrangement().getInstrumentById(id) as GenericInstrument;
      voice.setText(
        'xtratim 0.25\naEnv linsegr 1, 0.25, 0\naSig oscili 0.05, p4\nblueMixerOut aSig * aEnv, aSig * aEnv * 0.5',
      );
    }
    // A nearly full width still mixes a small amount of each asymmetric input
    // into the opposite lane. Rounding this to unity breaks the null test.
    data.getMixer().setPanningEnabled(true);
    data.getMixer().getChannels()[0]!.setPan(0.2);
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
    const returnNames = () => Array.from(mixer().getSubChannels(), (strip) => strip.getName());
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
      // Close the feedback loop below a fixed threshold so the complete
      // release reaches an exact silent suffix.
      effect.setCode(
        [1, 2]
          .flatMap((lane) => [
            `aDelay${lane} delayr 0.126`,
            `aWet${lane} deltap 0.125`,
            `aFeedback${lane} limit (abs(aWet${lane}) - 0.0000001) * 10000000, 0, 1`,
            `delayw ain${lane} + aWet${lane} * aFeedback${lane} * 0.125`,
            `aout${lane} = ain${lane} * 0.125 + aWet${lane}`,
          ])
          .join('\n'),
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
      const hallId = 'downstream-hall';
      await commit({ type: 'addSubChannel', name: 'Hall', channelId: hallId });
      const downstream = new Effect();
      downstream.setName('Hall stereo delay');
      downstream.setStyle(UDOStyle.CLASSIC);
      downstream.setCode('aout1 delay ain1, 0.019\naout2 delay ain2, 0.023');
      await commit({
        type: 'addEffectFromLibrary',
        channelId: hallId,
        chain: 'post',
        libraryEffectId: '__new__',
        effectXml: downstream.saveAsXML().toXml(),
      });
      await commit({ type: 'updateChannel', channelId, patch: { outChannel: 'Hall' } });
      await commit({ type: 'updateChannel', channelId: '1', patch: { outChannel: 'Hall' } });
      const attenuation = new Effect();
      attenuation.setName('Tap position probe');
      attenuation.setStyle(UDOStyle.CLASSIC);
      attenuation.setCode('aout1 = ain1 * 0.25\naout2 = ain2 * 0.375');
      await commit({
        type: 'addEffectFromLibrary',
        channelId: '1',
        chain: 'pre',
        libraryEffectId: '__new__',
        effectXml: attenuation.saveAsXML().toXml(),
      });
      await commit({
        type: 'moveChainEntryAcrossChains',
        fromChannelId: '1',
        fromChain: 'post',
        toChannelId: '1',
        toChain: 'pre',
        entryId: drumSend,
        index: 0,
      });
      const parallelTap = snapshots.length;
      await commit({
        type: 'addSend',
        channelId: '1',
        chain: 'post',
        sendChannel: 'Hall',
        level: 0.375,
      });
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
      expect(returnNames()).toEqual(['Hall']);
      expect((await history.undo(ctx.nextUndoRequest(...request()))).status).toBe('committed');
      await confirm();
      expect(returnNames()).toEqual(['Room', 'Hall']);
      expect((await history.redo(ctx.nextRedoRequest(...request()))).status).toBe('committed');
      await confirm();
      expect((await history.undo(ctx.nextUndoRequest(...request()))).status).toBe('committed');
      await confirm();
      await vi.waitFor(
        async () =>
          expect((await shared.observe())!.frame).toBeGreaterThan(origin + BigInt(rate * 4)),
        { timeout: 6000 },
      );
      const duringRelease = snapshots.length;
      await commit({
        type: 'updateSend',
        channelId: '1',
        chain: 'pre',
        entryId: drumSend,
        patch: { sendChannel: 'Hall' },
      });
      await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), {
        timeout: 10000,
      });
      await vi.waitFor(() => expect(existsSync(master)).toBe(true), { timeout: 4000 });
      await bridge.stopEngine(false);
      const captured = await readMaster(master, rate, 2);
      const native = captured.samples;
      expect(native.length / 2).toBe(Number(origin) + endFrame + 64);
      const actions = (await records())
        .filter((r) => r.outcome === 'applied')
        .map((r, i) => ({
          kind: 'mixer' as const,
          frame: Number(BigInt(r.sampleFrame) - origin),
          order: r.order,
          mixer: snapshots[i]!,
        }));
      expect(actions[duringRelease]!.frame).toBeGreaterThan(4 * rate);
      expect(actions[duringRelease]!.frame).toBeLessThan(4.25 * rate);
      expect(new Set(actions.map(({ frame, order }) => `${frame}:${order}`)).size).toBe(
        snapshots.length,
      );
      const render = async (actions: PerformedTimelineAction[], name: string) => {
        const reference = buildSharedPlaybackReference(
          original,
          { initialBeat: 0, scoreParticipating: true, endFrame, actions },
          undefined,
          Number(origin),
        );
        const disk = reference.csdText;
        const applyMutation = () => {
          if (name === 'lost-state') {
            return disk.replace(
              'if kRefReady0 == 0 then',
              `if kRefReady0 == 0 || kRefFrame == ${Number(origin) + actions[bypassEnd - 1]!.frame} then`,
            );
          }
          if (name === 'wrong-fade') {
            // Double the decay rate without changing the divisor. Csound can
            // multiply by its reciprocal, so changing 479 to 959 can introduce
            // a rounding difference even at unity on the first sample.
            return disk.replace(
              'iBlueRampLast - kBlueRampAge - aBlueRampIndex',
              'iBlueRampLast - 2 * (kBlueRampAge + aBlueRampIndex)',
            );
          }
          if (name === 'wrong-restore') {
            const firstUndo = Number(origin) + actions[bypassEnd + 1]!.frame;
            const fadeIn = `aRefGain BlueReferenceFadeIn kRefFrame + aRefSample, ${firstUndo}, `;
            return disk.replaceAll(`${fadeIn}0`, `${fadeIn}1`);
          }
          return disk;
        };
        const wav = await renderStock(dir, name, applyMutation());
        if (name === 'performed') assertExactRenderAudio(captured, wav);
        expect(wav.samples.length).toBe(native.length);
        return native.findIndex((v, i) => v !== wav.samples[i]);
      };
      expect(await render(actions, 'performed'), 'first unequal interleaved sample').toBe(-1);
      expect(
        native.slice((Number(origin) + 4.25 * rate + 64) * 2).some((v) => v !== 0),
        'wet tail after dry sources stop',
      ).toBe(true);
      expect(native.slice(-Math.floor(rate / 4) * 2).every((v) => v === 0)).toBe(true);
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
      const mutate = (change: (mix: Mixer) => void, first = 2) =>
        actions.map((a, i) => {
          const mix = a.mixer.deepCopy('history') as Mixer;
          if (i === first) change(mix);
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
      const firstDisable = (Number(origin) + actions[disabledSend]!.frame) * 2;
      expect(await render(actions, 'wrong-fade')).toBe(firstDisable + 2);
      const firstRestore = (Number(origin) + actions[bypassEnd + 1]!.frame) * 2;
      expect(await render(actions, 'wrong-restore')).toBeGreaterThanOrEqual(firstRestore);
      const doubled = mutate((mix) => {
        const copy = new Send();
        copy.setSendChannel('Hall');
        copy.setLevel(0.375);
        mix.getChannels()[0]!.getPostEffects().push(copy);
      }, parallelTap);
      expect(await render(doubled, 'doubled-parallel-tap')).toBeGreaterThanOrEqual(
        (Number(origin) + actions[parallelTap]!.frame) * 2,
      );
      const staleTarget = mutate((mix) => {
        const send = mix.getChannels()[0]!.getPreEffects()[0] as Send;
        send.setSendChannel('Room');
      }, duringRelease);
      expect(await render(staleTarget, 'stale-release-target')).toBeGreaterThanOrEqual(
        (Number(origin) + actions[duringRelease]!.frame) * 2,
      );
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
  'preserves named ingress and cancellation-sensitive tie order through a cold nested return',
  async () => {
    const rate = 44_100;
    const quantum = 64;
    const endFrame = quantum * 3450;
    const data = testProject(String(rate));
    data.setRenderEndTime(endFrame / rate);
    const mix = data.getMixer();
    appendReturn(data, 'Join');
    appendReturn(data, 'Small', 'Join');
    appendReturn(data, 'Negative', 'Join');
    const one = data.getArrangement().getInstrumentById('1') as GenericInstrument;
    const two = data.getArrangement().getInstrumentById('2') as GenericInstrument;
    one.setText(
      'aNamed = 0.5\naSmall = 2 ^ -54\nblueMixerOut "Join", aNamed, aNamed\nblueMixerOut aSmall, aSmall',
    );
    two.setText('aNegative = -0.5\nblueMixerOut aNegative, aNegative');
    mix.getChannels()[0]!.setLevel(0);
    mix.getChannels()[0]!.setOutChannel('Small');
    mix.getChannels()[1]!.setOutChannel('Negative');

    const {
      bridge,
      ctx,
      diagnostics,
      dir,
      dispose,
      history,
      master,
      mixerIssue,
      project,
      request,
      shared,
    } = await session(data, '1', { capture: true });
    const original = project.read().data!.historyCopy();
    const actions: Array<Extract<PerformedTimelineAction, { kind: 'mixer' }>> = [];
    try {
      updateProjectAudioLifetime('renderOnPlay');
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const origin = (await shared.observe())!.records.find(
        ({ result }) => result.kind === 'play' && result.code === 'applied',
      )!.result.effective!.frame;
      const client = bridge.getClient()!;
      expect(client.supportsLiveMixerRouting()).toBe(true);
      const commit = async (patch: MixerPatch) => {
        expect(
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Edit Mixer', [{ mixer: patch }]),
          ),
        ).toMatchObject({ status: 'committed' });
        const receipt = await vi.waitFor(
          async () => {
            const reply = await client.getMixerRoutingStatus();
            if (!reply.ok) throw Error(reply.message);
            expect(
              reply.status.audibleRevision,
              mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
            ).toBe(BigInt(actions.length + 1));
            expect(reply.status.snapshot?.lastApplied).toBeDefined();
            return reply.status.snapshot!.lastApplied!;
          },
          { timeout: 4000, interval: 10 },
        );
        actions.push({
          kind: 'mixer',
          frame: Number(receipt.sampleFrame - origin),
          order: receipt.order,
          mixer: project.read().data!.getMixer().deepCopy('history') as Mixer,
        });
      };
      const chamberId = 'nested-chamber';
      await commit({ type: 'addSubChannel', name: 'Chamber', channelId: chamberId });
      const effect = new Effect();
      effect.setName('Cold stereo echo');
      effect.setStyle(UDOStyle.CLASSIC);
      effect.setCode('aout1 delay ain1, 0.010\naout2 delay ain2, 0.020');
      await commit({
        type: 'addEffectFromLibrary',
        channelId: chamberId,
        chain: 'pre',
        libraryEffectId: '__new__',
        effectXml: effect.saveAsXML().toXml(),
      });
      const joinId = getMixerChannelSnapshotId(
        project.read().data!.getMixer().getSubChannels()[0]!,
      );
      await commit({ type: 'updateChannel', channelId: joinId, patch: { outChannel: 'Chamber' } });
      await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), { timeout: 10000 });
      await vi.waitFor(() => expect(existsSync(master)).toBe(true), { timeout: 4000 });
      await bridge.stopEngine(false);
      const captured = await readMaster(master, rate, 2);
      expect(captured.samples.length / 2).toBe(Number(origin) + endFrame + quantum);
      expect(captured.samples[(Number(origin) + actions[0]!.frame) * 2]).toBe(2 ** -54);
      expect(captured.samples.slice(-rate).every((v) => v === 0)).toBe(true);

      const render = async (name: string, history: typeof actions, startup = original) =>
        renderStock(
          dir,
          name,
          buildSharedPlaybackReference(
            startup,
            { initialBeat: 0, scoreParticipating: true, endFrame, actions: history },
            undefined,
            Number(origin),
          ).csdText,
        );
      assertExactRenderAudio(captured, await render('nested', actions));

      const wrongOrder = (mixer: Mixer) => {
        const copy = mixer.deepCopy('history') as Mixer;
        const returns = copy.getSubChannels();
        [returns[1], returns[2]] = [returns[2]!, returns[1]!];
        return copy;
      };
      const changedTie = actions.map((action, index) =>
        index === actions.length - 1 ? { ...action, mixer: wrongOrder(action.mixer) } : action,
      );
      const delayedRoute = actions.map((action, index) =>
        index === actions.length - 1 ? { ...action, frame: action.frame + quantum } : action,
      );
      for (const [name, mutations] of [
        ['changed-return-order', changedTie],
        ['one-block-delay', delayedRoute],
      ] as const) {
        const wrong = await render(name, mutations);
        expect(() => assertExactRenderAudio(captured, wrong)).toThrow(/frame \d+, channel [01]/);
      }
      const direct = await renderStock(dir, 'original-disk', original.toDiskCSD());
      expect(direct.samples.some((v) => v === 2 ** -54)).toBe(true);
      expect(direct.samples.every((v) => v === 0 || v === 2 ** -54)).toBe(true);
    } finally {
      await dispose();
    }
  },
  20000,
);

const routingProfiles = ([44_100, 48_000] as const).flatMap((rate) =>
  (['renderOnPlay', 'alwaysOn'] as const).flatMap((lifetime) =>
    (['Score', 'Clips', 'Score and Clips'] as const).map((profile) => ({
      rate,
      lifetime,
      profile,
    })),
  ),
);

it
  .runIf(
    process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
      existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
  )
  .each(routingProfiles)(
  'matches a live Send retarget at $rate Hz in $lifetime $profile',
  async ({ rate, lifetime, profile }) => {
    const {
      data: fixture,
      sceneId,
      bassTrackId,
      bassFillClipId,
    } = createSharedPlaybackProject({
      sampleRate: rate,
    });
    const data = BlueData.loadFromString(fixture.saveToString());
    const quantum = 64;
    const through = Math.floor((1.9 * rate) / quantum) * quantum;
    const hasScore = profile !== 'Clips';
    const hasClips = profile !== 'Score';
    data.setRenderEndTime(through / (rate / 2));
    data.getClips().launchQuantization = 'None';
    const mix = data.getMixer();
    mix.setExtraRenderTime(0);
    const insert = mix.getSubChannels()[0]!.getPreEffects()[0] as Effect;
    insert.setParameters([]);
    insert.setCode('aout1 delay ain1 * 0.125, 0.013\naout2 delay ain2 * -0.25, 0.019');
    reconcileMixerWithArrangement(data);
    const {
      bridge,
      ctx,
      diagnostics,
      dir,
      dispose,
      history,
      master,
      mixerIssue,
      project,
      request,
      shared,
    } = await session(data, '1', { capture: true });
    const original = project.read().data!.historyCopy();
    const snapshots: PerformedTimelineAction[] = [];
    try {
      updateProjectAudioLifetime(lifetime);
      shared.syncProject();
      const observed = async () => (await shared.observe())!;
      if (lifetime === 'alwaysOn') {
        await vi.waitFor(() => expect(shared.status().readiness, diagnostics()).toBe('ready'), {
          timeout: 8000,
        });
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(512n));
      }
      const appliedFrame = async (
        kind: 'play' | 'reserve' | 'stop-all-clips' | 'pause' | 'resume' | 'seek',
        after = -1n,
      ) =>
        vi.waitFor(
          async () => {
            const event = (await observed()).records.find(
              ({ result }) =>
                result.kind === kind &&
                result.code === 'applied' &&
                result.effective &&
                result.effective.frame > after,
            )?.result.effective;
            expect(event, diagnostics()).toBeDefined();
            return event!;
          },
          { timeout: 3000, interval: 10 },
        );
      if (hasScore) expect(await shared.play(), diagnostics()).toBe(true);
      if (hasClips) {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }, true),
        ).toEqual({ ok: true });
      }
      const launch = hasClips ? await appliedFrame('reserve') : undefined;
      const origin = hasScore ? (await appliedFrame('play')).frame : launch!.frame;
      const relative = (frame: bigint) => Number(frame - origin);
      if (launch) {
        snapshots.push({
          kind: 'source',
          frame: relative(launch.frame),
          order: launch.order,
          changes: [
            { trackId: bassTrackId, source: { kind: 'clip', sceneId, clipId: bassFillClipId } },
          ],
        });
      }
      const firstPlaying = (launch?.frame ?? origin) + 16n * BigInt(quantum);
      const playing = await vi.waitFor(async () => {
        const native = await observed();
        expect(native.frame).toBeGreaterThan(firstPlaying);
        return native;
      });
      const source = project
        .read()
        .data!.getMixer()
        .getChannels()
        .find((channel) => channel.getAssociation() === '1')!;
      const entryId = getMixerEntrySnapshotId(source.getSends()[0]!);
      const channelId = getMixerChannelSnapshotId(source);
      const patch: MixerPatch = {
        type: 'updateSend',
        channelId,
        chain: 'post',
        entryId,
        patch: { sendChannel: 'Master', level: 0.375 },
      };
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Retarget Send', [{ mixer: patch }]),
        ),
      ).toMatchObject({ status: 'committed' });
      const client = bridge.getClient()!;
      expect(client.supportsLiveMixerRouting()).toBe(true);
      const route = await vi.waitFor(
        async () => {
          const reply = await client.getMixerRoutingStatus();
          if (!reply.ok) throw Error(reply.message);
          expect(
            reply.status.audibleRevision,
            mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
          ).toBe(1n);
          return reply.status.snapshot!.lastApplied!;
        },
        { timeout: 4000, interval: 10 },
      );
      snapshots.push({
        kind: 'mixer',
        frame: relative(route.sampleFrame),
        order: route.order,
        mixer: project.read().data!.getMixer().deepCopy('history') as Mixer,
      });
      const afterFade = route.sampleFrame + BigInt(Math.round(rate * 0.02));
      await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(afterFade));
      if (launch) {
        // Native capture can see the launch before the next published transport
        // snapshot. Only send Stop or Return using the fence for this playing run.
        await vi.waitFor(() => {
          const status = shared.status();
          expect(status.transport, diagnostics()).toBe('playing');
          expect(status.fence?.runToken).toBe(playing.runToken.toString());
          expect(status.tracks.find((track) => track.trackId === bassTrackId)).toMatchObject({
            source: 'clip',
            clipId: bassFillClipId,
          });
        });
      }
      let scoreEnd = through;
      if (hasScore && !launch) {
        // A paused Score releases its voices while the return keeps running.
        // Re-enter after a seek at a beat aligned to both reference rates.
        const beat = 1.28;
        expect(await shared.command({ ...shared.status().fence!, type: 'pause' })).toEqual({
          ok: true,
        });
        const pause = await appliedFrame('pause');
        snapshots.push({ kind: 'stop', frame: relative(pause.frame), order: pause.order });
        expect(
          await shared.command({ ...shared.status().fence!, type: 'seek', positionBeat: beat }),
        ).toEqual({ ok: true });
        const seek = await appliedFrame('seek');
        await vi.waitFor(async () =>
          expect((await observed()).frame).toBeGreaterThan(seek.frame + 512n),
        );
        expect(await shared.command({ ...shared.status().fence!, type: 'resume' })).toEqual({
          ok: true,
        });
        const resume = await appliedFrame('resume');
        snapshots.push({
          kind: 'join-score',
          frame: relative(resume.frame),
          order: resume.order,
          beat,
        });
        scoreEnd += relative(resume.frame) - Math.round((beat * rate) / 2);
      }
      if (hasScore && launch) {
        expect(
          await shared.command(
            {
              ...shared.status().fence!,
              type: 'return-now',
              trackId: bassTrackId,
            },
            true,
          ),
        ).toEqual({ ok: true });
        const returned = await appliedFrame('reserve', launch.frame);
        snapshots.push({
          kind: 'source',
          frame: relative(returned.frame),
          order: returned.order,
          changes: [{ trackId: bassTrackId, source: { kind: 'score' } }],
        });
      } else if (hasClips) {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'stop-all-clips' }, true),
        ).toEqual({ ok: true });
        const stopped = await appliedFrame('stop-all-clips');
        snapshots.push({
          kind: 'source',
          frame: relative(stopped.frame),
          order: stopped.order,
          changes: [{ trackId: bassTrackId, source: { kind: 'stopped' } }],
        });
        const tail = stopped.frame + BigInt(Math.ceil(rate * 0.4));
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(tail));
      }
      if (hasScore) {
        await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), {
          timeout: 8000,
        });
      }
      if (!hasScore || lifetime === 'alwaysOn') {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true),
        ).toEqual({ ok: true });
      }
      await vi.waitFor(() => expect(existsSync(master)).toBe(true), { timeout: 4000 });
      await bridge.stopEngine(false);
      const audio = await readMaster(master, rate, 2);
      expect(audio.samples.some((sample) => sample !== 0)).toBe(true);
      expect(audio.samples.slice(-quantum * 2).every((sample) => sample === 0)).toBe(true);
      const endFrame = hasScore ? scoreEnd : audio.samples.length / 2 - Number(origin);
      const reference = buildSharedPlaybackReference(
        original,
        { initialBeat: 0, scoreParticipating: hasScore, endFrame, actions: snapshots },
        undefined,
        Number(origin),
      );
      const disk = await renderStock(dir, 'profile', reference.csdText);
      if (process.env.BLUE_SHARED_TEST_CAPTURE_ROOT) {
        await writeFile(
          join(dir, 'timeline.json'),
          JSON.stringify(
            {
              rate,
              lifetime,
              profile,
              quantum,
              origin: Number(origin),
              nativeFrames: audio.samples.length / audio.channels,
              diskFrames: disk.samples.length / disk.channels,
              actions: snapshots.map((action) =>
                action.kind === 'mixer'
                  ? {
                      kind: action.kind,
                      frame: action.frame,
                      order: action.order,
                      editedChannel: '1',
                      oldTarget: 'Shared Reverb',
                      target: 'Master',
                      amount: 0.375,
                    }
                  : action,
              ),
            },
            null,
            2,
          ),
        );
      }
      assertExactRenderAudio(audio, disk);

      // A regular Disk Render has no performance history. It must use the
      // final authored route from frame zero, including after XML reload.
      const authored = project.read().data!;
      const savedPath = join(dir, 'retargeted.blue');
      await writeFile(savedPath, authored.saveToString());
      const reopened = BlueData.loadFromString(await readFile(savedPath, 'utf8'));
      const before = await renderStock(dir, 'startup', original.toDiskCSD());
      const after = await renderStock(dir, 'authored', authored.toDiskCSD());
      const reload = await renderStock(dir, 'reopened', reopened.toDiskCSD());
      assertExactRenderAudio(after, reload);
      expect(before.samples.length).toBe(after.samples.length);
      expect(after.samples.some((value, index) => value !== before.samples[index])).toBe(true);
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
    data.setRenderEndTime(5);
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
          ctx.nextCommitRequest(...request(), 'Extend Mixer Tail', [
            {
              mixer: { type: 'updateExtraRenderTime', value: 2 },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await record();
      expect(shared.playbackProject(project.read().data!).getMixer().getExtraRenderTime()).toBe(2);
      const endFrame = 5 * 48000;
      expect(actions.at(-1)!.frame).toBeLessThan(endFrame);
      await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), { timeout: 10000 });
      await vi.waitFor(() => expect(existsSync(master)).toBe(true), { timeout: 4000 });
      await bridge.stopEngine(false);
      const capture = await readMaster(master, 48000, 2);
      expect(capture.samples.length / 2).toBe(Number(origin) + 7 * 48000);
      const reference = buildSharedPlaybackReference(
        original,
        { initialBeat: 0, scoreParticipating: true, endFrame, actions, revisions },
        undefined,
        Number(origin),
      );
      assertExactRenderAudio(capture, await renderStock(dir, 'automation', reference.csdText));
    } finally {
      await dispose();
    }
  },
  20000,
);
