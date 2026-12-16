import { existsSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { verifyPercussion } from './live-percussion-test-support';
import { BlueData, CurveType, Effect, GenericInstrument, UDOStyle } from '@blue/data';
import { vi, it, expect } from 'vite-plus/test';
import {
  makeLiveOrchestraFixture,
  orchestraTestBodies,
} from '../../../blue-data/src/blue-data/live-orchestra-test-fixtures';
import { reconcileMixerWithArrangement } from '../shared/project-editor';
import type { MixerPatch } from '../shared/project-editor/contract';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { updateProjectAudioLifetime } from './program-settings-store';
import { session } from './live-routing-test-support';

vi.mock('electron', () => ({ app: { getPath: () => tmpdir() }, BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

it
  .runIf(
    process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
      existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
  )
  .each(['alwaysOn', 'renderOnPlay'] as const)(
  'adopts Room, two Sends and Apply across a handoff (%s)',
  async (lifetime) => {
    const fixture = makeLiveOrchestraFixture({ mixing: true, statefulMixer: false });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    reconcileMixerWithArrangement(data);
    data.setRenderEndTime(8);
    data.setLoopRendering(true);
    data.getClips().launchQuantization = '1/2';
    const {
      shared,
      project,
      bridge,
      history,
      ctx,
      request,
      edit,
      apply,
      accepted,
      restart,
      dispose,
      diagnostics,
      mixerIssue,
    } = await session(data, fixture.leadId);
    const commit = async (patch: MixerPatch) =>
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Edit Mixer', [{ mixer: patch }]),
          )
        ).status,
      ).toBe('committed');
    try {
      expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      await accepted();
      const first = (await shared.observe())!;
      const client = bridge.getClient()!;
      const status = async () => {
        const result = await client.getMixerRoutingStatus();
        if (!result.ok) throw new Error(result.message + ' ' + diagnostics());
        return result.status;
      };
      const initial = await status();
      expect(initial.ready).toBe(true);
      expect(initial.sends).toHaveLength(0);
      await commit({ type: 'addSubChannel', name: 'Room' });
      const mixer = () => project.read().data!.getMixer();
      const channelId = getMixerChannelSnapshotId(mixer().getSubChannels()[0]!);
      const effect = new Effect();
      effect.setName('ReverbSC');
      effect.setStyle(UDOStyle.CLASSIC);
      effect.setCode('aout1, aout2 reverbsc ain1, ain2, 0.8, 9000');
      await commit({
        type: 'addEffectFromLibrary',
        channelId,
        chain: 'pre',
        libraryEffectId: '__new__',
        effectXml: effect.saveAsXML().toXml(),
      });
      for (const source of ['1', '2'])
        await commit({ type: 'addSend', channelId: source, chain: 'post', sendChannel: 'Room' });
      const id = getMixerEntrySnapshotId(mixer().getChannels()[1]!.getPostEffects()[0]!);
      await commit({
        type: 'updateSend',
        channelId: '2',
        chain: 'post',
        entryId: id,
        patch: { level: 0.3 },
      });
      await edit(orchestraTestBodies.revision);
      expect(apply().status).toBe('accepted');
      await accepted();
      await vi.waitFor(
        async () => {
          const active = await status();
          expect(
            active.sends.map((s) => s.amount).sort(),
            mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
          ).toEqual([0.3, 1]);
          const returns = active.strips.filter((s) => s.role === 1);
          expect(returns).toHaveLength(1);
          expect(active.snapshot?.chains[returns[0]!.slot * 2]).toHaveLength(1);
          expect(active.sends.every((s) => s.destination === returns[0]!.slot)).toBe(true);
        },
        { timeout: 5000 },
      );
      const trackId = fixture.leadTrack.getUniqueId();
      const source = () => shared.status().tracks.find((t) => t.trackId === trackId)?.source;
      expect(
        await shared.command(
          { ...shared.status().fence!, type: 'launch', sceneId: fixture.sceneId },
          true,
        ),
      ).toEqual({ ok: true });
      await vi.waitFor(() => expect(source()).toBe('clip'), { timeout: 3000 });
      expect(
        await shared.command({ ...shared.status().fence!, type: 'return-track', trackId }, true),
      ).toEqual({ ok: true });
      await vi.waitFor(() => expect(source()).toBe('score'), { timeout: 3000 });
      await vi.waitFor(
        async () => expect((await shared.observe())!.pass).toBeGreaterThan(first.pass),
        { timeout: 7000 },
      );
      expect((await shared.observe())!.runToken).toBe(first.runToken);
      expect(restart).not.toHaveBeenCalled();
      expect((await status()).sends).toHaveLength(2);
      if (lifetime === 'alwaysOn') {
        const before = (await status()).strips.find((s) => s.role === 1)!;
        // Undo the source draft, amount, both sends, effect, then the empty bus.
        for (let i = 0; i < 6; i++)
          expect((await history.undo(ctx.nextUndoRequest(...request()))).status).toBe('committed');
        await vi.waitFor(
          async () => {
            const current = await status();
            expect(current.sends).toHaveLength(0);
            expect(
              current.strips.some((s) => s.role === 1),
              mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
            ).toBe(false);
          },
          { timeout: 14000 },
        );
        for (let i = 0; i < 6; i++)
          expect((await history.redo(ctx.nextRedoRequest(...request()))).status).toBe('committed');
        await vi.waitFor(
          async () => {
            const current = await status();
            expect(
              current.sends.map((s) => s.amount).sort(),
              mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
            ).toEqual([0.3, 1]);
            expect(current.strips.find((s) => s.role === 1)!.incarnation).not.toBe(
              before.incarnation,
            );
          },
          { timeout: 5000 },
        );
        expect((await shared.observe())!.runToken).toBe(first.runToken);
      }
    } finally {
      await dispose();
    }
  },
  40000,
);

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'keeps a saved Send bound when a new return and tap are admitted',
  async () => {
    const fixture = makeLiveOrchestraFixture({ mixing: true, statefulMixer: true });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    reconcileMixerWithArrangement(data);
    data.setRenderEndTime(8);
    const { shared, bridge, ctx, request, history, diagnostics, dispose } = await session(
      data,
      fixture.leadId,
    );
    try {
      updateProjectAudioLifetime('renderOnPlay');
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const status = async () => {
        const result = await bridge.getClient()!.getMixerRoutingStatus();
        if (!result.ok) throw Error(result.message + ' ' + diagnostics());
        return result.status;
      };
      const old = (await status()).sends[0]!;
      expect(old.amount).toBe(0.375);
      for (const edit of [
        { type: 'addSubChannel', name: 'Room' },
        { type: 'addSend', channelId: '1', chain: 'pre', sendChannel: 'Room' },
      ] as const) {
        expect(
          (
            await history.commit(
              ctx.nextCommitRequest(...request(), 'Edit Mixer', [{ mixer: edit }]),
            )
          ).status,
        ).toBe('committed');
      }
      await vi.waitFor(
        async () => {
          const current = await status();
          expect(current.sends, diagnostics()).toHaveLength(2);
          expect(current.sends).toContainEqual(old);
        },
        { timeout: 4000 },
      );
    } finally {
      await dispose();
    }
  },
  20000,
);

