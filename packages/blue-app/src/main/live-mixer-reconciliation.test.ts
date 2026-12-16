import { describe, expect, it, vi } from 'vite-plus/test';
import { MIXER_BYPASS_TOKEN_FLAG } from '@blue/engine-client';
import type {
  EngineClient,
  MixerRevisionCandidate,
  MixerRoutingCandidate,
  MixerRevisionFence,
  MixerRevisionReply,
  MixerRevisionStatus,
  MixerStringWrite,
  MixerNumberWrite,
} from '@blue/engine-client';
import {
  LiveMixerReconciliation,
  type MixerEndpoint,
  type MixerEndpointEntry,
} from './live-mixer-reconciliation';
import { createDeferred } from './project-history-test-support';

const effect = (id: string): MixerEndpointEntry => ({
  id,
  kind: 'effect',
  enabled: true,
  hasDsp: true,
  definitionKey: 'definition',
  name: id,
});
const a = effect('delay');
const b = effect('filter');
const c = effect('waveshaper');
const cold = effect('unknown insert');
const coldCopy = (value: number, text: string): MixerEndpointEntry => {
  const numeric = { id: 'gain', channel: 'gk_copy', value };
  const string = { id: 'same-widget-id', channel: 'gS_copy', value: text };
  return {
    ...effect('copy'),
    numericBindings: new Map([[numeric.id, numeric.channel]]),
    numericValues: [numeric],
    stringBindings: [string],
    cold: {
      stereo: true,
      opcode: 'blueCold_copy',
      source: 'opcode blueCold_copy, aa, aa\nendop',
      numeric: [numeric],
      strings: [string],
    },
  };
};
const send: MixerEndpointEntry = {
  id: 'send',
  kind: 'send',
  enabled: true,
  definitionKey: 'return',
};

const mix = (
  first: readonly MixerEndpointEntry[],
  second: readonly MixerEndpointEntry[] = [],
): MixerEndpoint => [
  { key: 'track:pre', entries: first },
  { key: 'master:post', entries: second },
];
const applied = (audibleRevision: bigint, frame = 384n): MixerRevisionReply => ({
  ok: true,
  receipt: { outcome: 'applied', audibleRevision, sampleFrame: frame, order: 0 },
});

const status: MixerRevisionStatus = {
  configured: true,
  ready: true,
  tail: true,
  cold: false,
  engineGeneration: 20n,
  audibleRevision: 0n,
  maxSites: 512,
  maxEntries: 2048,
  maxReceipts: 128,
};

function observed(
  audibleRevision: bigint,
  chains: number[][],
  desiredRevision = 6n,
  requestId = 1n,
) {
  return {
    ok: true as const,
    status: {
      ...status,
      audibleRevision,
      frame: 512n,
      sampleRate: 48000,
      snapshot: {
        activeOwners: 3,
        highWater: 3,
        residentOwners: 3,
        released: 0n,
        documentId: 'project-id',
        chains,
        lastApplied: { requestId, desiredRevision, sampleFrame: 384n, order: 0 },
      },
    },
  };
}

function setup(
  endpoint = mix([a, send, b, c]),
  scopedControls = false,
  cold = false,
  options: Pick<
    ConstructorParameters<typeof LiveMixerReconciliation>[0],
    'stageColdAutomation' | 'supportsColdInstruments' | 'onOwnershipConfirmed'
  > & { readonly statefulStartup?: boolean } = {},
) {
  let isCurrent = true;
  let revision = 0n;
  const initialA = endpoint.flatMap(({ entries }) => entries).find(({ id }) => id === a.id) ?? a;
  const client = {
    setChannels: vi.fn<EngineClient['setChannels']>(async () => ({ ok: true, message: '' })),
    writeMixerString: vi.fn<
      (update: MixerStringWrite, canSend?: () => boolean) => Promise<MixerRevisionReply>
    >(async () => ({ ok: true, receipt: { outcome: 'prepared', audibleRevision: revision } })),
    writeMixerNumber: vi.fn<
      (update: MixerNumberWrite, canSend?: () => boolean) => Promise<MixerRevisionReply>
    >(async () => ({ ok: true, receipt: { outcome: 'prepared', audibleRevision: revision } })),
    getMixerRevisionStatus: vi.fn<
      () => Promise<{ ok: false; message: string } | { ok: true; status: MixerRevisionStatus }>
    >(async () => ({ ok: false, message: 'not available' })),
    prepareMixerRevision: vi.fn<(_: MixerRevisionCandidate) => Promise<MixerRevisionReply>>(
      async () => ({
        ok: true,
        receipt: { outcome: 'prepared', audibleRevision: revision },
      }),
    ),
    publishMixerRevision: vi.fn<
      (fence: MixerRevisionFence, canSend?: () => boolean) => Promise<MixerRevisionReply>
    >(async () => applied(++revision)),
    cancelMixerRevision: vi.fn(async (): Promise<MixerRevisionReply> => ({
      ok: true,
      receipt: { outcome: 'cancelled', audibleRevision: revision },
    })),
    inspectMixerRevision: vi.fn(async (): Promise<MixerRevisionReply> => applied(revision)),
  };
  const issue = vi.fn();
  const reconciliation = new LiveMixerReconciliation({
    endpoint,
    revision: 5,
    documentId: 'project-id',
    owners: new Map([
      [
        a.id,
        {
          token: 0,
          entry: initialA,
          reactivatable: !options.statefulStartup,
          bindings: new Map([['gain', 'gk_delay']]),
          strings: new Map([['same-widget-id', 'gS_delay']]),
        },
      ],
      [
        b.id,
        {
          token: 1,
          entry: b,
          reactivatable: true,
          bindings: new Map([['gain', 'gk_filter']]),
          strings: new Map([['same-widget-id', 'gS_filter']]),
        },
      ],
      [c.id, { token: 2, entry: c, reactivatable: true }],
      [send.id, { token: 1025, entry: send }],
    ]),
    isCurrent: () => isCurrent,
    wait: async () => {},
    onIssue: issue,
    status: {
      ...status,
      cold,
      stringControls: scopedControls,
      coldControls: cold && scopedControls,
    },
    ...options,
    client,
  });
  return {
    client,
    issue,
    reconciliation,
    end: () => {
      isCurrent = false;
    },
  };
}

