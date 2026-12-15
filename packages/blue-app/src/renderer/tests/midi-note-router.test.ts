import { describe, expect, it, vi } from 'vite-plus/test';
import { MidiNoteRouter, type BlueLiveTriggerFn } from '../services/midi-note-router';

function makeRouter(
  opts: {
    active?: boolean;
    trigger?: BlueLiveTriggerFn;
  } = {},
) {
  const active = opts.active ?? true;
  const trigger = opts.trigger ?? defaultTrigger;
  const calls: {
    type: 'noteOn' | 'noteOff';
    midiNote: number;
    channel: number;
    source: string;
    sourceId?: string;
  }[] = [];
  const triggerWrapper = async (request: Parameters<BlueLiveTriggerFn>[0]) => {
    calls.push({
      type: request.type,
      midiNote: request.midiNote,
      channel: request.channel,
      source: request.source,
      sourceId: request.sourceId,
    });
    return trigger(request);
  };
  const router = new MidiNoteRouter({
    trigger: triggerWrapper,
    isLiveActive: () => active,
  });
  return { router, calls };
}

const defaultTrigger = async () => ({ ok: true });

describe('MidiNoteRouter', () => {
  it('rejects out-of-range channels/notes/velocities', async () => {
    const { router } = makeRouter();
    const r1 = await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: -1,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(r1.accepted).toBe(false);
    const r2 = await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 200,
      velocity: 100,
      timestamp: 0,
    });
    expect(r2.accepted).toBe(false);
    const r3 = await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 200,
      timestamp: 0,
    });
    expect(r3.accepted).toBe(false);
  });

  it('normalizes hardware note-on velocity zero to note-off', async () => {
    const trigger = async (req: { type: 'noteOn' | 'noteOff' }) => ({ ok: true });
    const { router, calls } = makeRouter({ trigger });
    const res = await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 0,
    });
    expect(res.accepted).toBe(true);
    // velocity-zero note-on from hardware should not create a noteOn trigger.
    expect(calls.find((c) => c.type === 'noteOn')).toBeUndefined();
  });

  it('routes two overlapping hardware presses at the same pitch and cancels before acknowledgement', async () => {
    const start = Promise.withResolvers<{ ok: boolean }>();
    const trigger = vi.fn((request: Parameters<BlueLiveTriggerFn>[0]) =>
      request.type === 'noteOn' ? start.promise : Promise.resolve({ ok: true }),
    );
    const router = new MidiNoteRouter({ trigger, isLiveActive: () => true });
    const press = {
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:device',
      deviceId: 'device',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    } as const;
    const first = router.routeNote(press);
    const second = router.routeNote(press);
    await router.routeNote({ ...press, type: 'noteOff', velocity: 0 });
    const requests = trigger.mock.calls.map(([req]) => req);
    expect(requests.map((r) => r.type)).toEqual(['noteOn', 'noteOn', 'noteOff']);
    expect(requests[0]?.pressId).not.toBe(requests[1]?.pressId);
    expect(requests[2]?.pressId).toBe(requests[0]?.pressId);
    start.resolve({ ok: true });
    await Promise.all([first, second]);
    await router.releaseSource(press.sourceId);
    expect(trigger.mock.calls.at(-1)?.[0].pressId).toBe(requests[1]?.pressId);
    expect(router.heldCount).toBe(0);
  });

  it('releases two sources at equal pitch independently', async () => {
    const { router, calls } = makeRouter();
    // Same channel/note from two sources
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'virtual-keyboard:mouse:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(calls.filter((c) => c.type === 'noteOn')).toHaveLength(2);

    // The hardware release leaves the matching mouse press active.
    await router.routeNote({
      type: 'noteOff',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 0,
    });
    const noteOffs = calls.filter((c) => c.type === 'noteOff');
    expect(noteOffs).toHaveLength(1);

    // The mouse release addresses its own press.
    await router.routeNote({
      type: 'noteOff',
      sourceKind: 'mouse',
      sourceId: 'virtual-keyboard:mouse:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 0,
    });
    const final = calls.filter((c) => c.type === 'noteOff');
    expect(final).toHaveLength(2);
  });

  it('is idempotent for repeated note-ons of the same virtual key', async () => {
    const { router, calls } = makeRouter();
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'computer',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'computer',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(calls.filter((c) => c.type === 'noteOn')).toHaveLength(1);
  });

  it('pairs a rejected hardware attack with its own release before an overlapping accepted pitch', async () => {
    const trigger = vi
      .fn<BlueLiveTriggerFn>()
      .mockResolvedValue({ ok: true })
      .mockResolvedValueOnce({ ok: false });
    const router = new MidiNoteRouter({ trigger, isLiveActive: () => true });
    const press = {
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:device',
      deviceId: 'device',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    } as const;
    expect((await router.routeNote(press)).accepted).toBe(false);
    expect(router.heldCount).toBe(0);
    expect((await router.routeNote(press)).accepted).toBe(true);
    await router.routeNote({ ...press, type: 'noteOff', velocity: 0 });
    expect(trigger.mock.calls.filter(([event]) => event.type === 'noteOff')).toHaveLength(0);
    expect(router.heldCount).toBe(1);
    await router.routeNote({ ...press, type: 'noteOff', velocity: 0 });
    expect(trigger.mock.calls.at(-1)?.[0].pressId).toBe(trigger.mock.calls[1]?.[0].pressId);
    expect(router.heldCount).toBe(0);
  });

  it('release for an unknown source key is a no-op', async () => {
    const { router, calls } = makeRouter();
    await router.routeNote({
      type: 'noteOff',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 0,
    });
    expect(calls).toHaveLength(0);
  });

  it('releaseSource releases only that source and leaves peers held', async () => {
    const { router, calls } = makeRouter();
    // Hold the same note from two sources, then release only the hardware source.
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'virtual-keyboard:mouse:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.releaseSource('midi:a');
    expect(calls.filter((c) => c.type === 'noteOff')).toMatchObject([{ sourceId: 'midi:a' }]);
    expect(router.heldCount).toBe(1);

    await router.routeNote({
      type: 'noteOff',
      sourceKind: 'mouse',
      sourceId: 'virtual-keyboard:mouse:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 0,
    });
    expect(calls.filter((c) => c.type === 'noteOff')).toHaveLength(2);
    expect(router.heldCount).toBe(0);
  });

  it('sends note-off before an in-flight note-on is acknowledged', async () => {
    let resolveNoteOn: (() => void) | null = null;
    const trigger = vi.fn(async (req: { type: 'noteOn' | 'noteOff' }) => {
      if (req.type === 'noteOn') {
        await new Promise<void>((resolve) => {
          resolveNoteOn = resolve;
        });
      }
      return { ok: true };
    });
    const { router } = makeRouter({ trigger });

    const noteOn = router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    const noteOff = router.routeNote({
      type: 'noteOff',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 1,
    });
    await Promise.resolve();
    expect(trigger).toHaveBeenCalledTimes(2);

    resolveNoteOn?.();
    await Promise.all([noteOn, noteOff]);
    expect(trigger.mock.calls.map(([request]) => request.type)).toEqual(['noteOn', 'noteOff']);
    expect(router.heldCount).toBe(0);
  });

  it('failed note-on does not create cleanup debt', async () => {
    const trigger = async (req: { type: 'noteOn' | 'noteOff' }) =>
      req.type === 'noteOn' ? { ok: false, message: 'unmapped channel' } : { ok: true };
    const { router } = makeRouter({ trigger });
    const r = await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(r.accepted).toBe(false);
    expect(router.heldCount).toBe(0);
  });

  it('releaseAll emits a scoped end for each press', async () => {
    const { router, calls } = makeRouter();
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:b',
      deviceId: 'b',
      channel: 0,
      midiNote: 64,
      velocity: 100,
      timestamp: 0,
    });
    await router.releaseAll();
    expect(calls.filter((c) => c.type === 'noteOff')).toHaveLength(2);
    expect(router.heldCount).toBe(0);
  });
});

