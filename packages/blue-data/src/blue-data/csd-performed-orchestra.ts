import type { RuntimeTrackTarget } from '../score/runtime-score-provenance';
import { replaceTrackInstrumentP1 } from '../score/score-generation-options';
import type { CompileData } from '../compile-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { SILENT_ORCHESTRA_BODY } from './live-orchestra-plan';

/** A confirmed ordinary instrument body selected for new attacks at a performed boundary. */
export interface PerformedOrchestraAction {
  /** This control changes which authored instrument body future onsets hear. */
  readonly kind: 'orchestra';
  /** Numeric target in the ordinary authored or reserved layout. */
  readonly publicId: number;
  /** Exact accepted authored body, with Blue routing syntax. */
  readonly body: string;
  /** Structural operation, or undefined for a same-owner body edit. */
  readonly operation?: 'install' | 'withdraw' | 'renumber';
  /** Previous source label when an owner moves to another address. */
  readonly previousPublicId?: number;
  /** Public identity of the accepted logical owner, preserved across renumbering. */
  readonly ownerKey?: string;
  /** Stable Track whose assignable events use this embedded definition. */
  readonly trackId?: string;
}

type ReferenceAction = PerformedOrchestraAction & { readonly frame: number };

/** A silent logical position in the session's ordinary Csound execution order. */
export interface PerformedOrchestraReservation {
  /** Reserved numeric target, independent of the engine's private version bank. */
  readonly publicId: number;
  /** Existing Track owning this reserved route, when applicable. */
  readonly trackId?: string;
}

export function addPerformedOrchestraDefinitions(
  compileData: CompileData,
  reservations: readonly PerformedOrchestraReservation[],
  override?: { readonly publicId: number; readonly body: string },
): PerformedOrchestraReservation[] {
  const arrangement = compileData.getArrangement();
  const added: PerformedOrchestraReservation[] = [];
  for (const slot of reservations) {
    const { publicId, trackId } = slot;
    validateTarget(publicId);
    const target = String(publicId);
    const existing = arrangement.getInstrumentById(target);
    if (existing) {
      if (compileData.getInstrSourceId(existing) !== trackId)
        throw new Error('A performed Orchestra reservation changed source ownership.');
      continue;
    }
    const instrument = new GenericInstrument();
    instrument.setName('Reserved performed source');
    instrument.setText(SILENT_ORCHESTRA_BODY);
    arrangement.addInstrumentWithId(instrument, target);
    if (trackId !== undefined) compileData.addInstrSourceId(instrument, trackId);
    added.push(slot);
  }
  if (override) {
    const target = arrangement.getInstrumentById(String(override.publicId));
    if (target instanceof GenericInstrument) target.setText(override.body);
    else if (target instanceof BlueSynthBuilder) target.setInstrumentText(override.body);
    else
      throw new Error(
        'A performed Orchestra edit requires one Generic or BlueSynthBuilder instrument.',
      );
    // Stock generation must expand authored widgets and rename local UDOs
    // before buildPerformedOrchestra compares the complete fixed orchestra.
  }
  return added;
}

interface OwnerChoice {
  readonly frame: number;
  readonly owner: string | null;
}

function latestAt<T extends { readonly frame: number }>(
  choices: readonly T[] | undefined,
  frame: number,
): T | undefined {
  if (!choices) return undefined;
  for (let index = choices.length - 1; index >= 0; index--) {
    const choice = choices[index]!;
    if (choice.frame <= frame) return choice;
  }
  return undefined;
}

function validateTarget(target: number): void {
  if (!Number.isSafeInteger(target) || target < 1 || target > 32_767)
    throw new Error('A performed Orchestra edit requires a valid numeric target.');
}

export function preparePerformedOrchestraTargets(
  actions: readonly ReferenceAction[],
  initialTrackTargets: ReadonlyMap<string, string | number>,
  reservations: readonly PerformedOrchestraReservation[],
) {
  if (actions.length > 1024) throw new Error('The performed Orchestra exceeds its edit limit.');
  const dormant = new Set(reservations.map(({ publicId }) => publicId));
  const owners = new Map<number, OwnerChoice[]>();
  const tracks = new Map<string, Array<{ frame: number; target: number | null }>>();
  for (const [trackId, target] of initialTrackTargets) {
    tracks.set(trackId, [{ frame: -1, target: Number(target) }]);
  }
  const pendingOwner = (target: number) => String(target);
  const ownerAt = (target: number, frame: number, includePending = false) => {
    const choice = latestAt(owners.get(target), frame);
    if (choice) return choice.owner;
    return dormant.has(target) && !includePending ? null : pendingOwner(target);
  };
  const append = (target: number, frame: number, owner: string | null) => {
    if (!owners.has(target)) owners.set(target, []);
    owners.get(target)!.push({ frame, owner });
  };
  for (const action of actions) {
    const { frame, publicId, operation, previousPublicId, ownerKey, trackId } = action;
    validateTarget(publicId);
    if (operation === undefined) continue;
    if (!ownerKey || !/^[1-9]\d*$/.test(ownerKey)) {
      throw new Error('A structural Orchestra edit lacks a logical owner.');
    }
    if (trackId) {
      const choices = tracks.get(trackId) ?? [];
      choices.push({ frame, target: operation === 'withdraw' ? null : publicId });
      tracks.set(trackId, choices);
    }
    const previous = operation === 'renumber' ? previousPublicId : publicId;
    if (previous === undefined) throw new Error('A renumber has no original Orchestra target.');
    validateTarget(previous);
    const before = ownerAt(previous, frame);
    if (operation !== 'install') {
      if (before !== ownerKey)
        throw new Error('A performed Orchestra edit identified a stale owner.');
      append(previous, frame, null);
    }
    if (operation !== 'withdraw') {
      const occupant = ownerAt(publicId, frame);
      if (occupant !== null && occupant !== ownerKey)
        throw new Error('A performed Orchestra edit would displace another owner.');
      append(publicId, frame, ownerKey);
    }
  }
  return (
    target: number,
    trackId: string | null,
    trackTarget: RuntimeTrackTarget | undefined,
    bindingFrame: number,
    onFrame: number,
  ): number | null => {
    if (trackId && trackTarget?.assignable) {
      const overlay = latestAt(tracks.get(trackId), onFrame)?.target;
      if (overlay !== undefined && overlay !== null) {
        return Number(replaceTrackInstrumentP1(trackTarget.originalP1, overlay));
      }
      if (tracks.has(trackId)) target = Number(trackTarget.originalP1);
    }
    const label = Math.trunc(target);
    const accepted = ownerAt(label, onFrame);
    return accepted !== null && accepted === ownerAt(label, bindingFrame, true) ? target : null;
  };
}