describe('live mixer reconciliation', () => {
  it('bypasses an insert without changing its definition and restores values on re-enable', async () => {
    const { client, reconciliation, issue } = setup(mix([a, b, c]), true, true);
    const restored = { ...a, numericValues: [{ id: 'gain', value: 0.25 }] };
    reconciliation.commit(6, mix([{ ...a, enabled: false }, b, c]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0].chains).toEqual([
      [MIXER_BYPASS_TOKEN_FLAG, 1, 2],
      [],
    ]);
    reconciliation.commit(7, mix([restored, b, c]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0].chains).toEqual([[0, 1, 2], []]);
    expect(client.writeMixerNumber.mock.lastCall?.[0]).toMatchObject({
      token: 0,
      channel: 'gk_delay',
      value: 0.25,
    });
    expect(issue).not.toHaveBeenCalled();
  });

  it('prepares an initially bypassed effect once and retains it while disabled', async () => {
    const insert = coldCopy(0.2, 'delay.wav');
    const off = { ...insert, enabled: false };
    const { client, reconciliation, issue } = setup(mix([a, off, b]), true, true);
    reconciliation.commit(6, mix([a, insert, b]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      chains: [[0, 3, 1], []],
      coldOwners: [{ slot: 3 }],
    });
    reconciliation.commit(7, mix([a, off, b]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0].chains).toEqual([
      [0, MIXER_BYPASS_TOKEN_FLAG | 3, 1],
      [],
    ]);

    reconciliation.commit(8, mix([a, coldCopy(0.7, 'new.wav'), b]));
    await reconciliation.settled();
    expect(client.getMixerRevisionStatus).not.toHaveBeenCalled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).not.toHaveProperty('coldOwners');
    expect(client.writeMixerNumber.mock.lastCall?.[0]).toMatchObject({ token: 3, value: 0.7 });
    expect(client.writeMixerString.mock.lastCall?.[0]).toMatchObject({
      token: 3,
      value: 'new.wav',
    });
    expect(issue).not.toHaveBeenCalled();
  });

  it('does not attach a retired processor when Undo restores it bypassed', async () => {
    const insert = coldCopy(0.2, 'delay.wav');
    const off = { ...insert, enabled: false };
    const { client, reconciliation } = setup(mix([a, b]), true, true);
    for (const [i, next] of [mix([a, b, insert]), mix([a, b, off]), mix([a, b])].entries()) {
      reconciliation.commit(6 + i, next);
      await reconciliation.settled();
    }
    reconciliation.commit(9, mix([a, b, off]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision).toHaveBeenCalledTimes(3);
    reconciliation.commit(10, mix([a, b, insert]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      chains: [[0, 1, 3], []],
      coldOwners: [{ slot: 3 }],
    });
  });

  it('keeps new routing pending while adopting independent edits on running strips', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]));
    const room = { key: 'room:pre', entries: [cold] };
    const commit = async (revision: number, endpoint: MixerEndpoint) => {
      reconciliation.commit(revision, endpoint);
      await reconciliation.settled();
      return issue.mock.lastCall?.[0].detail;
    };
    const pending = await commit(6, [...mix([a, b, c]), { ...room, entries: [] }]);
    expect(pending).toMatch(/routing is pending/);
    expect(issue.mock.lastCall?.[0].restartRequired).toBe(true);
    expect(await commit(7, [...mix([a, b, c]), room])).toBe(pending);
    expect(await commit(8, [...mix([a, b, c, send]), room])).toBe(pending);
    expect(client.prepareMixerRevision).not.toHaveBeenCalled();
    expect(await commit(9, [...mix([a, b, send], [c]), room])).toBe(pending);
    expect(client.prepareMixerRevision.mock.calls[0]?.[0].chains).toEqual([[0, 1], [2]]);
    expect(await commit(10, mix([a, b], [c]))).toBeNull();
    expect(client.prepareMixerRevision).toHaveBeenCalledTimes(1);
  });

  it('distinguishes an added Send from an effect definition change and clears it on Undo', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]));
    reconciliation.commit(6, mix([a, b, c, send]));
    await reconciliation.settled();
    expect(issue.mock.lastCall?.[0].detail).toMatch(/Send routing is pending/);
    reconciliation.commit(7, mix([a, b, c]));
    await reconciliation.settled();
    expect(issue.mock.lastCall?.[0].detail).toBeNull();
    expect(client.prepareMixerRevision).not.toHaveBeenCalled();
  });
  it('keeps an excluded insert authored while adopting an independent move and drops only the undone failure', async () => {
    const { client, issue, reconciliation } = setup();
    expect(reconciliation.commit(6, mix([a, send, b, c, cold]))).toBe(true);
    await reconciliation.settled();
    expect(issue.mock.lastCall?.[0]).toMatchObject({
      revision: 6,
      owners: [cold.id],
      detail: expect.stringContaining('unknown insert'),
    });
    expect(client.prepareMixerRevision).not.toHaveBeenCalled();

    reconciliation.commit(7, mix([c, a, send, b, cold]), false, [c.id]);
    await reconciliation.settled();
    expect(client.prepareMixerRevision).toHaveBeenCalledExactlyOnceWith({
      fence: {
        documentId: 'project-id',
        engineGeneration: 20n,
        requestId: 1n,
        baseRevision: 0n,
        desiredRevision: 7n,
      },
      chains: [[2, 0, 1025, 1], []],
    });
    expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id] });

    reconciliation.commit(8, mix([c, a, send, b]));
    await reconciliation.settled();
    expect(issue.mock.lastCall?.[0]).toMatchObject({ revision: 8, detail: null });
    expect(client.publishMixerRevision).toHaveBeenCalledTimes(1);
  });

  it('reports the authored name and actual initializer failure for the invalid member of a Paste', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]), false, true);
    const paste = [
      {
        ...effect('owner-ok'),
        name: 'Concert Echo',
        cold: {
          stereo: true,
          opcode: 'BlueConcert',
          source: 'valid effect',
        },
      },
      {
        ...effect('owner-broken'),
        name: 'Broken Hall',
        cold: {
          stereo: true,
          opcode: 'BlueHall',
          source: 'invalid effect',
        },
      },
    ];
    client.prepareMixerRevision.mockImplementationOnce(async (candidate) => ({
      ok: true,
      receipt: {
        outcome: 'failed',
        audibleRevision: 0n,
        failedColdSlot: candidate.coldOwners?.[1]?.slot,
        detail: 'illegal delay time',
      },
    }));

    const authored = mix([a, b, c, ...paste]);
    expect(reconciliation.commit(6, authored)).toBe(true);
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0].chains).toEqual([[0, 1, 2, 3, 4], []]);
    expect(client.publishMixerRevision).not.toHaveBeenCalled();
    expect(issue).toHaveBeenCalledExactlyOnceWith({
      documentId: 'project-id',
      revision: 6,
      owners: ['owner-broken'],
      detail:
        '“Broken Hall” could not be applied during playback. Illegal delay time. Check the delay time in the effect editor, or undo the edit.',
    });
    expect(reconciliation.commit(7, authored)).toBe(false);
    await reconciliation.settled();
    reconciliation.commit(8, mix([c, a, b, ...paste]), false, [c.id]);
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      chains: [[2, 0, 1], []],
      fence: { baseRevision: 0n },
    });
    expect(client.publishMixerRevision).toHaveBeenCalledTimes(1);
    expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: ['owner-broken'] });
  });

  it.each([
    {
      reason: 'processor-slots',
      detail: 'All private stock mixer racks are still owned',
      scoped: false,
    },
    {
      reason: 'compiler-budget',
      detail: 'The stock Csound compiler allocation budget is full for this performance',
      scoped: true,
    },
    {
      reason: undefined,
      detail: 'The stock Csound private definition cache is full for this performance',
      scoped: false,
    },
  ] as const)(
    'names the affected Paste and gives the right recovery for $detail',
    async ({ reason, detail, scoped }) => {
      const { client, issue, reconciliation } = setup(mix([a, b, c]), true, true);
      const insert = coldCopy(0.2, 'initial.wav');
      const pair = [
        { ...insert, name: 'Echo copy' },
        { ...insert, id: 'other-copy', name: 'Hall copy' },
      ];
      const slotExhausted = reason === 'processor-slots';
      if (slotExhausted) {
        reconciliation.commit(6, mix([a, b]));
        await reconciliation.settled();
      }
      const active = slotExhausted ? [a, b] : [a, b, c];
      const capacity = async (candidate: MixerRevisionCandidate): Promise<MixerRevisionReply> => ({
        ok: true,
        receipt: {
          outcome: 'capacity',
          audibleRevision: candidate.fence.baseRevision,
          detail,
          capacityReason: reason,
          failedColdSlot: scoped ? candidate.coldOwners?.[1]?.slot : undefined,
        },
      });
      client.prepareMixerRevision.mockImplementationOnce(capacity);
      if (slotExhausted) client.prepareMixerRevision.mockImplementationOnce(capacity);
      reconciliation.commit(7, mix([...active, ...pair]));
      await reconciliation.settled();
      expect(client.publishMixerRevision).toHaveBeenCalledTimes(slotExhausted ? 1 : 0);
      expect(issue.mock.lastCall?.[0]).toMatchObject({
        owners: scoped ? [pair[1]!.id] : pair.map(({ id }) => id),
        detail: expect.stringMatching(
          slotExhausted ? /fade.*finish.*try the edit again/i : /reopen project audio.*compiler/i,
        ),
      });
      expect(issue.mock.lastCall?.[0]?.detail).toContain('Hall copy');
      if (slotExhausted) {
        expect(issue.mock.lastCall?.[0]?.detail).toContain('Echo copy');
        reconciliation.commit(8, mix(active));
        await reconciliation.settled();
        const expired = { ...observed(1n, [[0, 1], []]).status, frame: 864n, draining: 0 };
        client.getMixerRevisionStatus.mockResolvedValue({ ok: true, status: expired });
        reconciliation.commit(9, mix([...active, ...pair]));
        await reconciliation.settled();
        expect(client.publishMixerRevision).toHaveBeenCalledTimes(2);
        expect(issue.mock.lastCall?.[0]).toMatchObject({ revision: 8, detail: null });
      }
    },
  );

  it('reports the incompatible effect width and how to correct it before preparation', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]), false, true);
    const wrongWidth = {
      ...effect('owner-width'),
      name: 'Single Channel Colour',
      incompatibleChannels: { inputs: 1, outputs: 1, mixer: 2 },
    };
    reconciliation.commit(6, mix([a, b, c, wrongWidth]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision).not.toHaveBeenCalled();
    expect(issue).toHaveBeenCalledExactlyOnceWith({
      documentId: 'project-id',
      revision: 6,
      owners: ['owner-width'],
      detail:
        '“Single Channel Colour” could not be applied during playback. The effect has 1 input and 1 output channels. This mixer uses 2 channels. Match the input and output channel counts in the effect editor, or undo the edit.',
    });
  });

  it('declines a mixed Send paste and waits on an unavailable insertion anchor', async () => {
    const { client, issue, reconciliation } = setup();
    const copiedSend = { ...send, id: 'copy of Send' };
    reconciliation.commit(6, mix([a, send, cold, copiedSend, b, c]));
    await reconciliation.settled();
    reconciliation.commit(7, mix([a, send, b, cold, copiedSend, c]), false, [b.id]);
    await reconciliation.settled();
    expect(client.prepareMixerRevision).not.toHaveBeenCalled();
    expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id, copiedSend.id] });
  });

  it.each([false, true])(
    'completes a waiting move when its refused anchor is deleted (other refusal: %s)',
    async (withOtherRefusal) => {
      const suffix = withOtherRefusal ? [send] : [];
      const { client, issue, reconciliation } = setup(mix([a, b, c, ...suffix]), false, true);
      const other = withOtherRefusal ? [effect('unrelated refusal')] : [];
      reconciliation.commit(6, mix([a, b, c, cold, ...suffix]));
      await reconciliation.settled();
      reconciliation.commit(7, mix([a, c, b, cold, ...suffix]), false, [b.id]);
      await reconciliation.settled();
      expect(client.prepareMixerRevision).not.toHaveBeenCalled();
      if (withOtherRefusal) {
        reconciliation.commit(8, mix([a, c, b, cold, ...suffix], other));
        await reconciliation.settled();
      }

      reconciliation.commit(9, mix([a, c, b, ...suffix], other));
      await reconciliation.settled();
      expect(client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate.chains)).toEqual(
        [[withOtherRefusal ? [0, 2, 1, 1025] : [0, 2, 1], []]],
      );
      expect(client.publishMixerRevision).toHaveBeenCalledOnce();
      expect(issue.mock.lastCall?.[0]).toMatchObject(
        withOtherRefusal
          ? { revision: 9, owners: [other[0]!.id], detail: expect.any(String) }
          : { revision: 9, detail: null },
      );
    },
  );

  it.each(['file', 'number'] as const)(
    'retries only the failed insertion when its %s input is corrected',
    async (control) => {
      const { client, issue, reconciliation } = setup(mix([a, b, c]), true, true);
      const old = coldCopy(0.2, 'missing.wav');
      const other = effect('unrelated refusal');
      client.prepareMixerRevision.mockImplementationOnce(async (candidate) => ({
        ok: true,
        receipt: {
          outcome: 'failed',
          audibleRevision: 0n,
          failedColdSlot: candidate.coldOwners?.[0]?.slot,
          detail: control === 'file' ? 'Could not open sound file' : 'illegal delay time',
        },
      }));
      reconciliation.commit(6, mix([a, b, c, old]));
      await reconciliation.settled();
      reconciliation.commit(7, mix([a, b, c, { ...old, name: 'Renamed' }], [other]));
      await reconciliation.settled();
      expect(client.prepareMixerRevision).toHaveBeenCalledOnce();
      expect(issue.mock.lastCall?.[0]).toMatchObject({
        owners: [old.id],
        detail: expect.any(String),
      });

      const corrected =
        control === 'file' ? coldCopy(0.2, 'present.wav') : coldCopy(0.8, 'missing.wav');
      expect(reconciliation.commit(8, mix([a, b, c, corrected], [other]))).toBe(false);
      await reconciliation.settled();
      expect(client.prepareMixerRevision).toHaveBeenCalledTimes(2);
      expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
        chains: [[0, 1, 2, 3], []],
        coldOwners: [{ numeric: corrected.cold?.numeric, strings: corrected.cold?.strings }],
      });
      expect(client.publishMixerRevision).toHaveBeenCalledOnce();
      expect(issue.mock.lastCall?.[0]).toMatchObject({
        revision: 8,
        owners: [other.id],
        detail: expect.any(String),
      });
    },
  );

  it.each([false, true])(
    'applies a waiting move after a corrected insertion becomes audible (other refusal: %s)',
    async (withOtherRefusal) => {
      const { client, issue, reconciliation } = setup(mix([a, b, c]), false, true);
      const invalid = {
        ...cold,
        cold: { stereo: true, opcode: 'blueNew', source: 'invalid Csound definition' },
      };
      const corrected = {
        ...invalid,
        definitionKey: 'corrected definition',
        cold: { ...invalid.cold, source: 'opcode blueNew, aa, aa\nendop' },
      };
      client.prepareMixerRevision.mockResolvedValueOnce({
        ok: true,
        receipt: {
          outcome: 'unsupported',
          audibleRevision: 0n,
          detail: 'effect could not compile',
        },
      });

      reconciliation.commit(6, mix([a, b, c, invalid]));
      await reconciliation.settled();
      reconciliation.commit(7, mix([a, c, b, invalid]), false, [b.id]);
      await reconciliation.settled();
      expect(client.prepareMixerRevision).toHaveBeenCalledTimes(1);
      expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [invalid.id] });

      const other = withOtherRefusal ? [effect('independent invalid insert')] : [];
      if (withOtherRefusal) {
        reconciliation.commit(8, mix([a, c, b, invalid], other));
        await reconciliation.settled();
      }
      reconciliation.commit(9, mix([a, c, b, corrected], other));
      await reconciliation.settled();
      expect(client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate.chains)).toEqual(
        [
          [[0, 1, 2, 3], []],
          [[0, 1, 2, 3], []],
          [[0, 2, 1, 3], []],
        ],
      );
      expect(client.publishMixerRevision).toHaveBeenCalledTimes(2);
      expect(issue.mock.lastCall?.[0]).toMatchObject(
        withOtherRefusal
          ? { revision: 9, owners: [other[0]!.id], detail: expect.stringContaining(other[0]!.id) }
          : { revision: 9, detail: null },
      );
    },
  );

  it('adopts a pending cold copy with its latest numeric and string values on its first block', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]), true, true);
    const oldCopy = coldCopy(0.2, 'old.wav');
    const latestCopy = coldCopy(0.8, 'new.wav');

    const preparing = createDeferred<MixerRevisionReply>();
    client.prepareMixerRevision.mockReturnValueOnce(preparing.promise);
    reconciliation.commit(6, mix([a, b, c, oldCopy]));
    await vi.waitFor(() => expect(client.prepareMixerRevision).toHaveBeenCalledTimes(1));
    expect(client.prepareMixerRevision.mock.lastCall?.[0].coldOwners?.[0]).toMatchObject({
      slot: 3,
      numeric: oldCopy.cold?.numeric,
      strings: oldCopy.cold?.strings,
    });
    expect(reconciliation.commit(7, mix([a, b, c, latestCopy]))).toBe(false);
    preparing.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
    await reconciliation.settled();

    const oldRequest = client.prepareMixerRevision.mock.calls[0]![0];
    const adopted = client.prepareMixerRevision.mock.calls[1]![0];
    expect(client.cancelMixerRevision).toHaveBeenCalledExactlyOnceWith(oldRequest.fence);
    expect(client.publishMixerRevision.mock.lastCall?.[0]).toEqual(adopted.fence);
    expect(client.publishMixerRevision).toHaveBeenCalledOnce();
    expect(adopted.coldOwners).toMatchObject([
      {
        slot: 3,
        numeric: latestCopy.cold?.numeric,
        strings: latestCopy.cold?.strings,
      },
    ]);
    expect(adopted.chains).toEqual([[0, 1, 2, 3], []]);
    expect(client.writeMixerNumber).not.toHaveBeenCalled();
    expect(client.writeMixerString).not.toHaveBeenCalled();
    expect(issue).not.toHaveBeenCalled();
  });

  it('delivers later controls to only the new owner after its already-applied receipt arrives late', async () => {
    const { client, reconciliation } = setup(mix([a, b, c]), true, true);
    const receipt = createDeferred<MixerRevisionReply>();
    client.publishMixerRevision.mockReturnValueOnce(receipt.promise);
    const oldCopy = coldCopy(0.2, 'old.wav');
    const latestCopy = coldCopy(0.8, 'new.wav');
    reconciliation.commit(6, mix([a, b, c, oldCopy]));
    await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledOnce());
    reconciliation.commit(7, mix([a, b, c, latestCopy]));
    await reconciliation.writeEffectString(
      latestCopy.id,
      latestCopy.definitionKey,
      'same-widget-id',
      'new.wav',
      () => true,
    );
    await reconciliation.writeEffectNumbers(
      latestCopy.id,
      latestCopy.definitionKey,
      [{ parameterId: 'gain', value: 0.8 }],
      () => true,
    );
    expect(client.writeMixerString).not.toHaveBeenCalled();
    expect(client.writeMixerNumber).not.toHaveBeenCalled();

    receipt.resolve(applied(1n));
    await reconciliation.settled();
    expect(client.writeMixerString.mock.calls.map(([write]) => write)).toMatchObject([
      {
        fence: { baseRevision: 1n, desiredRevision: 7n },
        token: 3,
        channel: 'gS_copy',
        value: 'new.wav',
      },
    ]);
    expect(client.writeMixerNumber.mock.calls.map(([write]) => write)).toMatchObject([
      {
        fence: { baseRevision: 1n, desiredRevision: 7n },
        token: 3,
        channel: 'gk_copy',
        value: 0.8,
      },
    ]);
    expect(client.prepareMixerRevision).toHaveBeenCalledOnce();
  });

  it.each(['gain', 'file', 'removed', 'replaced'] as const)(
    'handles a cold owner’s pending control after a %s change',
    async (outcome) => {
      const { client, end, issue, reconciliation } = setup(mix([a, b, c]), true, true);
      const receipt = createDeferred<MixerRevisionReply>();
      client.publishMixerRevision
        .mockReturnValueOnce(receipt.promise)
        .mockResolvedValueOnce(applied(2n));
      const refused = { ok: false as const, message: 'temporary refusal' };
      if (outcome === 'file') client.writeMixerString.mockResolvedValueOnce(refused);
      else client.writeMixerNumber.mockResolvedValueOnce(refused);
      reconciliation.commit(6, mix([a, b, c, coldCopy(0.2, 'old.wav')]));
      await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledOnce());
      reconciliation.commit(7, mix([a, b, c, coldCopy(0.8, 'new.wav')]));
      receipt.resolve(applied(1n));
      await reconciliation.settled();
      expect(issue.mock.lastCall?.[0]).toMatchObject({
        owners: ['copy'],
        detail: expect.stringContaining('could not send'),
      });
      expect(client.writeMixerString.mock.lastCall?.[0]).toMatchObject({
        token: 3,
        value: 'new.wav',
      });
      if (outcome === 'replaced') {
        end();
        reconciliation.close();
        const replacement = setup(mix([a, b, c, coldCopy(0.3, 'replacement.wav')]), true, true);
        expect(replacement.client.writeMixerNumber).not.toHaveBeenCalled();
      } else {
        const revised = coldCopy(
          outcome === 'gain' ? 0.9 : 0.8,
          outcome === 'file' ? 'final.wav' : 'new.wav',
        );
        reconciliation.commit(8, mix(outcome === 'removed' ? [a, b, c] : [a, b, c, revised]));
      }
      await reconciliation.settled();
      expect(
        client.writeMixerNumber.mock.calls.map(([write]) => [write.token, write.value]),
      ).toEqual(
        outcome === 'gain'
          ? [
              [3, 0.8],
              [3, 0.9],
            ]
          : [[3, 0.8]],
      );
      expect(
        client.writeMixerString.mock.calls.map(([write]) => [write.token, write.value]),
      ).toEqual(
        outcome === 'file'
          ? [
              [3, 'new.wav'],
              [3, 'final.wav'],
            ]
          : [[3, 'new.wav']],
      );
      expect(issue.mock.lastCall?.[0].detail).toBeNull();
    },
  );

  it.each(['move', 'remove'] as const)(
    'keeps the warm Score alias only if both possible graphs retain it during a %s',
    async (gesture) => {
      const { client, reconciliation } = setup(mix([a, b, c]), true, true);
      const receipt = createDeferred<MixerRevisionReply>();
      client.publishMixerRevision.mockReturnValueOnce(receipt.promise);
      reconciliation.commit(6, gesture === 'move' ? mix([b, c], [a]) : mix([b, c]), false, [a.id]);
      await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledOnce());
      if (gesture === 'remove') {
        // Authored Undo already restores the identity while the possible native
        // result still has a detached tail for this startup slot.
        reconciliation.commit(7, mix([a, b, c]), false, [a.id]);
      }
      expect(reconciliation.hasStartupBindings(a.id, a.definitionKey)).toBe(gesture === 'move');
      expect(reconciliation.getEffectBindings(a.id, a.definitionKey) !== undefined).toBe(
        gesture === 'move',
      );
      receipt.resolve({ ok: true, receipt: { outcome: 'unknown', audibleRevision: 1n } });
      await reconciliation.settled();
      expect(reconciliation.getEffectBindings(a.id, a.definitionKey)).toBeUndefined();
      expect(reconciliation.hasStartupBindings(a.id, a.definitionKey)).toBe(gesture === 'move');
    },
  );

  it.each(['applied', 'unchanged'] as const)(
    'signals automation work when a lost receipt confirms the %s graph',
    async (result) => {
      const confirmed = vi.fn();
      const { client, reconciliation } = setup(mix([a, b, c]), true, true, {
        onOwnershipConfirmed: confirmed,
      });
      client.publishMixerRevision.mockResolvedValueOnce({
        ok: true,
        receipt: { outcome: 'unknown', audibleRevision: 1n },
      });
      reconciliation.commit(6, mix([a, b], [c]), false, [c.id]);
      await reconciliation.settled();
      expect(confirmed).not.toHaveBeenCalled();
      const applied = result === 'applied';
      client.getMixerRevisionStatus.mockResolvedValue(
        applied ? observed(1n, [[0, 1], [2]]) : observed(0n, [[0, 1, 2], []]),
      );
      reconciliation.retryOwnershipConfirmation();
      await reconciliation.settled();
      expect(confirmed).toHaveBeenCalledTimes(applied ? 1 : 2);
      if (!applied)
        expect(confirmed.mock.invocationCallOrder[0]).toBeLessThan(
          client.publishMixerRevision.mock.invocationCallOrder[1]!,
        );
    },
  );

  it('cancels a superseded prepare before an Undo can publish obsolete work', async () => {
    const { client, reconciliation } = setup();
    const prepared = createDeferred<MixerRevisionReply>();
    client.prepareMixerRevision.mockReturnValueOnce(prepared.promise);
    reconciliation.commit(6, mix([send, b, c], [a]), false, [a.id]);
    reconciliation.commit(7, mix([a, send, b, c]), false, [a.id]);
    prepared.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
    await reconciliation.settled();
    expect(client.cancelMixerRevision).toHaveBeenCalledOnce();
    expect(client.publishMixerRevision).not.toHaveBeenCalled();
  });

  it.each(['remove', 'reorder', 'cross-chain'] as const)(
    'replays a previously heard placement across a refused anchor after %s',
    async (kind) => {
      const { client, issue, reconciliation } = setup(mix([a, b, c]));
      const original = mix([a, b, cold, c]);
      const changed =
        kind === 'remove'
          ? mix([a, cold, c])
          : kind === 'reorder'
            ? mix([a, cold, c, b])
            : mix([a, cold, c], [b]);
      const retainedStateIds = ['start', 'refused', 'changed'];
      reconciliation.commit(6, original, false, [], {
        beforeStateId: 'start',
        afterStateId: 'refused',
        retainedStateIds,
        replay: false,
      });
      await reconciliation.settled();
      reconciliation.commit(7, changed, false, [b.id], {
        beforeStateId: 'refused',
        afterStateId: 'changed',
        retainedStateIds,
        replay: false,
      });
      await reconciliation.settled();
      reconciliation.commit(8, original, false, [b.id], {
        beforeStateId: 'changed',
        afterStateId: 'refused',
        retainedStateIds,
        replay: true,
      });
      await reconciliation.settled();
      reconciliation.commit(9, changed, false, [b.id], {
        beforeStateId: 'refused',
        afterStateId: 'changed',
        retainedStateIds,
        replay: true,
      });
      await reconciliation.settled();
      const heard =
        kind === 'remove' ? [[0, 2], []] : kind === 'reorder' ? [[0, 2, 1], []] : [[0, 2], [1]];
      expect(client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate.chains)).toEqual(
        [heard, [[0, 1, 2], []], heard],
      );
      expect(
        client.prepareMixerRevision.mock.calls.every(
          ([candidate]) => !candidate.coldOwners?.length,
        ),
      ).toBe(true);
      expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id] });
    },
  );

  it('keeps a new move waiting after Undo and Redo if its intended placement never sounded', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]));
    const original = mix([a, b, cold, c]);
    const moved = mix([b, a, cold, c]);
    const retainedStateIds = ['start', 'refused', 'moved', 'cut'];
    reconciliation.commit(6, original, false, [], {
      beforeStateId: 'start',
      afterStateId: 'refused',
      retainedStateIds,
      replay: false,
    });
    await reconciliation.settled();
    reconciliation.commit(7, moved, false, [a.id], {
      beforeStateId: 'refused',
      afterStateId: 'moved',
      retainedStateIds,
      replay: false,
    });
    await reconciliation.settled();
    reconciliation.commit(8, original, false, [a.id], {
      beforeStateId: 'moved',
      afterStateId: 'refused',
      retainedStateIds,
      replay: true,
    });
    await reconciliation.settled();
    reconciliation.commit(9, moved, false, [a.id], {
      beforeStateId: 'refused',
      afterStateId: 'moved',
      retainedStateIds,
      replay: true,
    });
    await reconciliation.settled();
    expect(client.prepareMixerRevision).not.toHaveBeenCalled();
    expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id] });

    reconciliation.commit(10, mix([b, a, c]), false, [], {
      beforeStateId: 'moved',
      afterStateId: 'cut',
      retainedStateIds,
      replay: false,
    });
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      chains: [[1, 0, 2], []],
    });
    expect(client.publishMixerRevision).toHaveBeenCalledOnce();
    expect(issue.mock.lastCall?.[0]).toMatchObject({ detail: null });
  });

  it('returns to the heard chain when the applied move acknowledgement follows Undo', async () => {
    const { client, reconciliation } = setup(mix([a, b, c]));
    const original = mix([a, b, cold, c]);
    const retainedStateIds = ['start', 'refused', 'moved'];
    reconciliation.commit(6, original, false, [], {
      beforeStateId: 'start',
      afterStateId: 'refused',
      retainedStateIds,
      replay: false,
    });
    await reconciliation.settled();
    const result = createDeferred<MixerRevisionReply>();
    client.publishMixerRevision
      .mockReturnValueOnce(result.promise)
      .mockResolvedValueOnce(applied(2n));
    reconciliation.commit(7, mix([a, cold, c], [b]), false, [b.id], {
      beforeStateId: 'refused',
      afterStateId: 'moved',
      retainedStateIds,
      replay: false,
    });
    await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledOnce());
    reconciliation.commit(8, original, false, [b.id], {
      beforeStateId: 'moved',
      afterStateId: 'refused',
      retainedStateIds,
      replay: true,
    });
    result.resolve(applied(1n));
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      fence: { baseRevision: 1n },
      chains: [[0, 1, 2], []],
    });
    expect(client.publishMixerRevision).toHaveBeenCalledTimes(2);
  });

  it('restores the owner while an independent move and correction keep their own order', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]), false, true);
    const retainedStateIds = ['start', 'refused', 'moved', 'removed', 'corrected'];
    const commit = (
      revision: number,
      endpoint: MixerEndpoint,
      beforeStateId: string,
      afterStateId: string,
      moved: readonly string[] = [],
      replay = false,
    ) =>
      reconciliation.commit(revision, endpoint, false, moved, {
        beforeStateId,
        afterStateId,
        retainedStateIds,
        replay,
      });
    commit(6, mix([a, cold, b, c]), 'start', 'refused');
    await reconciliation.settled();

    const prepared = createDeferred<MixerRevisionReply>();
    client.prepareMixerRevision.mockReturnValueOnce(prepared.promise);
    commit(7, mix([a, cold, c, b]), 'refused', 'moved', [c.id]);
    await vi.waitFor(() => expect(client.prepareMixerRevision).toHaveBeenCalledOnce());
    commit(8, mix([cold, c, b]), 'moved', 'removed');
    prepared.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
    await reconciliation.settled();

    commit(9, mix([a, cold, c, b]), 'removed', 'moved', [], true);
    await reconciliation.settled();
    expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id] });

    const corrected = {
      ...cold,
      definitionKey: 'corrected',
      cold: { stereo: true, opcode: 'blueNew', source: 'opcode blueNew, aa, aa\nendop' },
    };
    commit(10, mix([a, corrected, c, b]), 'moved', 'corrected');
    await reconciliation.settled();
    const proposals = client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate);
    expect(client.cancelMixerRevision).toHaveBeenCalledExactlyOnceWith(proposals[0]!.fence);
    const published = client.publishMixerRevision.mock.calls.map(
      ([fence]) => proposals.find((candidate) => candidate.fence === fence)!.chains,
    );
    expect(published).toEqual([
      [[0, 2, 1], []],
      [[2, 1], []],
      [[0, 2, 1], []],
      [[0, 3, 2, 1], []],
    ]);
    expect(issue.mock.lastCall?.[0]).toMatchObject({ revision: 10, detail: null });
  });

  it('restores beside the corrected insert and its accepted move after a late receipt', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]), false, true);
    const corrected = {
      ...cold,
      definitionKey: 'corrected',
      cold: { stereo: true, opcode: 'blueNew', source: 'opcode blueNew, aa, aa\nendop' },
    };
    const retainedStateIds = ['start', 'refused', 'waiting', 'corrected', 'removed', 'moved'];
    const commit = (
      revision: number,
      endpoint: MixerEndpoint,
      beforeStateId: string,
      afterStateId: string,
      moved: readonly string[] = [],
      replay = false,
    ) =>
      reconciliation.commit(revision, endpoint, false, moved, {
        beforeStateId,
        afterStateId,
        retainedStateIds,
        replay,
      });
    commit(6, mix([a, cold, b, c]), 'start', 'refused');
    await reconciliation.settled();
    commit(7, mix([a, c, cold, b]), 'refused', 'waiting', [c.id]);
    await reconciliation.settled();
    expect(client.publishMixerRevision).not.toHaveBeenCalled();

    const receipt = createDeferred<MixerRevisionReply>();
    client.publishMixerRevision
      .mockReturnValueOnce(receipt.promise)
      .mockResolvedValueOnce(applied(2n))
      .mockResolvedValueOnce(applied(3n))
      .mockResolvedValueOnce(applied(4n))
      .mockResolvedValueOnce(applied(5n));
    commit(8, mix([a, c, corrected, b]), 'waiting', 'corrected');
    await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledOnce());
    commit(9, mix([c, corrected, b]), 'corrected', 'removed');
    receipt.resolve(applied(1n));
    await reconciliation.settled();

    commit(10, mix([a, c, corrected, b]), 'removed', 'corrected', [], true);
    await reconciliation.settled();
    commit(11, mix([a, b, c, corrected]), 'corrected', 'moved', [b.id]);
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate.chains)).toEqual([
      [[0, 3, 1, 2], []],
      [[0, 2, 3, 1], []],
      [[2, 3, 1], []],
      [[0, 2, 3, 1], []],
      [[0, 1, 2, 3], []],
    ]);
    expect(client.prepareMixerRevision.mock.calls.map(([{ fence }]) => fence.baseRevision)).toEqual(
      [0n, 1n, 2n, 3n, 4n],
    );
    expect(issue.mock.lastCall?.[0]).toMatchObject({ detail: null });
  });

  it.each([false, true])(
    'settles three rapid moves in authored order while preparation is held (refused insert: %s)',
    async (withRefusal) => {
      const { client, reconciliation, issue } = setup(mix([a, b, c]));
      const other = withRefusal ? [cold] : [];
      if (withRefusal) {
        reconciliation.commit(6, mix([a, b, c], other));
        await reconciliation.settled();
      }
      const prepared = createDeferred<MixerRevisionReply>();
      client.prepareMixerRevision.mockReturnValueOnce(prepared.promise);
      reconciliation.commit(7, mix([b, a, c], other), false, [a.id]);
      reconciliation.commit(8, mix([b, c, a], other), false, [c.id]);
      reconciliation.commit(9, mix([b, a, c], other), false, [a.id]);
      prepared.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
      await reconciliation.settled();

      const proposed = client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate);
      expect(client.cancelMixerRevision).toHaveBeenCalledExactlyOnceWith(proposed[0]!.fence);
      const published = client.publishMixerRevision.mock.calls.map(
        ([fence]) => proposed.find((candidate) => candidate.fence === fence)!.chains,
      );
      expect(
        published.every(
          (rows) => ['1,0,2', '1,2,0'].includes(rows[0]!.join(',')) && rows[1]!.length === 0,
        ),
      ).toBe(true);
      expect(published.at(-1)).toEqual([[1, 0, 2], []]);
      if (withRefusal) expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id] });
      else expect(issue).not.toHaveBeenCalled();
    },
  );

  it('preserves accepted order when a move crosses chains and an interleaved move is undone', async () => {
    const { client, reconciliation, issue } = setup(mix([a, b, c]));
    const prepared = createDeferred<MixerRevisionReply>();
    client.prepareMixerRevision.mockReturnValueOnce(prepared.promise);
    reconciliation.commit(6, mix([b, c], [a]), false, [a.id]);
    reconciliation.commit(7, mix([b], [c, a]), false, [c.id]);
    reconciliation.commit(8, mix([b], [a, c]), false, [a.id]);
    // Undo the last move, keeping the two earlier cross-chain placements.
    reconciliation.commit(9, mix([b], [c, a]), false, [a.id]);
    prepared.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
    await reconciliation.settled();

    const proposed = client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate);
    const published = client.publishMixerRevision.mock.calls.map(
      ([fence]) => proposed.find((candidate) => candidate.fence === fence)!.chains,
    );
    expect(published.at(-1)).toEqual([[1], [2, 0]]);
    for (const chains of published)
      expect([
        [[1, 2], [0]],
        [[1], [2, 0]],
        [[1], [0, 2]],
      ]).toContainEqual(chains);
    expect(issue).not.toHaveBeenCalled();
  });

  it.each([false, true])(
    'supersedes the unpublished position of a removed owner (restored: %s)',
    async (restore) => {
      const { client, reconciliation, issue } = setup(mix([a, b, c]));
      const prepared = createDeferred<MixerRevisionReply>();
      client.prepareMixerRevision.mockReturnValueOnce(prepared.promise);
      reconciliation.commit(6, mix([b, a, c]), false, [a.id]);
      reconciliation.commit(7, mix([b, c, a]), false, [c.id]);
      reconciliation.commit(8, mix([b, c]));
      if (restore) reconciliation.commit(9, mix([b, c, a]));
      prepared.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
      await reconciliation.settled();

      const proposed = client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate);
      const published = client.publishMixerRevision.mock.calls.map(([fence]) =>
        proposed.find((candidate) => candidate.fence === fence)!,
      );
      expect(published.map(({ chains }) => chains)).toEqual([
        restore ? [[1, 2, 0], []] : [[1, 2], []],
      ]);
      expect(client.cancelMixerRevision).toHaveBeenCalledExactlyOnceWith(proposed[0]!.fence);
      expect(published.every(({ coldOwners }) => !coldOwners?.length)).toBe(true);
      expect(issue).not.toHaveBeenCalled();
    },
  );

  it.each(['correct', 'remove'] as const)(
    'waits for a dependent Add to use the mover’s settled position after anchor %s',
    async (outcome) => {
      const { client, issue, reconciliation } = setup(mix([a, b, c]), false, true);
      const insertion = {
        ...effect('dependent'),
        cold: {
          stereo: true,
          opcode: 'blueDependent',
          source: 'opcode blueDependent, aa, aa\nendop',
        },
      };
      const independent = {
        ...insertion,
        id: 'independent',
        cold: { ...insertion.cold, opcode: 'blueIndependent' },
      };
      reconciliation.commit(6, mix([a, cold, b, c]));
      await reconciliation.settled();
      reconciliation.commit(7, mix([a, c, cold, b]), false, [c.id]);
      await reconciliation.settled();
      reconciliation.commit(8, mix([a, insertion, c, cold, b]));
      await reconciliation.settled();
      expect(client.prepareMixerRevision).not.toHaveBeenCalled();

      reconciliation.commit(9, mix([a, insertion, c, cold, b], [independent]));
      await reconciliation.settled();
      expect(client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate.chains)).toEqual(
        [[[0, 1, 2], [3]]],
      );
      expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id] });

      const corrected = {
        ...cold,
        definitionKey: 'corrected',
        cold: { ...insertion.cold, opcode: 'blueNew' },
      };
      reconciliation.commit(
        10,
        mix([a, insertion, c, ...(outcome === 'correct' ? [corrected] : []), b], [independent]),
      );
      await reconciliation.settled();
      expect(
        client.prepareMixerRevision.mock.calls.slice(1).map(([candidate]) => candidate.chains),
      ).toEqual(
        outcome === 'correct'
          ? [
              [[0, 4, 1, 2], [3]],
              [[0, 2, 4, 1], [3]],
              [[0, 5, 2, 4, 1], [3]],
            ]
          : [
              [[0, 2, 1], [3]],
              [[0, 4, 2, 1], [3]],
            ],
      );
      expect(issue.mock.lastCall?.[0]).toMatchObject({ detail: null });
    },
  );

  it('rebases a same-definition initializer retry after its original successor moved', async () => {
    const { client, issue, reconciliation } = setup(mix([a, b, c]), true, true);
    const draft = coldCopy(0.2, 'old.wav');
    const corrected = coldCopy(0.8, 'new.wav');
    const insertion = {
      ...effect('dependent'),
      cold: {
        stereo: true,
        opcode: 'blueDependent',
        source: 'opcode blueDependent, aa, aa\nendop',
      },
    };
    client.prepareMixerRevision.mockResolvedValueOnce({
      ok: true,
      receipt: {
        outcome: 'failed',
        audibleRevision: 0n,
        failedColdSlot: 3,
        detail: 'invalid initialization value',
      },
    });
    reconciliation.commit(6, mix([a, draft, b, c]));
    await reconciliation.settled();
    reconciliation.commit(7, mix([a, draft, c], [b]), false, [b.id]);
    await reconciliation.settled();
    reconciliation.commit(8, mix([a, insertion, draft, c], [b]));
    await reconciliation.settled();
    expect(client.prepareMixerRevision).toHaveBeenCalledTimes(2);

    expect(reconciliation.commit(9, mix([a, insertion, corrected, c], [b]))).toBe(false);
    await reconciliation.settled();
    expect(
      client.prepareMixerRevision.mock.calls.slice(2).map(([candidate]) => candidate.chains),
    ).toEqual([
      [[0, 3, 2], [1]],
      [[0, 4, 3, 2], [1]],
    ]);
    expect(client.prepareMixerRevision.mock.calls[2]![0].coldOwners?.[0]).toMatchObject({
      numeric: corrected.cold?.numeric,
      strings: corrected.cold?.strings,
    });
    expect(issue.mock.lastCall?.[0]).toMatchObject({ detail: null });
  });

  it('never publishes an unauthored order across all three-move sequences on three effects', async () => {
    const moves = [
      [0, 1],
      [0, 2],
      [1, 0],
      [1, 2],
      [2, 0],
      [2, 1],
    ] as const;
    const slots = new Map([
      [a.id, 0],
      [b.id, 1],
      [c.id, 2],
    ]);
    for (const first of moves) {
      for (const second of moves) {
        for (const third of moves) {
          const { client, reconciliation } = setup(mix([a, b, c]));
          const prepared = createDeferred<MixerRevisionReply>();
          client.prepareMixerRevision.mockReturnValueOnce(prepared.promise);
          const chain = [a, b, c];
          const authored = [chain.map(({ id }) => slots.get(id)!).join(',')];
          for (const [index, [from, to]] of [first, second, third].entries()) {
            const entry = chain.splice(from, 1)[0]!;
            chain.splice(to, 0, entry);
            reconciliation.commit(6 + index, mix([...chain]), false, [entry.id]);
            authored.push(chain.map(({ id }) => slots.get(id)!).join(','));
          }
          prepared.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
          await reconciliation.settled();
          const proposals = client.prepareMixerRevision.mock.calls.map(([candidate]) => candidate);
          let audible = authored[0];
          let previous = 0;
          for (const [fence] of client.publishMixerRevision.mock.calls) {
            audible = proposals
              .find((candidate) => candidate.fence === fence)!
              .chains[0]!.join(',');
            previous = authored.indexOf(audible, previous + 1);
            expect(previous, `${authored.join(' → ')} published ${audible}`).toBeGreaterThan(0);
          }
          expect(audible, authored.join(' → ')).toBe(authored.at(-1));
        }
      }
    }
  });

  it('reconciles against a receipt recovered after an Undo raced the audio boundary', async () => {
    const { client, reconciliation } = setup();
    client.publishMixerRevision
      .mockResolvedValueOnce({ ok: true, receipt: { outcome: 'pending', audibleRevision: 0n } })
      .mockResolvedValueOnce(applied(2n));
    const inspected = createDeferred<MixerRevisionReply>();
    client.inspectMixerRevision.mockReturnValueOnce(inspected.promise);
    reconciliation.commit(6, mix([send, b, c], [a]), false, [a.id]);
    await vi.waitFor(() => expect(client.inspectMixerRevision).toHaveBeenCalledOnce());
    reconciliation.commit(7, mix([a, send, b, c]), false, [a.id]);
    inspected.resolve(applied(1n));
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      fence: { desiredRevision: 7n, baseRevision: 1n },
      chains: [[0, 1025, 1, 2], []],
    });
  });

  it('recovers a lost first receipt with two newer commits and uses both correct successor bases', async () => {
    const { client, reconciliation, issue } = setup();
    const delayed = createDeferred<MixerRevisionReply>();
    client.publishMixerRevision
      .mockReturnValueOnce(delayed.promise)
      .mockResolvedValueOnce(applied(2n))
      .mockResolvedValueOnce(applied(3n));
    client.getMixerRevisionStatus.mockResolvedValueOnce(observed(1n, [[1025, 1, 2], [0]]));

    reconciliation.commit(6, mix([send, b, c], [a]), false, [a.id]);
    await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledOnce());
    reconciliation.commit(7, mix([b, send, c], [a]), false, [b.id]);
    reconciliation.commit(8, mix([b, send], [a, c]), false, [c.id]);
    delayed.resolve({ ok: true, receipt: { outcome: 'unknown', audibleRevision: 1n } });
    await reconciliation.settled();
    expect(client.getMixerRevisionStatus).toHaveBeenCalledOnce();
    expect(
      client.prepareMixerRevision.mock.calls.map(([{ fence, chains }]) => [
        fence.baseRevision,
        fence.desiredRevision,
        chains,
      ]),
    ).toEqual([
      [0n, 6n, [[1025, 1, 2], [0]]],
      [1n, 7n, [[1, 1025, 2], [0]]],
      [
        2n,
        8n,
        [
          [1, 1025],
          [0, 2],
        ],
      ],
    ]);
    expect(issue).not.toHaveBeenCalled();
  });

  it.each([
    'applied',
    'unapplied',
    'removed',
    'new-generation',
    'changed-definition',
    'legacy',
    'queue-full',
  ] as const)(
    'replays only current manual controls after an uncertain publication is %s',
    async (outcome) => {
      const values = (gain: number, path: string) => ({
        ...a,
        numericValues: [{ id: 'gain', value: gain }],
        stringBindings: [{ id: 'same-widget-id', channel: 'gS_delay', value: path }],
      });
      const other = (gain?: number) => ({
        ...b,
        numericValues: gain === undefined ? [] : [{ id: 'gain', value: gain }],
      });
      const original = values(0.2, 'old.wav');
      const { client, issue, reconciliation } = setup(
        mix([original, send, other(0.2), c]),
        outcome !== 'legacy',
        true,
      );
      client.publishMixerRevision.mockResolvedValueOnce({
        ok: true,
        receipt: { outcome: 'unknown', audibleRevision: 0n },
      });
      reconciliation.commit(6, mix([original, send, other(0.2)], [c]), false, [c.id]);
      await reconciliation.settled();
      expect(issue.mock.lastCall?.[0].detail).toContain('could not confirm');
      const edit = async (revision: number, gain: number, path: string, otherGain?: number) => {
        reconciliation.commit(revision, mix([values(gain, path), send, other(otherGain)], [c]));
        await Promise.all([
          reconciliation.writeEffectNumbers(
            a.id,
            a.definitionKey,
            [{ parameterId: 'gain', value: gain }],
            () => true,
          ),
          reconciliation.writeEffectString(
            a.id,
            a.definitionKey,
            'same-widget-id',
            path,
            () => true,
          ),
        ]);
        await reconciliation.settled();
      };
      await edit(7, 0.5, 'draft.wav', 0.7);
      await edit(8, 0.8, 'new.wav');
      await edit(9, 0.5, 'draft.wav');
      await edit(10, 0.8, 'new.wav');
      expect(client.writeMixerNumber).not.toHaveBeenCalled();
      expect(client.writeMixerString).not.toHaveBeenCalled();
      const confirmations =
        outcome === 'unapplied'
          ? observed(0n, [[0, 1025, 1, 2], []])
          : observed(1n, [[0, 1025, 1], [2]]);
      client.getMixerRevisionStatus.mockResolvedValue({
        ...confirmations,
        status: {
          ...confirmations.status,
          engineGeneration: outcome === 'new-generation' ? 21n : 20n,
        },
      });
      if (outcome === 'queue-full')
        client.writeMixerNumber.mockResolvedValueOnce({
          ok: true,
          receipt: { outcome: 'capacity', audibleRevision: 1n },
        });
      if (outcome === 'removed') {
        client.publishMixerRevision.mockResolvedValueOnce(applied(2n));
        reconciliation.commit(11, mix([send, other()], [c]));
        await reconciliation.settled();
      } else if (outcome === 'changed-definition') {
        reconciliation.commit(
          11,
          mix(
            [{ ...values(0.9, 'replacement.wav'), definitionKey: 'replacement' }, send, other()],
            [c],
          ),
        );
        await reconciliation.settled();
      } else {
        await edit(11, 0.8, 'final.wav');
      }
      if (['removed', 'new-generation', 'changed-definition', 'legacy'].includes(outcome)) {
        expect(client.writeMixerNumber).not.toHaveBeenCalled();
        expect(client.writeMixerString).not.toHaveBeenCalled();
      } else {
        const baseRevision = outcome === 'unapplied' ? 0n : 1n;
        const latest = {
          fence: { baseRevision, desiredRevision: 11n },
          token: 0,
          channel: 'gk_delay',
          value: 0.8,
        };
        expect(client.writeMixerNumber.mock.calls.map(([write]) => write)).toMatchObject(
          outcome === 'queue-full' ? [latest, latest] : [latest],
        );
        expect(client.writeMixerString.mock.calls.map(([write]) => write)).toMatchObject([
          {
            fence: { baseRevision, desiredRevision: 11n },
            token: 0,
            channel: 'gS_delay',
            value: 'final.wav',
          },
        ]);
        expect(client.prepareMixerRevision).toHaveBeenCalledTimes(outcome === 'unapplied' ? 2 : 1);
      }
      expect(client.setChannels.mock.calls.map(([values]) => values)).toEqual(
        outcome === 'legacy' ? [[{ name: 'gk_delay', value: 0.8 }]] : [],
      );
      expect(issue.mock.lastCall?.[0].detail).toBe(
        outcome === 'changed-definition'
          ? 'This edit changes an existing effect definition. Turn Project Audio off, then press Play to hear it.'
          : null,
      );
    },
  );

  it('recovers a write attempted before the lost publication reply was known', async () => {
    const values = (value: number) => ({ ...a, numericValues: [{ id: 'gain', value }] });
    const { client, reconciliation, issue } = setup(mix([values(0.2), send, b, c]), true, true);
    const receipt = createDeferred<MixerRevisionReply>();
    client.publishMixerRevision.mockReturnValueOnce(receipt.promise);
    reconciliation.commit(6, mix([values(0.2), send, b], [c]), false, [c.id]);
    await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledOnce());

    reconciliation.commit(7, mix([values(0.8), send, b], [c]));
    client.writeMixerNumber.mockResolvedValueOnce({
      ok: true,
      receipt: { outcome: 'stale-base', audibleRevision: 1n },
    });
    const pendingWrite = reconciliation.writeEffectNumbers(
      a.id,
      a.definitionKey,
      [{ parameterId: 'gain', value: 0.8 }],
      () => true,
    );
    receipt.resolve({ ok: true, receipt: { outcome: 'unknown', audibleRevision: 1n } });
    await pendingWrite;
    await reconciliation.settled();
    expect(issue.mock.lastCall?.[0].detail).toContain('could not confirm');

    client.getMixerRevisionStatus.mockResolvedValue(observed(1n, [[0, 1025, 1], [2]]));
    reconciliation.commit(8, mix([values(0.8), send, b], [c]));
    await reconciliation.settled();
    expect(
      client.writeMixerNumber.mock.calls.map(([write]) => [write.fence.baseRevision, write.value]),
    ).toEqual([
      [0n, 0.8],
      [1n, 0.8],
    ]);
    expect(issue.mock.lastCall?.[0].detail).toBeNull();
  });

  it('drops outstanding controls when the document closes during ownership recovery', async () => {
    const values = (value: number) => ({ ...a, numericValues: [{ id: 'gain', value }] });
    const { client, end, issue, reconciliation } = setup(
      mix([values(0.2), send, b, c]),
      true,
      true,
    );
    client.publishMixerRevision.mockResolvedValueOnce({
      ok: true,
      receipt: { outcome: 'unknown', audibleRevision: 1n },
    });
    reconciliation.commit(6, mix([values(0.2), send, b], [c]), false, [c.id]);
    await reconciliation.settled();
    const delayed = createDeferred<Awaited<ReturnType<typeof client.getMixerRevisionStatus>>>();
    client.getMixerRevisionStatus.mockReturnValueOnce(delayed.promise);
    reconciliation.commit(7, mix([values(0.8), send, b], [c]));
    await vi.waitFor(() => expect(client.getMixerRevisionStatus).toHaveBeenCalledTimes(2));
    end();
    reconciliation.close();
    const replacement = setup(mix([values(0.2), send, b, c]), true, true);
    delayed.resolve(observed(1n, [[0, 1025, 1], [2]]));
    await reconciliation.settled();
    expect(client.writeMixerNumber).not.toHaveBeenCalled();
    expect(replacement.client.writeMixerNumber).not.toHaveBeenCalled();
    expect(issue.mock.lastCall?.[0].detail).toBeNull();
  });

  it.each([true, false])(
    'retains undelivered controls while an independent move publishes (scoped: %s)',
    async (scoped) => {
      const values = (value: number) => ({ ...a, numericValues: [{ id: 'gain', value }] });
      const { client, reconciliation, issue } = setup(mix([values(0.2), send, b, c]), scoped, true);
      client.publishMixerRevision
        .mockResolvedValueOnce({ ok: true, receipt: { outcome: 'unknown', audibleRevision: 1n } })
        .mockResolvedValueOnce(applied(2n));
      if (scoped) {
        client.writeMixerNumber
          .mockResolvedValueOnce({ ok: false, message: 'temporary control transport failure' })
          .mockResolvedValueOnce({
            ok: true,
            receipt: { outcome: 'stale-base', audibleRevision: 1n },
          });
      } else {
        client.setChannels
          .mockRejectedValueOnce(new Error('temporary channel transport failure'))
          .mockResolvedValueOnce({ ok: false, message: 'temporary channel rejection' });
      }
      reconciliation.commit(6, mix([values(0.2), send, b], [c]), false, [c.id]);
      await reconciliation.settled();
      reconciliation.commit(7, mix([values(0.8), send, b], [c]));
      await reconciliation.settled();
      client.getMixerRevisionStatus.mockResolvedValue(observed(1n, [[0, 1025, 1], [2]]));
      reconciliation.commit(8, mix([values(0.8), send, b], [c]));
      await reconciliation.settled();
      expect(issue.mock.lastCall?.[0]).toMatchObject({
        owners: [a.id],
        detail: expect.stringContaining('could not send'),
      });
      expect(client.publishMixerRevision).toHaveBeenCalledOnce();

      reconciliation.commit(9, mix([values(0.6), send], [c, b]), false, [b.id]);
      await reconciliation.settled();
      expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
        chains: [
          [0, 1025],
          [2, 1],
        ],
      });
      expect(client.publishMixerRevision).toHaveBeenCalledTimes(2);
      if (scoped) {
        expect(
          client.writeMixerNumber.mock.calls.map(([write]) => [
            write.fence.baseRevision,
            write.value,
          ]),
        ).toEqual([
          [1n, 0.8],
          [1n, 0.6],
          [2n, 0.6],
        ]);
      } else {
        expect(client.setChannels.mock.calls.map(([updates]) => updates[0]?.value)).toEqual([
          0.8, 0.6, 0.6,
        ]);
      }
      expect(issue.mock.lastCall?.[0].detail).toBeNull();
    },
  );

  it('rebases on the actual distinct native graph and preserves an independent deferred gesture', async () => {
    const { client, reconciliation, issue } = setup();
    reconciliation.commit(6, mix([a, send, b, c, cold]));
    await reconciliation.settled();
    client.prepareMixerRevision.mockResolvedValueOnce({
      ok: true,
      receipt: { outcome: 'stale-base', audibleRevision: 1n },
    });
    // Native played a separate prior move of C. The unsupported cold insert
    // remains authored and should not appear in the recovered engine graph.
    client.getMixerRevisionStatus.mockResolvedValueOnce(
      observed(1n, [[2, 0, 1025, 1], []], 4n, 50n),
    );
    client.publishMixerRevision.mockResolvedValueOnce(applied(2n));
    reconciliation.commit(7, mix([send, b, c, cold], [a]), false, [a.id]);
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      fence: { baseRevision: 1n, desiredRevision: 7n },
      chains: [[2, 1025, 1], [0]],
    });
    expect(issue.mock.lastCall?.[0]).toMatchObject({ owners: [cold.id] });
  });

  it('fences future writes when it cannot query the audible graph, then recovers on a later edit', async () => {
    const { client, reconciliation, issue } = setup();
    client.publishMixerRevision.mockResolvedValueOnce({
      ok: true,
      receipt: { outcome: 'unknown', audibleRevision: 1n },
    });
    await Promise.resolve(reconciliation.commit(6, mix([send, b, c], [a]), false, [a.id]));
    await reconciliation.settled();
    expect(issue).toHaveBeenCalledWith(
      expect.objectContaining({ detail: expect.stringContaining('could not confirm') }),
    );
    expect(client.prepareMixerRevision).toHaveBeenCalledOnce();
    client.getMixerRevisionStatus.mockResolvedValueOnce(observed(1n, [[1025, 1, 2], [0]]));
    client.publishMixerRevision.mockResolvedValueOnce(applied(2n));
    reconciliation.commit(7, mix([b, send, c], [a]), false, [b.id]);
    await reconciliation.settled();
    expect(client.prepareMixerRevision.mock.lastCall?.[0]).toMatchObject({
      fence: { baseRevision: 1n, desiredRevision: 7n },
    });
    expect(issue.mock.lastCall?.[0]).toMatchObject({ detail: null });
  });

  it.each([true, false])(
    'selects only the negotiated cold source (instrument: %s)',
    async (supportsColdInstruments) => {
      const { client, reconciliation } = setup(undefined, false, true, { supportsColdInstruments });
      const fresh = {
        ...cold,
        coldInstrumentSource: ';@blue-live-mixer-instr-v1\ninstr 1\nendin',
        cold: {
          stereo: true,
          opcode: 'blueFresh',
          source: 'opcode blueFresh, aa, aa\nendop',
        },
      };
      reconciliation.commit(6, mix([a, send, b, c, fresh]));
      await reconciliation.settled();
      expect(client.prepareMixerRevision.mock.lastCall?.[0].coldOwners).toMatchObject([
        { source: supportsColdInstruments ? fresh.coldInstrumentSource : fresh.cold.source },
      ]);
    },
  );

  it('stages a new owner’s automation before native readiness and releases an unapplied lane', async () => {
    const release = vi.fn(async () => {});
    const stage = vi.fn(async () => release);
    const { client, reconciliation } = setup(undefined, false, true, {
      stageColdAutomation: stage,
    });
    const fresh = {
      ...cold,
      numericBindings: new Map([['gain', 'gk_fresh']]),
      cold: {
        stereo: true,
        opcode: 'blueFresh',
        source: 'opcode blueFresh, aa, aa\nendop',
      },
    };
    client.publishMixerRevision.mockResolvedValueOnce({
      ok: true,
      receipt: { outcome: 'unsupported', audibleRevision: 0n, detail: 'could not adopt' },
    });
    reconciliation.commit(6, mix([a, send, b, c, fresh]));
    await reconciliation.settled();
    expect(stage.mock.invocationCallOrder[0]).toBeLessThan(
      client.prepareMixerRevision.mock.invocationCallOrder[0]!,
    );
    expect(stage).toHaveBeenCalledWith(
      [{ id: fresh.id, bindings: fresh.numericBindings }],
      expect.any(Function),
    );
    expect(release).toHaveBeenCalledOnce();
  });

  it.each([false, true])(
    'restores a removed stateful insert with fresh DSP on its original token after expiry: %s',
    async (expired) => {
      const { client, reconciliation, issue } = setup(undefined, false, true, {
        statefulStartup: true,
      });
      const stateful = {
        ...a,
        cold: {
          stereo: true,
          opcode: 'blueRestored',
          source: 'opcode blueRestored, aa, aa\nendop',
        },
      };
      reconciliation.commit(6, mix([send, b, c]));
      await reconciliation.settled();
      const frame = expired ? 896n : 448n;
      client.getMixerRevisionStatus.mockResolvedValue({
        ok: true,
        status: { ...status, cold: true, frame, sampleRate: 48000 },
      });
      if (!expired) {
        // Other inserts can briefly own every physical rack. Retry once the
        // audio callback has had time to release the previous incarnation.
        client.prepareMixerRevision.mockResolvedValueOnce({
          ok: true,
          receipt: {
            outcome: 'capacity',
            audibleRevision: 1n,
            capacityReason: 'processor-slots',
          },
        });
      }
      reconciliation.commit(7, mix([stateful, send, b, c]));
      await reconciliation.settled();
      expect(client.prepareMixerRevision).toHaveBeenCalledTimes(expired ? 2 : 3);
      for (const [candidate] of client.prepareMixerRevision.mock.calls.slice(1))
        expect(candidate).toMatchObject({
          fence: { baseRevision: 1n, desiredRevision: 7n },
          chains: [[0, 1025, 1, 2], []],
          coldOwners: [{ slot: 0, opcode: 'blueRestored' }],
        });
      expect(client.publishMixerRevision).toHaveBeenCalledTimes(2);
      expect(issue).not.toHaveBeenCalled();
    },
  );

  it('replays new controls after a late re-enable receipt and revokes them on removal', async () => {
    const warm = (value: number, path: string) => ({
      ...a,
      numericValues: [{ id: 'gain', value }],
      stringBindings: [{ id: 'same-widget-id', channel: 'gS_delay', value: path }],
    });
    const original = warm(0.8, 'new.wav');
    const staged = warm(0.2, 'old.wav');
    const { client, reconciliation } = setup(mix([original, b, c]), true, true);
    reconciliation.commit(6, mix([{ ...original, enabled: false }, b, c]));
    await reconciliation.settled();
    const accepted = createDeferred<MixerRevisionReply>();
    client.publishMixerRevision.mockReturnValueOnce(accepted.promise);
    reconciliation.commit(7, mix([staged, b, c]));
    await vi.waitFor(() => expect(client.publishMixerRevision).toHaveBeenCalledTimes(2));
    expect(client.writeMixerNumber.mock.lastCall?.[0]).toMatchObject({ token: 0, value: 0.2 });
    expect(client.writeMixerString.mock.lastCall?.[0]).toMatchObject({
      token: 0,
      value: 'old.wav',
    });
    reconciliation.commit(8, mix([original, b, c]));
    accepted.resolve(applied(2n));
    await reconciliation.settled();
    expect(
      client.writeMixerNumber.mock.calls.map(([write]) => [
        write.token,
        write.channel,
        write.value,
      ]),
    ).toEqual([
      [0, 'gk_delay', 0.2],
      [0, 'gk_delay', 0.8],
    ]);
    expect(
      client.writeMixerString.mock.calls.map(([write]) => [
        write.token,
        write.channel,
        write.value,
      ]),
    ).toEqual([
      [0, 'gS_delay', 'old.wav'],
      [0, 'gS_delay', 'new.wav'],
    ]);
    expect(client.prepareMixerRevision.mock.calls[1]?.[0]).toMatchObject({
      chains: [[0, 1, 2], []],
    });
    expect(client.prepareMixerRevision.mock.calls[1]?.[0].coldOwners).toBeUndefined();
    const canSend = [
      client.writeMixerNumber.mock.lastCall?.[1],
      client.writeMixerString.mock.lastCall?.[1],
    ];
    expect(canSend.map((guard) => guard?.())).toEqual([true, true]);
    reconciliation.commit(9, mix([b, c]));
    expect(canSend.map((guard) => guard?.())).toEqual([false, false]);
    await reconciliation.settled();
    expect(client.writeMixerNumber).toHaveBeenCalledTimes(2);
    expect(client.writeMixerString).toHaveBeenCalledTimes(2);
  });

  it('retries a scoped file write after the same owner moves to a newer audible revision', async () => {
    const { client, reconciliation } = setup(undefined, true);
    const staleWrite = createDeferred<MixerRevisionReply>();
    client.writeMixerString.mockReturnValueOnce(staleWrite.promise);
    const write = reconciliation.writeEffectString(
      a.id,
      a.definitionKey,
      'same-widget-id',
      'after move.wav',
      () => true,
    );
    reconciliation.commit(6, mix([send, b, c], [a]), false, [a.id]);
    await reconciliation.settled();
    staleWrite.resolve({ ok: true, receipt: { outcome: 'stale-base', audibleRevision: 1n } });
    await write;
    expect(
      client.writeMixerString.mock.calls.map(([{ fence, token, value }]) => [
        fence.baseRevision,
        token,
        value,
      ]),
    ).toEqual([
      [0n, 0, 'after move.wav'],
      [1n, 0, 'after move.wav'],
    ]);
  });

  it('keeps matching widget identities private to each owner and fences a write after removal', async () => {
    const { client, reconciliation } = setup(undefined, true);
    await reconciliation.writeEffectString(
      a.id,
      a.definitionKey,
      'same-widget-id',
      'echo.wav',
      () => true,
    );
    await reconciliation.writeEffectString(
      b.id,
      b.definitionKey,
      'same-widget-id',
      'filter.wav',
      () => true,
    );
    expect(
      client.writeMixerString.mock.calls.map(([{ token, channel, value }]) => [
        token,
        channel,
        value,
      ]),
    ).toEqual([
      [0, 'gS_delay', 'echo.wav'],
      [1, 'gS_filter', 'filter.wav'],
    ]);

    reconciliation.commit(6, mix([send, b, c], [a]), false, [a.id]);
    await reconciliation.settled();
    await reconciliation.writeEffectNumbers(
      a.id,
      a.definitionKey,
      [{ parameterId: 'gain', value: 0.75 }],
      () => true,
    );
    expect(client.writeMixerNumber.mock.lastCall?.[0]).toMatchObject({
      fence: { baseRevision: 1n },
      token: 0,
      channel: 'gk_delay',
    });
    await reconciliation.writeEffectString(
      a.id,
      a.definitionKey,
      'same-widget-id',
      'changed.wav',
      () => true,
    );
    const canSend = client.writeMixerString.mock.lastCall?.[1];
    expect(canSend?.()).toBe(true);
    reconciliation.commit(7, mix([send, b, c]));
    expect(canSend?.()).toBe(false);
    await reconciliation.settled();
    await reconciliation.writeEffectString(
      a.id,
      a.definitionKey,
      'same-widget-id',
      'too late.wav',
      () => true,
    );
    expect(client.writeMixerString).toHaveBeenCalledTimes(3);

    const restored = {
      ...a,
      stringBindings: [{ id: 'same-widget-id', channel: 'gS_delay', value: 'restored.wav' }],
      numericValues: [{ id: 'gain', value: 0.25 }],
    };
    reconciliation.commit(8, mix([send, b, c], [restored]));
    await reconciliation.settled();
    const fence = client.prepareMixerRevision.mock.lastCall?.[0].fence;
    expect(client.writeMixerString.mock.lastCall?.[0]).toMatchObject({
      fence,
      token: 0,
      channel: 'gS_delay',
      value: 'restored.wav',
    });
    expect(client.writeMixerNumber.mock.lastCall?.[0]).toMatchObject({
      fence,
      token: 0,
      channel: 'gk_delay',
      value: 0.25,
    });
    expect(client.writeMixerString.mock.invocationCallOrder.at(-1)).toBeLessThan(
      client.publishMixerRevision.mock.invocationCallOrder.at(-1)!,
    );
  });

  it('ignores a previous session completion after device teardown', async () => {
    const { client, issue, reconciliation, end } = setup();
    const prepared = createDeferred<MixerRevisionReply>();
    client.prepareMixerRevision.mockReturnValueOnce(prepared.promise);
    reconciliation.commit(6, mix([send, b, c], [a]), false, [a.id]);
    end();
    reconciliation.close();
    prepared.resolve({ ok: true, receipt: { outcome: 'prepared', audibleRevision: 0n } });
    await reconciliation.settled();
    expect(client.publishMixerRevision).not.toHaveBeenCalled();
    expect(issue).not.toHaveBeenCalled();
  });
});