describe('MidiNoteRouter target-aware routing (Spec 067)', () => {
  type TriggerRecord = {
    type: 'noteOn' | 'noteOff';
    midiNote: number;
    channel: number;
    target?: { kind: string };
    liveSessionId?: number;
    sourceId?: string;
  };

  function makeTargetRouter(
    opts: {
      resolveTarget?: (
        channel: number,
      ) => { target: { kind: string; [k: string]: unknown }; liveSessionId: number } | null;
      triggerOk?: (req: TriggerRecord) => boolean;
    } = {},
  ) {
    const calls: TriggerRecord[] = [];
    const resolveTarget =
      opts.resolveTarget ??
      ((channel: number) => ({
        target: { kind: 'channel', channel },
        liveSessionId: 1,
      }));
    const triggerOk = opts.triggerOk ?? (() => true);
    const trigger = async (req: Parameters<BlueLiveTriggerFn>[0]) => {
      const record: TriggerRecord = {
        type: req.type,
        midiNote: req.midiNote,
        channel: req.channel,
        target: req.target as { kind: string } | undefined,
        liveSessionId: req.liveSessionId,
        sourceId: req.sourceId,
      };
      calls.push(record);
      return triggerOk(record) ? { ok: true } : { ok: false, message: 'rejected' };
    };
    const router = new MidiNoteRouter({
      trigger,
      isLiveActive: () => true,
      resolveTarget,
    });
    return { router, calls };
  }

  const defaultTrigger = async () => ({ ok: true });

  it('resolves the target at note-on and forwards it with the live session id', async () => {
    const { router, calls } = makeTargetRouter({
      resolveTarget: () => ({ target: { kind: 'track', trackId: 'track-1' }, liveSessionId: 7 }),
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'vk:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(calls).toHaveLength(1);
    expect(calls[0]?.target).toEqual({ kind: 'track', trackId: 'track-1' });
    expect(calls[0]?.liveSessionId).toBe(7);
  });

  it('retains the note-on target on the matching note-off', async () => {
    let session = 1;
    const { router, calls } = makeTargetRouter({
      resolveTarget: () => ({
        target: { kind: 'track', trackId: 'track-1' },
        liveSessionId: session,
      }),
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'vk:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    // Simulate a focus/session change before note-off.
    session = 2;
    await router.routeNote({
      type: 'noteOff',
      sourceKind: 'mouse',
      sourceId: 'vk:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 1,
    });
    const off = calls.find((c) => c.type === 'noteOff');
    expect(off?.target).toEqual({ kind: 'track', trackId: 'track-1' });
    expect(off?.liveSessionId).toBe(1); // retained from note-on, not the current session
  });

  it('keeps equal pitches on different targets independent', async () => {
    const { router, calls } = makeTargetRouter({
      resolveTarget: (channel) =>
        channel === 0
          ? { target: { kind: 'track', trackId: 'track-a' }, liveSessionId: 1 }
          : { target: { kind: 'track', trackId: 'track-b' }, liveSessionId: 1 },
    });
    // Same pitch, two different targets — two independent note-ons.
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:b',
      deviceId: 'b',
      channel: 1,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(calls.filter((c) => c.type === 'noteOn')).toHaveLength(2);
    expect(router.heldCount).toBe(2);
  });

  it('multiple sources on the same target/pitch keep separate presses', async () => {
    const { router, calls } = makeTargetRouter({
      resolveTarget: () => ({ target: { kind: 'track', trackId: 'track-a' }, liveSessionId: 1 }),
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'vk:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(calls.filter((c) => c.type === 'noteOn')).toHaveLength(2);
    expect(router.heldCount).toBe(2);
  });

  it('source cleanup emits an exact release for each input channel', async () => {
    const { router, calls } = makeTargetRouter({
      resolveTarget: () => ({ target: { kind: 'track', trackId: 'track-a' }, liveSessionId: 1 }),
    });
    // A hardware source may hold the same target/pitch on more than one input channel.
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:shared',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:shared',
      deviceId: 'a',
      channel: 1,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });

    await router.releaseSource('midi:shared');

    expect(calls.filter((c) => c.type === 'noteOff')).toHaveLength(2);
    expect(calls.find((c) => c.type === 'noteOff')?.target).toEqual({
      kind: 'track',
      trackId: 'track-a',
    });
    expect(router.heldCount).toBe(0);
  });

  it('rejects silently when no target resolves and creates no held state', async () => {
    const { router, calls } = makeTargetRouter({ resolveTarget: () => null });
    const res = await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'vk:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(res.accepted).toBe(false);
    expect(router.heldCount).toBe(0);
    expect(calls).toHaveLength(0);
  });

  it('failed note-on creates no held state or aggregate entry', async () => {
    const { router, calls } = makeTargetRouter({
      resolveTarget: () => ({ target: { kind: 'track', trackId: 'track-x' }, liveSessionId: 1 }),
      triggerOk: (req) => req.type !== 'noteOn',
    });
    const res = await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'vk:mouse',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    expect(res.accepted).toBe(false);
    expect(router.heldCount).toBe(0);
    expect(calls).toHaveLength(1);
  });

  it('releaseSource emits the stored target on final release after a focus change', async () => {
    let current: { kind: string; [k: string]: unknown } = { kind: 'track', trackId: 'track-a' };
    const { router, calls } = makeTargetRouter({
      resolveTarget: () => ({ target: current, liveSessionId: 1 }),
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    current = { kind: 'orchestra', assignmentId: 'orchestra-b' }; // focus changed across target kinds
    await router.releaseSource('midi:a');
    const off = calls.find((c) => c.type === 'noteOff');
    expect(off?.target).toEqual({ kind: 'track', trackId: 'track-a' }); // original target
  });

  it('Direct Channel mode uses the event channel and does not retarget held notes on mode change', async () => {
    let mode: 'focus' | 'channel' = 'focus';
    const { router, calls } = makeTargetRouter({
      resolveTarget: (channel) =>
        mode === 'channel'
          ? { target: { kind: 'channel', channel }, liveSessionId: 1 }
          : { target: { kind: 'track', trackId: 'track-1' }, liveSessionId: 1 },
    });
    // Start a note in focus mode (targets track-1).
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'vk:m',
      deviceId: null,
      channel: 2,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    // Switch to channel mode while held.
    mode = 'channel';
    // The matching note-off must still release the original track-1 target.
    await router.routeNote({
      type: 'noteOff',
      sourceKind: 'mouse',
      sourceId: 'vk:m',
      deviceId: null,
      channel: 2,
      midiNote: 60,
      velocity: 0,
      timestamp: 1,
    });
    const off = calls.find((c) => c.type === 'noteOff');
    expect(off?.target).toEqual({ kind: 'track', trackId: 'track-1' });
  });
});

describe('MidiNoteRouter lifecycle stress (Spec 067 US4)', () => {
  type TriggerRecord = {
    type: 'noteOn' | 'noteOff';
    midiNote: number;
    target?: { kind: string };
    liveSessionId?: number;
    sourceId?: string;
  };

  function makeStressRouter(
    resolveTarget: (
      channel: number,
    ) => { target: { kind: string; [k: string]: unknown }; liveSessionId: number } | null,
  ) {
    const calls: TriggerRecord[] = [];
    const trigger = async (req: Parameters<BlueLiveTriggerFn>[0]) => {
      calls.push({
        type: req.type,
        midiNote: req.midiNote,
        target: req.target as { kind: string } | undefined,
        liveSessionId: req.liveSessionId,
        sourceId: req.sourceId,
      });
      return { ok: true };
    };
    const router = new MidiNoteRouter({
      trigger,
      isLiveActive: () => true,
      resolveTarget,
    });
    return { router, calls };
  }
  const defaultTrigger = async () => ({ ok: true });

  it('focus change between note-on and note-off keeps the release on the original target', async () => {
    let trackId = 'track-a';
    const { router, calls } = makeStressRouter(() => ({
      target: { kind: 'track', trackId },
      liveSessionId: 1,
    }));
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    trackId = 'track-b';
    await router.routeNote({
      type: 'noteOff',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 0,
      timestamp: 1,
    });
    const off = calls.find((c) => c.type === 'noteOff');
    expect(off?.target).toEqual({ kind: 'track', trackId: 'track-a' });
  });

  it('equal pitch across two targets releases only the targeted one', async () => {
    const { router, calls } = makeStressRouter((channel) => ({
      target: channel === 0 ? { kind: 'track', trackId: 'a' } : { kind: 'track', trackId: 'b' },
      liveSessionId: 1,
    }));
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:a',
      deviceId: 'a',
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    await router.routeNote({
      type: 'noteOn',
      sourceKind: 'hardware',
      sourceId: 'midi:b',
      deviceId: 'b',
      channel: 1,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    });
    // Release only source a (target a); target b must keep sounding.
    await router.releaseSource('midi:a');
    const offs = calls.filter((c) => c.type === 'noteOff');
    expect(offs).toHaveLength(1);
    expect(offs[0]?.target).toEqual({ kind: 'track', trackId: 'a' });
    expect(router.heldCount).toBe(1);
  });

  it('100-cycle focus/switch/release leaves no stuck notes', async () => {
    const { router } = makeStressRouter((channel) => ({
      target: { kind: 'track', trackId: `track-${channel}` },
      liveSessionId: 1,
    }));
    for (let i = 0; i < 100; i++) {
      await router.routeNote({
        type: 'noteOn',
        sourceKind: 'hardware',
        sourceId: `midi:${i}`,
        deviceId: `${i}`,
        channel: i % 16,
        midiNote: 60,
        velocity: 100,
        timestamp: i,
      });
      await router.releaseSource(`midi:${i}`);
    }
    expect(router.heldCount).toBe(0);
  });

  it('a late failed admission cannot delete a replacement press', async () => {
    const old = Promise.withResolvers<{ ok: boolean }>();
    const trigger = vi
      .fn<BlueLiveTriggerFn>()
      .mockResolvedValue({ ok: true })
      .mockReturnValueOnce(old.promise);
    let session = 1;
    const router = new MidiNoteRouter({
      trigger,
      isLiveActive: () => true,
      resolveTarget: (channel) => ({
        target: { kind: 'channel', channel },
        liveSessionId: session,
      }),
    });
    const event = {
      type: 'noteOn',
      sourceKind: 'mouse',
      sourceId: 'vk:m',
      deviceId: null,
      channel: 0,
      midiNote: 60,
      velocity: 100,
      timestamp: 0,
    } as const;
    const first = router.routeNote(event);
    await router.releaseAll();
    session++;
    await router.routeNote(event);
    old.resolve({ ok: false });
    await first;
    expect(router.heldCount).toBe(1);
    await router.routeNote({ ...event, type: 'noteOff' });
    const [before, oldOff, after, currentOff] = trigger.mock.calls.map(([request]) => request);
    expect(oldOff?.liveSessionId).toBe(1);
    expect(oldOff?.pressId).toBe(before?.pressId);
    expect(currentOff?.liveSessionId).toBe(2);
    expect(currentOff?.pressId).toBe(after?.pressId);
    expect(after?.pressId).not.toBe(before?.pressId);
    expect(router.heldCount).toBe(0);
  });
});