function findDefinition(stock: string, target: number) {
  const template = new RegExp(
    `^([ \\t]*instr[ \\t]+${target}[ \\t]*;[^\\n]*\\n)([\\s\\S]*?)(^[ \\t]*endin[ \\t]*$)`,
    'gm',
  );
  const [match, duplicate] = [...stock.matchAll(template)];
  if (!match || duplicate)
    throw new Error('The applied Orchestra edit has no unique stock definition.');
  const [definition, header, body, end] = match;
  return { definition, header: header!, body: body!, end: end!, index: match.index };
}

interface VersionChoice {
  readonly frame: number;
  readonly version: number;
}

interface TargetProgram {
  readonly bodies: string[];
  readonly choices: VersionChoice[];
  readonly versionsByAuthoring: Map<string, number>;
}

export function buildPerformedOrchestra(
  stockCsd: string,
  originalOrchestra: string,
  actions: readonly ReferenceAction[],
  notes: readonly {
    readonly target: number;
    readonly onFrame: number;
    readonly ordinal?: number;
  }[],
  compileStock: (publicId: number, body: string) => string,
): string {
  if (!actions.length) return stockCsd;
  if (actions.length > 1024) throw new Error('The performed Orchestra exceeds its edit limit.');
  const programs = new Map<number, TargetProgram>();
  for (const action of actions) {
    const { publicId, body, frame } = action;
    if (action.operation === 'withdraw') continue;
    validateTarget(publicId);
    const input = findDefinition(originalOrchestra, publicId);
    let program = programs.get(publicId);
    if (!program) {
      program = {
        bodies: [input.body],
        choices: [],
        versionsByAuthoring: new Map(),
      };
      programs.set(publicId, program);
    }
    let version = program.versionsByAuthoring.get(body);
    if (version === undefined) {
      const edited = compileStock(publicId, body);
      const output = findDefinition(edited, publicId);
      if (
        originalOrchestra.replace(input.definition, () => input.header + input.end) !==
        edited.replace(output.definition, () => output.header + output.end)
      ) {
        throw new Error('The applied Orchestra edit also changed the fixed stock orchestra.');
      }
      version = output.body === input.body ? 0 : program.bodies.length;
      if (version) program.bodies.push(output.body);
      program.versionsByAuthoring.set(body, version);
    }
    program.choices.push({ frame, version });
  }

  for (const [target, program] of programs) {
    const ordinalsByVersion = new Map<number, number[]>();
    for (const note of notes) {
      if (Math.trunc(note.target) !== target) continue;
      let index = program.choices.length - 1;
      while (index >= 0 && program.choices[index]!.frame > note.onFrame) index--;
      const version = program.choices[index]?.version ?? 0;
      if (!version) continue;
      if (note.ordinal === undefined)
        throw new Error('A performed Orchestra onset lacks a stock activation order.');
      const rows = ordinalsByVersion.get(version) ?? [];
      rows.push(note.ordinal);
      ordinalsByVersion.set(version, rows);
    }
    if (!ordinalsByVersion.size) continue;
    const original = findDefinition(stockCsd, target);
    const counter = `giBlueReferenceOrchestraCount${target}`;
    const versionVar = 'iBlueReferenceDefinition';
    const ordinalVar = 'iBlueReferenceOrchestraOrdinal';
    const lines = [
      `${counter} init 0`,
      original.header.trimEnd(),
      `${ordinalVar} init ${counter}`,
      `${counter} = ${counter} + 1`,
      `${versionVar} init 0`,
    ];
    // Stock Score still owns p1, the activation list, and note end scheduling.
    // Select once at init using the onset's ordinal, including the warm prefix.
    for (const [version, ordinals] of ordinalsByVersion) {
      for (const ordinal of ordinals) {
        lines.push(`if ${ordinalVar} == ${ordinal} then`, `${versionVar} = ${version}`, 'endif');
      }
    }
    let prior = false;
    for (const version of ordinalsByVersion.keys()) {
      lines.push(
        `${prior ? 'elseif' : 'if'} ${versionVar} == ${version} then`,
        program.bodies[version]!.trimEnd(),
      );
      prior = true;
    }
    lines.push('else', original.body.trimEnd(), 'endif', original.end);
    stockCsd =
      stockCsd.slice(0, original.index) +
      lines.join('\n') +
      stockCsd.slice(original.index + original.definition.length);
  }
  return stockCsd;
}
