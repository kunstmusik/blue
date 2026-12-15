import { describe, expect, it, vi } from 'vite-plus/test';
import { BlueData, GenericInstrument, mapMidiTrigger } from '@blue/data';
import { ProjectMidiInput } from './project-midi-input';
import { createDeferred } from './project-history-test-support';
import { ProjectPerformance } from './project-performance';
import { isPerformanceNote } from './ipc/project-performance';
import type { BlueLiveNoteTriggerRequest } from '../shared/project-editor';
import type { ProjectInputBatch, ProjectInputRelease } from '@blue/engine-client';

const press: BlueLiveNoteTriggerRequest = {
  type: 'noteOn',
  channel: 0,
  midiNote: 60,
  velocity: 79,
  source: 'mouse',
  liveSessionId: 2,
  pressId: 1,
  inputEpoch: '1',
};
function setup() {
  const data = new BlueData();
  data.getArrangement().addInstrumentWithId(new GenericInstrument(), '7');
  const send = vi.fn(async ({ identity }: ProjectInputBatch) => ({
    ok: true as const,
    receipt: { identity, disposition: 'admitted' as const, diagnostic: '' },
  }));
  const release = vi.fn(async ({ identity }: ProjectInputRelease) => ({
    ok: true as const,
    receipt: { identity, disposition: 'cancelled' as const, diagnostic: '' },
  }));
  const input = new ProjectPerformance({
    transport: {
      owner: { sessionId: 3n, generation: 1n },
      isCurrent: () => true,
      client: {
        projectInputBatch: send,
        projectInputRelease: release,
        projectInputPanic: vi.fn(),
        readProjectInputReceipts: vi.fn(),
      },
    },
    generation: 2,
    retain: () => vi.fn(),
    fault: vi.fn(),
    diagnostic: vi.fn(),
    snapshot: () => ({ sampleRate: 48000, appliedRevision: 1n }),
    targets: () => [
      { kind: 'orchestra', assignmentId: '7', runtimeInstrumentId: '7' },
      { kind: 'orchestra', assignmentId: 'named', runtimeInstrumentId: 'Bell' },
      ...Array.from({ length: 18 }, (_, i) => ({
        kind: 'track' as const,
        trackId: 'track' + i,
        runtimeInstrumentId: 100 + i,
      })),
    ],
  });
  const midiInput = new ProjectMidiInput(input);
  return {
    data,
    input,
    send,
    release,
    trigger: (request: Partial<BlueLiveNoteTriggerRequest>) =>
      midiInput.trigger(data, 6n, { ...press, ...request }, () => true),
  };
}

describe('Live input on the installed project catalog', () => {
  it.each([
    [undefined, 7.06],
    [{ kind: 'channel', channel: 0 }, 7.06],
    [{ kind: 'track', trackId: 'track17' }, 117.06],
    [{ kind: 'orchestra', assignmentId: '7' }, 7.06],
    [{ kind: 'orchestra', assignmentId: 'named' }, 'Bell'],
  ] as const)(
    'resolves %j and releases the exact token after focus changes',
    async (target, instrument) => {
      const { trigger, send, release, data } = setup();
      expect(await trigger({ target })).toEqual({ ok: true });
      const row = send.mock.calls[0]![0].rows[0]!;
      const mapped = mapMidiTrigger(data.getMidiInputProcessor(), press);
      expect(row).toMatchObject({
        instrument,
        duration: -1,
        pfields: [Number(mapped.mappedPitchValue), Number(mapped.mappedAmplitudeValue)],
      });
      await trigger({ type: 'noteOff', target: { kind: 'track', trackId: 'unrelated' } });
      await trigger({ type: 'noteOff' });
      expect(release).toHaveBeenCalledOnce();
      expect(release.mock.calls[0]![0]).toMatchObject({ owner: 6n, token: row.token });
    },
  );
  it('rejects disabled, missing, malformed and stale requests without fallback', async () => {
    const { input, trigger, send } = setup();
    for (const request of [
      { channel: 10 },
      { target: { kind: 'track', trackId: 'missing' } },
      { target: { kind: 'orchestra', assignmentId: 'disabled' } },
      { liveSessionId: 1 },
      { liveSessionId: undefined },
    ] as const)
      expect((await trigger(request)).ok).toBe(false);
    for (const request of [
      { channel: 17 },
      { target: { kind: 'channel', channel: 1 } },
      { midiNote: 60.5 },
      { velocity: -1 },
      { source: 'fake' },
    ])
      expect(isPerformanceNote({ ...press, ...request })).toBe(false);
    input.dispose();
    expect((await trigger({})).ok).toBe(false);
    expect(send).not.toHaveBeenCalled();
  });
  it('keeps same-pitch press IDs separate and releases them before admission replies', async () => {
    const { trigger, input, send, release } = setup();
    const admitted = createDeferred<Awaited<ReturnType<typeof send>>>();
    send.mockReturnValueOnce(admitted.promise);
    const first = trigger({ pressId: 17 });
    expect(await trigger({ pressId: 18 })).toEqual({ ok: true });
    expect(await trigger({ type: 'noteOff', pressId: 17 })).toEqual({ ok: true });
    const [a, b] = send.mock.calls.map(([batch]) => batch);
    expect(a?.rows[0]?.token).not.toBe(b?.rows[0]?.token);
    expect(release).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ token: a?.rows[0]?.token }),
      expect.any(Function),
    );
    admitted.resolve({
      ok: true,
      receipt: { identity: a!.identity, disposition: 'admitted', diagnostic: '' },
    });
    await first;
    expect(await trigger({ type: 'noteOff', pressId: 18 })).toEqual({ ok: true });
    expect(release.mock.calls[1]?.[0].token).toBe(b?.rows[0]?.token);
    input.dispose();
  });

  it('exposes engine rejection without claiming a sounding note', async () => {
    const { input, trigger, send } = setup();
    send.mockImplementationOnce(
      async ({ identity }) =>
        ({
          ok: true,
          receipt: { identity, disposition: 'rejected', diagnostic: 'No assigned target' },
        }) as never,
    );
    expect(await trigger({})).toEqual({ ok: false, message: 'No assigned target' });
    expect(input.active).toBe(false);
  });
});
