import {
  MAX_RUNTIME_SCORE_BYTES,
  type RuntimeScoreSharedCandidate,
} from './runtime-score-protocol';
const MAX_POINTS = 1024,
  MAX_VALUES = 8192,
  MAX_DEFINITIONS = 64,
  MAX_OCCURRENCES = 128,
  MAX_CONTROLS = 64,
  MAX_BODY_BYTES = 262144,
  MAX_BINDINGS = 8192;

export interface MachineAutomation {
  readonly curve: 'LINEAR' | 'EXPONENTIAL' | 'STEP';
  readonly points: readonly { phase: number; value: number }[];
}

export interface SharedMachineControlValue {
  readonly owner: bigint;
  readonly control: bigint;
  readonly value: number;
  /** Omitted for scalar-only edits. An empty curve explicitly disables automation. */
  readonly automation?: MachineAutomation;
}

function writeAutomation(buffer: Buffer, offset: number, automation: MachineAutomation): number {
  const curve = ['LINEAR', 'EXPONENTIAL', 'STEP'].indexOf(automation.curve);
  if (curve < 0 || automation.points.length > MAX_POINTS)
    throw new RangeError('Invalid shared Machine automation');
  offset = buffer.writeUInt8(curve, offset);
  offset = buffer.writeUInt16LE(automation.points.length, offset);
  let last = 0;
  for (const { phase, value } of automation.points) {
    if (!(phase >= last && phase <= 1) || !Number.isFinite(value))
      throw new RangeError('Invalid shared Machine automation point');
    last = phase;
    offset = buffer.writeDoubleLE(phase, offset);
    offset = buffer.writeDoubleLE(value, offset);
  }
  return offset;
}

/** Tag 5. Preserve the v1 wire format for batches containing only static values. */
export function encodeMachineControlValues(values: readonly SharedMachineControlValue[]) {
  if (!values.length || values.length > MAX_VALUES)
    throw new RangeError('Invalid shared Machine control count');
  const extended = values.some((row) => row.automation !== undefined);
  let bytes = 3 + (extended ? 25 : 24) * values.length;
  for (const { automation } of values) {
    if (!automation) continue;
    if (automation.points.length > MAX_POINTS)
      throw new RangeError('Invalid shared Machine automation');
    bytes += 3 + 16 * automation.points.length;
  }
  if (bytes > MAX_RUNTIME_SCORE_BYTES)
    throw new RangeError('Shared Machine controls exceed the stage budget');
  const b = Buffer.alloc(bytes);
  b[0] = extended ? 2 : 1;
  let offset = b.writeUInt16LE(values.length, 1);
  const seen = new Map<bigint, Set<bigint>>();
  for (const { owner, control, value, automation } of values) {
    const controls = seen.get(owner) ?? new Set<bigint>();
    if (owner <= 0n || control <= 0n || !Number.isFinite(value) || controls.has(control))
      throw new RangeError('Invalid shared Machine control value');
    controls.add(control);
    seen.set(owner, controls);
    offset = b.writeBigUInt64LE(owner, offset);
    offset = b.writeBigUInt64LE(control, offset);
    offset = b.writeDoubleLE(value, offset);
    if (extended) {
      offset = b.writeUInt8(automation ? 1 : 0, offset);
      if (automation) offset = writeAutomation(b, offset, automation);
    }
  }
  return b;
}

export interface SharedMachineResources {
  definitions: readonly { routeTarget: number; controlCount: number; body: string }[];
  occurrences: readonly {
    definition: number;
    owner: bigint;
    originSeconds: number;
    durationSeconds: number;
    controls: readonly (MachineAutomation & { id: bigint; value: number })[];
  }[];
  bindings: readonly { clipInstance: bigint; eventKey: bigint; occurrence: number }[];
}