describe('routing on the mixer publication queue', () => {
  const strip = (id: string, role: 'source' | 'return' | 'master') => ({
    id,
    role,
    name: id,
    ordinal: 0,
    levelDb: 0,
    gate: 1,
    pan: 0,
    output: role === 'master' ? null : 'Master',
  });
  const routing = {
    version: 1 as const,
    namedIngress: [],
    strips: [
      { ...strip('lead', 'source'), output: 1, gate: 1 as const, slot: 0, meterKey: '1' },
      {
        ...strip('Master', 'master'),
        output: null,
        gate: 1 as const,
        slot: 1,
        meterKey: 'sub_Master',
      },
    ],
    sends: [],
  };
  const sendEntry = { ...send, definitionKey: 'Room', amount: 0.5, gate: 1 };
  function project(room = false, tap = false, amount = 0.5): MixerEndpoint {
    return [
      strip('lead', 'source'),
      strip('Master', 'master'),
      ...(room ? [strip('Room', 'return')] : []),
    ].flatMap((s) =>
      ['pre', 'post'].map((t) => ({
        key: s.id + ':' + t,
        strip: s,
        entries: tap && t === 'post' && s.id === 'lead' ? [{ ...sendEntry, amount }] : [],
      })),
    );
  }
  function start(
    maxStrips = 256,
    stageRouteAutomation?: ConstructorParameters<
      typeof LiveMixerReconciliation
    >[0]['stageRouteAutomation'],
  ) {
    let rev = 0n;
    const client = {
      prepareMixerRevision: vi.fn(),
      publishMixerRevision: vi.fn(),
      inspectMixerRevision: vi.fn(),
      cancelMixerRevision: vi.fn(),
      prepareMixerRouting: vi.fn(
        async (_candidate: MixerRoutingCandidate): Promise<MixerRevisionReply> => ({
          ok: true,
          receipt: { outcome: 'prepared', audibleRevision: rev },
        }),
      ),
      publishMixerRouting: vi.fn(async (): Promise<MixerRevisionReply> => applied(++rev)),
      cancelMixerRouting: vi.fn(async (): Promise<MixerRevisionReply> => ({
        ok: true,
        receipt: { outcome: 'cancelled', audibleRevision: rev },
      })),
      inspectMixerRouting: vi.fn(async () => applied(rev)),
      getMixerRoutingStatus: vi.fn<EngineClient['getMixerRoutingStatus']>(),
    };
    const onIssue = vi.fn();
    const reconciliation = new LiveMixerReconciliation({
      onIssue,
      documentId: 'project-id',
      revision: 0,
      endpoint: project(),
      owners: new Map(),
      stageRouteAutomation,
      routing,
      routeStatus: {
        ...status,
        snapshot: {
          activeOwners: 0,
          highWater: 0,
          residentOwners: 0,
          released: 0n,
          documentId: null,
          chains: Array.from({ length: 512 }, () => []),
        },
        ingressEpoch: 1n,
        maxStrips,
        maxSends: 1024,
        strips: routing.strips.map((s) => ({
          ...s,
          role: s.role === 'source' ? 0 : 2,
          output: s.output ?? 65535,
          incarnation: 1n,
        })),
        sends: [],
      },
      status,
      client,
      isCurrent: () => true,
      wait: async () => {},
    });
    return { client, reconciliation, onIssue };
  }
  it('acknowledges unchanged mixer gates without publishing an audio revision', async () => {
    const { client, reconciliation } = start();
    expect(reconciliation.commit(1, project())).toBe(false);
    await reconciliation.settled();
    expect(reconciliation.hasReconciledRevision(1)).toBe(true);
    expect(reconciliation.hasReconciledRevision(2)).toBe(false);
    expect(client.prepareMixerRouting).not.toHaveBeenCalled();
  });

  it('keeps an uninstalled disabled insert out of the audible route revisions', async () => {
    const { client, reconciliation } = start();
    const draft = project().map((site, index) =>
      index === 0 ? { ...site, entries: [{ ...cold, enabled: false }] } : site,
    );
    reconciliation.commit(1, draft);
    await reconciliation.settled();
    expect(client.prepareMixerRouting).not.toHaveBeenCalled();
    reconciliation.commit(2, project());
    await reconciliation.settled();
    expect(client.prepareMixerRouting).not.toHaveBeenCalled();
  });
  it('adopts gates restored with Score history but refuses a combined topology edit', async () => {
    const { client, reconciliation } = start();
    const muted = project().map((site) => ({
      ...site,
      strip: { ...site.strip!, gate: 0 },
    }));
    reconciliation.commit(1, muted, true);
    await reconciliation.settled();
    expect(client.prepareMixerRouting.mock.calls[0]?.[0].strips.map((strip) => strip.gate)).toEqual(
      [0, 0],
    );
    reconciliation.commit(2, project(true), true);
    await reconciliation.settled();
    expect(client.prepareMixerRouting).toHaveBeenCalledTimes(1);
    expect(client.publishMixerRouting).toHaveBeenCalledTimes(1);
  });
  it('prepares empty Room, adds a tap, restores history and protects against slot reuse', async () => {
    const { client, reconciliation } = start();
    for (const [i, mix] of [
      project(true),
      project(true, true),
      project(true, true, 0.25),
      project(true),
      project(),
      project(true),
    ].entries()) {
      reconciliation.commit(i + 1, mix);
      await reconciliation.settled();
    }
    const calls = client.prepareMixerRouting.mock.calls.map(([c]) => c);
    expect(calls.map((c) => c.strips.length)).toEqual([3, 3, 3, 3, 2, 3]);
    expect(calls[1]!.sends[0]).toMatchObject({ amount: 0.5, destination: 2 });
    expect(calls[2]!.sends[0]).toMatchObject({ amount: 0.25, destination: 2 });
    expect(calls[5]!.strips.find((s) => s.slot === 2)!.incarnation).toBeGreaterThan(
      calls[0]!.strips.find((s) => s.slot === 2)!.incarnation,
    );
    expect(client.prepareMixerRevision).not.toHaveBeenCalled();
  });
  it('clears an undone capacity refusal and retries a later pending return when a slot is freed', async () => {
    const { client, reconciliation, onIssue } = start(3);
    const hall = ['pre', 'post'].map((chain) => ({
      key: `Hall:${chain}`,
      strip: strip('Hall', 'return'),
      entries: [],
    }));
    const room = project(true);
    const both = [...room, ...hall];
    const commit = async (revision: number, mix: MixerEndpoint) => {
      reconciliation.commit(revision, mix);
      await reconciliation.settled();
    };
    await commit(1, room);
    await commit(2, both);
    expect(onIssue.mock.lastCall?.[0]).toMatchObject({
      detail: expect.stringContaining('capacity'),
    });
    expect(client.prepareMixerRouting).toHaveBeenCalledTimes(1);

    await commit(3, room);
    expect(onIssue.mock.lastCall?.[0]).toMatchObject({ revision: 3, detail: null });
    await commit(4, both);
    expect(onIssue.mock.lastCall?.[0]).toMatchObject({
      revision: 4,
      detail: expect.stringContaining('capacity'),
    });
    await commit(5, [...project(), ...hall]);
    expect(onIssue.mock.lastCall?.[0]).toMatchObject({ revision: 5, detail: null });
    const graphs = client.prepareMixerRouting.mock.calls.map(([candidate]) => candidate);
    expect(graphs.map(({ strips }) => strips.length)).toEqual([3, 2, 3]);
    const oldReturn = graphs[0]!.strips[1]!;
    const reusedReturn = graphs[2]!.strips[1]!;
    expect(reusedReturn.slot).toBe(oldReturn.slot);
    expect(reusedReturn.incarnation).toBeGreaterThan(oldReturn.incarnation);
  });

  it.each(['remove', 'restore'] as const)(
    'rebases a queued edit after a late receipt for %s on a return',
    async (action) => {
      const { client, reconciliation } = start();
      const room = project(true, true);
      // Removing Room retargets its Send to Master. Undo restores both together.
      const removed = project(false, true).map((site) => ({
        ...site,
        entries: site.entries.map((entry) => ({ ...entry, definitionKey: 'Master' })),
      }));
      reconciliation.commit(1, action === 'remove' ? room : removed);
      await reconciliation.settled();
      const receipt = createDeferred<void>();
      const publish = client.publishMixerRouting.getMockImplementation()!;
      client.publishMixerRouting.mockImplementationOnce(async () => {
        const result = await publish();
        await receipt.promise;
        return result;
      });
      reconciliation.commit(2, action === 'remove' ? removed : room);
      await vi.waitFor(() => expect(client.publishMixerRouting).toHaveBeenCalledTimes(2));
      reconciliation.commit(3, action === 'remove' ? room : project(true, true, 0.25));
      receipt.resolve();
      await reconciliation.settled();

      expect(client.publishMixerRouting).toHaveBeenCalledTimes(3);
      const latest = client.prepareMixerRouting.mock.lastCall![0];
      expect(latest.fence).toMatchObject({ baseRevision: 2n, desiredRevision: 3n });
      expect(latest.strips).toHaveLength(3);
      expect(latest.sends[0]).toMatchObject({
        destination: 2,
        amount: action === 'remove' ? 0.5 : 0.25,
      });
    },
  );

  it.each(['confirmed', 'wrong-owner', 'stale-generation'] as const)(
    'inspects a lost routing receipt before adopting %s',
    async (mode) => {
      const { client, reconciliation } = start();
      client.publishMixerRouting.mockResolvedValueOnce({
        ok: true,
        receipt: { outcome: 'unknown', audibleRevision: 0n },
      });
      client.getMixerRoutingStatus.mockImplementation(async () => {
        const c = client.prepareMixerRouting.mock.calls[0]![0];
        const snapshot = observed(
          1n,
          c.chains.map((row) => [...row]),
          c.fence.desiredRevision,
          c.fence.requestId,
        );
        return {
          ok: true,
          status: {
            ...snapshot.status,
            maxStrips: 256,
            maxSends: 1024,
            ingressEpoch: c.ingressEpoch,
            sends: c.sends,
            strips:
              mode === 'wrong-owner' ? c.strips.map((s) => ({ ...s, incarnation: 42n })) : c.strips,
            engineGeneration: mode === 'stale-generation' ? 19n : 20n,
          },
        };
      });
      reconciliation.commit(1, project(true));
      await reconciliation.settled();
      reconciliation.commit(2, project(true, true));
      await reconciliation.settled();
      expect(client.getMixerRoutingStatus).toHaveBeenCalled();
      if (mode === 'confirmed')
        expect(client.prepareMixerRouting.mock.lastCall![0].fence.baseRevision).toBe(1n);
      else expect(client.prepareMixerRouting).toHaveBeenCalledTimes(1);
    },
  );
  it('does not double a dry signal when a requested wet insert is unsupported', async () => {
    const { client, reconciliation } = start();
    const wet = (tap: boolean) =>
      project(true, tap).map((site) =>
        site.key === 'Room:pre' ? { ...site, entries: [cold] } : site,
      );
    reconciliation.commit(1, project(true));
    await reconciliation.settled();
    reconciliation.commit(2, wet(false));
    reconciliation.commit(3, wet(true));
    await reconciliation.settled();
    expect(client.prepareMixerRouting).toHaveBeenCalledTimes(1);
    reconciliation.commit(4, project(true, true));
    await reconciliation.settled();
    expect(client.prepareMixerRouting.mock.lastCall![0].sends).toHaveLength(1);
  });
  it('retries strip and output edits after a blocked return is repaired', async () => {
    const { client, reconciliation } = start();
    const mix = (levelDb: number, output: string, broken: boolean) =>
      project(true).map((site) => ({
        ...site,
        strip:
          site.strip?.id === 'Room'
            ? { ...site.strip, levelDb }
            : site.strip?.id === 'lead'
              ? { ...site.strip, output }
              : site.strip,
        entries: site.key === 'Room:pre' && broken ? [cold] : site.entries,
      }));
    reconciliation.commit(1, mix(0, 'Master', true));
    await reconciliation.settled();
    reconciliation.commit(2, mix(-6, 'Master', true));
    await reconciliation.settled();
    reconciliation.commit(3, mix(-6, 'Room', true));
    await reconciliation.settled();
    expect(client.prepareMixerRouting).not.toHaveBeenCalled();
    reconciliation.commit(4, mix(-6, 'Room', false));
    await reconciliation.settled();
    const installed = client.prepareMixerRouting.mock.lastCall![0];
    expect(installed.strips.find(({ slot }) => slot === 0)?.output).toBe(2);
    expect(installed.strips.find(({ slot }) => slot === 2)?.levelDb).toBe(-6);
  });

  it('releases staged route curves if Undo supersedes preparation before admission', async () => {
    const rollback = vi.fn(async () => {});
    const stage = vi.fn(async () => rollback);
    const { client, reconciliation } = start(256, stage);
    reconciliation.commit(1, project(true, true));
    reconciliation.commit(2, project());
    await reconciliation.settled();
    expect(stage).toHaveBeenCalledOnce();
    expect(rollback).toHaveBeenCalledOnce();
    expect(client.publishMixerRouting).not.toHaveBeenCalled();
  });
  it('cancels superseded preparation and ignores completions after close', async () => {
    const { client, reconciliation } = start();
    reconciliation.commit(1, project(true));
    reconciliation.commit(2, project());
    await reconciliation.settled();
    expect(client.cancelMixerRouting).toHaveBeenCalledOnce();
    expect(client.publishMixerRouting).not.toHaveBeenCalled();
    reconciliation.commit(3, project(true));
    reconciliation.close();
    await reconciliation.settled();
    expect(client.publishMixerRouting).not.toHaveBeenCalled();
  });
});