const profiles = [44100, 48000].flatMap((rate) =>
  (['renderOnPlay', 'alwaysOn'] as const).flatMap((lifetime) =>
    (['Score', 'Clips', 'Shared'] as const).map((playback) => ({ rate, lifetime, playback })),
  ),
);
it
  .runIf(
    process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
      existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
  )
  .each(profiles)(
  'publishes 100 routing edits and reversals at $rate $lifetime $playback',
  async ({ rate, lifetime, playback }) => {
    const fixture = makeLiveOrchestraFixture({ mixing: true, statefulMixer: false });
    // Isolate a timing witness on the right, outside the Master's click
    // correction. The dry and routed paths remain active on the left.
    fixture.drums.setText('aHit = p4\noutch 2, aHit * 0.125\nblueMixerOut aHit, aHit * 0');
    fixture.lead.setText(orchestraTestBodies.lead.replace('aLead * 0.5', 'aLead * 0'));
    if (playback === 'Shared') {
      const scene = fixture.data.getClips().getScene(fixture.sceneId)!;
      scene.cells.splice(
        0,
        scene.cells.length,
        ...scene.cells.filter((c) => c.trackId !== fixture.drumTrack.getUniqueId()),
      );
    }
    const data = BlueData.loadFromString(fixture.data.saveToString());
    const props = data.getProjectProperties();
    props.sampleRate = props.diskSampleRate = String(rate);
    reconcileMixerWithArrangement(data);
    data.setLoopRendering(true);
    data
      .getScore()
      .getTimeContext()
      .getTempoMap()
      .setTempoPoint(0, 0, rate / 400, CurveType.CONSTANT);
    data.setRenderEndTime(0.64);
    data.getClips().launchQuantization = 'None';
    const {
      shared,
      project,
      bridge,
      history,
      ctx,
      request,
      restart,
      diagnostics,
      dispose,
      mixerIssue,
      edit,
      apply,
      master,
      accepted,
    } = await session(data, fixture.leadId, { bindControls: true, capture: true });
    try {
      expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);
      shared.syncProject();
      if (lifetime === 'alwaysOn')
        await vi.waitFor(() => expect(shared.status().readiness, diagnostics()).toBe('ready'), {
          timeout: 10000,
        });
      if (playback !== 'Clips') expect(await shared.play(), diagnostics()).toBe(true);
      if (playback !== 'Score') {
        expect(
          await shared.command(
            { ...shared.status().fence!, type: 'launch', sceneId: fixture.sceneId },
            true,
          ),
        ).toEqual({ ok: true });
        await vi.waitFor(
          () => expect(shared.status().tracks.some((t) => t.source === 'clip')).toBe(true),
          { timeout: 5000 },
        );
      }
      const first = (await shared.observe())!;
      const status = async () => {
        const result = await bridge.getClient()!.getMixerRoutingStatus();
        if (!result.ok) throw Error(result.message + diagnostics());
        return result.status;
      };
      const initial = await status();
      expect(initial.ready).toBe(true);
      expect(initial.sampleRate).toBe(rate);
      let current = initial;
      const advance = async (patch?: MixerPatch) => {
        const result = patch
          ? await history.commit(
              ctx.nextCommitRequest(...request(), 'Edit Mixer', [{ mixer: patch }]),
            )
          : await history.undo(ctx.nextUndoRequest(...request()));
        expect(result.status, JSON.stringify(patch)).toBe('committed');
        const next = current.audibleRevision + 1n;
        await vi.waitFor(
          async () => {
            current = await status();
            expect(
              current.audibleRevision,
              mixerIssue.mock.lastCall?.[0].detail ?? diagnostics(),
            ).toBe(next);
          },
          { interval: 8, timeout: 3000 },
        );
        expect(current.engineGeneration).toBe(initial.engineGeneration);
      };
      const mixer = () => project.read().data!.getMixer();
      const track = getMixerChannelSnapshotId(mixer().getChannelListGroups()[0]![0]!);
      for (let cycle = 0; cycle < 10; cycle++) {
        await advance({ type: 'addSubChannel', name: 'Room' });
        const room = getMixerChannelSnapshotId(mixer().getSubChannels()[0]!);
        const roomSlot = current.strips.find((s) => s.role === 1)!.slot;
        await advance({
          type: 'addSend',
          channelId: '2',
          chain: cycle % 2 ? 'pre' : 'post',
          sendChannel: 'Room',
        });
        expect(current.sends[0]?.destination).toBe(roomSlot);
        await advance({
          type: 'updateChannel',
          channelId: cycle % 2 ? '1' : track,
          patch: { outChannel: 'Room' },
        });
        expect(current.strips.filter((s) => s.output === roomSlot)).toHaveLength(1);
        await advance({ type: 'addSubChannel', name: 'Hall' });
        await advance({ type: 'updateChannel', channelId: room, patch: { outChannel: 'Hall' } });
        const hallSlot = current.strips.find((s) => s.role === 1 && s.slot !== roomSlot)!.slot;
        expect(current.strips.find((s) => s.slot === roomSlot)?.output).toBe(hallSlot);
        if (cycle === 0) {
          const reopened = BlueData.loadFromString(project.read().data!.saveToString());
          expect(reopened.getMixer().getSubChannels()[0]!.getOutChannel()).toBe('Hall');
        }
        for (let n = 0; n < 5; n++) await advance();
        expect(current.sends).toHaveLength(0);
        expect(current.strips.filter((s) => s.role === 1)).toHaveLength(0);
        expect(current.strips.map((s) => [s.slot, s.output, s.incarnation])).toEqual(
          initial.strips.map((s) => [s.slot, s.output, s.incarnation]),
        );
        if (cycle === 5 && playback === 'Shared')
          expect(
            await shared.command(
              {
                ...shared.status().fence!,
                type: 'return-track',
                trackId: fixture.leadTrack.getUniqueId(),
              },
              true,
            ),
          ).toEqual({ ok: true });
        expect((await shared.observe())!.runToken).toBe(first.runToken);
      }
      expect(current.audibleRevision - initial.audibleRevision).toBe(100n);
      const last = (await shared.observe())!;
      const origin = first.records.find(
        ({ result }) =>
          result.code === 'applied' && result.kind === (playback === 'Clips' ? 'reserve' : 'play'),
      )?.result.effective?.frame;
      expect(origin).toBeDefined();
      if (playback !== 'Clips') {
        for (const type of ['pause', 'resume'] as const)
          expect(await shared.command({ ...shared.status().fence!, type })).toEqual({ ok: true });
        expect(
          await shared.command({ ...shared.status().fence!, type: 'seek', positionBeat: 0.2 }),
        ).toEqual({ ok: true });
      }
      await edit(orchestraTestBodies.revision);
      expect(apply().status).toBe('accepted');
      await accepted();
      expect((await status()).audibleRevision).toBe(current.audibleRevision);
      expect(restart).not.toHaveBeenCalled();
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true)).toEqual({
        ok: true,
      });
      verifyPercussion(
        await readFile(master),
        Number(origin!),
        Number(last.frame),
        playback === 'Clips',
        [],
      );
    } finally {
      await dispose();
    }
  },
  60000,
);

