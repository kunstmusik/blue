import { GenericInstrument } from '../instruments/generic-instrument';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import type { Instrument } from '../instruments/instrument';
import type { InstrumentAssignment } from '../instruments/instrument-assignment';
import type { CompileData } from '../compile-data';
import { MAX_RUNTIME_SCORE_PFIELDS } from '../score/runtime-score-provenance';
import {
  directOutputs,
  externalOperations,
  externalPrefixes,
} from './live-orchestra-scope.generated';
import { isStartupFunctionTable } from '../score/startup-function-table';
import { BSBCompilationUnit } from '../instruments/blue-synth-builder/bsb-compilation-unit';
import {
  expandLiveOrchestraWidgets,
  hasMatchingLiveOrchestraContributions,
  type LiveOrchestraSourceBindings,
} from './live-orchestra-source-bindings';
import { parseBlueMixerOut, parseOutputArguments } from './blue-mixer-out';
import { replaceOpcodeNames, stripSingleLineComments } from '../utilities/text';
import { checkVoiceOutputs, qualifyFixedCode, useMusicalClock } from './live-orchestra-fixed-bsb';

/** Requests an optional ordered startup layout for a stock shared scheduler. */
export interface LiveOrchestraCompileOptions {
  /** Optional detached document identity for each authored arrangement row, keyed by public ID. */
  readonly ownerByAssignmentId?: ReadonlyMap<string, string>;
  /** Reserve up to four dormant public addresses at startup, or reproduce the supplied startup reservations. */
  readonly coldSources?: true | readonly number[];
  /** Reserve up to four existing instrument-free Tracks, or reproduce their supplied startup addresses. */
  readonly coldTrackSources?: true | ReadonlyMap<string, number>;
  /** Original Track inventory for preserving dormant reservations through removal and Undo. */
  readonly startupTrackIds?: readonly string[];
  /** Cold addresses that have been accepted by the running engine and may receive future notes. */
  readonly acceptedColdPublicIds?: ReadonlySet<number>;
  /** Confirmed embedded Track targets, keyed by the owning Track's durable ID. */
  readonly acceptedTrackTargets?: ReadonlyMap<string, number>;
}

/** An authored assignment or an embedded Track owning an editable definition. */
export type LiveOrchestraOwner =
  | Readonly<{
      /** An instrument assigned to a public arrangement label. */
      kind: 'arrangement';
      /** Detached document identity or the public label when no identity was supplied. */
      key: string;
    }>
  | Readonly<{
      /** A project Track carrying its own instrument. */
      kind: 'track';
      /** Stable ID of the Track in the authored Score. */
      trackId: string;
    }>;

/** Ordered project bus variables, or null when the instrument writes directly to the device output. */
export type LiveOrchestraRoute = readonly string[] | null;

/** One immutable, compiled source description and its ordered startup and revision addresses. */
export interface LiveOrchestraDefinition {
  /** Authored numeric instrument label. Events and exposed p1 values keep this label. */
  readonly publicId: number;
  /** Owner identity in the detached project snapshot. */
  readonly owner: LiveOrchestraOwner;
  /** Editor whose source field supplies the body for this startup. */
  readonly sourceKind: 'generic' | 'blueSynthBuilder';
  /** Exact authored source text. */
  readonly body: string;
  /** Validated local DSP with the route expanded for compilation. */
  readonly compiledBody: string;
  /** Exact startup declarations, opcode aliases, and widget substitutions used by this owner. */
  readonly bindings?: LiveOrchestraSourceBindings;
  /** Resolved output route for this startup. */
  readonly route: LiveOrchestraRoute;
  /** Set on a reserved address whose synthesized startup body is silent. */
  readonly dormant?: true;
  /** Numeric Csound address of the initial definition. */
  readonly startupAddress: number;
  /** First inclusive private Csound address for a replacement. */
  readonly firstPrivateAddress: number;
  /** Last inclusive private Csound address for a replacement. */
  readonly lastPrivateAddress: number;
}

