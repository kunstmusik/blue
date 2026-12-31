import { readFileSync } from 'node:fs';
import { describe, it, expect } from 'vite-plus/test';
import {
  encodeCreateAutomation,
  encodeUpdateAutomation,
  encodeNameCommand,
  encodeNoPayloadCommand,
  decodeAutomationList,
  decodeEngineStatePayload,
  AutomationCurveCode,
  CMD_CREATE_AUTOMATION,
  CMD_UPDATE_AUTOMATION,
  CMD_BATCH_CREATE_AUTOMATIONS,
  CMD_BATCH_UPDATE_AUTOMATIONS,
  CMD_DELETE_AUTOMATION,
  CMD_ENABLE_AUTOMATION,
  CMD_DISABLE_AUTOMATION,
  CMD_LIST_AUTOMATION,
  CMD_CLEAR_AUTOMATION,
  CMD_GET_ENGINE_STATE,
  CMD_GET_CAPABILITIES,
  CMD_BATCH_SET_CHANNELS,
  CMD_BATCH_GET_CHANNELS,
  CMD_SET_CHANNEL,
  CMD_GET_CHANNEL,
  CMD_RUNTIME_SCORE_CLIPS_FEEDBACK,
  encodeBatchCreateAutomations,
  encodeBatchUpdateAutomations,
  decodeBatchAutomationIds,
  encodeSetChannels,
  encodeGetChannels,
  decodeBatchChannelValues,
  encodeSetChannel,
  encodeGetChannel,
} from '../src/protocol';
import {
  MAX_RUNTIME_SCORE_CLIPS,
  encodeRuntimeScoreStatus,
  encodeRuntimeScoreClipsFeedback,
  decodeRuntimeScoreClipsFeedback,
  encodeRuntimeScoreClipsStatus,
  decodeRuntimeScoreClipsStatus,
  encodeRuntimeScorePublish,
  encodeRuntimeScoreSharedPublish,
  encodeRuntimeScoreControl,
  encodeRuntimeScoreRetire,
  decodeRuntimeScoreStatus,
  decodeRuntimeScoreResult,
  type RuntimeScoreCandidate,
  type RuntimeScoreSharedCandidate,
} from '../src/runtime-score-protocol';

import {
  decodeRuntimeScoreSharedResult,
  decodeRuntimeScoreSharedSnapshot,
  encodeRuntimeScoreSharedControl,
  encodeRuntimeScoreSharedRead,
  type RuntimeScoreSharedControl,
} from '../src/runtime-score-shared-protocol';

