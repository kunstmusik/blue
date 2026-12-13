import { describe, expect, it } from 'vite-plus/test';
import {
  buildLiveRoutingPlan,
  validateLiveRouting,
  type LiveRoutingStrip,
} from './live-routing-plan';

const master: LiveRoutingStrip = { id: 'master-slot', name: 'Master', role: 'master', sends: [] };
const source: LiveRoutingStrip = { id: 'voice', name: 'Lead', role: 'source', sends: [] };
const room: LiveRoutingStrip = { id: 'room-slot', name: 'Room A', role: 'return', sends: [] };
const hall: LiveRoutingStrip = { id: 'hall-slot', name: 'Hall', role: 'return', sends: [] };

describe('live mixer routing graph', () => {
  it('resolves declared names exactly and preserves distinct taps including zero amounts', () => {
    const input: LiveRoutingStrip[] = [
      {
        ...source,
        output: 'master',
        sends: [
          { id: 's1', destination: 'Room A', amount: 0, enabled: true, tap: 'pre' },
          { id: 's2', destination: 'Room A', amount: 0.3, enabled: false, tap: 'post' },
        ],
      },
      room,
      master,
    ];
    expect(validateLiveRouting(input)).toEqual([]);
    const plan = buildLiveRoutingPlan(input);
    expect(plan.strips[0]).toMatchObject({
      outputId: master.id,
      sends: [
        { targetId: room.id, tap: 'pre', amount: 0 },
        { targetId: room.id, tap: 'post' },
      ],
    });
    input[0] = { ...source, output: 'room-slot' };
    expect(plan.strips[0]?.sends).toHaveLength(2);
    expect(Object.isFrozen(plan.strips[0]?.sends[0])).toBe(true);
    expect(validateLiveRouting(input)).toMatchObject([{ code: 'invalid-destination' }]);
  });

  it('rejects reserved names, case-sensitive typos and colliding Csound aliases', () => {
    expect(validateLiveRouting([master, { ...room, name: 'master' }])).toContainEqual(
      expect.objectContaining({ code: 'invalid-name', channelId: room.id }),
    );
    expect(validateLiveRouting([master, room, { ...hall, name: 'Room_A' }])).toContainEqual(
      expect.objectContaining({ code: 'duplicate-name', channelId: hall.id }),
    );
    expect(validateLiveRouting([master, room, { ...source, output: 'ROOM A' }])).toContainEqual(
      expect.objectContaining({ code: 'invalid-destination', channelId: source.id }),
    );
    expect(
      validateLiveRouting([
        master,
        { ...source, name: 'Destination' },
        { ...room, output: 'Destination' },
      ]),
    ).toContainEqual(expect.objectContaining({ code: 'invalid-destination', channelId: room.id }));
  });

  it('finds hidden and disconnected cycles through disabled Sends and output edges', () => {
    const input = [
      {
        ...room,
        output: 'Hall',
      },
      master,
      {
        ...hall,
        sends: [{ id: 's', destination: 'Room A', amount: 0, enabled: false }],
      },
    ];
    expect(validateLiveRouting(input).filter(({ code }) => code === 'cycle')).toMatchObject([
      { channelId: room.id, destination: 'Hall' },
      { channelId: hall.id, entryId: 's', destination: 'Room A' },
    ]);
    expect(() => buildLiveRoutingPlan(input)).toThrow(/cycle/);
  });

  it('retains the stock reverse postorder for returns even when presentation order differs', () => {
    const chamber: LiveRoutingStrip = { id: 'c', name: 'Chamber', role: 'return', sends: [] };
    const input = [room, hall, { ...chamber, output: 'Room A' }, source, master];
    expect(buildLiveRoutingPlan(input).processingOrder).toEqual([
      source.id,
      chamber.id,
      hall.id,
      room.id,
      master.id,
    ]);
  });

  it('rejects invalid Send amounts and master outbound edges', () => {
    expect(
      validateLiveRouting([
        master,
        {
          ...source,
          sends: [{ id: 'bad', destination: 'Master', amount: Infinity, enabled: true }],
        },
      ]),
    ).toMatchObject([{ code: 'invalid-send-amount', entryId: 'bad' }]);
    expect(validateLiveRouting([{ ...master, output: 'Room A' }, room])).toMatchObject([
      { code: 'invalid-destination', channelId: master.id },
    ]);
  });
});
