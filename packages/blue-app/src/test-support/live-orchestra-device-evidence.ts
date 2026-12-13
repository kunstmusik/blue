import {
  decimal,
  measureDriver,
  requireEvidence,
  type DriverTrace,
} from './device-performance-evidence';

/** A measured engine or device result that did not meet its expected boundary. */
export class OrchestraMeasurementFailure extends Error {}

export interface OrchestraDeviceGesture {
  gesture: string;
  outcome: 'applied' | 'compile-failure' | 'cancelled';
  target: number;
  sourceSha256?: string;
  restores?: 'startup' | string;
}

export interface OrchestraDeviceEdit extends OrchestraDeviceGesture {
  generation: string;
  documentId: string;
  documentRevision: string;
  requestId: string;
  baseRevision: string;
  appliedRevision: string;
  expectedVersion: string;
  appliedVersion: string;
  requestNs: string;
  completionNs: string;
  readyNs?: string;
  /** Independent observation of the first available block for the prepared change. */
  firstEligibleFrame?: number;
  frame?: number;
  order?: number;
}

export function verifyOrchestraDeviceEdits(
  rows: readonly OrchestraDeviceEdit[],
  expected: readonly OrchestraDeviceGesture[],
  generation: string,
  startupVersion: string,
  endFrame: number,
  block: number,
) {
  requireEvidence(
    Array.isArray(rows) && rows.length === expected.length,
    'Record one complete native receipt for every named Orchestra gesture.',
  );
  const applied: OrchestraDeviceEdit[] = [];
  const preparationMs: number[] = [];
  const confirmationMs: number[] = [];
  const versionByGesture = new Map([['startup', startupVersion]]);
  const active = new Map([[2, startupVersion]]);
  let audibleRevision = 0n;
  let requestId = 0n;
  let documentRevision = 0n;
  let lastRequest = -1n;
  let lastFrame = -1;
  let lastOrder = -1;
  const doc = rows[0]?.documentId;
  for (const [index, row] of rows.entries()) {
    const gesture = expected[index]!;
    const request = decimal(row.requestNs);
    const receipt = decimal(row.completionNs);
    const id = decimal(row.requestId);
    const revision = decimal(row.documentRevision);
    requireEvidence(
      doc &&
        row.documentId === doc &&
        row.generation === generation &&
        row.gesture === gesture.gesture &&
        row.target === gesture.target &&
        id > requestId &&
        revision >= documentRevision &&
        request >= lastRequest &&
        receipt >= request,
      'The Orchestra receipt order, gesture, document or audio generation is inconsistent.',
    );
    requestId = id;
    documentRevision = revision;
    lastRequest = request;
    const base = decimal(row.baseRevision);
    const adopted = decimal(row.appliedRevision);
    const next = row.outcome === 'applied' ? audibleRevision + 1n : audibleRevision;
    if (row.outcome !== gesture.outcome || base !== audibleRevision || adopted !== next)
      throw new OrchestraMeasurementFailure(`Unexpected audible revision after ${row.gesture}.`);
    const previousVersion = active.get(row.target) ?? '0';
    decimal(row.appliedVersion);
    decimal(row.expectedVersion);
    if (row.outcome !== 'applied') {
      if (
        row.appliedVersion !== previousVersion ||
        row.frame !== undefined ||
        row.order !== undefined
      )
        throw new OrchestraMeasurementFailure(
          `A refused or cancelled gesture changed its audible version (${row.gesture}).`,
        );
      continue;
    }
    const restored =
      gesture.restores === undefined ? undefined : versionByGesture.get(gesture.restores);
    if (
      row.appliedVersion !== row.expectedVersion ||
      (gesture.restores !== undefined && restored !== row.appliedVersion) ||
      row.sourceSha256 !== gesture.sourceSha256 ||
      (gesture.sourceSha256 === undefined && row.appliedVersion !== '0') ||
      (gesture.sourceSha256 !== undefined && row.appliedVersion === '0')
    )
      throw new OrchestraMeasurementFailure(`Wrong accepted source or version for ${row.gesture}.`);
    const ready = decimal(row.readyNs!);
    const frame = row.frame;
    const order = row.order;
    requireEvidence(
      frame !== undefined &&
        order !== undefined &&
        Number.isSafeInteger(frame) &&
        frame >= 0 &&
        frame < endFrame &&
        frame % block === 0 &&
        Number.isSafeInteger(order) &&
        order >= 0 &&
        (frame > lastFrame || (frame === lastFrame && order > lastOrder)) &&
        ready >= request &&
        receipt >= ready &&
        Number.isSafeInteger(row.firstEligibleFrame),
      'A native Orchestra receipt lacks ordered control-block and preparation evidence.',
    );
    if (frame !== row.firstEligibleFrame)
      throw new OrchestraMeasurementFailure(
        `The ${row.gesture} receipt missed its first eligible block.`,
      );
    lastFrame = frame;
    lastOrder = order;
    audibleRevision = adopted;
    active.set(row.target, row.appliedVersion);
    versionByGesture.set(row.gesture, row.appliedVersion);
    applied.push(row);
    preparationMs.push(Number(ready - request) / 1e6);
    confirmationMs.push(Number(receipt - ready) / 1e6);
  }
  return { applied, preparationMs, confirmationMs };
}

export function verifyOrchestraDriver(
  trace: DriverTrace,
  sampleRate: number,
  callbackFrames: number,
  captureFrames: number,
) {
  const result = measureDriver(trace, sampleRate, callbackFrames, captureFrames);
  if (result.missed || result.xruns || result.discontinuities) {
    throw new OrchestraMeasurementFailure(
      `Driver continuity or deadline failure (${result.missed} late callbacks, ${result.xruns} xruns, ${result.discontinuities} discontinuities).`,
    );
  }
  return result;
}