describe('Shared Score wire format', () => {
  const fixtures = readFileSync(
    new URL('../../../native/blue-engine/tests/fixtures/shared-playback-wire.tsv', import.meta.url),
    'utf8',
  )
    .trim()
    .split('\n')
    .slice(1)
    .map((row) => {
      const [name, type, valid, hex] = row.split('\t');
      return { name, type, valid: valid === '1', bytes: Buffer.from(hex, 'hex') };
    });

  const owner = { sessionId: 9_007_199_254_740_993n, generation: 0xfedc_ba98_7654_3210n };
  const revision = 9_007_199_254_740_999n;
  const runToken = 0x8000_0000_0000_0015n;
  const instanceId = 0x8000_0000_0000_0002n;
  const commandId = 0xffff_ffff_ffff_fffen;
  const frame = 0xf000_0000_0000_0001n;
  const candidate: RuntimeScoreSharedCandidate = {
    owner,
    revision,
    expectedAppliedRevision: revision - 1n,
    endBeat: 8,
    tailSeconds: 0.25,
    tempo: [{ beat: 0, bpm: 120, linear: false }],
    events: [
      { key: 9n, startBeat: 0.125, endBeat: 1.25, pfields: [7.25, 0.125, 1.125, -0.5] },
      { key: 10n, startBeat: 0.125, endBeat: 0.5, pfields: [7.125, 0.125, 0.375, 4] },
    ],
    automations: [],
    clips: [
      {
        trackKey: 8,
        instanceId,
        durationBeats: 4,
        loop: true,
        audioReader: true,
        events: [{ key: 11n, startBeat: 0, endBeat: 4, pfields: [7.25, 0, 4] }],
      },
    ],
    trackKeys: [7, 8],
    scoreTrackKeys: [7, 0],
    scoreOrder: [1, 0],
    readerEntries: [
      {
        clipInstanceId: instanceId,
        eventKey: 11n,
        mediaId: 12n,
        mediaRevision: revision,
        renderedStart: 10n,
        renderedEnd: 40n,
        entryFrame: 20n,
      },
    ],
  };
  const withTrackInstrument = {
    ...candidate,
    trackInstrumentTargets: [{ trackKey: 7, target: 80 }],
    events: [
      { ...candidate.events[0]!, trackTarget: { originalP1: 1.25, assignable: true } },
      candidate.events[1]!,
    ],
  } satisfies RuntimeScoreSharedCandidate;
  const fence = { owner, requiredAppliedRevision: revision, runToken, commandId };
  const reserve = {
    ...fence,
    kind: 'reserve',
    grid: 'bar',
    crossing: { beat: 20, pass: 4n },
    changes: [
      { trackKey: 7, source: { kind: 'score' }, entry: 'triggerFromStart' },
      { trackKey: 8, source: { kind: 'clip', instanceId }, entry: 'legatoFromProject' },
    ],
  } satisfies RuntimeScoreSharedControl;

  it('encodes mixed publications and all golden requests with the v2 envelope', () => {
    const requests = new Map([
      ['mixed', encodeRuntimeScoreSharedPublish(candidate)],
      ['mixed-track', encodeRuntimeScoreSharedPublish(withTrackInstrument)],
      ['capture-crossing', encodeRuntimeScoreSharedControl(reserve)],
      [
        'prepared-return',
        encodeRuntimeScoreSharedControl({
          ...fence,
          kind: 'reserve',
          grid: 'immediate',
          prepared: true,
          changes: [reserve.changes[0]!],
        }),
      ],
      [
        'resume-parked',
        encodeRuntimeScoreSharedControl({
          ...fence,
          runToken: 0n,
          kind: 'play',
          positionBeat: 0,
          boundedEndBeat: 8,
        }),
      ],
      [
        'ready',
        encodeRuntimeScoreSharedControl({
          ...fence,
          kind: 'ready',
          commandId: commandId + 1n,
          targetCommandId: commandId,
        }),
      ],
      [
        'cancel',
        encodeRuntimeScoreSharedControl({
          ...fence,
          kind: 'cancel',
          commandId: commandId + 1n,
          targetCommandId: commandId,
          trackKeys: [7],
        }),
      ],
      [
        'stop-all-clips',
        encodeRuntimeScoreSharedControl({ ...fence, kind: 'stop-all-clips', grid: 'bar' }),
      ],
      [
        'stop-clip',
        encodeRuntimeScoreSharedControl({ ...fence, kind: 'stop-clip', trackKey: 8, instanceId }),
      ],
      [
        'seek-clear-end',
        encodeRuntimeScoreSharedControl({
          ...fence,
          kind: 'seek',
          positionBeat: 4,
          clearBoundedEnd: true,
        }),
      ],
      ['read-current', encodeRuntimeScoreSharedRead()],
      ['read-after', encodeRuntimeScoreSharedRead({ owner, afterRecord: frame })],
      ['read-current-phase', encodeRuntimeScoreSharedRead(undefined, true)],
      ['read-after-phase', encodeRuntimeScoreSharedRead({ owner, afterRecord: frame }, true)],
    ]);
    for (const row of fixtures.filter((entry) => entry.valid && entry.type === 'request')) {
      expect(requests.get(row.name), row.name).toEqual(row.bytes);
    }
    expect(() => encodeRuntimeScorePublish(candidate)).toThrow();
  });

  it('keeps legacy Seek bytes and adds one negotiated flag to clear the bounded end', () => {
    const seek = { ...fence, kind: 'seek', positionBeat: 4 } as const;
    expect(encodeRuntimeScoreSharedControl(seek)).toEqual(
      Buffer.from(
        '373100000001000000000020001032547698badcfefeffffffffffffff07000000000020001500000000000080040000000000001040',
        'hex',
      ),
    );
    const fixture = fixtures.find(({ name }) => name === 'seek-clear-end');
    expect(fixture).toMatchObject({ valid: true, type: 'request' });
    expect(encodeRuntimeScoreSharedControl({ ...seek, clearBoundedEnd: true })).toEqual(
      fixture?.bytes,
    );
    expect(() =>
      encodeRuntimeScoreSharedControl({ ...seek, clearBoundedEnd: false as never }),
    ).toThrow();
  });

  it('requires unique Track reservations and finite scoped fallback selectors', () => {
    for (const trackInstrumentTargets of [
      [
        { trackKey: 7, target: 80 },
        { trackKey: 8, target: 80 },
      ],
      [
        { trackKey: 7, target: 80 },
        { trackKey: 7, target: 81 },
      ],
      [{ trackKey: 999, target: 80 }],
      [{ trackKey: 7, target: 65536 }],
    ]) {
      expect(() =>
        encodeRuntimeScoreSharedPublish({ ...withTrackInstrument, trackInstrumentTargets }),
      ).toThrow('Track instrument');
    }
    for (const originalP1 of [-1, 0.25, Infinity, NaN, 65536]) {
      expect(() =>
        encodeRuntimeScoreSharedPublish({
          ...withTrackInstrument,
          events: [
            { ...candidate.events[0]!, trackTarget: { originalP1, assignable: true } },
            candidate.events[1]!,
          ],
        }),
      ).toThrow('Track target');
    }
    expect(() =>
      encodeRuntimeScoreSharedPublish({
        ...withTrackInstrument,
        events: [...withTrackInstrument.events].reverse(),
      }),
    ).toThrow('Track target');
  });

  it('rejects invalid ownership, membership, frame spans and combined counts before sending', () => {
    expect(() => encodeRuntimeScoreSharedPublish({ ...candidate, trackKeys: [7, 7] })).toThrow();
    expect(() =>
      encodeRuntimeScoreSharedPublish({ ...candidate, scoreTrackKeys: [42, 0] }),
    ).toThrow();
    expect(() => encodeRuntimeScoreSharedPublish({ ...candidate, scoreOrder: [0, 0] })).toThrow();
    expect(() =>
      encodeRuntimeScoreSharedPublish({
        ...candidate,
        readerEntries: [{ ...candidate.readerEntries![0]!, entryFrame: 40n }],
      }),
    ).toThrow();
    const events = Array.from({ length: 8192 }, (_, i) => ({
      key: BigInt(i + 1),
      startBeat: 0,
      endBeat: 1,
      pfields: [1, 0, 1],
    }));
    expect(() =>
      encodeRuntimeScoreSharedPublish({
        ...candidate,
        events,
        scoreTrackKeys: events.map(() => 7),
        scoreOrder: events.map((_, i) => i),
      }),
    ).toThrow('counts');
    expect(() =>
      encodeRuntimeScoreSharedControl({
        ...reserve,
        changes: [reserve.changes[0]!, reserve.changes[0]!],
      }),
    ).toThrow();
    expect(() =>
      encodeRuntimeScoreSharedControl({ ...fence, kind: 'stop', commandId: 0n }),
    ).toThrow();
    expect(() =>
      encodeRuntimeScoreSharedControl({
        ...fence,
        kind: 'ready',
        targetCommandId: commandId,
      }),
    ).toThrow();
    expect(() =>
      encodeRuntimeScoreSharedControl({ ...fence, kind: 'stop-clip', trackKey: 0, instanceId }),
    ).toThrow();
    expect(() =>
      encodeRuntimeScoreSharedControl({ ...fence, kind: 'stop-clip', trackKey: 8, instanceId: 0n }),
    ).toThrow();
    expect(() => encodeRuntimeScoreSharedRead({ afterRecord: frame })).toThrow();
  });

  it.each(fixtures.filter((entry) => entry.type === 'result'))('decodes result $name', (row) => {
    if (!row.valid) {
      expect(() => decodeRuntimeScoreSharedResult(row.bytes)).toThrow();
      return;
    }
    const result = decodeRuntimeScoreSharedResult(row.bytes);
    if (row.name === 'reader-capacity') {
      expect(result).toMatchObject({
        kind: 'publish',
        code: 'rejected',
        identity: commandId,
        revision,
        reason: 'missing-binding',
        readerDiagnostic: {
          issue: 'capacity',
          trackKey: 8,
          clipInstanceId: instanceId,
          eventKey: 11n,
        },
      });
      return;
    }
    expect(result.readerDiagnostic).toBeUndefined();
    expect(result.code).toBe(row.name.startsWith('applied') ? 'applied' : row.name);
    expect(result.identity).toBe(row.name === 'ready' ? commandId + 1n : commandId);
    expect(result.runToken).toBe(runToken);
    expect(result.revision).toBe(revision);
    expect(result.crossing?.frame).toBe(row.name === 'applied-frame-zero' ? 0n : frame);
    expect(result.members[1]?.source).toEqual({ kind: 'clip', instanceId });
    if (result.code === 'applied') expect(result.effective?.frame).toBe(result.crossing?.frame);
  });

  it('rejects phase without negotiated layout and rejects out-of-range timing', () => {
    const phase = fixtures.find((row) => row.name === 'snapshot-clip-phase')!.bytes;
    expect(() => decodeRuntimeScoreSharedSnapshot(phase)).toThrow();

    const timing = Buffer.alloc(16);
    timing.writeDoubleLE(1024.25);
    timing.writeDoubleLE(16384.5, 8);
    const invalid = Buffer.from(phase);
    invalid.writeDoubleLE(16384.5, invalid.indexOf(timing));
    expect(() => decodeRuntimeScoreSharedSnapshot(invalid, true)).toThrow();
  });

  it.each(fixtures.filter((entry) => entry.type === 'snapshot'))(
    'decodes snapshot $name',
    (row) => {
      if (!row.valid) {
        expect(() => decodeRuntimeScoreSharedSnapshot(row.bytes)).toThrow();
        return;
      }
      const includeClipPhase = row.name === 'snapshot-clip-phase';
      const snapshot = decodeRuntimeScoreSharedSnapshot(row.bytes, includeClipPhase);
      expect(snapshot.owner).toEqual(owner);
      expect(snapshot.runToken).toBe(runToken);
      expect(snapshot.frame).toBe(frame);
      expect(snapshot.overflow).toBe(row.name === 'snapshot-overflow');
      const includeReaders = row.name === 'snapshot-score-readers' || includeClipPhase;
      if (row.name === 'snapshot-retirement' || includeReaders) {
        expect(snapshot.retirementThroughCommandId).toBe(commandId);
        expect(snapshot.retainedClips).toEqual([
          { instanceId, mediaRevision: 0n },
          { instanceId, mediaRevision: revision },
        ]);
      } else {
        expect(snapshot.retainedClips).toBeUndefined();
        expect(snapshot.retirementThroughCommandId).toBeUndefined();
      }
      if (includeReaders) {
        expect(snapshot.retainedScoreReaders).toEqual([
          { mediaId: instanceId, mediaRevision: revision },
          { mediaId: instanceId, mediaRevision: revision + 1n },
        ]);
      } else {
        expect(snapshot.retainedScoreReaders).toBeUndefined();
      }
      expect(snapshot.scoreParticipating).toBe(true);
      expect(snapshot.tracks[1]).toEqual({
        trackKey: 8,
        source: { kind: 'clip', instanceId },
        ...(includeClipPhase && { clipPhase: { phaseFrames: 1024.25, cycleFrames: 16384.5 } }),
        pending: {
          commandId: commandId - 1n,
          source: { kind: 'stopped' },
          crossing: { beat: 24, pass: 4n, frame: frame + 64n },
        },
      });
      expect(snapshot.tracks[0]).not.toHaveProperty('clipPhase');
      expect(snapshot.results[0]?.identity).toBe(commandId);
      expect(snapshot.records[0]).toMatchObject({
        sequence: frame,
        releases: [{ trackKey: 7, voiceHandle: frame - 1n, generation: runToken }],
      });
    },
  );
});

