import { describe, expect, it } from 'vite-plus/test';
import { GenericInstrument } from '../instruments/generic-instrument';
import { compileLiveMixerEffect } from '../mixer/live-mixer-plan';
import { makeLiveMixerFixture } from './live-mixer-test-fixtures';

describe('interactive BlueMixer generation', () => {
  it('compiles distinct processor slots once and exposes the independently ordered sites', () => {
    const { data, channel, steady, echo, shape, send } = makeLiveMixerFixture();
    const initial = data.toRealtimePlaybackCSD(undefined, true, undefined, {});
    const sites = initial.liveMixer!.sites;
    expect(sites).toHaveLength(8);
    const pre = sites[0]!;
    expect(pre.entries).toMatchObject([
      { kind: 'effect', id: echo.getRuntimeIdentity(), slot: 0 },
      { kind: 'send', id: send.getRuntimeIdentity(), slot: 1024 },
      { kind: 'effect', id: shape.getRuntimeIdentity(), slot: 1 },
    ]);
    expect(sites[1]!.entries).toEqual([]);
    expect(initial.csdText).toMatch(/;@blue-live-mixer-site 0 1024 1\n;@blue-live-mixer-site\n/);
    expect(initial.csdText).toContain('blueMixerCount 1');
    expect(initial.csdText).toContain('perf objects[kMixEntry]');
    expect(initial.csdText).toContain('kMixSendGain =');
    expect(initial.csdText).toContain('bm_meter_peak');

    channel.getPreEffects().splice(0, 1);
    steady.getPostEffects().unshift(echo);
    const moved = data.toRealtimePlaybackCSD(undefined, true, undefined, {});
    expect(moved.liveMixer!.sites[3]!.entries[0]).toMatchObject({ id: echo.getRuntimeIdentity() });
    expect(moved.liveMixer!.fingerprint).not.toBe(initial.liveMixer!.fingerprint);
    expect(moved.startupDependencySignature).toBe(initial.startupDependencySignature);
    expect(data.toDiskCSD()).not.toContain('blueMixerCount');
  });

  it('exports only history-free precompiled owners for post-expiry reactivation', () => {
    const { data, shape } = makeLiveMixerFixture();
    // The first echo has state. The adjacent arithmetic effect can start again.
    let rendered = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(rendered.csdText).toMatch(/^;@blue-live-mixer-reactivate 1 2 3$/m);
    expect(rendered.liveMixer?.reactivatableSlots).toEqual([1, 2, 3]);
    shape.setCode('aout1 = ain1 * gaRuntimeOther\naout2 = ain2');
    rendered = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(rendered.csdText).toMatch(/^;@blue-live-mixer-reactivate 2 3$/m);
    expect(rendered.liveMixer?.reactivatableSlots).toEqual([2, 3]);
  });

  it('emits unused scalar cold slots only for a host that requests the bank', () => {
    const { data, channel, shape } = makeLiveMixerFixture();
    channel.getPreEffects().length = 0;
    const ordinary = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    const cold = data.toRealtimePlaybackCSD(undefined, false, undefined, { coldBank: true });
    expect(ordinary.csdText).not.toContain('blueMixerCold');
    expect(cold.csdText).toContain(';@blue-live-mixer-cold-bank-v1');
    expect(
      cold.csdText.match(/^blueMixerCold\d+@global:Opcode = create\(opcoderef\("abs"\)\)$/gm),
    ).toHaveLength(16);
    expect(cold.csdText).toContain('aMixWet1, aMixWet2 perf blueMixerCold15, aMixIn1, aMixIn2');
    expect(cold.csdText).toContain('kMixColdSlot = -2 - kMixEntry');
    expect(cold.csdText).not.toContain('blueMixerColdInstr');
    const instruments = data.toRealtimePlaybackCSD(undefined, false, undefined, {
      coldBank: true,
      coldInstrumentBank: true,
    });
    expect(instruments.csdText).toContain(';@blue-live-mixer-instr-v1');
    expect(instruments.csdText).toContain(
      'instr +blueMixerColdRunner15\nendin\nblueMixerColdDef15:InstrDef init nstrnum("blueMixerColdRunner15")\nblueMixerColdInstr15@global:Instr = create(blueMixerColdDef15)',
    );
    expect(instruments.csdText).toContain('kMixColdSlot = -18 - kMixEntry');
    expect(instruments.csdText).toContain(
      'gaBlueMixerColdIn1_15 = aMixIn1\ngaBlueMixerColdIn2_15 = aMixIn2\nkMixColdStatus perf blueMixerColdInstr15',
    );
    expect(instruments.csdText).toContain('aMixWet2 = gaBlueMixerColdOut2_15');
    expect(instruments.csdText).toContain(
      'if kMixColdStatus != 0 then\nkMixColdOk = 0\naMixWet1 = aMixIn1\naMixWet2 = aMixIn2\nendif',
    );
    expect(instruments.csdText).toContain(
      'if kMixColdOk == 1 then\nkMixComplete blueMixerEnd\nendif',
    );
    expect(instruments.csdText).toContain(
      'instr +blueMixerColdCleanup15\nxtratim 0\ndelete blueMixerColdInstr15\nblueMixerColdReleased 15\nendin',
    );
    expect(instruments.liveMixer?.coldInstrumentBank).toBe(true);
    expect(cold.liveMixer?.coldInstrumentBank).toBe(false);
    expect(instruments.startupDependencySignature).not.toBe(cold.startupDependencySignature);
    expect(cold.startupDependencySignature).not.toBe(ordinary.startupDependencySignature);
    channel.getPreEffects().push(shape);
    expect(
      data.toRealtimePlaybackCSD(undefined, false, undefined, { coldBank: true })
        .startupDependencySignature,
    ).toBe(cold.startupDependencySignature);
  });

  it('generates cold banks and matching effect bodies through output 256', () => {
    const { data, channel, shape } = makeLiveMixerFixture(256);
    channel.getPreEffects().length = 0;
    const render = data.toRealtimePlaybackCSD(undefined, false, undefined, {
      coldBank: true,
      coldInstrumentBank: true,
    });
    expect(render.liveMixer).toMatchObject({ channelCount: 256, coldInstrumentBank: true });
    expect(render.csdText).toContain('aMixWet256 perf blueMixerCold15, aMixIn1');
    expect(render.csdText).toContain('gaBlueMixerColdIn256_15 = aMixIn256');
    expect(render.csdText).toContain('aMixWet256 = gaBlueMixerColdOut256_15');
    const cold = compileLiveMixerEffect(shape, { beat: 0 });
    expect(cold).toMatchObject({ inputs: 256, outputs: 256 });
    expect(cold.instrumentDefinition).toContain('ain256 = gaBlueMixerColdIn256');
    expect(cold.instrumentDefinition).toContain('gaBlueMixerColdOut256 = aout256');
  });

  it('keeps first-insert and disabled positions out of immutable startup dependencies', async () => {
    const { data, channel, shape } = makeLiveMixerFixture(4);
    channel.getPreEffects().length = 0;
    const empty = await data.toRealtimePlaybackCSDAsync(undefined, undefined, false, undefined, {});
    expect(empty.liveMixer!.channelCount).toBe(4);
    expect(empty.liveMixer!.sites[0]!.entries).toEqual([]);
    expect(empty.csdText).toContain('aMixWet1, aMixWet2, aMixWet3, aMixWet4 perf');
    shape.setEnabled(false);
    channel.getPreEffects().push(shape);
    const disabled = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(disabled.liveMixer!.sites[0]!.entries[0]).toMatchObject({ enabled: false, slot: null });
    shape.setEnabled(true);
    const inserted = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(inserted.startupDependencySignature).toBe(empty.startupDependencySignature);
    expect(inserted.liveMixer!.sites[0]!.entries[0]).toMatchObject({ enabled: true, slot: 0 });

    (data.getArrangement().getArrangement()[0]!.instr as GenericInstrument).setText('out 0.125');
    expect(
      data.toRealtimePlaybackCSD(undefined, false, undefined, {}).startupDependencySignature,
    ).not.toBe(empty.startupDependencySignature);
  });
});