/** Immutable session-local definitions and fixed program captured from a qualifying startup. */
export interface LiveOrchestraPlan {
  /** Qualified owners in ascending authored numeric address order. */
  readonly definitions: readonly LiveOrchestraDefinition[];
  /** Why each scheduled, non-replaceable source must keep its startup body, by public ID. */
  readonly fixedSourceReasons?: Readonly<Record<number, string>>;
  /** Assigned numeric labels occupied by disabled rows in the project. */
  readonly inactivePublicIds: readonly number[];
  /** Numeric Csound address assigned to BlueMixer when mixing is enabled. */
  readonly mixerAddress?: number;
  /** Fixed helper addresses started once by the shared host on the first musical block. */
  readonly alwaysOnAddresses: readonly number[];
  /** Authored numeric addresses retained for fixed source instruments. */
  readonly pinnedInstrumentAddresses: readonly number[];
  /** Generated opcode definitions whose fixed BSB dependency scope was checked. */
  readonly fixedOpcodeNames: readonly string[];
  /** Exact startup signature with only the described editable bodies replaced by binding markers. */
  readonly fixedProgram: string;
}

function refusal(reason: string): never {
  throw new Error('Live Orchestra cannot apply ' + reason + '.');
}

// Csound owns DSP syntax and type checking. Check only the boundaries of a
// private voice. Its clock, event lifetime and outputs belong to the host.
// These are compatibility checks for trusted project code, not a sandbox.
const deviceOutputs = new Set(directOutputs.split(' '));
const outsideVoice = new Set(externalOperations.split(' '));
const outsidePrefixes = externalPrefixes.split(' ');
const reservedGlobal = /^g[aikSfwbBt]_?blue/i;
const widgetGlobal = /^(?:gk_blue_auto|gS_blue_str)\d+$/;
function checkVoiceScope(source: string): void {
  for (const line of source.split('\n')) {
    if (/[^\w \t+*/%<>=&|!~^?:(),.[\]-]|\/\*|\*\//.test(line))
      refusal('preprocessing, strings or block comments in a private voice');
    let forSeparator = /^for\b/.test(line);
    for (const token of line.match(/0dbfs\b|[a-zA-Z_]\w*/g) ?? []) {
      const name = token.toLowerCase();
      if (
        outsideVoice.has(name) ||
        outsidePrefixes.some((prefix) => name.startsWith(prefix)) ||
        (token === 'in' && !forSeparator) ||
        /^[aikbsfw]?blue/i.test(token) ||
        (reservedGlobal.test(token) && !widgetGlobal.test(token))
      )
        refusal('a private voice using ' + token);
      if (token === 'in') forSeparator = false;
      if (
        /^p\d+$/.test(token) &&
        (+token.slice(1) < 1 || +token.slice(1) > MAX_RUNTIME_SCORE_PFIELDS)
      )
        refusal('an unsupported p-field ' + token);
    }
  }
}

function readLiveOrchestraBody(
  instrument: Instrument,
  direct = false,
  bindings?: LiveOrchestraSourceBindings,
): {
  body: string;
  lines: string[];
  output: string[];
} {
  if (!(instrument instanceof GenericInstrument || instrument instanceof BlueSynthBuilder))
    refusal('a script-generated or preset-based instrument');
  if (!hasMatchingLiveOrchestraContributions(instrument, bindings))
    refusal('changed instrument global code, startup tables or UDO definitions');
  const startupScore = instrument.getGlobalSco();
  const score = bindings?.widgets
    ? new BSBCompilationUnit(bindings.widgets.replacements).replaceBSBValues(startupScore)
    : startupScore;
  if (
    score
      .split(/\r?\n/)
      .map((line) => line.split(';', 1)[0]!.trim())
      .some((statement) => statement && !isStartupFunctionTable(statement))
  ) {
    refusal('an instrument with non-table Global Score statements');
  }
  const body =
    instrument instanceof BlueSynthBuilder ? instrument.getInstrumentText() : instrument.getText();
  let expanded = body;
  if (instrument instanceof BlueSynthBuilder) {
    if (instrument.getAlwaysOnInstrumentText().trim())
      refusal('a BlueSynthBuilder with always-on code');
    expanded =
      expandLiveOrchestraWidgets(instrument, body, bindings?.widgets) ??
      refusal('changed BlueSynthBuilder widget substitutions');
  }
  if (bindings?.opcodeRenames.length)
    expanded = replaceOpcodeNames(new Map(bindings.opcodeRenames), expanded);
  const lines = expanded
    .split(/\r?\n/)
    .map(stripSingleLineComments)
    .map((line) => line.trim())
    .filter(Boolean);
  if (lines.some((line) => /[^\t\x20-\x7E]/.test(line))) refusal('a non-ASCII statement');
  const last = lines.at(-1) ?? '';
  let output: string[] = [];
  if (/^blueMixerOut\b/.test(last)) {
    lines.pop();
    output = parseBlueMixerOut(last).args;
    if (output.some((arg) => !arg.trim())) refusal('an invalid blueMixerOut output list');
  }
  if (!direct && !output.length) refusal('a source without a final blueMixerOut');
  checkVoiceOutputs(lines);
  // Only a device-bound instrument may use stock output statements. Check
  // their arguments like any other DSP, preserving the authored statements.
  let hasDeviceOutput = false;
  for (const line of lines) {
    const opcode = direct ? /^(\w+)(?=[ \t(])/.exec(line)?.[1] : undefined;
    if (opcode && deviceOutputs.has(opcode)) {
      const argumentsText = line.slice(opcode.length);
      const { args } = parseOutputArguments(argumentsText);
      // Csound reports an unpaired outch selector only during performance.
      if (opcode === 'outch' && args.length % 2 !== 0)
        refusal('outch without a signal for each output channel');
      if (args.some((arg) => !arg.trim())) refusal('an invalid device output list');
      hasDeviceOutput = true;
      checkVoiceScope(argumentsText);
    } else {
      checkVoiceScope(line);
    }
  }
  if (!output.length && !hasDeviceOutput) refusal('a source without device output or blueMixerOut');
  checkVoiceScope(output.join('\n'));
  return { body, lines, output };
}

function expandVoice(
  leaf: ReturnType<typeof readLiveOrchestraBody>,
  route: LiveOrchestraRoute,
): string {
  // Match Arrangement's stock expansion. Mixer writes stop at the last
  // available bus, while Csound handles the complete direct output list.
  const args = leaf.output.map((arg) => arg.trim());
  const output = route
    ? args.slice(0, route.length).map((arg, index) => `${route[index]} += ${arg}`)
    : args.length
      ? [`outc ${args.join(', ')}`]
      : [];
  return [...leaf.lines, ...output].join('\n');
}

/**
 * Validates one proposed body against the startup definition's unchanged route and returns its expanded Csound body.
 * @param plan - Qualified, immutable startup projection.
 * @param publicId - Integral public label of the existing scheduled source.
 * @param instrument - Detached authored candidate with any resource dependencies still attached.
 * @throws When the owner is unqualified or the authored candidate falls outside the private voice and routing boundaries.
 */
export function prepareLiveOrchestraCandidate(
  plan: LiveOrchestraPlan,
  publicId: number,
  instrument: Instrument,
): string {
  const current = plan.definitions.find((definition) => definition.publicId === publicId);
  if (!current) refusal('an unqualified source address');
  if ((current.sourceKind === 'blueSynthBuilder') !== instrument instanceof BlueSynthBuilder)
    refusal('a change of instrument type');
  return expandVoice(
    readLiveOrchestraBody(instrument, current.route === null, current.bindings),
    current.route,
  );
}

function normalizeExpandedBody(text: string): string {
  return text
    .split(/\r?\n/)
    .map((line) => stripSingleLineComments(line).trim())
    .map((line) => line.replace(/[ \t]+/g, ' ').replace(/ ?([=,]) ?/g, '$1'))
    .filter(Boolean)
    .join('\n');
}

function checkedExpandedBody(
  instrument: Instrument,
  expanded: string,
  route: LiveOrchestraRoute,
  bindings: LiveOrchestraSourceBindings | undefined,
): { body: string; compiledBody: string } {
  const leaf = readLiveOrchestraBody(instrument, route === null, bindings);
  const compiledBody = expandVoice(leaf, route);
  // The ordinary renderer preserves authored spacing around route arguments.
  // Remove that formatting only when checking the independently expanded body.
  if (normalizeExpandedBody(expanded) !== normalizeExpandedBody(compiledBody)) {
    refusal('an unexpected source expansion');
  }
  return { body: leaf.body, compiledBody };
}

export interface CompiledOrchestraBody {
  readonly assignment: InstrumentAssignment;
  readonly expanded: string;
  readonly generatedMixerWrites?: ReadonlySet<number>;
  readonly bindings?: LiveOrchestraSourceBindings;
  readonly route: LiveOrchestraRoute;
  readonly text: string;
}

export const capturedLiveOrchestraBodies = new WeakMap<CompileData, CompiledOrchestraBody[]>();
export const reservedLiveOrchestraSources = new WeakMap<CompileData, ReadonlySet<number>>();

export const SHARED_ORCHESTRA_VOICE =
  'iBlueSharedTarget = p1\niBlueSharedClock = p2\niBlueSharedDuration = p3\n' +
  'p1, p2, p3 blueOrchestraVoice iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n';
export const SHARED_ORCHESTRA_TIME =
  'p1, p2, p3 blueOrchestraTime iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n';

const MAX_CSOUND_ADDRESS = 32_767;
// Only pin labels that cannot travel exactly to every possible private address.
export function requiresPinnedAddress(p1: number): boolean {
  const fraction = p1 - Math.trunc(p1);
  return MAX_CSOUND_ADDRESS + fraction - MAX_CSOUND_ADDRESS !== fraction;
}

const ADDRESS_WIDTH = 64;
const PRIVATE_ADDRESSES = 15;
const NUMERIC_ADDRESS = /^[1-9]\d*$/;
const COLD_SOURCE_CAPACITY = 4;

// A dormant voice needs only one silent signal. Its route marker already
// reserves every bus in the layout for the first audible definition.
export const SILENT_ORCHESTRA_BODY = 'aZero init 0\nblueMixerOut aZero';

export function reserveLiveOrchestraSources(
  compileData: CompileData,
  authored: readonly InstrumentAssignment[],
  requested: LiveOrchestraCompileOptions['coldSources'],
  requestedTracks: LiveOrchestraCompileOptions['coldTrackSources'],
  emptyTrackIds: readonly string[],
  mixing: boolean,
): void {
  if (!requested && !requestedTracks) return;
  const arrangement = compileData.getArrangement();
  const coldIds = new Map<number, string | undefined>();
  let next =
    Math.ceil(
      Math.max(
        0,
        ...authored.map(({ arrangementId }) => Number(arrangementId) || 0),
        ...arrangement.getArrangement().map(({ arrangementId }) => Number(arrangementId) || 0),
      ),
    ) + 1;
  if (requested === true) {
    // Allow a couple of previously disabled voices to become active and keep
    // room for Add and Duplicate. Generated Track IDs already occupy their
    // ordinary addresses and must stay there.
    let stockMixerLabel = 1;
    if (mixing) {
      while (arrangement.getInstrumentById(String(stockMixerLabel))) ++stockMixerLabel;
    }
    const mixerBeforeSource =
      mixing &&
      arrangement
        .getArrangement()
        .some(({ arrangementId }) => Number(arrangementId) > stockMixerLabel);
    for (const assignment of authored) {
      const id = Number(assignment.arrangementId);
      if (
        !assignment.enabled &&
        !(mixerBeforeSource && id === stockMixerLabel) &&
        NUMERIC_ADDRESS.test(assignment.arrangementId) &&
        id <= MAX_CSOUND_ADDRESS &&
        !arrangement.getInstrumentById(String(id))
      ) {
        coldIds.set(id, undefined);
        if (coldIds.size === COLD_SOURCE_CAPACITY / 2) break;
      }
    }
    for (; next <= MAX_CSOUND_ADDRESS && coldIds.size < COLD_SOURCE_CAPACITY; ++next)
      coldIds.set(next, undefined);
  } else if (requested) {
    for (const id of requested) {
      if (!Number.isInteger(id) || id < 1 || id > MAX_CSOUND_ADDRESS || coldIds.has(id))
        refusal('an invalid cold source address');
      coldIds.set(id, undefined);
    }
    if (coldIds.size > COLD_SOURCE_CAPACITY) refusal('too many cold source addresses');
  }
  if (requestedTracks === true) {
    const candidates = new Set(emptyTrackIds.slice(0, COLD_SOURCE_CAPACITY));
    for (const trackId of candidates) {
      while (coldIds.has(next)) ++next;
      if (next > MAX_CSOUND_ADDRESS) break;
      coldIds.set(next++, trackId);
    }
  } else if (requestedTracks) {
    if (requestedTracks.size > COLD_SOURCE_CAPACITY) refusal('too many cold Track addresses');
    const empty = new Set(emptyTrackIds);
    for (const [trackId, id] of requestedTracks) {
      if (
        !empty.has(trackId) ||
        !Number.isInteger(id) ||
        id < 1 ||
        id > MAX_CSOUND_ADDRESS ||
        coldIds.has(id)
      )
        refusal('an invalid cold Track address');
      coldIds.set(id, trackId);
    }
  }
  for (const [id, trackId] of coldIds) {
    if (arrangement.getInstrumentById(String(id))) refusal('a cold source address already in use');
    // A fresh Orchestra strip is named for its instrument. Without a strip
    // whose name matches the numeric label, stock BlueMixerOut uses Master.
    // A disabled row with an existing numeric strip keeps its exact route.
    const silent = new GenericInstrument();
    silent.setName('Blue reserved Orchestra source');
    silent.setText(SILENT_ORCHESTRA_BODY);
    arrangement.addInstrumentWithId(silent, String(id));
    if (trackId !== undefined) compileData.addInstrSourceId(silent, trackId);
  }
  if (coldIds.size) reservedLiveOrchestraSources.set(compileData, new Set(coldIds.keys()));
}

function publicAddress(assignment: InstrumentAssignment): number {
  const { arrangementId } = assignment;
  const address = Number(arrangementId);
  if (!NUMERIC_ADDRESS.test(arrangementId) || address > MAX_CSOUND_ADDRESS) {
    refusal('a named or unsupported instrument address');
  }
  return address;
}

export function prepareLiveOrchestraLayout({
  precisionSensitiveTargets,
  authored,
  compiled,
  automationTargets,
  trackInstrumentIds,
  sourceId,
  alwaysOnTargets,
  mixer,
  coldSources,
  options,
}: {
  precisionSensitiveTargets: ReadonlySet<number>;
  authored: readonly InstrumentAssignment[];
  compiled: readonly CompiledOrchestraBody[];
  automationTargets: ReadonlySet<number>;
  trackInstrumentIds: ReadonlyMap<string, string | number>;
  sourceId: (instrument: Instrument) => string | undefined;
  alwaysOnTargets: ReadonlySet<number>;
  mixer: boolean;
  coldSources?: ReadonlySet<number>;
  options: LiveOrchestraCompileOptions;
}): {
  body: string;
  fixedBody: string;
  markers: string;
  helpers: ReadonlyMap<number, number>;
  lastAddressById: ReadonlyMap<number, number>;
  plan: Omit<LiveOrchestraPlan, 'fixedProgram' | 'fixedOpcodeNames'>;
} {
  const authoredIds = new Map<number, InstrumentAssignment>();
  for (const entry of authored) {
    const id = publicAddress(entry);
    if (authoredIds.has(id)) refusal('a duplicate authored address');
    authoredIds.set(id, entry);
  }
  const positions = new Set<number>();
  const pinned = new Set<number>();
  const editable = new Map<number, ReturnType<typeof checkedExpandedBody>>();
  const fixedSourceReasons: Record<number, string> = {};
  for (const { assignment, expanded, route, bindings, generatedMixerWrites } of compiled) {
    const id = publicAddress(assignment);
    if (positions.has(id)) refusal('a duplicate compiled address');
    positions.add(id);
    if (assignment.instr instanceof BlueSynthBuilder) {
      if (precisionSensitiveTargets.has(id)) {
        fixedSourceReasons[id] = 'This BlueSynthBuilder preserves fractional instrument numbers.';
      } else if (
        authoredIds.get(id)?.enabled &&
        sourceId(assignment.instr) === undefined &&
        !alwaysOnTargets.has(id)
      ) {
        try {
          editable.set(id, checkedExpandedBody(assignment.instr, expanded, route, bindings));
          continue;
        } catch (error) {
          if (!(error instanceof Error)) throw error;
          fixedSourceReasons[id] = error.message;
        }
      }
      pinned.add(id);
    } else if (
      assignment.instr instanceof GenericInstrument &&
      !alwaysOnTargets.has(id) &&
      (coldSources?.has(id) ||
        authoredIds.get(id)?.enabled ||
        Number(trackInstrumentIds.get(sourceId(assignment.instr) ?? '')) === id)
    ) {
      const instrument = assignment.instr;
      try {
        editable.set(id, checkedExpandedBody(instrument, expanded, route, bindings));
      } catch (error) {
        if (!(error instanceof Error)) throw error;
        const reason = `Instrument ${id}: ${error.message}`;
        // An ordinary scheduled body need not be replaceable. Keep its exact
        // compiled code in the startup signature and reserve no revision slots.
        // Still verify that relocating voices cannot redirect authored events.
        try {
          qualifyFixedCode(expanded, 'generic', generatedMixerWrites);
        } catch (dependency) {
          throw new Error(reason, { cause: dependency });
        }
        fixedSourceReasons[id] = reason;
      }
    }
  }
  // A private bank must never displace a later fixed BSB or reverse execution order.
  const lastPinned = Math.max(0, ...pinned);
  for (const id of editable.keys()) {
    if (id >= lastPinned) continue;
    if (coldSources?.has(id))
      refusal('a graph without space between fixed and editable instrument addresses');
    editable.delete(id);
    pinned.add(id);
    fixedSourceReasons[id] = 'This source keeps its position before a fixed instrument.';
  }
  let originalMixerAddress: number | undefined;
  if (mixer) {
    originalMixerAddress = 1;
    while (positions.has(originalMixerAddress)) ++originalMixerAddress;
    positions.add(originalMixerAddress);
  }
  const addresses = new Map<number, number>();
  const lastAddressById = new Map<number, number>();
  let lastAddress = 0;
  for (const id of [...positions].sort((a, b) => a - b)) {
    const keepAddress =
      pinned.has(id) || (fixedSourceReasons[id] && lastAddress < id && id < ADDRESS_WIDTH);
    const address = keepAddress ? id : Math.max(lastAddress + 1, ADDRESS_WIDTH);
    const reservedEnd = address + (editable.has(id) ? PRIVATE_ADDRESSES : 0);
    if (address <= lastAddress || reservedEnd > MAX_CSOUND_ADDRESS) {
      refusal('a graph without space between fixed and editable instrument addresses');
    }
    addresses.set(id, address);
    lastAddressById.set(id, reservedEnd);
    lastAddress = reservedEnd;
  }

  const markers = [';@blue-live-orchestra-v1'];
  const definitions: LiveOrchestraDefinition[] = [];
  const body: string[] = [];
  const fixed: string[] = [];
  const owners = new Set<string>();
  for (const entry of compiled) {
    const { assignment } = entry;
    const instrument = assignment.instr;
    const id = publicAddress(assignment);
    const address = addresses.get(id)!;
    const trackId = sourceId(instrument);
    const isArrangement = trackId === undefined && authoredIds.get(id)?.enabled === true;
    const dormant = coldSources?.has(id) === true;
    const isTrack =
      trackId !== undefined && (dormant || Number(trackInstrumentIds.get(trackId)) === id);
    const makeBody = (expanded: string, wrapper = true) =>
      `\tinstr ${address}\t;${instrument.getName().replace(/\r\n?|\n/g, ' ')}\n` +
      (wrapper ? SHARED_ORCHESTRA_VOICE : '') +
      expanded.trimEnd() +
      '\n\n' +
      (wrapper ? SHARED_ORCHESTRA_TIME : '') +
      '\tendin\n\n';
    if (pinned.has(id)) {
      markers.push(`;@blue-live-orchestra-pinned ${id}`);
      const text = useMusicalClock(entry.text);
      body.push(text);
      fixed.push(text);
      continue;
    }
    if (alwaysOnTargets.has(id)) {
      markers.push(`;@blue-live-orchestra-helper ${id} ${address}`);
      const text = makeBody(useMusicalClock(entry.expanded), false);
      body.push(text);
      fixed.push(text);
      continue;
    }
    const candidate = editable.get(id);
    if (candidate && (isArrangement || isTrack || dormant)) {
      const owner: LiveOrchestraOwner = isTrack
        ? Object.freeze({ kind: 'track', trackId: trackId! })
        : Object.freeze({
            kind: 'arrangement',
            key: dormant
              ? `reserved-${id}`
              : (options.ownerByAssignmentId?.get(String(id)) ?? String(id)),
          });
      const ownerKey =
        owner.kind === 'track' ? `track:${owner.trackId}` : `arrangement:${owner.key}`;
      if (owners.has(ownerKey)) refusal('a duplicate source owner');
      owners.add(ownerKey);
      const { body: authoredBody, compiledBody } = candidate;
      const first = address + 1;
      const last = address + PRIVATE_ADDRESSES;
      const route = entry.route ? Object.freeze(entry.route) : null;
      const sourceKind = instrument instanceof BlueSynthBuilder ? 'blueSynthBuilder' : 'generic';
      definitions.push(
        Object.freeze({
          publicId: id,
          owner,
          sourceKind,
          body: authoredBody,
          compiledBody,
          ...(entry.bindings && { bindings: entry.bindings }),
          route,
          ...(dormant && { dormant: true as const }),
          startupAddress: address,
          firstPrivateAddress: first,
          lastPrivateAddress: last,
        }),
      );
      markers.push(
        `;@blue-live-orchestra-${dormant ? 'cold' : 'source'} ${id} ${address} ${first} ${last}`,
      );
      if (route) markers.push(`;@blue-live-orchestra-route ${id} ${route.join(' ')}`);
      body.push(makeBody(compiledBody));
      fixed.push(
        makeBody(
          `;@blue-live-orchestra-binding ${JSON.stringify([owner, route, sourceKind, entry.bindings ?? null])}`,
        ),
      );
    } else {
      const knownReader =
        trackId !== undefined && /^Track Audio (Playback|Excerpt)\b/.test(instrument.getName());
      if (!fixedSourceReasons[id] && !knownReader && !automationTargets.has(id))
        refusal('an unaccounted startup instrument');
      markers.push(`;@blue-live-orchestra-fixed ${id} ${address}`);
      const text = makeBody(
        fixedSourceReasons[id] ? useMusicalClock(entry.expanded) : entry.expanded,
      );
      body.push(text);
      fixed.push(text);
    }
  }
  if (!definitions.length && !pinned.size && !Object.keys(fixedSourceReasons).length)
    refusal('a graph without scheduled sources');
  const mixerAddress =
    originalMixerAddress === undefined ? undefined : addresses.get(originalMixerAddress);
  if (mixerAddress !== undefined) {
    const logical = coldSources?.size ? ` ${originalMixerAddress}` : '';
    markers.push(`;@blue-live-orchestra-mixer ${mixerAddress}${logical}`);
  }
  const helpers = new Map([...alwaysOnTargets].map((id) => [id, addresses.get(id)!]));
  return {
    body: body.join(''),
    fixedBody: fixed.join(''),
    markers: markers.join('\n'),
    helpers,
    lastAddressById,
    plan: {
      fixedSourceReasons: Object.freeze(fixedSourceReasons),
      definitions: Object.freeze(definitions.sort((a, b) => a.publicId - b.publicId)),
      inactivePublicIds: Object.freeze(
        [...authoredIds]
          .filter(([, entry]) => !entry.enabled)
          .map(([id]) => id)
          .sort((a, b) => a - b),
      ),
      alwaysOnAddresses: Object.freeze([...helpers.values()]),
      pinnedInstrumentAddresses: Object.freeze([...pinned].sort((a, b) => a - b)),
      mixerAddress,
    },
  };
}