describe('Runtime Score wire format', () => {
  const fixtures = readFileSync(
    new URL('../../../native/blue-engine/tests/fixtures/runtime-score-wire.tsv', import.meta.url),
    'utf8',
  )
    .trim()
    .split('\n')
    .slice(1)
    .map((row) => {
      const [name, kind, valid, hex] = row.split('\t');
      return { name, kind, valid: valid === '1', bytes: Buffer.from(hex, 'hex') };
    });
  const owner = { sessionId: 9_007_199_254_740_993n, generation: 0xfedc_ba98_7654_3210n };
  const commandId = 0xffff_ffff_ffff_fffen;
  const revision = 9_007_199_254_740_999n;
  const effectiveFrame = 0xf000_0000_0000_0001n;
  const candidate: RuntimeScoreCandidate = {
    owner,
    revision,
    expectedAppliedRevision: revision - 1n,
    endBeat: 8,
    tailSeconds: 0.25,
    tempo: [
      { beat: 0, bpm: 60, linear: true },
      { beat: 4, bpm: 120, linear: false },
    ],
    events: [
      {
        key: 0x8000_0000_0000_0001n,
        startBeat: 0.125,
        endBeat: 1.25,
        pfields: [7.25, 0.125, 1.125, -0.5],
      },
    ],
    automations: [
      {
        name: 'kvol',
        curve: AutomationCurveCode.LINEAR,
        enabled: true,
        resolutionDecimal: '0.01',
        points: [
          { time: 0, value: 0.125 },
          { time: 0.5, value: 0.875 },
        ],
      },
    ],
  };

  const clipsCandidate: RuntimeScoreCandidate = {
    ...candidate,
    endBeat: 0,
    tailSeconds: 0,
    tempo: [{ beat: 0, bpm: 60, linear: false }],
    events: [],
    automations: [],
    clips: [
      {
        instanceId: 0x8000_0000_0000_0001n,
        durationBeats: 2,
        loop: true,
        events: candidate.events,
      },
      {
        instanceId: 0x8000_0000_0000_0002n,
        durationBeats: 2,
        loop: false,
        events: candidate.events,
      },
    ],
  };

  it('decodes clip ownership and active IDs and rejects invalid launcher candidates', () => {
    for (const { name, valid, bytes } of fixtures.filter(({ kind }) => kind === 'clips-status')) {
      if (valid) {
        expect(decodeRuntimeScoreClipsStatus(bytes), name).toEqual({
          readiness: 'ready',
          owner,
          appliedRevision: revision,
          frame: effectiveFrame,
          ...(name === 'clips-status-queued'
            ? {
                activeInstanceIds: [0x8000_0000_0000_0001n],
                queuedInstanceIds: [0x8000_0000_0000_0002n],
              }
            : { activeInstanceIds: [0x8000_0000_0000_0001n, 0x8000_0000_0000_0002n] }),
        });
      } else {
        expect(() => decodeRuntimeScoreClipsStatus(bytes), name).toThrow(RangeError);
      }
    }
    const first = clipsCandidate.clips![0]!;
    for (const invalid of [
      { ...clipsCandidate, events: candidate.events },
      { ...clipsCandidate, tempo: candidate.tempo },
      { ...clipsCandidate, clips: [first, first] },
      { ...clipsCandidate, clips: [{ ...first, trackKey: 0 }] },
      { ...clipsCandidate, clips: [{ ...first, trackKey: 2 ** 32 }] },
      { ...clipsCandidate, clips: [{ ...first, trackKey: 1, audioReader: true }] },
      { ...clipsCandidate, clips: [{ ...first, stopRevision: revision + 1n }] },
      { ...clipsCandidate, clipLaunchGrid: [{ startBeat: 2, intervalBeats: 4 }] },
      { ...clipsCandidate, clipLaunchGrid: [{ startBeat: 0, intervalBeats: 0 }] },
      { ...clipsCandidate, clipLaunchGrid: [{ startBeat: 0, intervalBeats: Infinity }] },
      { ...clipsCandidate, clips: [{ ...first, durationBeats: 1 }] },
      { ...clipsCandidate, clips: [{ ...first, durationBeats: 65_537 }] },
    ]) {
      expect(() => encodeRuntimeScorePublish(invalid)).toThrow(RangeError);
    }
  });

  it('encodes and strictly validates 0x35 clips-feedback requests and payloads', () => {
    const currentReq = encodeRuntimeScoreClipsFeedback();
    expect(currentReq).toEqual(Buffer.from([CMD_RUNTIME_SCORE_CLIPS_FEEDBACK, 0, 0, 0, 0]));
    const ownerReq = encodeRuntimeScoreClipsFeedback(owner);
    expect(ownerReq.length).toBe(21);
    expect(ownerReq.readUInt8(0)).toBe(CMD_RUNTIME_SCORE_CLIPS_FEEDBACK);
    expect(ownerReq.readUInt32LE(1)).toBe(16);
    expect(ownerReq.readBigUInt64LE(5)).toBe(owner.sessionId);
    expect(ownerReq.readBigUInt64LE(13)).toBe(owner.generation);
    expect(() => encodeRuntimeScoreClipsFeedback({ sessionId: 0n, generation: 1n })).toThrow(
      RangeError,
    );
    expect(() => encodeRuntimeScoreClipsFeedback({ sessionId: 1n, generation: 0n })).toThrow(
      RangeError,
    );

    type RowInput = {
      instanceId: bigint;
      state: number;
      audibleRevision: bigint;
      phaseFrames: bigint;
      cycleFrames: bigint;
      stopRevision: bigint;
      stopFrame: bigint;
    };

    const buildFeedback = (
      opts: {
        readiness?: number;
        sessionId?: bigint;
        generation?: bigint;
        appliedRevision?: bigint;
        frame?: bigint;
        rowCountHeader?: number;
        rows?: RowInput[];
      } = {},
    ): Buffer => {
      const rows = opts.rows ?? [];
      const buf = Buffer.alloc(35 + rows.length * 49);
      buf.writeUInt8(opts.readiness ?? 0, 0);
      buf.writeBigUInt64LE(opts.sessionId ?? owner.sessionId, 1);
      buf.writeBigUInt64LE(opts.generation ?? owner.generation, 9);
      buf.writeBigUInt64LE(opts.appliedRevision ?? revision, 17);
      buf.writeBigUInt64LE(opts.frame ?? effectiveFrame, 25);
      buf.writeUInt16LE(opts.rowCountHeader ?? rows.length, 33);
      for (const [index, row] of rows.entries()) {
        const offset = 35 + index * 49;
        buf.writeBigUInt64LE(row.instanceId, offset);
        buf.writeUInt8(row.state, offset + 8);
        buf.writeBigUInt64LE(row.audibleRevision, offset + 9);
        buf.writeBigUInt64LE(row.phaseFrames, offset + 17);
        buf.writeBigUInt64LE(row.cycleFrames, offset + 25);
        buf.writeBigUInt64LE(row.stopRevision, offset + 33);
        buf.writeBigUInt64LE(row.stopFrame, offset + 41);
      }
      return buf;
    };

    // Valid: idle / non-ready empty reply
    expect(
      decodeRuntimeScoreClipsFeedback(
        buildFeedback({
          readiness: 1,
          sessionId: 0n,
          generation: 0n,
          appliedRevision: 0n,
          frame: 0n,
          rows: [],
        }),
      ),
    ).toEqual({
      readiness: 'no-engine',
      owner: { sessionId: 0n, generation: 0n },
      appliedRevision: 0n,
      frame: 0n,
      rows: [],
    });

    // Valid: queued + active + stopping rows
    expect(
      decodeRuntimeScoreClipsFeedback(
        buildFeedback({
          rows: [
            {
              instanceId: 1n,
              state: 1,
              audibleRevision: 0n,
              phaseFrames: 0n,
              cycleFrames: 0n,
              stopRevision: 0n,
              stopFrame: 0n,
            },
            {
              instanceId: 2n,
              state: 2,
              audibleRevision: revision - 1n,
              phaseFrames: 128n,
              cycleFrames: 44100n,
              stopRevision: 0n,
              stopFrame: 0n,
            },
            {
              instanceId: 3n,
              state: 2,
              audibleRevision: revision,
              phaseFrames: 44099n,
              cycleFrames: 44100n,
              stopRevision: revision,
              stopFrame: effectiveFrame + 44100n,
            },
          ],
        }),
      ),
    ).toEqual({
      readiness: 'ready',
      owner,
      appliedRevision: revision,
      frame: effectiveFrame,
      rows: [
        {
          instanceId: 1n,
          state: 'queued',
          audibleRevision: 0n,
          phaseFrames: 0n,
          cycleFrames: 0n,
          stopRevision: 0n,
          stopFrame: 0n,
        },
        {
          instanceId: 2n,
          state: 'active',
          audibleRevision: revision - 1n,
          phaseFrames: 128n,
          cycleFrames: 44100n,
          stopRevision: 0n,
          stopFrame: 0n,
        },
        {
          instanceId: 3n,
          state: 'active',
          audibleRevision: revision,
          phaseFrames: 44099n,
          cycleFrames: 44100n,
          stopRevision: revision,
          stopFrame: effectiveFrame + 44100n,
        },
      ],
    });

    // Valid: max 128 rows
    const maxRows: RowInput[] = Array.from({ length: MAX_RUNTIME_SCORE_CLIPS }, (_, i) => ({
      instanceId: BigInt(i + 1),
      state: 2,
      audibleRevision: revision,
      phaseFrames: BigInt(i),
      cycleFrames: 1000n,
      stopRevision: 0n,
      stopFrame: 0n,
    }));
    expect(decodeRuntimeScoreClipsFeedback(buildFeedback({ rows: maxRows })).rows).toHaveLength(
      MAX_RUNTIME_SCORE_CLIPS,
    );

    const validActive: RowInput = {
      instanceId: 10n,
      state: 2,
      audibleRevision: revision,
      phaseFrames: 0n,
      cycleFrames: 1000n,
      stopRevision: 0n,
      stopFrame: 0n,
    };

    const validQueued: RowInput = {
      instanceId: 11n,
      state: 1,
      audibleRevision: 0n,
      phaseFrames: 0n,
      cycleFrames: 0n,
      stopRevision: 0n,
      stopFrame: 0n,
    };

    // Malformed payloads
    const invalidPayloads: Array<[string, Buffer]> = [
      ['short header', Buffer.alloc(34)],
      ['trailing byte', Buffer.concat([buildFeedback({ rows: [] }), Buffer.from([0])])],
      ['truncated row', buildFeedback({ rows: [validActive] }).subarray(0, 35 + 48)],
      ['rowCount header mismatch', buildFeedback({ rowCountHeader: 2, rows: [validActive] })],
      ['unknown readiness', buildFeedback({ readiness: 6 })],
      [
        'over 128 rows',
        buildFeedback({
          rows: [...maxRows, { ...validActive, instanceId: BigInt(MAX_RUNTIME_SCORE_CLIPS + 1) }],
        }),
      ],
      [
        'zero generation with ready',
        buildFeedback({ readiness: 0, sessionId: 0n, generation: 0n }),
      ],
      ['zero generation with nonzero session', buildFeedback({ readiness: 1, generation: 0n })],
      ['non-ready with rows', buildFeedback({ readiness: 1, rows: [validActive] })],
      ['non-ready with appliedRevision', buildFeedback({ readiness: 1, frame: 0n })],
      ['non-ready with frame', buildFeedback({ readiness: 1, appliedRevision: 0n })],
      [
        'rows with zero appliedRevision',
        buildFeedback({ appliedRevision: 0n, rows: [validQueued] }),
      ],
      ['zero instanceId', buildFeedback({ rows: [{ ...validActive, instanceId: 0n }] })],
      ['duplicate instanceId', buildFeedback({ rows: [validActive, validQueued, validActive] })],
      ['unknown state 0', buildFeedback({ rows: [{ ...validQueued, state: 0 }] })],
      ['unknown state 3', buildFeedback({ rows: [{ ...validQueued, state: 3 }] })],
      [
        'queued nonzero audibleRevision',
        buildFeedback({ rows: [{ ...validQueued, audibleRevision: 1n }] }),
      ],
      [
        'queued nonzero phaseFrames',
        buildFeedback({ rows: [{ ...validQueued, phaseFrames: 1n }] }),
      ],
      [
        'queued nonzero cycleFrames',
        buildFeedback({ rows: [{ ...validQueued, cycleFrames: 1n }] }),
      ],
      [
        'queued nonzero stopRevision',
        buildFeedback({ rows: [{ ...validQueued, stopRevision: 1n }] }),
      ],
      ['queued nonzero stopFrame', buildFeedback({ rows: [{ ...validQueued, stopFrame: 1n }] })],
      [
        'active zero audibleRevision',
        buildFeedback({ rows: [{ ...validActive, audibleRevision: 0n }] }),
      ],
      [
        'active audibleRevision > appliedRevision',
        buildFeedback({ rows: [{ ...validActive, audibleRevision: revision + 1n }] }),
      ],
      ['active zero cycleFrames', buildFeedback({ rows: [{ ...validActive, cycleFrames: 0n }] })],
      ['active phase === cycle', buildFeedback({ rows: [{ ...validActive, phaseFrames: 1000n }] })],
      ['active phase > cycle', buildFeedback({ rows: [{ ...validActive, phaseFrames: 1001n }] })],
      [
        'active stopRevision without stopFrame',
        buildFeedback({ rows: [{ ...validActive, stopRevision: revision, stopFrame: 0n }] }),
      ],
      [
        'active stopFrame without stopRevision',
        buildFeedback({ rows: [{ ...validActive, stopRevision: 0n, stopFrame: 500n }] }),
      ],
      [
        'active stopRevision > appliedRevision',
        buildFeedback({
          rows: [{ ...validActive, stopRevision: revision + 1n, stopFrame: 500n }],
        }),
      ],
    ];
    for (const [label, payload] of invalidPayloads) {
      expect(() => decodeRuntimeScoreClipsFeedback(payload), label).toThrow(RangeError);
    }

    const expectedGoldens: Record<string, ReturnType<typeof decodeRuntimeScoreClipsFeedback>> = {
      'clips-feedback-empty': {
        readiness: 'ready',
        owner,
        appliedRevision: revision,
        frame: effectiveFrame,
        rows: [],
      },
      'clips-feedback-non-ready': {
        readiness: 'unsupported-session',
        owner: { sessionId: 0n, generation: owner.generation },
        appliedRevision: 0n,
        frame: 0n,
        rows: [],
      },
      'clips-feedback-queued': {
        readiness: 'ready',
        owner,
        appliedRevision: revision,
        frame: effectiveFrame,
        rows: [
          {
            instanceId: 0x8000_0000_0000_0001n,
            state: 'queued',
            audibleRevision: 0n,
            phaseFrames: 0n,
            cycleFrames: 0n,
            stopRevision: 0n,
            stopFrame: 0n,
          },
        ],
      },
      'clips-feedback-active': {
        readiness: 'ready',
        owner,
        appliedRevision: revision,
        frame: effectiveFrame,
        rows: [
          {
            instanceId: 0x8000_0000_0000_0001n,
            state: 'active',
            audibleRevision: revision - 1n,
            phaseFrames: 128n,
            cycleFrames: 1024n,
            stopRevision: 0n,
            stopFrame: 0n,
          },
          {
            instanceId: 0x8000_0000_0000_0002n,
            state: 'queued',
            audibleRevision: 0n,
            phaseFrames: 0n,
            cycleFrames: 0n,
            stopRevision: 0n,
            stopFrame: 0n,
          },
        ],
      },
      'clips-feedback-stopping': {
        readiness: 'ready',
        owner,
        appliedRevision: revision,
        frame: effectiveFrame,
        rows: [
          {
            instanceId: 0x8000_0000_0000_0001n,
            state: 'active',
            audibleRevision: revision - 1n,
            phaseFrames: 128n,
            cycleFrames: 1024n,
            stopRevision: revision,
            stopFrame: effectiveFrame + 1024n,
          },
        ],
      },
    };
    const feedbackFixtures = fixtures.filter(({ kind }) => kind === 'clips-feedback');
    expect(feedbackFixtures.length).toBeGreaterThanOrEqual(16);
    for (const { name, valid, bytes } of feedbackFixtures) {
      if (valid) {
        expect(expectedGoldens[name], name).toBeDefined();
        expect(decodeRuntimeScoreClipsFeedback(bytes), name).toEqual(expectedGoldens[name]);
      } else {
        expect(() => decodeRuntimeScoreClipsFeedback(bytes), name).toThrow(RangeError);
      }
    }
  });

  it('encodes the native request goldens without rounding identities', () => {
    const legato = (clipLaunchMode: 'legatoFromClip' | 'legatoFromProject') =>
      encodeRuntimeScorePublish({
        ...clipsCandidate,
        clipLaunchMode,
        clipLaunchGrid: [{ startBeat: 0, intervalBeats: 4 }],
        clips: [
          {
            instanceId: 1n,
            trackKey: 0xfedcba98,
            durationBeats: 2,
            loop: true,
            events: [],
            stopRevision: revision,
          },
          {
            instanceId: 2n,
            trackKey: 0xfedcba98,
            durationBeats: 2,
            loop: true,
            audioReader: true,
            events: [{ key: 9n, startBeat: 0, endBeat: 2, pfields: [9, 0, 2, 0.125] }],
          },
        ],
      });
    const requests: Record<string, Buffer> = {
      'publish-clips-legato-clip': legato('legatoFromClip'),
      'publish-clips-legato-project': legato('legatoFromProject'),
      'current-status': encodeRuntimeScoreStatus(),
      'clips-current': encodeRuntimeScoreClipsStatus(),
      'clips-owner': encodeRuntimeScoreClipsStatus(owner),
      'clips-feedback-current': encodeRuntimeScoreClipsFeedback(),
      'clips-feedback-owner': encodeRuntimeScoreClipsFeedback(owner),
      'publish-clips': encodeRuntimeScorePublish(clipsCandidate),
      'publish-clips-quantized': encodeRuntimeScorePublish({
        ...clipsCandidate,
        clips: [
          { instanceId: 1n, durationBeats: 2, loop: true, events: [], stopRevision: revision },
          { instanceId: 2n, durationBeats: 2, loop: false, events: [] },
        ],
        clipLaunchGrid: [
          { startBeat: 0, intervalBeats: 3 },
          { startBeat: 3, intervalBeats: 2.5 },
        ],
      }),
      'command-status': encodeRuntimeScoreStatus(owner, commandId),
      'abandon-command': encodeRuntimeScoreStatus(owner, commandId, 'abandon-unseen-command'),
      'resolve-publication': encodeRuntimeScoreStatus(owner, 0n, revision),
      retire: encodeRuntimeScoreRetire(owner),
      seek: encodeRuntimeScoreControl({
        owner,
        commandId,
        requiredAppliedRevision: revision,
        kind: 'seek',
        positionBeat: 0.125,
      }),
      publish: encodeRuntimeScorePublish(candidate),
      'publish-reanchor-fixed': encodeRuntimeScorePublish({
        ...candidate,
        loop: { enabled: false, startBeat: 0, endBeat: 0 },
        fixedChannels: [{ name: 'gain', value: -2.5 }],
        reanchorBeat: 4,
      }),
      'publish-loop-fixed': encodeRuntimeScorePublish({
        ...candidate,
        loop: { enabled: true, startBeat: 0, endBeat: 4 },
        fixedChannels: [{ name: 'gain', value: -2.5 }],
      }),
      'publish-loop': encodeRuntimeScorePublish({
        ...candidate,
        loop: { enabled: true, startBeat: 0, endBeat: 4 },
      }),
      'publish-disable-loop': encodeRuntimeScorePublish({
        ...candidate,
        loop: { enabled: false, startBeat: 0, endBeat: 0 },
      }),
    };
    for (const fixture of fixtures.filter(({ kind, valid }) => kind === 'request' && valid)) {
      expect(requests[fixture.name], fixture.name).toEqual(fixture.bytes);
    }
  });

  it('rejects invalid ownership, revisions, duplicate keys and non-finite fields before sending', () => {
    expect(() => encodeRuntimeScoreStatus(owner, 0n, 'abandon-unseen-command')).toThrow(RangeError);
    expect(() => encodeRuntimeScoreStatus(undefined, commandId, 'abandon-unseen-command')).toThrow(
      RangeError,
    );
    expect(() => encodeRuntimeScoreStatus(owner, commandId, revision)).toThrow(RangeError);
    expect(() => encodeRuntimeScoreStatus(owner, 0n, 0n)).toThrow(RangeError);
    expect(() => encodeRuntimeScoreStatus(undefined, 0n, revision)).toThrow(RangeError);
    for (const reanchorBeat of [-1, NaN, Infinity, candidate.endBeat + 1]) {
      expect(() => encodeRuntimeScorePublish({ ...candidate, reanchorBeat })).toThrow(RangeError);
    }
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        reanchorBeat: 2,
        loop: { enabled: true, startBeat: 0, endBeat: 4 },
      }),
    ).toThrow(RangeError);
    expect(() => encodeRuntimeScoreRetire({ ...owner, sessionId: 0n })).toThrow(RangeError);
    expect(() =>
      encodeRuntimeScorePublish({ ...candidate, expectedAppliedRevision: revision }),
    ).toThrow(RangeError);
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        events: [candidate.events[0], candidate.events[0]],
      }),
    ).toThrow(RangeError);
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        events: [{ ...candidate.events[0], pfields: [1, 0, 0.5, NaN] }],
      }),
    ).toThrow(RangeError);
    expect(() =>
      encodeRuntimeScoreControl({
        owner,
        commandId,
        requiredAppliedRevision: revision,
        kind: 'seek',
        positionBeat: Infinity,
      }),
    ).toThrow(RangeError);
    expect(() =>
      encodeRuntimeScorePublish({ ...candidate, tempo: [{ beat: 0, bpm: 0, linear: true }] }),
    ).toThrow(RangeError);
  });

  it('reads bounded rejection causes in mutation and retained lookup replies', () => {
    const result = Buffer.from(fixtures.find((row) => row.name === 'rejected-result')!.bytes);
    const status = Buffer.from(fixtures.find((row) => row.name === 'runtime-status')!.bytes);
    result.copy(status, 74);
    for (const [trailer, rejection] of [
      [Buffer.from([1, 4, ...Buffer.from('gain')]), { kind: 'missing-channel', channel: 'gain' }],
      [Buffer.from([2, 64, 0, 0, 0]), { kind: 'starts-per-block', limit: 64 }],
    ] as const) {
      expect(decodeRuntimeScoreResult(Buffer.concat([result, trailer])).rejection).toEqual(
        rejection,
      );
      expect(decodeRuntimeScoreStatus(Buffer.concat([status, trailer])).result.rejection).toEqual(
        rejection,
      );
    }
    for (const invalid of [
      [0],
      [9],
      [1, 0],
      [1, 1, 0],
      [1, 1, 255],
      [1, 3, 65],
      [2, 0, 0, 0, 0],
      [2, 64],
      [4, 0],
    ]) {
      expect(() => decodeRuntimeScoreResult(Buffer.concat([result, Buffer.from(invalid)]))).toThrow(
        RangeError,
      );
    }
    result[8] = 5;
    expect(() => decodeRuntimeScoreResult(Buffer.concat([result, Buffer.from([4])]))).toThrow(
      RangeError,
    );
  });

  it('decodes exact applied frames and rejects malformed results and status', () => {
    for (const { name, kind, valid, bytes } of fixtures.filter(
      ({ kind }) => kind === 'result' || kind === 'status',
    )) {
      if (!valid) {
        const decode = kind === 'result' ? decodeRuntimeScoreResult : decodeRuntimeScoreStatus;
        expect(() => decode(bytes), name).toThrow(RangeError);
      } else if (name.startsWith('rejected-missing-') || name.startsWith('rejected-limit-')) {
        const result =
          kind === 'result'
            ? decodeRuntimeScoreResult(bytes)
            : decodeRuntimeScoreStatus(bytes).result;
        expect(result).toEqual({
          identity: commandId,
          code: 'rejected',
          effectiveFrame: 0n,
          rejection: name.startsWith('rejected-missing-')
            ? { kind: 'missing-channel', channel: 'gain' }
            : { kind: 'starts-per-block', limit: 64 },
        });
      } else if (kind === 'result') {
        expect(decodeRuntimeScoreResult(bytes)).toEqual({
          identity: commandId,
          code: name.split('-')[0],
          effectiveFrame: name === 'applied-result' ? effectiveFrame : 0n,
        });
      } else {
        expect(decodeRuntimeScoreStatus(bytes)).toMatchObject({
          readiness: 'ready',
          owner,
          acceptedRevision: revision,
          appliedRevision: revision - 1n,
          appliedFrame: effectiveFrame - 8n,
          frame: effectiveFrame,
          positionBeat: 0.125,
          positionSeconds: 0.1240234375,
          pass: 0x8000_0000_0000_0002n,
          transport: 'paused',
          lastCommandId: commandId,
          result: { identity: commandId, code: 'applied', effectiveFrame },
          sampleRate: 48_000,
          ksmps: 32,
          limits: { candidateBytes: 4 * 1024 * 1024, events: 8192, voiceRecords: 4096 },
          failedDispatchCount: 0x8000_0000_0000_0003n,
          lastFailedTrigger: 0x8000_0000_0000_0004n,
          lastDispatchError: -42,
        });
      }
    }
  });

  it.each([3, 64, 65, 255, 256, 1998, 32_767])(
    'encodes the count and final value of a %i-field note',
    (count) => {
      const fields = Array.from({ length: count }, (_, i) => i + 1);
      const message = encodeRuntimeScorePublish({
        ...candidate,
        events: [{ ...candidate.events[0]!, pfields: fields }],
        automations: [],
      });
      const countOffset = 5 + 56 + candidate.tempo.length * 17 + 24;
      const wide = count > 255;
      expect(message.readUInt8(countOffset)).toBe(wide ? 0 : count);
      if (wide) expect(message.readUInt16LE(countOffset + 1)).toBe(count);
      const fieldOffset = countOffset + (wide ? 3 : 1);
      expect(message.readDoubleLE(fieldOffset + 8 * (count - 1))).toBe(count);
      expect(message.length).toBe(fieldOffset + 8 * count + 2);
    },
  );

  it.each([2, 32_768])('rejects notes with %i numeric fields', (count) => {
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        events: [{ ...candidate.events[0]!, pfields: Array<number>(count).fill(1) }],
      }),
    ).toThrow(/p-fields/);
  });

  it('counts extended headers and all numeric fields toward the 4 MiB revision limit', () => {
    const fields = Array<number>(32_767).fill(1);
    const events = Array.from({ length: 16 }, (_, i) => ({
      ...candidate.events[0]!,
      key: BigInt(i + 1),
      pfields: fields,
    }));
    expect(() =>
      encodeRuntimeScorePublish({ ...candidate, events: events.slice(1) }),
    ).not.toThrow();
    expect(() => encodeRuntimeScorePublish({ ...candidate, events })).toThrow(/byte limit/);
  });

  it('enforces v1 codec bounds for payload bytes, events, tempo, pfields, automations, tail, resolutions, and UTF-8 names', () => {
    // 8192 events boundary (with 3 pfields to stay under 4 MiB)
    const maxEvents = Array.from({ length: 8192 }, (_, index) => ({
      key: BigInt(index + 1),
      startBeat: index * 0.25,
      endBeat: index * 0.25 + 0.25,
      pfields: [1, index * 0.25, 0.25],
    }));
    expect(() => encodeRuntimeScorePublish({ ...candidate, events: maxEvents })).not.toThrow();
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        events: [
          ...maxEvents,
          { key: 8193n, startBeat: 3000, endBeat: 3001, pfields: [1, 3000, 1] },
        ],
      }),
    ).toThrow(RangeError);

    // 1024 tempo rows boundary
    const maxTempo = Array.from({ length: 1024 }, (_, index) => ({
      beat: index,
      bpm: 60 + (index % 60),
      linear: index % 2 === 0,
    }));
    expect(() => encodeRuntimeScorePublish({ ...candidate, tempo: maxTempo })).not.toThrow();
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        tempo: [...maxTempo, { beat: 1024, bpm: 120, linear: false }],
      }),
    ).toThrow(RangeError);

    // 4 MiB payload cap (7810 * 537 + 257 + 75 = 4,194,302 <= 4,194,304; +8 bytes = 4,194,310 > 4 MiB)
    const denseFields = [1, 0, 1, ...Array<number>(61).fill(0)];
    const denseEvents = Array.from({ length: 7810 }, (_, index) => ({
      key: BigInt(index + 1),
      startBeat: index * 0.25,
      endBeat: index * 0.25 + 0.25,
      pfields: denseFields,
    }));
    const nearCapEvents = [
      ...denseEvents,
      {
        key: 7811n,
        startBeat: 2000,
        endBeat: 2001,
        pfields: [1, 2000, 1, ...Array.from({ length: 26 }, () => 0)],
      },
    ];
    const encodedNearCap = encodeRuntimeScorePublish({
      ...candidate,
      tempo: [{ beat: 0, bpm: 60, linear: false }],
      events: nearCapEvents,
      automations: [],
    });
    expect(encodedNearCap.length - 5).toBeLessThanOrEqual(4 * 1024 * 1024);

    const overCapEvents = [
      ...denseEvents,
      {
        key: 7811n,
        startBeat: 2000,
        endBeat: 2001,
        pfields: [1, 2000, 1, ...Array.from({ length: 27 }, () => 0)],
      },
    ];
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        tempo: [{ beat: 0, bpm: 60, linear: false }],
        events: overCapEvents,
        automations: [],
      }),
    ).toThrow(RangeError);

    // 256 automation channels boundary
    const maxAutomations = Array.from({ length: 256 }, (_, index) => ({
      name: `gk_ch_${index}`,
      curve: AutomationCurveCode.LINEAR,
      enabled: true,
      resolutionDecimal: '-1',
      points: [{ time: 0, value: 0.5 }],
    }));
    expect(() =>
      encodeRuntimeScorePublish({ ...candidate, automations: maxAutomations }),
    ).not.toThrow();
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        automations: [
          ...maxAutomations,
          {
            name: 'gk_ch_256',
            curve: AutomationCurveCode.LINEAR,
            enabled: true,
            resolutionDecimal: '-1',
            points: [{ time: 0, value: 0.5 }],
          },
        ],
      }),
    ).toThrow(RangeError);

    // 65536 total automation points boundary
    const maxPoints = Array.from({ length: 32_768 }, (_, index) => ({
      time: index * 0.01,
      value: 0.5,
    }));
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        automations: [
          {
            name: 'gk_p0',
            curve: AutomationCurveCode.LINEAR,
            enabled: true,
            resolutionDecimal: '-1',
            points: maxPoints,
          },
          {
            name: 'gk_p1',
            curve: AutomationCurveCode.LINEAR,
            enabled: true,
            resolutionDecimal: '-1',
            points: maxPoints,
          },
        ],
      }),
    ).not.toThrow();
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        automations: [
          {
            name: 'gk_p0',
            curve: AutomationCurveCode.LINEAR,
            enabled: true,
            resolutionDecimal: '-1',
            points: maxPoints,
          },
          {
            name: 'gk_p1',
            curve: AutomationCurveCode.LINEAR,
            enabled: true,
            resolutionDecimal: '-1',
            points: [...maxPoints, { time: 400, value: 0.5 }],
          },
        ],
      }),
    ).toThrow(RangeError);

    // 60s tail cap
    expect(() => encodeRuntimeScorePublish({ ...candidate, tailSeconds: 60 })).not.toThrow();
    expect(() => encodeRuntimeScorePublish({ ...candidate, tailSeconds: 60.001 })).toThrow(
      RangeError,
    );
    expect(() => encodeRuntimeScorePublish({ ...candidate, tailSeconds: -0.1 })).toThrow(
      RangeError,
    );

    // Non-ASCII and overlong resolution text
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        automations: [{ ...candidate.automations[0], resolutionDecimal: `1${'0'.repeat(255)}` }],
      }),
    ).not.toThrow();
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        automations: [{ ...candidate.automations[0], resolutionDecimal: `1${'0'.repeat(256)}` }],
      }),
    ).toThrow(RangeError);
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        automations: [{ ...candidate.automations[0], resolutionDecimal: '0.1µ' }],
      }),
    ).toThrow(RangeError);

    // Invalid UTF-8, NUL, empty, and overlong channel names
    expect(() =>
      encodeRuntimeScorePublish({
        ...candidate,
        automations: [{ ...candidate.automations[0], name: '調'.repeat(21) }],
      }),
    ).not.toThrow();
    for (const badName of ['gk_\uD800', 'gk\0bad', '', 'a'.repeat(64), '調'.repeat(22)]) {
      expect(() =>
        encodeRuntimeScorePublish({
          ...candidate,
          automations: [{ ...candidate.automations[0], name: badName }],
        }),
      ).toThrow(RangeError);
    }
  });
});