/** Tag 3. Validate the complete resource graph against the nested event inventory before delivery. */
export function encodeMachineResources(
  plan: SharedMachineResources,
  score: Pick<RuntimeScoreSharedCandidate, 'events' | 'clips' | 'readerEntries'>,
) {
  const { definitions, occurrences, bindings } = plan;
  function check(condition: unknown): asserts condition {
    if (!condition) throw new RangeError('Invalid or unsupported shared Machine resources');
  }
  check(
    definitions.length > 0 &&
      definitions.length <= MAX_DEFINITIONS &&
      occurrences.length > 0 &&
      occurrences.length <= MAX_OCCURRENCES &&
      bindings.length > 0 &&
      bindings.length <= MAX_BINDINGS,
  );
  let size = 0;
  const parts: Buffer[] = [];
  function next(n: number) {
    size += n;
    check(size <= MAX_RUNTIME_SCORE_BYTES);
    const b = Buffer.alloc(n);
    parts.push(b);
    return b;
  }
  const version = next(9);
  version[0] = 1;
  version.writeUInt16LE(definitions.length, 1);
  version.writeUInt16LE(occurrences.length, 3);
  version.writeUInt32LE(bindings.length, 5);
  for (const d of definitions) {
    check(
      Number.isInteger(d.routeTarget) &&
        d.routeTarget >= 0 &&
        d.routeTarget <= 0xffffffff &&
        Number.isInteger(d.controlCount) &&
        d.controlCount >= 0 &&
        d.controlCount <= MAX_CONTROLS &&
        d.body.trim().length &&
        !d.body.includes('\0'),
    );
    const length = Buffer.byteLength(d.body);
    check(length <= MAX_BODY_BYTES);
    const b = next(10 + length);
    b.writeUInt32LE(d.routeTarget);
    b.writeUInt16LE(d.controlCount, 4);
    b.writeUInt32LE(length, 6);
    b.write(d.body, 10);
    check(b.toString('utf8', 10) === d.body);
  }
  const used = new Set<number>();
  for (const o of occurrences) {
    check(
      Number.isInteger(o.definition) &&
        definitions[o.definition]?.controlCount === o.controls.length &&
        o.owner > 0n &&
        Number.isFinite(o.originSeconds) &&
        Number.isFinite(o.durationSeconds) &&
        o.durationSeconds > 0,
    );
    used.add(o.definition);
    const b = next(26);
    b.writeUInt16LE(o.definition);
    b.writeBigUInt64LE(o.owner, 2);
    b.writeDoubleLE(o.originSeconds, 10);
    b.writeDoubleLE(o.durationSeconds, 18);
    const ids = new Set<bigint>();
    for (const c of o.controls) {
      check(
        c.id > 0n && !ids.has(c.id) && Number.isFinite(c.value) && c.points.length <= MAX_POINTS,
      );
      ids.add(c.id);
      const row = next(19 + c.points.length * 16);
      row.writeBigUInt64LE(c.id);
      row.writeDoubleLE(c.value, 8);
      writeAutomation(row, 16, c);
    }
  }
  check(used.size === definitions.length);
  const eligible = (rows: RuntimeScoreSharedCandidate['events']) =>
    new Set(rows.filter((e) => !e.trackTarget).map((e) => e.key));
  const events = new Map([[0n, eligible(score.events)]]);
  for (const clip of score.clips ?? []) {
    // Instance zero belongs exclusively to the Score.
    check(clip.instanceId > 0n);
    if (!clip.audioReader) events.set(clip.instanceId, eligible(clip.events));
  }
  for (const reader of score.readerEntries ?? [])
    events.get(reader.clipInstanceId)?.delete(reader.eventKey);
  const scope = new Map<number, bigint>();
  for (const r of bindings) {
    check(
      r.eventKey > 0n &&
        Number.isInteger(r.occurrence) &&
        occurrences[r.occurrence] &&
        events.get(r.clipInstance)?.delete(r.eventKey),
    );
    check(!scope.has(r.occurrence) || scope.get(r.occurrence) === r.clipInstance);
    scope.set(r.occurrence, r.clipInstance);
    const b = next(18);
    b.writeBigUInt64LE(r.clipInstance);
    b.writeBigUInt64LE(r.eventKey, 8);
    b.writeUInt16LE(r.occurrence, 16);
  }
  check(scope.size === occurrences.length);
  return Buffer.concat(parts, size);
}
