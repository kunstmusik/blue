import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { BlueData, Effect, UDOStyle } from '@blue/data';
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