describe('Automation Protocol Encoding', () => {
  it('encodes createAutomation with correct binary layout', () => {
    const buf = encodeCreateAutomation(
      'gk_blue_auto0', // name
      AutomationCurveCode.LINEAR, // curve
      true, // enabled
      '1E-31', // canonical exact resolution text
      [
        // points
        { time: 0.0, value: 0.5 },
        { time: 4.0, value: 1.0 },
      ],
    );

    // Command byte
    expect(buf.readUInt8(0)).toBe(CMD_CREATE_AUTOMATION);

    // Read payload length
    const payloadLen = buf.readUInt32LE(1);
    expect(payloadLen).toBeGreaterThan(0);

    // Payload starts at offset 5
    const payload = buf.subarray(5);

    // Channel name: "gk_blue_auto0\0"
    const nameEnd = payload.indexOf(0);
    expect(nameEnd).toBe('gk_blue_auto0'.length);
    expect(payload.toString('utf-8', 0, nameEnd)).toBe('gk_blue_auto0');

    let offset = nameEnd + 1; // past null terminator

    // curve (u8)
    expect(payload.readUInt8(offset)).toBe(AutomationCurveCode.LINEAR);
    offset += 1;

    // enabled (u8)
    expect(payload.readUInt8(offset)).toBe(1);
    offset += 1;

    // resolution length and canonical ASCII text
    const resolutionLength = payload.readUInt32LE(offset);
    offset += 4;
    expect(payload.toString('ascii', offset, offset + resolutionLength)).toBe('1E-31');
    offset += resolutionLength;

    // n_points (u32)
    expect(payload.readUInt32LE(offset)).toBe(2);
    offset += 4;

    // Point 0: time=0.0, value=0.5
    expect(payload.readDoubleLE(offset)).toBeCloseTo(0.0, 6);
    offset += 8;
    expect(payload.readDoubleLE(offset)).toBeCloseTo(0.5, 6);
    offset += 8;

    // Point 1: time=4.0, value=1.0
    expect(payload.readDoubleLE(offset)).toBeCloseTo(4.0, 6);
    offset += 8;
    expect(payload.readDoubleLE(offset)).toBeCloseTo(1.0, 6);
  });

  it('encodes updateAutomation with UPDATE command byte', () => {
    const buf = encodeUpdateAutomation('test', AutomationCurveCode.STEP, true, '0.1', [
      { time: 0, value: 1 },
    ]);

    expect(buf.readUInt8(0)).toBe(CMD_UPDATE_AUTOMATION);
  });

  it('encodes all curve types correctly', () => {
    for (const code of [
      AutomationCurveCode.STEP,
      AutomationCurveCode.LINEAR,
      AutomationCurveCode.EXPONENTIAL,
    ] as const) {
      const buf = encodeCreateAutomation('ch', code, true, '0', []);
      const payload = buf.subarray(5);
      const nameEnd = payload.indexOf(0);
      expect(payload.readUInt8(nameEnd + 1)).toBe(code);
    }
  });

  it('encodes enabled=false as 0', () => {
    const buf = encodeCreateAutomation('ch', AutomationCurveCode.LINEAR, false, '0', []);
    const payload = buf.subarray(5);
    const nameEnd = payload.indexOf(0);
    // enabled byte is right after curve byte
    expect(payload.readUInt8(nameEnd + 1 + 1)).toBe(0);
  });

  it('preserves exact decimal resolution text without numeric conversion', () => {
    const resolution = '123456789012345678901234567890.0000000000000000000000000000001';
    const buf = encodeCreateAutomation('ch', AutomationCurveCode.LINEAR, true, resolution, []);
    const payload = buf.subarray(5);
    const nameEnd = payload.indexOf(0);
    const resolutionLengthOffset = nameEnd + 1 + 1 + 1;
    const resolutionLength = payload.readUInt32LE(resolutionLengthOffset);
    expect(
      payload.toString(
        'ascii',
        resolutionLengthOffset + 4,
        resolutionLengthOffset + 4 + resolutionLength,
      ),
    ).toBe(resolution);
  });

  it('encodes with no points', () => {
    const buf = encodeCreateAutomation('ch', AutomationCurveCode.LINEAR, true, '0', []);
    const payload = buf.subarray(5);
    const nameEnd = payload.indexOf(0);
    const resolutionLengthOffset = nameEnd + 1 + 1 + 1;
    const resolutionLength = payload.readUInt32LE(resolutionLengthOffset);
    const nPointsOffset = resolutionLengthOffset + 4 + resolutionLength;
    expect(payload.readUInt32LE(nPointsOffset)).toBe(0);
  });

  it('rejects lossy or malformed automation inputs before sending', () => {
    expect(() =>
      encodeCreateAutomation('ch', AutomationCurveCode.LINEAR, true, '1,0', []),
    ).toThrow();
    expect(() =>
      encodeCreateAutomation('ch', AutomationCurveCode.LINEAR, true, '1e-7', []),
    ).toThrow();
    expect(() =>
      encodeCreateAutomation('ch', AutomationCurveCode.LINEAR, true, '1', [
        { time: Number.NaN, value: 0 },
      ]),
    ).toThrow();
    expect(() =>
      encodeCreateAutomation('ch\0bad', AutomationCurveCode.LINEAR, true, '1', []),
    ).toThrow();
  });

  it('encodes name-only commands (delete, enable, disable)', () => {
    const deleteBuf = encodeNameCommand(CMD_DELETE_AUTOMATION, 'gk_blue_auto0');
    expect(deleteBuf.readUInt8(0)).toBe(CMD_DELETE_AUTOMATION);
    expect(deleteBuf.toString('utf-8', 5, 5 + 'gk_blue_auto0'.length)).toBe('gk_blue_auto0');

    const enableBuf = encodeNameCommand(CMD_ENABLE_AUTOMATION, 'test');
    expect(enableBuf.readUInt8(0)).toBe(CMD_ENABLE_AUTOMATION);

    const disableBuf = encodeNameCommand(CMD_DISABLE_AUTOMATION, 'test');
    expect(disableBuf.readUInt8(0)).toBe(CMD_DISABLE_AUTOMATION);
  });

  it('encodes no-payload commands (list, clear)', () => {
    const listBuf = encodeNoPayloadCommand(CMD_LIST_AUTOMATION);
    expect(listBuf.readUInt8(0)).toBe(CMD_LIST_AUTOMATION);
    expect(listBuf.readUInt32LE(1)).toBe(0); // zero payload length

    const clearBuf = encodeNoPayloadCommand(CMD_CLEAR_AUTOMATION);
    expect(clearBuf.readUInt8(0)).toBe(CMD_CLEAR_AUTOMATION);
    expect(clearBuf.length).toBe(5);
  });

  it('encodes getEngineState as a no-payload command', () => {
    const buf = encodeNoPayloadCommand(CMD_GET_ENGINE_STATE);

    expect(buf.readUInt8(0)).toBe(CMD_GET_ENGINE_STATE);
    expect(buf.readUInt32LE(1)).toBe(0);
    expect(buf.length).toBe(5);
  });

  it('reserves command 0x09 for engine capabilities', () => {
    expect(CMD_GET_CAPABILITIES).toBe(0x09);
    const buf = encodeNoPayloadCommand(CMD_GET_CAPABILITIES);
    expect(buf.readUInt8(0)).toBe(0x09);
  });
});

