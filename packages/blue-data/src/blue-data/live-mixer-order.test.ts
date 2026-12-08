import { describe, expect, it } from 'vite-plus/test';
import { GenericInstrument } from '../instruments/generic-instrument';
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
    const { data, channel, shape } = makeLiveMixerFixture();
    // The first echo has state. The adjacent arithmetic effect can start again.
    let rendered = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(rendered.csdText).toMatch(/^;@blue-live-mixer-reactivate 1 2 3$/m);
    shape.setCode('aout1 = ain1 * gaRuntimeOther\naout2 = ain2');
    rendered = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(rendered.csdText).toMatch(/^;@blue-live-mixer-reactivate 2 3$/m);

    channel.getPreEffects().length = 0;
    expect(data.toRealtimePlaybackCSD(undefined, false, undefined, {}).csdText).not.toContain(
      ';@blue-live-mixer-cold-v1',
    );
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
