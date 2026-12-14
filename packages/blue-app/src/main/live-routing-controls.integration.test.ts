import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import {
  BlueData,
  Channel,
  Send,
  type Mixer,
  GenericInstrument,
  GenericScore,
  PolyObject,
  TimeBehavior,
  TimeDuration,
} from '@blue/data';
import { expect, it, vi } from 'vite-plus/test';
import {
  createScoreDocumentSnapshot,
  reconcileMixerWithArrangement,
} from '../shared/project-editor';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { buildSharedPlaybackReference } from '@blue/data/test-support';
import { updateProjectAudioLifetime } from './program-settings-store';
import { renderStock, session } from './live-routing-test-support';

vi.mock('electron', () => ({ app: { getPath: () => tmpdir() }, BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'performs fader, pan, mute, and solo in the same adopted block',
  async () => {
    const { data, rate, ksmps } = controlsProject();
    const { bridge, shared, history, ctx, request, master, dispose, diagnostics } = await session(
      data,
      '1',
      { capture: true, bindControls: true },
    );
    try {
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const client = bridge.getClient()!;
      const start = (await shared.observe())!.frame;
      await vi.waitFor(async () => {
        expect((await shared.observe())!.frame).toBeGreaterThan(start + BigInt(rate / 5));
      });
      const edit = ctx.nextCommitRequest(...request(), 'Adjust Mixer', [
        {
          mixer: {
            type: 'updateChannel',
            channelId: '1',
            patch: { level: -6, pan: 0.25, solo: true },
          },
        },
        { mixer: { type: 'updateChannel', channelId: '2', patch: { muted: true } } },
      ]);
      expect(await history.commit(edit)).toMatchObject({ status: 'committed' });
      const frame = await vi.waitFor(
        async () => {
          const result = await client.getMixerRoutingStatus();
          expect(result.ok && result.status.snapshot?.lastApplied).toMatchObject({
            desiredRevision: BigInt(request()[1]),
          });
          if (!result.ok || !result.status.snapshot?.lastApplied) throw Error(diagnostics());
          const { sampleFrame } = result.status.snapshot.lastApplied;
          expect((await shared.observe())!.frame).toBeGreaterThan(sampleFrame + BigInt(ksmps * 5));
          return Number(sampleFrame);
        },
        { timeout: 5000 },
      );

      await bridge.stopEngine(false);
      const raw = await readFile(master);
      expect(raw.subarray(0, 8).toString()).toBe('BLUEMAST');
      const sample = (at: number, lane: number) => raw.readDoubleLE(16 + (at * 2 + lane) * 8);
      expect(sample(frame - 1, 0)).toBeCloseTo(0.375, 12);
      expect(sample(frame - 1, 1)).toBeCloseTo(0.375, 12);
      // Csound's ampdb table and JS exponentiation differ in their last digits.
      const lead = 0.125 * 10 ** (-6 / 20);
      const muted = 0.25 * (1 - ksmps / (0.005 * rate));
      expect(sample(frame, 0)).toBeCloseTo(lead + muted, 7);
      expect(sample(frame, 1)).toBeCloseTo(lead * 0.5 + muted, 7);
      expect(sample(frame + 4 * ksmps, 0)).toBeCloseTo(lead, 7);
      expect(sample(frame + 4 * ksmps, 1)).toBeCloseTo(lead * 0.5, 7);
    } finally {
      await dispose();
    }
  },
  12000,
);

function controlsProject() {
  const data = new BlueData();
  const rate = 48_000;
  const ksmps = 64;
  const properties = data.getProjectProperties();
  properties.sampleRate = properties.diskSampleRate = String(rate);
  properties.ksmps = properties.diskKsmps = String(ksmps);
  properties.channels = properties.diskChannels = '2';
  properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
  properties.zeroDbFS = properties.diskZeroDbFS = '1';
  for (const id of ['1', '2']) {
    const instrument = new GenericInstrument();
    instrument.setText('aSignal = p4\nblueMixerOut aSignal, aSignal');
    data.getArrangement().addInstrumentWithId(instrument, id);
  }
  data.getMixer().setEnabled(true);
  data.getMixer().setPanningEnabled(true);
  reconcileMixerWithArrangement(data);
  const notes = new GenericScore();
  notes.setTimeBehavior(TimeBehavior.NONE);
  notes.setScoreText('i1 0 3 0.125\ni2 0 3 0.25');
  notes.setSubjectiveDuration(TimeDuration.beats(3));
  const group = data.getScore()[0];
  if (!(group instanceof PolyObject)) throw Error('Expected the default Score layer.');
  group[0]!.push(notes);
  data.setRenderEndTime(3);

  return { data, rate, ksmps };
}
it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'restores automated Send and return on the first live block at the current beat',
  async () => {
    const { data, rate, ksmps } = controlsProject();
    // Leave room for the routed instrument's release followed by real silence.
    const endFrame = 4 * rate;
    data.setRenderEndTime(4);
    const voice = data.getArrangement().getInstrumentById('1') as GenericInstrument;
    voice.setText(
      'xtratim 0.25\naEnv linsegr 1, 0.25, 0\naSignal = p4 * aEnv\nblueMixerOut aSignal, aSignal',
    );
    const room = new Channel();
    room.setName('Room');
    room.setOutChannel('Master');
    data.getMixer().getSubChannels().push(room);
    const tap = new Send();
    tap.setSendChannel('Room');
    tap.setLevel(1);
    data.getMixer().getChannels()[0]!.getPostEffects().push(tap);
    for (const [parameter, value] of [
      [tap.getLevelParameter(), 0.5],
      [room.getLevelParameter(), -6],
      [room.getPanParameter(), 0.25],
    ] as const) {
      parameter.setAutomationEnabled(true);
      parameter.setPoints([
        { time: 0, value: 0 },
        { time: 0.01, value },
        { time: 8, value },
      ]);
    }
    const channelId = getMixerChannelSnapshotId(room);
    const entryId = getMixerEntrySnapshotId(tap);
    const parameterId = tap.getLevelParameter().getUniqueId();
    const {
      bridge,
      shared,
      history,
      ctx,
      request,
      master,
      dispose,
      diagnostics,
      mixerIssue,
      project,
      dir,
    } = await session(data, '1', { capture: true, bindControls: true });
    try {
      updateProjectAudioLifetime('renderOnPlay');
      const token = 1024;
      vi.stubEnv('BLUE_LIVE_MIXER_SEND_CAPTURE_TOKEN', String(token));
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Remove Room', [
            { mixer: { type: 'removeChainEntry', channelId: '1', chain: 'post', entryId } },
            { mixer: { type: 'removeSubChannel', channelId } },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const client = bridge.getClient()!;
      expect(client.supportsLiveMixerRouteAutomation()).toBe(true);
      const original = project.read().data!.historyCopy();
      const origin = Number(
        (await shared.observe())!.records.find(
          ({ result }) => result.kind === 'play' && result.code === 'applied',
        )!.result.effective!.frame,
      );
      const snapshots: Mixer[] = [];
      const start = (await shared.observe())!.frame;
      await vi.waitFor(async () => {
        expect((await shared.observe())!.frame).toBeGreaterThan(start + BigInt(rate / 5));
      });
      const frames: number[] = [];
      for (const undo of [true, false, true]) {
        const result = undo
          ? await history.undo(ctx.nextUndoRequest(...request()))
          : await history.redo(ctx.nextRedoRequest(...request()));
        expect(result.status).toBe('committed');
        snapshots.push(project.read().data!.getMixer().deepCopy('history') as Mixer);
        frames.push(
          await vi.waitFor(
            async () => {
              const status = await client.getMixerRoutingStatus();
              if (!status.ok) throw Error(status.message);
              expect(
                status.status.snapshot?.lastApplied?.desiredRevision,
                diagnostics() + JSON.stringify(mixerIssue.mock.calls),
              ).toBe(BigInt(request()[1]));
              const frame = status.status.snapshot!.lastApplied!.sampleFrame;
              expect((await shared.observe())!.frame).toBeGreaterThan(frame + BigInt(ksmps * 12));
              return Number(frame);
            },
            { timeout: 3500 },
          ),
        );
      }
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Move tap', [
            {
              mixer: {
                type: 'moveChainEntryAcrossChains',
                fromChannelId: '1',
                fromChain: 'post',
                toChannelId: '1',
                toChain: 'pre',
                entryId,
                index: 0,
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      snapshots.push(project.read().data!.getMixer().deepCopy('history') as Mixer);
      const moved = await vi.waitFor(async () => {
        const status = await client.getMixerRoutingStatus();
        if (!status.ok) throw Error(status.message);
        expect(status.status.snapshot?.lastApplied?.desiredRevision).toBe(BigInt(request()[1]));
        const frame = status.status.snapshot!.lastApplied!.sampleFrame;
        expect((await shared.observe())!.frame).toBeGreaterThan(frame + BigInt(ksmps * 12));
        const [send] = status.status.sends;
        expect(send?.token).toBe(token);
        return { frame: Number(frame), incarnation: send!.incarnation };
      });
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Edit Send curve', [
            {
              score: {
                type: 'setAutomationPoints',
                parameterId,
                points: [
                  { time: 0, value: 0 },
                  { time: 0.01, value: 0.25 },
                  { time: 8, value: 0.25 },
                ],
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await shared.whenEditsSettled();
      snapshots.push(project.read().data!.getMixer().deepCopy('history') as Mixer);
      const edited = (await shared.observe())!.frame + BigInt(rate / 8);
      await vi.waitFor(async () => expect((await shared.observe())!.frame).toBeGreaterThan(edited));
      const group = createScoreDocumentSnapshot(project.read().data!).layerGroups[0]!;
      const layer = {
        rootGroupIndex: 0,
        groupId: group.groupId,
        layerIndex: 0,
        layerId: group.layers[0]!.layerId,
        layerKind: 'soundObject' as const,
      };
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Assign Send automation', [
            { score: { type: 'assignAutomationToLayer', parameterId, layer } },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      expect(
        await history.commit(
          ctx.nextCommitRequest(...request(), 'Release Send automation', [
            { score: { type: 'removeAutomationFromLayer', parameterId, layer } },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await shared.whenEditsSettled();
      snapshots.push(project.read().data!.getMixer().deepCopy('history') as Mixer);
      await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), { timeout: 8000 });
      await vi.waitFor(() => expect(existsSync(master)).toBe(true), { timeout: 4000 });
      await bridge.stopEngine(false);
      const raw = await readFile(master);
      const sample = (at: number, lane: number) => raw.readDoubleLE(16 + (at * 2 + lane) * 8);
      const totalFrames = origin + endFrame + ksmps;
      expect(raw.subarray(0, 8).toString()).toBe('BLUEMAST');
      expect(raw.readUInt32LE(8)).toBe(rate);
      expect(raw.readUInt32LE(12)).toBe(2);
      expect(raw.length).toBe(16 + totalFrames * 2 * 8);

      // The observation file supplies timing only. Project history supplies
      // both automation curves and the eventual fixed amount independently.
      const trace = await readFile(`${master}.send.tsv`, 'utf8');
      const changes = trace
        .trimEnd()
        .split(/\r?\n/)
        .map((line) => {
          const columns = line.split('\t');
          expect(columns).toHaveLength(3);
          const [frame, owner, amount] = columns;
          return { frame: Number(frame), owner: BigInt(owner!), amount: Number(amount) };
        });
      expect(changes.map((c) => c.amount)).toEqual([0, 0.5, 0, 0.5, 0.25, 1]);
      expect(changes.slice(0, 4).map((c) => c.frame)).toEqual([0, ...frames]);
      expect(changes[0]!.owner).toBe(0n);
      expect(changes[1]!.owner).toBeGreaterThan(0n);
      expect(changes[1]!.owner).not.toBe(moved.incarnation);
      expect(changes[2]!.owner).toBe(0n);
      expect(moved.incarnation).toBeGreaterThan(0n);
      expect(changes.slice(3).every((c) => c.owner === moved.incarnation)).toBe(true);
      const curve = changes[4]!.frame;
      const release = changes[5]!.frame;
      expect(curve).toBeGreaterThan(moved.frame);
      expect(curve).toBeLessThan(release);
      expect(release).toBeLessThan(origin + 3 * rate);
      expect(sample(moved.frame + ksmps * 10, 0)).toBeCloseTo(
        0.375 + 0.125 * 0.5 * 10 ** (-6 / 20),
        7,
      );
      expect(sample(curve, 0)).toBeCloseTo(0.375 + 0.125 * 0.25 * 10 ** (-6 / 20), 7);
      expect(sample(release, 0)).toBeCloseTo(0.375 + 0.125 * 10 ** (-6 / 20), 7);
      const actions = [...frames, moved.frame, curve, release].map((frame, i) => ({
        kind: 'mixer' as const,
        frame: frame - origin,
        order: 0,
        mixer: snapshots[i]!,
      }));
      expect(actions.every(({ frame }) => frame >= 0 && frame % ksmps === 0)).toBe(true);
      for (const lane of [0, 1]) {
        expect(sample(origin + 3 * rate + ksmps, lane)).toBeGreaterThan(0);
        for (let frame = origin + 3.5 * rate; frame < totalFrames; frame++) {
          if (sample(frame, lane) !== 0)
            throw Error(`Unexpected output at frame ${frame}, channel ${lane + 1}`);
        }
      }
      for (const [name, late] of [
        ['automated-room', -1],
        ['late-curve', 4],
        ['late-release', 5],
      ] as const) {
        const timeline = actions.map((action, i) =>
          i === late ? { ...action, frame: action.frame + ksmps } : action,
        );
        const reference = buildSharedPlaybackReference(
          original,
          {
            initialBeat: 0,
            scoreParticipating: true,
            endFrame,
            actions: timeline,
          },
          undefined,
          origin,
        );
        const disk = await renderStock(dir, name, reference.csdText);
        expect(disk.sampleRate).toBe(rate);
        expect(disk.channels).toBe(2);
        expect(disk.samples).toHaveLength(totalFrames * 2);
        const mismatch = disk.samples.findIndex(
          (value, i) => !Number.isFinite(value) || value !== raw.readDoubleLE(16 + i * 8),
        );
        if (late < 0 && mismatch >= 0) {
          const frame = Math.floor(mismatch / 2);
          const lane = mismatch % 2;
          throw Error(
            `Room Send ${token} first differs at frame ${frame}, channel ${lane + 1}: live ${sample(frame, lane)}, disk ${disk.samples[mismatch]}. Applied frames: ${actions.map((a) => a.frame + origin).join(', ')}`,
          );
        }
        if (late >= 0) expect(Math.floor(mismatch / 2), name).toBe(origin + actions[late]!.frame);
      }
      for (const frame of [frames[0]!, frames[2]!]) {
        const wet = 0.125 * 0.5 * 10 ** (-6 / 20);
        for (const [lane, scale] of [
          [0, 1],
          [1, 0.5],
        ] as const) {
          expect(sample(frame - 1, lane)).toBeCloseTo(0.375, 7);
          expect(sample(frame, lane)).toBeCloseTo(
            0.375 + (wet * scale * ksmps) / (0.005 * rate),
            7,
          );
          expect(sample(frame + ksmps * 5, lane)).toBeCloseTo(0.375 + wet * scale, 7);
        }
      }
    } finally {
      await dispose();
    }
  },
  15000,
);

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'edits a duplicated startup Send independently of its automated source through Undo and Redo',
  async () => {
    const { data, rate, ksmps } = controlsProject();
    const source = new Send();
    source.setLevel(0.75);
    source.getLevelParameter().setAutomationEnabled(true);
    source.getLevelParameter().setPoints([
      { time: 0, value: 0.5 },
      { time: 4, value: 0.5 },
    ]);
    data.getMixer().getChannels()[0]!.getPostEffects().push(source);
    const entryId = getMixerEntrySnapshotId(source);
    const { bridge, shared, history, ctx, request, master, dispose, diagnostics } = await session(
      data,
      '1',
      { capture: true, bindControls: true },
    );
    try {
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const client = bridge.getClient()!;
      const start = (await shared.observe())!.frame;
      await vi.waitFor(async () => {
        expect((await shared.observe())!.frame).toBeGreaterThan(start + BigInt(rate / 10));
      });
      const captureAfterEdit = async () =>
        vi.waitFor(
          async () => {
            const status = await client.getMixerRoutingStatus();
            if (!status.ok) throw Error(status.message);
            const applied = status.status.snapshot?.lastApplied;
            expect(applied?.desiredRevision, diagnostics()).toBe(BigInt(request()[1]));
            const frame = applied!.sampleFrame + BigInt(ksmps * 10);
            expect((await shared.observe())!.frame).toBeGreaterThan(frame);
            return Number(frame);
          },
          { timeout: 3000, interval: 10 },
        );
      const copy = 'independent-send';
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Duplicate Send', [
              {
                mixer: {
                  type: 'duplicateChainEntry',
                  channelId: '1',
                  chain: 'post',
                  entryId,
                  newEntryId: copy,
                },
              },
            ]),
          )
        ).status,
      ).toBe('committed');
      const duplicated = await captureAfterEdit();
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Adjust Send', [
              {
                mixer: {
                  type: 'updateSend',
                  channelId: '1',
                  chain: 'post',
                  entryId: copy,
                  patch: { level: 0.25 },
                },
              },
            ]),
          )
        ).status,
      ).toBe('committed');
      const adjusted = await captureAfterEdit();
      expect((await history.undo(ctx.nextUndoRequest(...request()))).status).toBe('committed');
      const undone = await captureAfterEdit();
      expect((await history.redo(ctx.nextRedoRequest(...request()))).status).toBe('committed');
      const redone = await captureAfterEdit();
      await bridge.stopEngine(false);
      const raw = await readFile(master);
      for (const [frame, amount] of [
        [duplicated, 0.75],
        [adjusted, 0.25],
        [undone, 0.75],
        [redone, 0.25],
      ] as const) {
        // Both dry voices, plus the original at its automated half gain and the independent copy.
        for (const lane of [0, 1])
          expect(raw.readDoubleLE(16 + (frame * 2 + lane) * 8)).toBeCloseTo(
            0.375 + 0.125 * (0.5 + amount),
            12,
          );
      }
    } finally {
      await dispose();
    }
  },
  12000,
);