describe('Automation List Decoding', () => {
  it('decodes empty list', () => {
    const payload = Buffer.alloc(4);
    payload.writeUInt32LE(0, 0);
    const entries = decodeAutomationList(payload);
    expect(entries).toEqual([]);
  });

  it('decodes list with one entry', () => {
    // count(4) + id(4) + enabled(1) + channel(64) + n_points(4) = 77
    const payload = Buffer.alloc(4 + 73);
    let offset = 0;
    payload.writeUInt32LE(1, offset);
    offset += 4; // count = 1
    payload.writeUInt32LE(42, offset);
    offset += 4; // id = 42
    payload.writeUInt8(1, offset);
    offset += 1; // enabled = true
    // channel name (64 bytes, null-padded)
    const name = 'gk_blue_auto0';
    payload.write(name, offset, 'utf-8');
    offset += 64;
    payload.writeUInt32LE(3, offset);
    offset += 4; // n_points = 3

    const entries = decodeAutomationList(payload);
    expect(entries.length).toBe(1);
    expect(entries[0].id).toBe(42);
    expect(entries[0].enabled).toBe(true);
    expect(entries[0].channel).toBe('gk_blue_auto0');
    expect(entries[0].nPoints).toBe(3);
  });

  it('decodes list with multiple entries', () => {
    const entrySize = 4 + 1 + 64 + 4; // 73
    const payload = Buffer.alloc(4 + entrySize * 2);
    let offset = 0;
    payload.writeUInt32LE(2, offset);
    offset += 4;
    // Entry 0
    payload.writeUInt32LE(0, offset);
    offset += 4;
    payload.writeUInt8(1, offset);
    offset += 1;
    Buffer.from('ch0\0').copy(payload, offset);
    offset += 64;
    payload.writeUInt32LE(2, offset);
    offset += 4;
    // Entry 1
    payload.writeUInt32LE(1, offset);
    offset += 4;
    payload.writeUInt8(0, offset);
    offset += 1;
    Buffer.from('ch1\0').copy(payload, offset);
    offset += 64;
    payload.writeUInt32LE(0, offset);
    offset += 4;

    const entries = decodeAutomationList(payload);
    expect(entries.length).toBe(2);
    expect(entries[0].channel).toBe('ch0');
    expect(entries[0].enabled).toBe(true);
    expect(entries[1].channel).toBe('ch1');
    expect(entries[1].enabled).toBe(false);
  });

  it('preserves ordinary failure behavior with and without typed terminal diagnostics', () => {
    const failure = {
      state: 'stopped',
      stopReason: 'error',
      engineCreated: true,
      running: false,
      sampleFrames: 88200,
      sampleRate: 44100,
      ksmps: 64,
      sequence: 7,
      lastError: 'Two notes failed',
    };
    for (const extra of [{}, { passId: 6, csoundErrors: 2, failureReason: 'csound-errors' }]) {
      expect(decodeEngineStatePayload(JSON.stringify({ ...failure, ...extra }))).toMatchObject(
        failure,
      );
    }
  });

  it('decodes engine state snapshots from JSON payloads', () => {
    const snapshot = decodeEngineStatePayload(
      Buffer.from(
        JSON.stringify({
          state: 'stopped',
          stopReason: 'completed',
          engineCreated: true,
          running: false,
          sampleFrames: 88200,
          sampleRate: 44100,
          ksmps: 64,
          sequence: 7,
          lastError: '',
        }),
        'utf-8',
      ),
    );

    expect(snapshot).toEqual({
      state: 'stopped',
      stopReason: 'completed',
      engineCreated: true,
      running: false,
      sampleFrames: 88200,
      sampleRate: 44100,
      ksmps: 64,
      sequence: 7,
      lastError: '',
    });
  });
});

