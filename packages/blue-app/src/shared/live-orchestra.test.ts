import { describe, expect, it } from 'vite-plus/test';
import {
  getLiveOrchestraSnapshotForBinding,
  isLiveOrchestraApplyRequest,
  isLiveOrchestraApplyResult,
  isLiveOrchestraStatusSnapshot,
  isNewerLiveOrchestraStatus,
  type LiveOrchestraApplyRequest,
  type LiveOrchestraStatusSnapshot,
} from './live-orchestra';

const arrangement = { kind: 'arrangement', key: '5' } as const;
const track = { kind: 'track', key: '1:2' } as const;

const snapshot: LiveOrchestraStatusSnapshot = {
  documentId: 'doc-1',
  generation: '3',
  sequence: '24',
  owners: [
    {
      owner: arrangement,
      publicId: '42',
      authored: { version: '9', label: 'Version 9' },
      accepted: { version: '7', label: 'Version 7' },
      pendingCorrelation: null,
      activity: true,
      state: 'failed',
      reason: { code: 'compiler-failed', message: 'Fix the instrument body and try again.' },
      outputReference: 'Orchestra',
    },
    {
      owner: track,
      publicId: 'Lead',
      authored: { version: '0', label: 'Version 0' },
      accepted: null,
      pendingCorrelation: null,
      activity: false,
      state: 'inactive',
    },
  ],
};

const request: LiveOrchestraApplyRequest = {
  documentId: snapshot.documentId,
  generation: snapshot.generation,
  owner: arrangement,
  expectedVersion: snapshot.owners[0]!.authored.version,
  correlation: 'try-1',
};

describe('live orchestra editor contract', () => {
  it('accepts canonical dec64 and rejects malformed fences, extra fields and native/source payloads', () => {
    expect(isLiveOrchestraApplyRequest(request)).toBe(true);
    expect(isLiveOrchestraApplyRequest({ ...request, generation: '18446744073709551615' })).toBe(
      true,
    );
    expect(
      [
        { ...request, documentId: '' },
        { ...request, generation: 3 },
        { ...request, generation: '03' },
        { ...request, generation: '18446744073709551616' },
        { ...request, expectedVersion: '-1' },
        { ...request, correlation: ' '.repeat(4) },
        { ...request, owner: { ...arrangement, key: ' ' } },
        { ...request, owner: { ...arrangement, kind: 'live' } },
        { ...request, owner: { ...arrangement, handle: '12' } },
        { ...request, body: 'outs aLeft, aRight' },
        { ...request, path: '/orchestra' },
      ].map(isLiveOrchestraApplyRequest),
    ).toEqual(Array(11).fill(false));
  });

  it('accepts readable authored and sounding labels, an inactive unset sound, and a reason on refusal', () => {
    expect(isLiveOrchestraStatusSnapshot(snapshot)).toBe(true);
    expect(isLiveOrchestraStatusSnapshot({ ...snapshot, sequence: 24 })).toBe(false);
    expect(
      isLiveOrchestraStatusSnapshot({
        ...snapshot,
        owners: [...snapshot.owners, snapshot.owners[0]],
      }),
    ).toBe(false);
    expect(
      isLiveOrchestraStatusSnapshot({
        ...snapshot,
        owners: [{ ...snapshot.owners[0]!, authored: { version: '4', label: '' } }],
      }),
    ).toBe(false);
    expect(
      isLiveOrchestraApplyResult({ status: 'accepted', correlation: request.correlation }),
    ).toBe(true);
    expect(
      isLiveOrchestraApplyResult({ status: 'unchanged', correlation: request.correlation }),
    ).toBe(true);
    expect(
      isLiveOrchestraApplyResult({
        status: 'refused',
        reason: { code: 'stale-version', message: 'The committed instrument version changed.' },
      }),
    ).toBe(true);
    expect(isLiveOrchestraApplyResult({ status: 'refused', reason: 'unexpected' })).toBe(false);
  });

  it('ignores stale, duplicate and foreign status, and accepts the first update from a newer generation', () => {
    expect(
      isNewerLiveOrchestraStatus(snapshot, { ...snapshot, sequence: '25' }, snapshot.documentId),
    ).toBe(true);
    expect(isNewerLiveOrchestraStatus(snapshot, snapshot, snapshot.documentId)).toBe(false);
    expect(
      isNewerLiveOrchestraStatus(snapshot, { ...snapshot, sequence: '23' }, snapshot.documentId),
    ).toBe(false);
    expect(
      isNewerLiveOrchestraStatus(
        snapshot,
        { ...snapshot, generation: '2', sequence: '100' },
        snapshot.documentId,
      ),
    ).toBe(false);
    expect(
      isNewerLiveOrchestraStatus(
        snapshot,
        { ...snapshot, generation: '4', sequence: '0' },
        snapshot.documentId,
      ),
    ).toBe(true);
    expect(
      isNewerLiveOrchestraStatus(null, { ...snapshot, documentId: 'doc-2' }, snapshot.documentId),
    ).toBe(false);
  });

  it('discloses only a detached Track sender’s exact bound owner', () => {
    expect(getLiveOrchestraSnapshotForBinding(snapshot, 'project')).toBe(snapshot);
    expect(getLiveOrchestraSnapshotForBinding(snapshot, null)).toBeNull();
    expect(getLiveOrchestraSnapshotForBinding(snapshot, { ...track, key: '2:2' })).toEqual({
      ...snapshot,
      owners: [],
    });
    expect(getLiveOrchestraSnapshotForBinding(snapshot, track)).toEqual({
      ...snapshot,
      owners: [snapshot.owners[1]],
    });
  });
});
