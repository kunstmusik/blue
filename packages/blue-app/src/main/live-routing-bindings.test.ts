import { BlueData, BSBHSlider, Effect, type LiveMixerRoutingManifest } from '@blue/data';
import { MIXER_BYPASS_TOKEN_FLAG, type MixerRoutingStatus } from '@blue/engine-client';
import { expect, it } from 'vite-plus/test';
import {
  assignExplicitBsbWidgetSnapshotId,
  assignExplicitMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import {
  compileLiveMixer,
  ensureMixerEditorIdentities,
  snapshotInstalledMixer,
} from './live-mixer-project';
import type { MixerEndpoint } from './live-mixer-reconciliation';
import { withRouteMeters } from './meter-binding';
import { LiveRoutingReconciliation, type RouteStrip } from './live-routing-reconciliation';

const master: RouteStrip = {
  id: 'master-bus',
  editorId: 'master',
  role: 'master',
  name: 'Master',
  ordinal: 0,
  output: null,
  levelDb: 0,
  pan: 0.5,
  gate: 1,
};
const source: RouteStrip = {
  ...master,
  id: 'lead-bus',
  editorId: 'lead',
  role: 'source',
  name: 'Lead',
  output: 'Master',
};
const room: RouteStrip = {
  ...master,
  id: 'room-bus',
  editorId: 'room',
  role: 'return',
  name: 'Room',
  output: 'Master',
};
const endpoint: MixerEndpoint = [
  { key: 'lead-bus:pre', strip: source, entries: [] },
  {
    key: 'lead-bus:post',
    strip: source,
    entries: [
      {
        kind: 'send',
        id: 'startup',
        editorId: 'send-1',
        definitionKey: 'Master',
        enabled: true,
        amount: 0.25,
        gate: 1,
      },
    ],
  },
  { key: 'master-bus:pre', strip: master, entries: [] },
  { key: 'master-bus:post', strip: master, entries: [] },
];
const manifest: LiveMixerRoutingManifest = {
  version: 1,
  namedIngress: [],
  strips: [
    { ...source, output: 1, slot: 0, gate: 1, meterKey: 'lead' },
    { ...master, output: null, slot: 1, gate: 1, meterKey: 'master' },
  ],
  sends: [
    {
      id: 'startup',
      token: 1024,
      destination: 1,
      enabled: true,
      amount: 0.25,
      gate: 1,
      amountChannel: 'gkStartupSend',
    },
  ],
};
const status: MixerRoutingStatus = {
  ready: true,
  configured: true,
  cold: true,
  tail: true,
  engineGeneration: 1n,
  audibleRevision: 0n,
  snapshot: {
    activeOwners: 0,
    highWater: 0,
    residentOwners: 0,
    released: 0n,
    documentId: null,
    chains: Array.from({ length: 512 }, (_, i) => (i === 1 ? [1024] : [])),
  },
  ingressEpoch: 1n,
  maxStrips: 256,
  maxSends: 1024,
  maxSites: 512,
  maxEntries: 2048,
  maxReceipts: 128,
  strips: [
    { slot: 0, role: 0, output: 1, incarnation: 1n, levelDb: 0, pan: 0.5, gate: 1 },
    { slot: 1, role: 2, output: 65535, incarnation: 1n, levelDb: 0, pan: 0.5, gate: 1 },
  ],
  sends: [{ token: 1024, destination: 1, incarnation: 1n, enabled: true, amount: 0.25, gate: 1 }],
};

it('retains effect and widget bindings when a Score edit recompiles against the installed mixer', () => {
  const data = new BlueData();
  const effect = new Effect();
  const wet = new BSBHSlider();
  effect.getGraphicInterface().getRootGroup().addChild(wet);
  data.getMixer().getMaster().getPreEffects().push(effect);
  assignExplicitMixerEntrySnapshotId(effect, 'startup-reverb');
  assignExplicitBsbWidgetSnapshotId(wet, 'startup-wet');
  const projected = new BlueData();
  projected.setMixer(snapshotInstalledMixer(data.getMixer()));
  ensureMixerEditorIdentities(projected);

  const copy = projected.getMixer().getMaster().getPreEffects()[0] as Effect;
  const control = copy.getGraphicInterface().getRootGroup().getChildren()[0]!;
  expect(copy).not.toBe(effect);
  expect(control).not.toBe(wet);
  expect(compileLiveMixer.effectIdentity!(copy)).toBe('startup-reverb');
  expect(compileLiveMixer.widgetIdentity!(control)).toBe('startup-wet');
});

it.each(['dualPan', 'stereoPan'] as const)(
  'does not silently approximate %s on a new return',
  (stereoPanMode) => {
    const routing = new LiveRoutingReconciliation(manifest, status, endpoint);
    const site = { key: 'room-bus:pre', strip: { ...room, stereoPanMode }, entries: [] };
    expect(() => routing.plan([...endpoint, site], new Map())).toThrow(/Balance/);
    const corrected = routing.plan([...endpoint, { ...site, strip: room }], new Map());
    expect(corrected.stripOwners.get(room.id)?.slot).toBe(2);
  },
);

it('protects compiled automation and binds new faders and Sends only after adoption', () => {
  const routing = new LiveRoutingReconciliation(manifest, status, endpoint);
  const scoped: MixerEndpoint = [
    ...endpoint,
    { key: 'room-bus:pre', strip: room, entries: [] },
    {
      key: 'room-bus:post',
      strip: room,
      entries: [
        {
          kind: 'send',
          id: 'new-send',
          editorId: 'send-2',
          definitionKey: 'Master',
          enabled: true,
          amount: 0.45,
          gate: 1,
        },
      ],
    },
  ];
  expect(routing.ownsControl('lead:send-1::sendLevel', scoped)).toBe(true);
  expect(routing.ownsControl('room::level', scoped)).toBe(true);
  expect(routing.ownsControl('room:send-2::sendLevel', scoped)).toBe(true);
  expect(routing.binding('room::level')).toBeUndefined();
  expect(routing.binding('room:send-2::sendLevel')).toBeUndefined();

  routing.adopt(routing.plan(scoped, new Map()), scoped);
  const fader = routing.binding('room::level');
  const send = routing.binding('room:send-2::sendLevel');
  expect(fader).toMatchObject({ kind: 1, slot: 2 });
  expect(routing.binding('room::pan')).toMatchObject({ kind: 2, slot: 2 });
  expect(send).toMatchObject({ kind: 0, slot: 1025 });
  expect(routing.binding('lead:send-1::sendLevel')).toBeUndefined();

  const controls = [
    {
      label: 'Lead',
      key: 'lead:send-1::sendLevel',
      ownerId: 'send-1',
      kind: 'send' as const,
      runtimeId: 'startup',
      value: 0.25,
      automated: true,
    },
    {
      label: 'Room',
      key: 'room::level',
      ownerId: 'room',
      kind: 'strip' as const,
      runtimeId: room.id,
      value: -6,
      automated: true,
    },
    {
      label: 'Room → Master',
      key: 'room:send-2::sendLevel',
      ownerId: 'send-2',
      kind: 'send' as const,
      runtimeId: 'new-send',
      value: 0.45,
      automated: true,
    },
  ];
  expect(routing.updateAutomation(controls).pending.map(({ ownerId }) => ownerId)).toEqual([
    'room',
    'send-2',
  ]);
  expect(routing.binding('room::level')).toBeUndefined();
  expect(routing.binding('room::volume')).toBeUndefined();
  expect(routing.binding('room:send-2::sendLevel')).toBeUndefined();
  expect(routing.binding('room::pan')).toBeDefined();
  const names = controls.map((control) => routing.automationName(control));
  expect(names).toEqual([
    undefined,
    `blue_route_level_2_${fader!.incarnation}`,
    `blue_route_send_1025_${send!.incarnation}`,
  ]);
  const automationOff = controls.map((control) => ({ ...control, automated: false }));
  expect(routing.updateAutomation(automationOff).released.map(({ value }) => value)).toEqual([
    -6, 0.45,
  ]);
  expect(routing.binding('room::level')).toBe(fader);
  expect(routing.binding('room:send-2::sendLevel')).toBe(send);

  routing.adopt(routing.plan(endpoint, new Map()), endpoint);
  expect(routing.binding('room::level')).toBeUndefined();
  expect(routing.automationName(controls[2]!)).toBeUndefined();
  routing.adopt(routing.plan(scoped, new Map()), scoped);
  expect(routing.binding('room::level')?.incarnation).not.toBe(fader?.incarnation);
  expect(routing.binding('room:send-2::sendLevel')?.incarnation).not.toBe(send?.incarnation);
});

it('rejects a stale layout before binding any strip or Send', () => {
  const stale = [
    { ...status, strips: status.strips.map((s) => ({ ...s, incarnation: 2n })) },
    { ...status, sends: status.sends.map((s) => ({ ...s, incarnation: 2n })) },
    {
      ...status,
      snapshot: {
        ...status.snapshot!,
        chains: Array.from({ length: 512 }, (_, i) => (i === 0 ? [1024] : [])),
      },
    },
    { ...status, snapshot: undefined },
  ];
  for (const peer of stale)
    expect(() => new LiveRoutingReconciliation(manifest, peer, endpoint)).toThrow(/startup/);
});

it.each([false, true])(
  'protects the startup return slot while preserving named ingress: %s',
  (pinned) => {
    const returnStrip = { ...room, slot: 2, output: 1, gate: 1 as const, meterKey: 'room' };
    const placed = [
      ...endpoint,
      { key: 'room-bus:pre', strip: room, entries: [] },
      { key: 'room-bus:post', strip: room, entries: [] },
    ];
    const routing = new LiveRoutingReconciliation(
      {
        ...manifest,
        namedIngress: pinned ? [room.id] : [],
        strips: [...manifest.strips, returnStrip],
      },
      {
        ...status,
        strips: [...status.strips, { ...returnStrip, role: 1, incarnation: 1n }],
      },
      placed,
    );
    if (pinned) {
      expect(() => routing.plan(endpoint, new Map())).toThrow('writes directly to Room');
      return;
    }
    const removed = routing.plan(endpoint, new Map());
    expect(removed.stripOwners.get(room.id)).toBeUndefined();
    routing.adopt(removed, endpoint);
    const other = { ...room, id: 'other', editorId: 'other', name: 'Other' };
    const added = routing.plan(
      [...endpoint, { key: 'other:pre', strip: other, entries: [] }],
      new Map(),
    );
    expect(added.stripOwners.get(other.id)).toMatchObject({ slot: 3 });
    const restored = routing.plan(placed, new Map());
    expect(restored.stripOwners.get(room.id)).toMatchObject({ slot: 2 });
    expect(restored.stripOwners.get(room.id)!.incarnation).toBeGreaterThan(1n);
  },
);

it('publishes the bypass bit on a routed effect, including when moving its strip', () => {
  const routing = new LiveRoutingReconciliation(manifest, status, endpoint);
  const fx = {
    kind: 'effect' as const,
    id: 'echo',
    enabled: false,
    definitionKey: 'delay',
  };
  const placed = [...endpoint, { key: 'room-bus:pre', strip: room, entries: [fx] }];
  const owners = new Map([[fx.id, { token: 4 }]]);
  const pre = routing.plan(placed, owners);
  expect(pre.chains[4]).toEqual([4 | MIXER_BYPASS_TOKEN_FLAG]);
  routing.adopt(pre, placed);
  const post = routing.plan(
    [
      ...endpoint,
      { key: 'room-bus:pre', strip: room, entries: [] },
      { key: 'room-bus:post', strip: room, entries: [{ ...fx, enabled: true }] },
    ],
    owners,
  );
  expect(post.chains[4]).toEqual([]);
  expect(post.chains[5]).toEqual([4]);
});

it('binds only confirmed return meters and uses a fresh key for a restored startup slot', () => {
  const initial = [
    ...endpoint,
    { key: 'room-bus:pre', strip: room, entries: [] },
    { key: 'room-bus:post', strip: room, entries: [] },
  ];
  const startup = {
    ...manifest,
    strips: [...manifest.strips, { ...room, output: 1, slot: 2, gate: 1, meterKey: 'sub_Room' }],
  } as const;
  const routing = new LiveRoutingReconciliation(
    startup,
    {
      ...status,
      strips: [
        ...status.strips,
        { slot: 2, role: 1, output: 1, incarnation: 1n, levelDb: 0, pan: 0.5, gate: 1 },
      ],
    },
    initial,
  );
  const payload = {
    nchnls: 2,
    entries: [
      { kind: 'source', csdKey: 'lead', stripId: 'lead', displayName: 'Lead' },
      { kind: 'sub', csdKey: 'sub_Room', stripId: 'room', displayName: 'Room' },
    ],
  } as const;
  const bound = () => withRouteMeters(payload, routing.meterOwners).entries;
  expect(bound()).toEqual([
    payload.entries[0],
    { kind: 'sub', csdKey: 'route_2_1', stripId: 'room', displayName: 'Room', incarnation: '1' },
  ]);
  const renamed = initial.map((site) =>
    site.strip?.id === room.id ? { ...site, strip: { ...room, name: 'New Room' } } : site,
  );
  routing.adopt(routing.plan(renamed, new Map()), renamed);
  expect(bound()[1]).toMatchObject({ csdKey: 'route_2_1', displayName: 'New Room' });
  routing.adopt(routing.plan(endpoint, new Map()), endpoint);
  expect(bound()).toEqual([payload.entries[0]]);
  routing.adopt(routing.plan(renamed, new Map()), renamed);
  expect(bound()[1]).toMatchObject({
    csdKey: 'route_2_2',
    displayName: 'New Room',
    incarnation: '2',
  });
});

it('rebinds compiled Send controls at the confirmed tap and fences automation by stable identity', () => {
  const routing = new LiveRoutingReconciliation(manifest, status, endpoint);
  const sourceSend = endpoint[1]!.entries[0]!;
  const moved: MixerEndpoint = [
    endpoint[0]!,
    { ...endpoint[1]!, entries: [] },
    ...endpoint.slice(2),
    { key: 'room-bus:pre', strip: room, entries: [] },
    { key: 'room-bus:post', strip: room, entries: [sourceSend] },
  ];
  const original = 'lead:send-1::sendLevel';
  const destination = 'room:send-1::sendLevel';
  expect(routing.compiledSendBinding(original, endpoint)).toBe('gkStartupSend');
  expect(routing.compiledSendBinding(original, moved)).toBeUndefined();
  expect(routing.compiledSendBinding(destination, moved)).toBeUndefined();
  const prepared = routing.plan(moved, new Map());
  expect(prepared.sendOwners.get('startup')).toMatchObject({ token: 1024, incarnation: 1n });
  routing.adopt(prepared, moved);
  expect(routing.compiledSendBinding(original, moved)).toBeUndefined();
  expect(routing.compiledSendBinding(destination, moved)).toBe('gkStartupSend');
  expect(
    routing.updateAutomation([
      {
        label: 'Room',
        key: destination,
        ownerId: 'send-1',
        runtimeId: 'startup',
        kind: 'send',
        value: 0.7,
        automated: true,
      },
    ]).pending,
  ).toEqual([]);
  expect(routing.compiledSendBinding(destination, moved)).toBeUndefined();
  expect(routing.ownsControl(destination, moved)).toBe(true);
});

it('protects an installed raw destination from a newly authored matching return', () => {
  const routing = new LiveRoutingReconciliation(
    { ...manifest, unmappedIngress: ['ga_bluesub_Room_0'] },
    status,
    endpoint,
  );
  expect(() =>
    routing.plan([...endpoint, { key: 'room-bus:pre', strip: room, entries: [] }], new Map()),
  ).toThrow(/installed instrument.*Room/);
  const unrelated = { ...room, name: 'New Return' };
  expect(
    routing
      .plan([...endpoint, { key: 'room-bus:pre', strip: unrelated, entries: [] }], new Map())
      .stripOwners.has(room.id),
  ).toBe(true);
});
