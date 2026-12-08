import { assertExactRenderAudio } from '../../../blue-data/src/test-support/csd-render-fixtures';
import { decimal, requireEvidence } from './device-performance-evidence';

const expectedActiveEffects = [48, 49, 48, 49, 48];

/** Compare from frame zero through the separately recorded transport stop. */
export function verifyLiveMixerCapture(
  stock: Parameters<typeof assertExactRenderAudio>[0],
  master: Parameters<typeof assertExactRenderAudio>[1],
  expectedFrames: number,
  wholeScore: boolean,
) {
  requireEvidence(
    Number.isSafeInteger(expectedFrames) &&
      expectedFrames > 0 &&
      master.samples.length === expectedFrames * master.channels,
    'The native capture must end at the recorded transport endpoint.',
  );
  // A stopped whole Score has a longer natural Disk render. Shared replay
  // already has an explicit exclusive end frame in the performed timeline.
  const expected = wholeScore
    ? { ...stock, samples: stock.samples.subarray(0, expectedFrames * stock.channels) }
    : stock;
  assertExactRenderAudio(expected, master);
}

export interface LiveMixerDeviceEdit {
  schemaVersion: number;
  documentId: string;
  engineGeneration: string;
  requestId: string;
  baseRevision: string;
  desiredRevision: string;
  audibleRevision: string;
  requestNs: string;
  readyNs: string;
  completionNs: string;
  readyFrame: string;
  sampleFrame: string;
  order: number;
  outcome: string;
  chains: number[][];
  owners: Array<{ id: string; kind: 'effect' | 'send'; token: number | null }>;
  resources?: {
    frame: string;
    audibleRevision: string;
    draining: number;
    snapshot?: {
      activeOwners: number;
      highWater: number;
      residentOwners: number;
      released: number | string;
      documentId: string;
      lastApplied?: {
        requestId: string;
        desiredRevision: string;
        sampleFrame: string;
        order: number;
      };
      chains: number[][];
    };
  };
}

export function verifyLiveMixerEdits(
  rows: readonly LiveMixerDeviceEdit[],
  captureGeneration: string,
  steadyEndFrame: number,
  block: number,
) {
  requireEvidence(
    rows.length === expectedActiveEffects.length,
    'Capture one native receipt for each of the five actual Mixer gestures.',
  );
  let lastFrame = -1;
  let lastOrder = -1;
  let audible: bigint | undefined;
  let lastDesired = -1n;
  let lastReleased = 0n;
  const requests = new Set<string>();
  const doc = rows[0]!.documentId;
  const readyMs: number[] = [];
  const appliedMs: number[] = [];
  const readyToAppliedFrames: number[] = [];
  for (const [index, row] of rows.entries()) {
    const frame = Number(decimal(row.sampleFrame));
    const readyFrame = Number(decimal(row.readyFrame));
    const base = decimal(row.baseRevision);
    const adopted = decimal(row.audibleRevision);
    const desired = decimal(row.desiredRevision);
    const request = decimal(row.requestNs);
    const ready = decimal(row.readyNs);
    const completion = decimal(row.completionNs);
    requireEvidence(
      row.schemaVersion === 1 &&
        row.outcome === 'applied' &&
        !!doc &&
        row.documentId === doc &&
        row.engineGeneration === captureGeneration &&
        !requests.has(row.requestId) &&
        (audible === undefined || base === audible) &&
        adopted === base + 1n &&
        desired > lastDesired &&
        Number.isSafeInteger(frame) &&
        frame % block === 0 &&
        Number.isSafeInteger(readyFrame) &&
        readyFrame <= frame &&
        readyFrame % block === 0 &&
        frame >= steadyEndFrame &&
        (frame > lastFrame || (frame === lastFrame && row.order > lastOrder)) &&
        ready >= request &&
        completion >= ready &&
        Array.isArray(row.chains) &&
        row.chains.every(Array.isArray) &&
        Array.isArray(row.owners),
      'The native edit trace has a missing, duplicated, reordered, rejected, or unfenced gesture.',
    );
    const tokens = row.chains.flat();
    const active = new Map(
      row.owners.filter((owner) => owner.token !== null).map((owner) => [owner.token, owner]),
    );
    requireEvidence(
      new Set(tokens).size === tokens.length &&
        tokens.every((token) => active.has(token)) &&
        tokens.filter((token) => active.get(token)?.kind === 'effect').length ===
          expectedActiveEffects[index],
      'The performed edit did not activate the expected set of mixer effects.',
    );
    const resources = row.resources;
    const snapshot = resources?.snapshot;
    const lastApplied = snapshot?.lastApplied;
    requireEvidence(
      resources &&
        snapshot &&
        lastApplied &&
        decimal(resources.frame) >= BigInt(frame) &&
        resources.audibleRevision === row.audibleRevision &&
        snapshot.documentId === doc &&
        lastApplied.requestId === row.requestId &&
        lastApplied.desiredRevision === row.desiredRevision &&
        lastApplied.sampleFrame === row.sampleFrame &&
        lastApplied.order === row.order &&
        JSON.stringify(snapshot.chains) === JSON.stringify(row.chains) &&
        [
          snapshot.activeOwners,
          snapshot.highWater,
          snapshot.residentOwners,
          resources.draining,
        ].every((n) => Number.isSafeInteger(n) && n >= 0) &&
        snapshot.activeOwners === expectedActiveEffects[index] &&
        snapshot.highWater >= snapshot.activeOwners + resources.draining &&
        decimal(String(snapshot.released)) >= lastReleased,
      'The native resource and routing snapshot must identify this applied edit.',
    );
    lastReleased = decimal(String(snapshot.released));
    lastFrame = frame;
    lastOrder = row.order;
    audible = adopted;
    lastDesired = desired;
    requests.add(row.requestId);
    readyMs.push(Number(ready - request) / 1e6);
    appliedMs.push(Number(completion - ready) / 1e6);
    readyToAppliedFrames.push(frame - readyFrame);
  }
  requireEvidence(
    JSON.stringify(rows[1]!.chains) === JSON.stringify(rows[3]!.chains) &&
      JSON.stringify(rows[2]!.chains) === JSON.stringify(rows[4]!.chains),
    'Undo and Redo did not restore the accepted mixer routing.',
  );
  return { rows, readyMs, appliedMs, readyToAppliedFrames };
}