describe('Batch Channel Protocol Encoding (batch-channels-v1)', () => {
  const utf8Name = 'gk_blue_auto151·調';

  it('encodes a batch set payload with count, length-prefixed UTF-8 names, and little-endian f64 values', () => {
    const buf = encodeSetChannels([
      { name: 'gk_blue_auto0', value: 42.5 },
      { name: utf8Name, value: -0.25 },
    ]);

    expect(buf.readUInt8(0)).toBe(CMD_BATCH_SET_CHANNELS);
    const payloadLen = buf.readUInt32LE(1);
    expect(payloadLen).toBe(buf.length - 5);

    expect(buf.readUInt16LE(5)).toBe(2);
    // first entry: nameLength(2) + name + f64
    expect(buf.readUInt16LE(7)).toBe('gk_blue_auto0'.length);
    expect(buf.toString('utf-8', 9, 9 + 'gk_blue_auto0'.length)).toBe('gk_blue_auto0');
    expect(buf.readDoubleLE(9 + 'gk_blue_auto0'.length)).toBe(42.5);

    // second entry follows immediately
    const secondStart = 9 + 'gk_blue_auto0'.length + 8;
    expect(buf.readUInt16LE(secondStart)).toBe(Buffer.byteLength(utf8Name, 'utf-8'));
    expect(
      buf.toString(
        'utf-8',
        secondStart + 2,
        secondStart + 2 + Buffer.byteLength(utf8Name, 'utf-8'),
      ),
    ).toBe(utf8Name);
    expect(buf.readDoubleLE(secondStart + 2 + Buffer.byteLength(utf8Name, 'utf-8'))).toBe(-0.25);
  });

  it('encodes a batch get payload without values', () => {
    const buf = encodeGetChannels(['a', 'b']);
    expect(buf.readUInt8(0)).toBe(CMD_BATCH_GET_CHANNELS);
    expect(buf.readUInt16LE(5)).toBe(2);
    expect(buf.readUInt16LE(7)).toBe(1);
    expect(buf.toString('utf-8', 9, 10)).toBe('a');
    expect(buf.readUInt16LE(10)).toBe(1);
    expect(buf.toString('utf-8', 12, 13)).toBe('b');
    expect(buf.length).toBe(5 + 2 + 2 + 1 + 2 + 1);
  });

  it('round-trips values through the documented get response payload', () => {
    const payload = Buffer.alloc(2 + 3 * 8);
    payload.writeUInt16LE(3, 0);
    payload.writeDoubleLE(1.5, 2);
    payload.writeDoubleLE(-7.25, 10);
    payload.writeDoubleLE(0.1, 18);
    expect(decodeBatchChannelValues(payload)).toEqual([1.5, -7.25, 0.1]);
  });

  it('rejects empty batches, oversized batches, duplicates, NULs, long names, and non-finite values', () => {
    expect(() => encodeSetChannels([])).toThrow(RangeError);
    expect(() => encodeGetChannels([])).toThrow(RangeError);
    expect(() =>
      encodeSetChannels(Array.from({ length: 257 }, (_, i) => ({ name: `c${i}`, value: 0 }))),
    ).toThrow(RangeError);
    expect(() => encodeGetChannels(Array.from({ length: 257 }, (_, i) => `c${i}`))).toThrow(
      RangeError,
    );
    expect(() =>
      encodeSetChannels([
        { name: 'a', value: 1 },
        { name: 'a', value: 2 },
      ]),
    ).toThrow(/duplicate/i);
    expect(() => encodeGetChannels(['a', 'a'])).toThrow(/duplicate/i);
    expect(() => encodeSetChannels([{ name: 'a\0b', value: 1 }])).toThrow(/NUL/i);
    expect(() => encodeSetChannels([{ name: '', value: 1 }])).toThrow(RangeError);
    expect(() => encodeGetChannels(['x'.repeat(64)])).toThrow(/limit/i);
    expect(() => encodeSetChannels([{ name: 'a', value: Number.NaN }])).toThrow(/finite/i);
    expect(() => encodeSetChannels([{ name: 'a', value: Number.POSITIVE_INFINITY }])).toThrow(
      /finite/i,
    );
  });

  it('rejects malformed get response payloads without partial results', () => {
    expect(() => decodeBatchChannelValues(Buffer.alloc(1))).toThrow(RangeError);
    expect(() => decodeBatchChannelValues(Buffer.alloc(0))).toThrow(RangeError);
    // count says 2 but only one value present
    const truncated = Buffer.alloc(2 + 8);
    truncated.writeUInt16LE(2, 0);
    expect(() => decodeBatchChannelValues(truncated)).toThrow(/length does not match count/i);
    // trailing bytes after the declared values
    const trailing = Buffer.alloc(2 + 8 + 1);
    trailing.writeUInt16LE(1, 0);
    expect(() => decodeBatchChannelValues(trailing)).toThrow(RangeError);
  });

  it('keeps single-channel commands unchanged', () => {
    const setBuf = encodeSetChannel('gk_blue_auto0', 5);
    expect(setBuf.readUInt8(0)).toBe(CMD_SET_CHANNEL);
    const getBuf = encodeGetChannel('gk_blue_auto0');
    expect(getBuf.readUInt8(0)).toBe(CMD_GET_CHANNEL);
    expect(getBuf.toString('utf-8', 5, 5 + 'gk_blue_auto0'.length + 1)).toBe('gk_blue_auto0\0');
  });
});