it.runIf(
  process.env.BLUE_REQUIRE_LIVE_ROUTING_TESTS === '1' ||
    existsSync(process.env.BLUE_ENGINE_PATH ?? ''),
)(
  'keeps named writers protected until correction, Save As and a fresh audio session',
  async () => {
    const fixture = makeLiveOrchestraFixture({ mixing: true, statefulMixer: true });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    const instrument = data.getArrangement().getInstrumentById(fixture.leadId) as GenericInstrument;
    instrument.setText(
      orchestraTestBodies.lead.replace('blueMixerOut ', 'blueMixerOut "Orchestra Return", '),
    );
    reconcileMixerWithArrangement(data);
    data.setLoopRendering(true);
    data.setRenderEndTime(8);
    const {
      shared,
      project,
      bridge,
      history,
      dir,
      ctx,
      request,
      diagnostics,
      dispose,
      mixerIssue,
      edit,
    } = await session(data, fixture.leadId);
    try {
      updateProjectAudioLifetime('renderOnPlay');
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const fence = shared.status().fence!;
      const status = async () => {
        const result = await bridge.getClient()!.getMixerRoutingStatus();
        if (!result.ok) throw Error(result.message);
        return result.status;
      };
      const initial = await status();
      const channelId = getMixerChannelSnapshotId(data.getMixer().getSubChannels()[0]!);
      const remove = () =>
        history.commit(
          ctx.nextCommitRequest(...request(), 'Remove Return', [
            { mixer: { type: 'removeSubChannel', channelId } },
          ]),
        );
      expect((await remove()).status).toBe('committed');
      await vi.waitFor(
        () => expect(mixerIssue.mock.lastCall?.[0].detail).toMatch(/writes directly/),
        { timeout: 4000 },
      );
      expect((await status()).audibleRevision).toBe(initial.audibleRevision);
      expect((await history.undo(ctx.nextUndoRequest(...request()))).status).toBe('committed');
      await edit(orchestraTestBodies.lead);
      expect((await remove()).status).toBe('committed');
      const xml = project.read().data!.saveToString();
      const path = join(dir, 'Room corrected.blue');
      await writeFile(path, xml);
      project.publishPath(path);
      history.checkpointSave();
      expect(history.isDirty()).toBe(false);
      const reopened = BlueData.loadFromString(await readFile(path, 'utf8'));
      expect(reopened.getMixer().getSubChannels()).toHaveLength(0);
      expect(reopened.toDiskCSD()).not.toContain('Orchestra Return');
      expect((await status()).audibleRevision).toBe(initial.audibleRevision);
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true)).toEqual({
        ok: true,
      });
      project.close();
      project.replace(reopened, path);
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      expect((await status()).strips.some((s) => s.role === 1)).toBe(false);
      expect((await shared.command({ ...fence, type: 'pause' })).ok).toBe(false);
      expect((await shared.observe())!.transport).toBe('playing');
    } finally {
      await dispose();
    }
  },
  25000,
);
