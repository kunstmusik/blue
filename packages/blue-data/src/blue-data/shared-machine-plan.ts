import { machineTableRegistry, type SharedMachineTableBank } from './shared-machine-table-bank';
import type { AutomationCurve, Parameter } from '../automation/parameter';
import type { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import type { SoundOccurrence } from '../sound-objects/note';
import type { TimeContext } from '../time/time-context';
import { qualifyFixedCode } from './live-orchestra-fixed-bsb';
import { readMachineStatements } from './shared-machine-tables';

/** Numeric control address and schema expected by an immutable private definition. */
export interface SharedMachineParameter {
  /** Canonical widget-backed parameter identity. */
  readonly id: string;
  /** Zero-based position in the definition's per-occurrence control storage. */
  readonly slot: number;
  /** Name used by the expanded instrument body to read the stored value. */
  readonly variable: string;
  /** Smallest allowed value. */
  readonly minimum: number;
  /** Largest allowed value. */
  readonly maximum: number;
  /** Exact authored value step, with a negative value indicating continuous values. */
  readonly resolution: string;
}

/** Immutable private code and the fixed shared resources it expects. */
export interface SharedMachineDefinition {
  /** Exact structural identity of the expanded body, schema and route. */
  readonly key: string;
  /** Compiled widget substitutions and control variables, awaiting native route and slot binding. */
  readonly body: string;
  /** Original Track destination, or null for an unscoped instrument. */
  readonly trackId: string | null;
  /** Controls consumed by the expanded body in slot order. */
  readonly parameterSchema: readonly SharedMachineParameter[];
  /** Dependency signature of the fixed orchestra required by the body. */
  readonly dependencySignature: string;
}

/** One control's initial value and complete occurrence-local automation. */
export interface SharedMachineControl {
  /** Parameter ID in the matching immutable definition. */
  readonly parameterId: string;
  /** Value at local phase zero, or the fixed value for a disabled curve. */
  readonly value: number;
  /** Interpolation authored for this control. */
  readonly curve: AutomationCurve;
  /** Ordered local phase samples from zero to one. */
  readonly points: readonly {
    /** Normalized position in the complete local envelope, from zero to one. */
    readonly phase: number;
    /** Finite control value at this local position. */
    readonly value: number;
  }[];
}

/** A single private playback envelope shared by its surviving self-directed notes. */
export interface SharedMachineOccurrence {
  /** Stable evaluation-local placement and repetition identity. */
  readonly id: string;
  /** Canonical Machine identity, shared across linked placements of the same source. */
  readonly ownerId: string;
  /** Original Track destination, or null for an unscoped instrument. */
  readonly trackId: string | null;
  /** Definition that each attack must pin through release. */
  readonly definitionKey: string;
  /** Full envelope start in project beats, before playback clipping. */
  readonly originBeat: number;
  /** Full envelope duration in project beats, before playback clipping. */
  readonly spanBeats: number;
  /** Full envelope start in project-clock seconds, before playback clipping. */
  readonly originSeconds: number;
  /** Full envelope duration in project-clock seconds. */
  readonly spanSeconds: number;
  /** Initial values and independent automation for this occurrence. */
  readonly controls: readonly SharedMachineControl[];
}

/** Complete serializable private resource plan of a detached Score or performance batch. */
export interface SharedMachinePlan {
  /** Expanded definitions deduplicated by code, schema, route and startup dependencies. */
  readonly definitions: readonly SharedMachineDefinition[];
  /** Independent clocks and control values for occurrences referenced by the final events. */
  readonly occurrences: readonly SharedMachineOccurrence[];
}

/** Fixed orchestra against which a private Machine candidate is qualified. */
export interface SharedMachineStartup {
  /** Complete table inventory already resident in this session. */
  readonly machineTables?: readonly SharedMachineTableBank[];
  /** Installed Csound document used to validate fixed dependencies. */
  readonly csdText: string;
  /** Structural identity of the fixed orchestra and startup resources. */
  readonly dependencySignature: string;
}

/**
 * Expands and qualifies an editable private instrument against the installed startup.
 * Controls retain their stable IDs and local phase. No runtime code is executed.
 * @param model - Machine instrument template, read through a detached copy.
 * @param trackId - Stable Track destination, or null for an unscoped voice.
 * @param startup - Fixed orchestra providing shared dependencies.
 * @param ownerId - Canonical Machine identity for binding installed startup tables.
 * @param machineName - Display name of the owning Machine for diagnostics.
 * @throws If the definition or its controls cannot be safely staged.
 */
export function prepareSharedMachineInstrument(
  model: BlueSynthBuilder,
  trackId: string | null,
  startup: SharedMachineStartup,
  ownerId = '',
  machineName = model.getName(),
): {
  /** Qualified immutable body and its fixed startup requirements. */
  definition: SharedMachineDefinition;
  /** Ordered initial values and curves for the instrument's controls. */
  controls: readonly SharedMachineControl[];
} {
  const { definition, controls } = preparePrivateInstrument(
    model,
    model,
    trackId,
    startupDependencyCheck(startup.csdText),
    machineTableRegistry(startup.machineTables ?? []),
    ownerId,
    machineName,
  );
  return { definition: bindDefinition(definition, startup.dependencySignature), controls };
}

export function createSharedMachinePlanBuilder(
  clock: Pick<TimeContext, 'beatsToSeconds'>,
  startup: SharedMachineStartup,
  acceptedInstruments?: ReadonlyMap<string, BlueSynthBuilder>,
  tables = machineTableRegistry(startup.machineTables ?? []),
) {
  const hasDependency = startupDependencyCheck(startup.csdText);
  const definitions = new Map<string, PreparedDefinition>();
  const occurrences = new Map<string, SharedMachineOccurrence>();
  const groupById = new Map<string, object>();
  const instrumentCache = new Map<
    string,
    Map<
      string | null,
      {
        definition: PreparedDefinition;
        controls: readonly SharedMachineControl[];
      }
    >
  >();

  function capture(
    info: { id: string; ownerId: string; trackId: string | null },
    occurrence: SoundOccurrence,
    machineName?: string,
  ): void {
    const existing = occurrences.get(info.id);
    if (existing) {
      if (
        !occurrence.groupId ||
        groupById.get(info.id) !== occurrence.groupId ||
        existing.ownerId !== info.ownerId ||
        existing.trackId !== info.trackId
      )
        throw new Error('Shared Machine event has an ambiguous private occurrence.');
      return;
    }
    const originBeat = occurrence.envelopeStart;
    const spanBeats = occurrence.envelopeDuration;
    const originSeconds = clock.beatsToSeconds(originBeat);
    const spanSeconds = clock.beatsToSeconds(originBeat + spanBeats) - originSeconds;
    if (
      !Number.isFinite(originBeat) ||
      !Number.isFinite(spanBeats) ||
      spanBeats <= 0 ||
      !Number.isFinite(originSeconds) ||
      !Number.isFinite(spanSeconds) ||
      spanSeconds <= 0 ||
      (occurrence.trackId ?? null) !== info.trackId
    )
      throw new Error(
        'Shared Machine requires a finite positive envelope and its original Track route.',
      );

    const authored = occurrence.instrument;
    const accepted = acceptedInstruments?.get(info.ownerId) ?? authored;
    let byRoute = instrumentCache.get(info.ownerId);
    if (!byRoute) {
      byRoute = new Map();
      instrumentCache.set(info.ownerId, byRoute);
    }
    let prepared = byRoute.get(info.trackId);
    if (!prepared) {
      prepared = preparePrivateInstrument(
        accepted,
        authored,
        info.trackId,
        hasDependency,
        tables,
        info.ownerId,
        machineName ?? occurrence.machine?.getName() ?? accepted.getName(),
      );
      byRoute.set(info.trackId, prepared);
    }
    const { definition, controls } = prepared;
    definitions.set(definition.identity, definition);
    if (occurrence.groupId) groupById.set(info.id, occurrence.groupId);
    occurrences.set(info.id, {
      ...info,
      definitionKey: definition.identity,
      originBeat,
      spanBeats,
      originSeconds,
      spanSeconds,
      controls,
    });
  }

  return {
    capture,
    finish(dependencySignature = startup.dependencySignature): SharedMachinePlan {
      const bound = new Map(
        [...definitions].map(([identity, definition]) => [
          identity,
          bindDefinition(definition, dependencySignature),
        ]),
      );
      return {
        definitions: [...bound.values()],
        occurrences: [...occurrences.values()].map((occurrence) => ({
          ...occurrence,
          definitionKey: bound.get(occurrence.definitionKey)!.key,
        })),
      };
    },
  };
}

type PreparedDefinition = Omit<SharedMachineDefinition, 'key' | 'dependencySignature'> & {
  identity: string;
};

function bindDefinition(
  { identity, ...definition }: PreparedDefinition,
  dependencySignature: string,
): SharedMachineDefinition {
  return {
    ...definition,
    dependencySignature,
    key: JSON.stringify([dependencySignature, identity]),
  };
}

function readStartupSection(csdText: string, tag: 'CsInstruments' | 'CsScore'): string[] {
  const opening = `<${tag}>`;
  const start = csdText.indexOf(opening);
  const end = csdText.lastIndexOf(`</${tag}>`);
  if (start === -1 || end < start) return [];
  const statements = readMachineStatements(csdText.slice(start + opening.length, end));
  let inInstrument = false;
  return statements
    .map((statement) => {
      if (/^instr\b/i.test(statement)) inInstrument = true;
      if (!inInstrument) return statement;
      if (/^endin\b/i.test(statement)) inInstrument = false;
      // Reserve the position so matches cannot span an intervening instrument.
      return '\0';
    })
    .filter(Boolean);
}

function startupDependencyCheck(csdText: string) {
  const sections = new Map<'CsInstruments' | 'CsScore', readonly string[]>();
  return (section: 'CsInstruments' | 'CsScore', source: string | null) => {
    if (!source?.trim()) return true;
    const statements = readMachineStatements(source).filter(Boolean);
    if (!statements.length) return true;
    let installed = sections.get(section);
    if (!installed) {
      installed = readStartupSection(csdText, section);
      sections.set(section, installed);
    }
    return installed.some(
      (statement, index, all) =>
        statement === statements[0] &&
        statements.every((line, offset) => all[index + offset] === line),
    );
  };
}

function preparePrivateInstrument(
  model: BlueSynthBuilder,
  liveControls: BlueSynthBuilder,
  trackId: string | null,
  hasDependency: ReturnType<typeof startupDependencyCheck>,
  tables: ReturnType<typeof machineTableRegistry>,
  ownerId: string,
  name: string,
) {
  const instrument = model.deepCopy('history');
  if (instrument.generateAlwaysOnInstrument()?.trim())
    throw new Error('Shared Machine private instruments cannot stage always-on initialization.');
  // Expand startup placeholders as fixed widget values, before assigning
  // the control variables that are only available inside the private voice.
  for (const parameter of instrument.getParameters()) parameter.setCompilationVarName('');
  const globals = instrument.generateGlobalOrc()?.trim() ?? '';
  const udo = instrument.getOpcodeListText();
  const score = instrument.generateGlobalSco();
  const needsTableCompilation =
    readMachineStatements(globals).some((statement) => /^[^\s]+[ \t]+ftgen\b/i.test(statement)) ||
    !hasDependency('CsInstruments', globals);
  if (!hasDependency('CsInstruments', udo) || !hasDependency('CsScore', score)) {
    throw new Error('Shared Machine private dependencies require a compatible startup orchestra.');
  }
  if (instrument.getStringChannels().length)
    throw new Error('Shared Machine private string channels require a compatible runtime binding.');

  const parameters = instrument.getParameters();
  const identities = new Set<string>();
  const parameterSchema = parameters.map((parameter, slot): SharedMachineParameter => {
    const id = parameter.getUniqueId();
    const minimum = parameter.getMinimum();
    const maximum = parameter.getMaximum();
    if (
      !id.trim() ||
      identities.has(id) ||
      !Number.isFinite(minimum) ||
      !Number.isFinite(maximum) ||
      maximum < minimum
    )
      throw new Error(
        'Shared Machine requires a valid distinct identity and range for each control.',
      );
    identities.add(id);
    const variable = `gk_blueMachineControl${slot}`;
    parameter.setCompilationVarName(variable);
    return { id, slot, variable, minimum, maximum, resolution: parameter.getResolutionText() };
  });
  const current: ReadonlyMap<string, Parameter> =
    model === liveControls
      ? new Map()
      : new Map(
          liveControls.getParameters().map((parameter) => [parameter.getUniqueId(), parameter]),
        );
  const controls = parameters.map((accepted): SharedMachineControl => {
    const live = current.get(accepted.getUniqueId());
    const parameter =
      live &&
      live.getMinimum() === accepted.getMinimum() &&
      live.getMaximum() === accepted.getMaximum() &&
      live.getResolutionText() === accepted.getResolutionText()
        ? live
        : accepted;
    const points = parameter.isAutomationEnabled()
      ? parameter.getPoints().map(({ time, value }) => ({ phase: time, value }))
      : [];
    const value = parameter.getValue(0);
    if (
      !Number.isFinite(value) ||
      points.some(
        (point, index) =>
          !Number.isFinite(point.value) ||
          !Number.isFinite(point.phase) ||
          point.phase < 0 ||
          point.phase > 1 ||
          (index > 0 && point.phase < points[index - 1]!.phase),
      )
    )
      throw new Error('Shared Machine controls require finite ordered local automation.');
    return { parameterId: parameter.getUniqueId(), value, curve: parameter.getCurve(), points };
  });
  const source = instrument.generateInstrument(parameters);
  const { body, startup: declarations } = tables.bind(
    ownerId,
    name,
    needsTableCompilation ? globals : '',
    source,
    model,
  );
  qualifyFixedCode(body, 'generic');
  const identity = JSON.stringify([trackId, body, parameterSchema, declarations]);
  return { definition: { identity, body, trackId, parameterSchema }, controls };
}