describe('Batch Automation Protocol Encoding', () => {
  const sampleEntries = [
    {
      name: 'auto_a',
      curve: AutomationCurveCode.LINEAR,
      enabled: true,
      resolutionDecimal: '-1',
      points: [
        { time: 0, value: 0.25 },
        { time: 1, value: 0.75 },
      ],
    },
    {
      name: 'auto_b',
      curve: AutomationCurveCode.EXPONENTIAL,
      enabled: false,
      resolutionDecimal: '0.01',
      points: [{ time: 2, value: 0.5 }],
    },
  ];

  it('packs count(u16) + per-entry payloads for BATCH_CREATE and BATCH_UPDATE', () => {
    const createBuf = encodeBatchCreateAutomations(sampleEntries);
    expect(createBuf.readUInt8(0)).toBe(CMD_BATCH_CREATE_AUTOMATIONS);
    expect(createBuf.readUInt32LE(1)).toBe(createBuf.length - 5);
    expect(createBuf.readUInt16LE(5)).toBe(2);

    const firstSingle = encodeCreateAutomation(
      sampleEntries[0].name,
      sampleEntries[0].curve,
      sampleEntries[0].enabled,
      sampleEntries[0].resolutionDecimal,
      sampleEntries[0].points,
    ).subarray(5);
    const secondSingle = encodeCreateAutomation(
      sampleEntries[1].name,
      sampleEntries[1].curve,
      sampleEntries[1].enabled,
      sampleEntries[1].resolutionDecimal,
      sampleEntries[1].points,
    ).subarray(5);
    expect(createBuf.subarray(7)).toEqual(Buffer.concat([firstSingle, secondSingle]));

    const updateBuf = encodeBatchUpdateAutomations(sampleEntries);
    expect(updateBuf.readUInt8(0)).toBe(CMD_BATCH_UPDATE_AUTOMATIONS);
    expect(updateBuf.subarray(5)).toEqual(createBuf.subarray(5));
  });

  it('rejects empty, oversized, duplicate, non-canonical decimal, and non-finite entries', () => {
    expect(() => encodeBatchCreateAutomations([])).toThrow(RangeError);
    expect(() =>
      encodeBatchUpdateAutomations(
        Array.from({ length: 257 }, (_, i) => ({
          name: `a_${i}`,
          curve: AutomationCurveCode.LINEAR,
          enabled: true,
          resolutionDecimal: '-1',
          points: [{ time: 0, value: 1 }],
        })),
      ),
    ).toThrow(RangeError);
    expect(() => encodeBatchCreateAutomations([sampleEntries[0], { ...sampleEntries[0] }])).toThrow(
      /duplicate/i,
    );
    expect(() =>
      encodeBatchUpdateAutomations([{ ...sampleEntries[0], resolutionDecimal: '1e-7' }]),
    ).toThrow(/canonical/i);
    expect(() =>
      encodeBatchCreateAutomations([
        { ...sampleEntries[0], points: [{ time: 0, value: Number.NaN }] },
      ]),
    ).toThrow(/finite/i);
  });

  it('decodes and validates BATCH_CREATE_AUTOMATIONS response IDs', () => {
    const respPayload = Buffer.alloc(2 + 2 * 4);
    respPayload.writeUInt16LE(2, 0);
    respPayload.writeUInt32LE(11, 2);
    respPayload.writeUInt32LE(12, 6);
    expect(decodeBatchAutomationIds(respPayload)).toEqual([11, 12]);
    expect(() => decodeBatchAutomationIds(Buffer.alloc(1))).toThrow(RangeError);
    expect(() => decodeBatchAutomationIds(respPayload.subarray(0, 7))).toThrow(RangeError);
  });
});
