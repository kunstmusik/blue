import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import type { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { readLiveOrchestraBody } from './live-orchestra-plan';

/** A confirmed ordinary instrument body selected for new attacks at a performed boundary. */
export interface PerformedOrchestraAction {
  /** This control changes which authored instrument body future onsets hear. */
  readonly kind: 'orchestra';
  /** Public numeric arrangement label to revise. */
  readonly publicId: number;
  /** Exact accepted authored body, with Blue routing syntax. */
  readonly body: string;
}

type ReferenceAction = PerformedOrchestraAction & { readonly frame: number };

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
  data: BlueData,
  originalOrchestra: string,
  actions: readonly ReferenceAction[],
  notes: readonly {
    readonly target: number;
    readonly onFrame: number;
    readonly ordinal?: number;
  }[],
  compileStock: (project: BlueData) => string,
): string {
  if (!actions.length) return stockCsd;
  if (actions.length > 1024) throw new Error('The performed Orchestra exceeds its edit limit.');
  const programs = new Map<number, TargetProgram>();
  for (const action of actions) {
    const { publicId, body, frame } = action;
    if (!Number.isSafeInteger(publicId) || publicId < 1 || publicId > 32_767) {
      throw new Error('A performed Orchestra edit requires an original numeric arrangement label.');
    }
    const assignments = data
      .getArrangement()
      .getArrangement()
      .filter((entry) => entry.arrangementId === String(publicId));
    const authored = assignments[0]?.instr;
    if (
      assignments.length !== 1 ||
      !assignments[0]?.enabled ||
      !(authored instanceof GenericInstrument || authored instanceof BlueSynthBuilder)
    ) {
      throw new Error(
        'A performed Orchestra edit requires one enabled Generic or BlueSynthBuilder instrument.',
      );
    }
    const input = findDefinition(originalOrchestra, publicId);
    let program = programs.get(publicId);
    if (!program) {
      const initial = readLiveOrchestraBody(authored);
      program = {
        bodies: [input.body],
        choices: [],
        versionsByAuthoring: new Map([[initial.body, 0]]),
      };
      programs.set(publicId, program);
    }
    let version = program.versionsByAuthoring.get(body);
    if (version === undefined) {
      const revision = data.deepCopy('history');
      const instrument = revision.getArrangement().getInstrumentById(String(publicId));
      if (instrument instanceof BlueSynthBuilder) instrument.setInstrumentText(body);
      else if (instrument instanceof GenericInstrument) instrument.setText(body);
      else throw new Error('The performed Orchestra source changed type.');
      readLiveOrchestraBody(instrument);
      const edited = compileStock(revision);
      const output = findDefinition(edited, publicId);
      if (
        originalOrchestra.replace(input.definition, input.header + input.end) !==
        edited.replace(output.definition, output.header + output.end)
      ) {
        throw new Error('The applied Orchestra edit also changed the fixed stock orchestra.');
      }
      version = program.bodies.length;
      program.bodies.push(output.body);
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
