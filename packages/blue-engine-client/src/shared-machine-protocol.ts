import type { RuntimeScoreSharedCandidate } from './runtime-score-protocol';
export interface SharedMachineControlValue {
  readonly owner: bigint;
  readonly control: bigint;
  readonly value: number;
}

/** Tag 5. Explicit unautomated values indexed by canonical Machine and control IDs. */
export function encodeMachineControlValues(values: readonly SharedMachineControlValue[]) {
  if (!values.length || values.length > 8192)
    throw new RangeError('Invalid shared Machine control count');
  const b = Buffer.alloc(3 + 24 * values.length);
  b[0] = 1;
  let offset = b.writeUInt16LE(values.length, 1);
  const seen = new Map<bigint, Set<bigint>>();
  for (const { owner, control, value } of values) {
    const controls = seen.get(owner) ?? new Set<bigint>();
    if (owner <= 0n || control <= 0n || !Number.isFinite(value) || controls.has(control))
      throw new RangeError('Invalid shared Machine control value');
    controls.add(control);
    seen.set(owner, controls);
    offset = b.writeBigUInt64LE(owner, offset);
    offset = b.writeBigUInt64LE(control, offset);
    offset = b.writeDoubleLE(value, offset);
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
    controls: readonly {
      id: bigint;
      value: number;
      curve: 'LINEAR' | 'EXPONENTIAL' | 'STEP';
      points: readonly { phase: number; value: number }[];
    }[];
  }[];
  bindings: readonly { clipInstance: bigint; eventKey: bigint; occurrence: number }[];
}

/** Tag 3. Validate the complete resource graph against the nested event inventory before delivery. */
export function encodeMachineResources(
  plan: SharedMachineResources,
  score: Pick<RuntimeScoreSharedCandidate, 'events' | 'clips'>,
) {
  const { definitions, occurrences, bindings } = plan;
  function check(condition: unknown): asserts condition {
    if (!condition) throw new RangeError('Invalid or unsupported shared Machine resources');
  }
  check(
    definitions.length > 0 &&
      definitions.length <= 64 &&
      occurrences.length > 0 &&
      occurrences.length <= 128 &&
      bindings.length > 0 &&
      bindings.length <= 8192,
  );
  let size = 0;
  const parts: Buffer[] = [];
  function next(n: number) {
    size += n;
    check(size <= 4194304);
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
        Number.isInteger(d.controlCount) &&
        d.controlCount <= 64 &&
        d.body.trim().length &&
        !d.body.includes('\0'),
    );
    const length = Buffer.byteLength(d.body);
    check(length <= 262144);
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
      const curve = ['LINEAR', 'EXPONENTIAL', 'STEP'].indexOf(c.curve);
      check(
        c.id > 0n &&
          !ids.has(c.id) &&
          curve >= 0 &&
          Number.isFinite(c.value) &&
          c.points.length <= 1024,
      );
      ids.add(c.id);
      const row = next(19 + c.points.length * 16);
      row.writeBigUInt64LE(c.id);
      row.writeDoubleLE(c.value, 8);
      row[16] = curve;
      row.writeUInt16LE(c.points.length, 17);
      let last = 0,
        i = 19;
      for (const p of c.points) {
        check(Number.isFinite(p.value) && p.phase >= last && p.phase <= 1);
        last = p.phase;
        i = row.writeDoubleLE(p.phase, i);
        i = row.writeDoubleLE(p.value, i);
      }
    }
  }
  check(used.size === definitions.length);
  const events = new Map([[0n, new Set(score.events.map((e) => e.key))]]);
  for (const clip of score.clips ?? [])
    events.set(clip.instanceId, new Set(clip.events.map((e) => e.key)));
  const scope = new Map<number, bigint>();
  for (const r of bindings) {
    check(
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
