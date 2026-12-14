import type { Parameter } from '../automation/parameter';
import { BSBFileSelector } from '../instruments/blue-synth-builder/bsb-file-selector';
import { BSBGroup } from '../instruments/blue-synth-builder/bsb-group';
import type { BSBWidget } from '../instruments/blue-synth-builder/bsb-widget';
import { OpcodeList } from '../opcodes/opcode-list';
import { UDOStyle } from '../opcodes/udo-style';
import type { Channel } from './channel';
import { Effect } from './effect';
import type { Send } from './send';

const MAX_EFFECT_SLOTS = 1024;
const MAX_MIXER_SITES = 512;
const MAX_MIXER_NUMERIC_PORTS = 4096;
const MAX_MIXER_STRING_PORTS = 256;
const MAX_EFFECT_STRING_BYTES = 4096;
const stringEncoder = new TextEncoder();
const stringWidgetIdentities = new WeakMap<BSBFileSelector, string>();

/** Host options for generating the native interactive mixer in a realtime CSD. */
export interface LiveMixerCompileOptions {
  /** Supplies the editor's session ID for a canonical effect or leaves its existing runtime ID intact. */
  readonly effectIdentity?: (effect: Effect) => string | undefined;
  /** Supplies the editor's session ID for a canonical widget missing a persistent ID. */
  readonly widgetIdentity?: (widget: BSBWidget) => string | undefined;
  /** Emits the stock same-instance cold installation bank for a host that requests it. */
  readonly coldBank?: boolean;
  /** Also emits reusable instrument slots when supported by the native host. */
  readonly coldInstrumentBank?: boolean;
  /** Emit the scheduled routing path when the engine negotiates it. */
  readonly routing?: boolean;
  /** Stock Score automation channels compiled at shared audio startup, in instrument order. */
  readonly sharedEffectAutomation?: readonly string[];
}

/** A compiled channel bound to one owner and one parameter or widget. */
export interface LiveMixerBinding<Value extends number | string> {
  /** Session identifier of the parameter or widget within the owning effect. */
  readonly id: string;
  /** Csound channel name reserved for this effect's binding. */
  readonly channel: string;
  /** Initial value at the requested playback start. */
  readonly value: Value;
}

/** Private Csound definition and initial bindings of one effect. */
export interface LiveMixerEffectDefinition {
  /** Session-local effect identity shared by moves and history copies. */
  readonly id: string;
  /** The current authored enabled state. */
  readonly enabled: boolean;
  /** Exact definition comparison key, independent of the compiled owner namespace. */
  readonly definitionKey: string;
  /** Private generated Csound definition and its private opcode dependencies. */
  readonly definition: string;
  /** Prepared same-instance instrument source for qualified context-independent effect bodies. */
  readonly instrumentDefinition?: string;
  /** Generated name of the effect opcode. */
  readonly opcode: string;
  /** Whether this effect requires a stereo-capable panner. */
  readonly stereo: boolean;
  /** Owner-local numeric control channels. */
  readonly numericBindings: readonly LiveMixerBinding<number>[];
  /** Owner-local string control channels. */
  readonly stringBindings: readonly LiveMixerBinding<string>[];
  /** Declared input channel count. */
  readonly inputs: number;
  /** Declared output channel count. */
  readonly outputs: number;
}

/** One authored effect or send and its disposable interactive mixer bindings. */
export type LiveMixerEntry =
  | (LiveMixerEffectDefinition & {
      /** Indicates a DSP effect. */
      readonly kind: 'effect';
      /** Startup object-array index, or null for an effect with no sounding storage. */
      readonly slot: number | null;
    })
  | {
      /** Session-local send identity. */
      readonly id: string;
      /** Indicates a send operation at the current signal tap. */
      readonly kind: 'send';
      /** The current authored enabled state. */
      readonly enabled: boolean;
      /** Fixed send token, or null for a disabled send. */
      readonly slot: number | null;
      /** Destination bus name. */
      readonly target: string;
      /** Index in the existing mute/solo gate bank, or null for a disabled send. */
      readonly gateOrdinal: number | null;
    };

/** Options for preparing a detached effect for native cold admission. */
export interface LiveMixerEffectCompileOptions {
  /** Current position of the running transport, in project beats. */
  readonly beat: number;
  /** Stable editor owner ID when it differs from the effect's runtime ID. */
  readonly ownerId?: string;
  /** A native reservation identifier isolated from any prior incarnation. */
  readonly namespace?: string;
  /** Supplies the editor's session ID for a canonical widget missing a persistent ID. */
  readonly widgetIdentity?: LiveMixerCompileOptions['widgetIdentity'];
}

/** One editable Pre or Post section in mixer execution order. */
export interface LiveMixerSite {
  /** Session-local mixer strip identity. */
  readonly channelId: string;
  /** Position relative to the strip fader. */
  readonly chain: 'pre' | 'post';
  /** Authored order, including entries with no active DSP. */
  readonly entries: readonly LiveMixerEntry[];
}

/** One startup strip and its allocated native routing slot. */
export interface LiveMixerRouteStrip {
  /** Session-local project ID independent of the strip name. */
  readonly id: string;
  /** Native strip slot. Its two processor sites are slot times two, followed by the Post site. */
  readonly slot: number;
  /** Strip role determines which parts of the routing schedule can move. */
  readonly role: 'source' | 'return' | 'master';
  /** Saved display name. */
  readonly name: string;
  /** Destination strip slot, or null for the Master terminal. */
  readonly output: number | null;
  /** Position among strips of the same role in the authored project. */
  readonly ordinal: number;
  /** Initial level in decibels. */
  readonly levelDb: number;
  /** Initial normalized pan position. */
  readonly pan: number;
  /** Initial output gate target. */
  readonly gate: 0 | 1;
  /** Meter key used by the installed mixer, including the initial return incarnation. */
  readonly meterKey: string;
}

/** Startup identity and control binding of an active Send. */
export interface LiveMixerRouteSend {
  /** Session-local Send identity. */
  readonly id: string;
  /** Token used in a native site schedule. */
  readonly token: number;
  /** Target strip slot. */
  readonly destination: number;
  /** Whether the tap contributes signal in the startup graph. */
  readonly enabled: boolean;
  /** Initial finite linear gain. */
  readonly amount: number;
  /** Initial Send gate target. */
  readonly gate: 0 | 1;
  /** Startup automation channel if the Send's amount was compiled. */
  readonly amountChannel?: string;
}

/** Negotiated startup projection for the running mixer routing owner. */
export interface LiveMixerRoutingManifest {
  /** Version of the native routing manifest. */
  readonly version: 1;
  /** Strip identities for named ingress that the installed source code can still address. */
  readonly namedIngress: readonly string[];
  /** Lane-zero symbol names for compiled writes without a startup strip. */
  readonly unmappedIngress?: readonly string[];
  /** Startup strips, in authored order with their fixed startup slots. */
  readonly strips: readonly LiveMixerRouteStrip[];
  /** Startup Sends with tokens and their initial controls. */
  readonly sends: readonly LiveMixerRouteSend[];
}

/** Detached mixer projection delivered with the interactive startup CSD. */
export interface LiveMixerManifest {
  /** Number of audio channels in each generated mixer bus. */
  readonly channelCount: number;
  /** Pre and Post sites for each source, then sorted returns and Master. Array indexes address native sites. */
  readonly sites: readonly LiveMixerSite[];
  /** Startup effects whose instance can be reused after complete retirement. */
  readonly reactivatableSlots: readonly number[];
  /** Whether this CSD includes a reusable instrument bank as well as its startup effect objects. */
  readonly coldInstrumentBank: boolean;
  /** Scheduled routing projection, when explicitly negotiated. */
  readonly routing?: LiveMixerRoutingManifest;
  /** Exact comparison key including authored order, definitions, control values, and automation. */
  readonly fingerprint: string;
}

interface PreparedEffectBindings {
  readonly numeric: LiveMixerBinding<number>[];
  readonly strings: Array<LiveMixerBinding<string> & { objectName: string }>;
}

export interface LiveMixerPlan {
  readonly manifest: LiveMixerManifest;
  readonly sites: ReadonlyMap<Channel, number>;
  readonly sends: ReadonlyMap<Send, number>;
  readonly coldBank: boolean;
}

// Csound host channels have a 63-byte limit. Admission also checks the generated namespaces.
function encodeId(id: string): string {
  let hash = 0xcbf29ce484222325n;
  for (let index = 0; index < id.length; index++) {
    hash = BigInt.asUintN(64, (hash ^ BigInt(id.charCodeAt(index))) * 0x100000001b3n);
  }
  return hash.toString(16).padStart(16, '0');
}

function mixerChains(channels: readonly Channel[]) {
  return channels.flatMap((channel) => [channel.getPreEffects(), channel.getPostEffects()]);
}

function effectNamespace(effect: Effect): string {
  return `blueLiveEffect${encodeId(effect.getRuntimeIdentity())}`;
}

export function getEffectFileSelectors(effect: Effect): BSBFileSelector[] {
  const selectors: BSBFileSelector[] = [];
  const operands = new Set<string>();
  const embedded = new Set<string>();
  for (const match of effect
    .getCode()
    .matchAll(
      /("(?:\\.|[^"\\])*"|\{\{[\s\S]*?\}\})|\/\*[\s\S]*?\*\/|\/\/[^\r\n]*|;[^\r\n]*|<([^<>\r\n]+)>/g,
    )) {
    if (match[2]) operands.add(match[2]);
    if (match[1]) {
      for (const name of match[1].matchAll(/<([^<>\r\n]+)>/g)) embedded.add(name[1]!);
    }
  }
  const visit = (group: BSBGroup) => {
    for (const widget of group.getChildren()) {
      if (widget instanceof BSBGroup) visit(widget);
      if (
        widget instanceof BSBFileSelector &&
        widget.stringChannelEnabled &&
        operands.has(widget.objectName) &&
        !embedded.has(widget.objectName)
      ) {
        selectors.push(widget);
      }
    }
  };
  visit(effect.getGraphicInterface().rootGroup);
  return selectors;
}

function getStringWidgetIdentity(
  widget: BSBFileSelector,
  identify?: LiveMixerCompileOptions['widgetIdentity'],
): string {
  return identify?.(widget) || stringWidgetIdentities.get(widget) || widget.id || widget.objectName;
}

export function copyLiveMixerWidgetIdentities(
  source: Effect,
  target: Effect,
  identify?: LiveMixerCompileOptions['widgetIdentity'],
): void {
  const original = getEffectFileSelectors(source);
  for (const [index, widget] of getEffectFileSelectors(target).entries()) {
    if (original[index])
      stringWidgetIdentities.set(widget, getStringWidgetIdentity(original[index], identify));
  }
}

export function formatMixerStringLiteral(value: string): string {
  return JSON.stringify(value).replaceAll('$', '\\$');
}

function isLiveMixerStringValue(value: string): boolean {
  return !value.includes('\0') && stringEncoder.encode(value).length <= MAX_EFFECT_STRING_BYTES;
}

/**
 * Reads the current Csound filename from an effect's enabled string widget.
 * @param widgetId - Owning effect's widget ID from its compilation binding.
 * @param identify - Optional editor identity lookup used for the compilation.
 * @returns The normalized filename, or undefined when the widget or value is ineligible.
 */
export function readLiveMixerEffectStringValue(
  effect: Effect,
  widgetId: string,
  identify?: LiveMixerCompileOptions['widgetIdentity'],
): string | undefined {
  const selector = getEffectFileSelectors(effect).find(
    (widget) => getStringWidgetIdentity(widget, identify) === widgetId,
  );
  const value = selector?.getStringChannel()?.value;
  return value !== undefined && isLiveMixerStringValue(value) ? value : undefined;
}

function supportsEffectStringWidgets(widgets: readonly BSBFileSelector[]): boolean {
  const ids = new Set<string>();
  const names = new Set<string>();
  for (const widget of widgets) {
    const id = getStringWidgetIdentity(widget);
    const binding = widget.getStringChannel()!;
    if (ids.has(id) || names.has(binding.objectName) || !isLiveMixerStringValue(binding.value)) {
      return false;
    }
    ids.add(id);
    names.add(binding.objectName);
  }
  return true;
}

export function supportsLiveMixerProfile(
  channels: readonly Channel[],
  width: number,
  sendGates: ReadonlyMap<Send, number>,
): boolean {
  if (channels.length * 2 > MAX_MIXER_SITES || !Number.isSafeInteger(width) || width <= 0)
    return false;
  const ids = new Set<string>();
  const namespaces = new Set<string>();
  let effects = 0;
  let numericPorts = 0;
  let stringPorts = 0;
  for (const chain of mixerChains(channels)) {
    for (const entry of chain) {
      const id = entry.getRuntimeIdentity();
      if (!id.trim() || ids.has(id)) return false;
      ids.add(id);
      if (!(entry instanceof Effect)) continue;
      const namespace = effectNamespace(entry);
      if (namespaces.has(namespace)) return false;
      namespaces.add(namespace);
      if (!entry.isEnabled() || !entry.getCode()) continue;
      effects++;
      const widgets = getEffectFileSelectors(entry);
      numericPorts += entry.getParameters().length;
      stringPorts += widgets.length;
      if (
        entry.getNumIns() !== width ||
        entry.getNumOuts() !== width ||
        !supportsEffectStringWidgets(widgets)
      ) {
        return false;
      }
    }
  }
  return (
    effects <= MAX_EFFECT_SLOTS &&
    numericPorts <= MAX_MIXER_NUMERIC_PORTS &&
    stringPorts <= MAX_MIXER_STRING_PORTS &&
    [...sendGates.values()].every((ordinal) => ordinal < MAX_EFFECT_SLOTS)
  );
}

export function prepareLiveMixerBindings(channels: readonly Channel[], beat: number) {
  const result = new Map<Effect, PreparedEffectBindings>();
  for (const chain of mixerChains(channels)) {
    for (const entry of chain) {
      if (!(entry instanceof Effect)) continue;
      result.set(entry, prepareEffectBindings(entry, effectNamespace(entry), beat));
    }
  }
  return result;
}

function prepareEffectBindings(
  entry: Effect,
  prefix: string,
  beat: number,
): PreparedEffectBindings {
  const numeric = entry.getParameters().map((parameter, index) => {
    const channel = `gk_${prefix}_${index}`;
    parameter.setCompilationVarName(channel);
    return {
      id: parameter.getUniqueId(),
      channel,
      value: parameter.isAutomationEnabled() ? parameter.getValue(beat) : parameter.getFixedValue(),
    };
  });
  const strings = getEffectFileSelectors(entry).map((widget, index) => {
    const binding = widget.getStringChannel()!;
    binding.channelName = `gS_${prefix}_${index}`;
    return {
      id: getStringWidgetIdentity(widget),
      objectName: binding.objectName,
      channel: binding.channelName,
      value: binding.value,
    };
  });
  return { numeric, strings };
}

function compileDefinition(effect: Effect, opcode: string): string {
  const dependencies = new OpcodeList();
  const generated = effect.generateUDO(0, effect.getParameters(), dependencies, opcode);
  return [dependencies.toString().trimEnd(), generated].filter(Boolean).join('\n');
}

const instrumentOpcodes = new Set([
  'abs',
  'ampdb',
  'butterlp',
  'ceil',
  'cos',
  'dbamp',
  'delay',
  'delay1',
  'delayr',
  'delayw',
  'deltap',
  'deltap3',
  'diskin2',
  'exp',
  'filelen',
  'floor',
  'frac',
  'i',
  'init',
  'int',
  'limit',
  'log',
  'max',
  'min',
  'mpulse',
  'oscili',
  'reverbsc',
  'sin',
  'sqrt',
  'strcmp',
  'strcmpk',
  'strcpy',
  'strcpyk',
  'strlenk',
  'tan',
]);

function compileInstrumentDefinition(effect: Effect): string | undefined {
  // Some supported stock builds cannot safely retire a manual Instr with UDOs.
  if (effect.getOpcodeList().size()) return;
  const body = effect.compileProcessingCode(effect.getParameters());
  const qualify = () =>
    body
      .replace(/"(?:\\[\s\S]|[^"\\])*"|\/\*[\s\S]*?\*\/|;[^\r\n]*|\/\/[^\r\n]*/g, ' ')
      .split(/\r?\n/)
      .map((line) => line.trim())
      .every((line) => {
        if (!line) return true;
        if (/\b(?:p\d+|this_instr|this|self|(?:gaBlueMixerCold|blueMixerCold)\w*)\b/.test(line))
          return false;
        if (
          [...line.matchAll(/\b([A-Za-z_]\w*)(?::[A-Za-z_]\w*)?\s*\(/g)].some(
            ([, name]) => !instrumentOpcodes.has(name!) && name !== 'if' && name !== 'elseif',
          )
        )
          return false;
        if (/^(?:[aikS]\w*\s*(?:[+*/-]?=)|(?:if|elseif)\b.*\bthen$|(?:else|endif)$)/.test(line))
          return true;
        const bare = /^([A-Za-z_]\w*)(?:\s|$)/.exec(line)?.[1];
        if (bare && instrumentOpcodes.has(bare)) return true;
        const opcode = /^[aikS]\w*(?:\s*,\s*[aikS]\w*)*\s+([A-Za-z_]\w*)(?:\s|$)/.exec(line)?.[1];
        return opcode !== undefined && instrumentOpcodes.has(opcode);
      });

  // Only dispatch context-independent statements as an Instr. The legacy UDO
  // compiler handles bodies that depend on enclosing note or UDO semantics.
  if (!body || !qualify()) return;
  const inputs = Array.from({ length: effect.getNumIns() }, (_, index) => {
    const lane = index + 1;
    return `ain${lane} = gaBlueMixerColdIn${lane}`;
  });
  const outputs = Array.from({ length: effect.getNumOuts() }, (_, index) => {
    const lane = index + 1;
    return `gaBlueMixerColdOut${lane} = aout${lane}`;
  });
  return [';@blue-live-mixer-instr-v1', ';@blue-live-mixer-body', ...inputs, body, ...outputs].join(
    '\n',
  );
}

function definitionKey(
  definition: string,
  opcode: string,
  bindings: PreparedEffectBindings,
): string {
  return JSON.stringify([
    definition.split(opcode).join('blueLiveDefinition'),
    bindings.numeric.map(({ id }) => id),
    bindings.strings.map(({ objectName }) => objectName),
  ]);
}

/** Describes an effect's process and binding definitions without allocating sounding storage. */
export function describeLiveMixerEffect(effect: Effect): string {
  const snapshot = effect.deepCopy('history') as Effect;
  const opcode = 'blueLiveDefinition';
  const bindings = prepareEffectBindings(snapshot, opcode, 0);
  return definitionKey(compileDefinition(snapshot, opcode), opcode, bindings);
}

/**
 * Compiles a detached effect and current-time values for native qualification.
 * The result does not reserve a slot or authorize installation.
 */
export function compileLiveMixerEffect(
  effect: Effect,
  options: LiveMixerEffectCompileOptions,
): LiveMixerEffectDefinition {
  const snapshot = effect.deepCopy('history') as Effect;
  copyLiveMixerWidgetIdentities(effect, snapshot, options.widgetIdentity);
  if (options.ownerId !== undefined) snapshot.setRuntimeIdentity(options.ownerId);
  const baseOpcode = effectNamespace(snapshot);
  const opcode =
    options.namespace === undefined ? baseOpcode : `${baseOpcode}_${encodeId(options.namespace)}`;
  const bindings = prepareEffectBindings(snapshot, opcode, options.beat);
  const definition = compileDefinition(snapshot, opcode);
  const instrumentDefinition = compileInstrumentDefinition(snapshot);
  const outputs = snapshot.getNumOuts();
  return {
    id: snapshot.getRuntimeIdentity(),
    enabled: snapshot.isEnabled(),
    definitionKey: definitionKey(definition, opcode, bindings),
    definition,
    instrumentDefinition,
    opcode,
    stereo: outputs > 1,
    numericBindings: bindings.numeric,
    stringBindings: bindings.strings,
    inputs: snapshot.getNumIns(),
    outputs,
  };
}

function parameterAutomation(parameter: Parameter) {
  return [
    parameter.getUniqueId(),
    parameter.isAutomationEnabled(),
    parameter.getCurve(),
    parameter.getResolution(),
    parameter.getPoints(),
    parameter.getFixedValue(),
  ];
}

function hasHistoryFreeAudioAssignments(
  effect: Effect,
  definition: string,
  bindings: PreparedEffectBindings,
): boolean {
  if (
    effect.getStyle() !== UDOStyle.MODERN ||
    effect.getOpcodeList().size() ||
    bindings.strings.length
  ) {
    return false;
  }

  const inputs = Array.from({ length: effect.getNumIns() }, (_, index) => `ain${index + 1}`);
  const assigned = new Set(inputs);
  const controls = new Set(bindings.numeric.map(({ channel }) => channel));
  const lines = definition
    .trim()
    .split('\n')
    .slice(1, -1)
    .map((line) => line.split(';', 1)[0]!.trim())
    .filter(Boolean);
  const outputs = Array.from({ length: effect.getNumOuts() }, (_, index) => `aout${index + 1}`);
  const exit = lines.pop();
  if (exit?.replace(/\s+/g, ' ') !== `xout ${outputs.join(',')}`) return false;

  // Every audio value must be assigned from this block's inputs and controls.
  for (const line of lines) {
    const assignment = /^(a[A-Za-z0-9_]*)\s*=\s*(.+)$/.exec(line);
    if (!assignment || inputs.includes(assignment[1]!)) return false;
    const expression = assignment[2]!;
    if (/[A-Za-z_]\w*\s*\(/.test(expression)) return false;
    const tokens = expression.match(
      /(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?|[A-Za-z_]\w*|[ \t()+*-]+/g,
    );
    if (!tokens || tokens.join('') !== expression) return false;
    if (
      tokens.some(
        (token) => /^[A-Za-z_]/.test(token) && !assigned.has(token) && !controls.has(token),
      )
    ) {
      return false;
    }
    assigned.add(assignment[1]!);
  }

  return outputs.every((output) => assigned.has(output));
}

export function buildLiveMixerPlan(
  channels: readonly Channel[],
  channelCount: number,
  sendGates: ReadonlyMap<Send, number>,
  effectBindings: ReadonlyMap<Effect, PreparedEffectBindings>,
  mixerControls: {
    readonly initialGates: readonly number[];
    readonly panning: readonly (boolean | number)[];
    readonly sourceLayouts: readonly string[];
  },
  coldBank: boolean,
  coldInstrumentBank = false,
): LiveMixerPlan {
  const sitesByChannel = new Map<Channel, number>();
  const sends = new Map<Send, number>();
  const sites: LiveMixerSite[] = [];
  const reactivatableSlots: number[] = [];
  let effectSlot = 0;
  for (const channel of channels) {
    sitesByChannel.set(channel, sites.length);
    for (const chain of ['pre', 'post'] as const) {
      const entries = (chain === 'pre' ? channel.getPreEffects() : channel.getPostEffects()).map(
        (item): LiveMixerEntry => {
          const id = item.getRuntimeIdentity();
          const enabled = item.isEnabled();
          if (!(item instanceof Effect)) {
            const gateOrdinal = sendGates.get(item) ?? null;
            const slot = gateOrdinal === null ? null : MAX_EFFECT_SLOTS + gateOrdinal;
            if (slot !== null) sends.set(item, slot);
            return {
              id,
              kind: 'send',
              enabled,
              slot,
              target: item.getSendChannel() || 'Master',
              gateOrdinal,
            };
          }

          const bindings = effectBindings.get(item)!;
          const { numeric: numericBindings, strings: stringBindings } = bindings;
          const opcode = effectNamespace(item);
          const definition = compileDefinition(item, opcode);
          let slot: number | null = null;
          if (enabled && definition) {
            slot = effectSlot++;
            if (hasHistoryFreeAudioAssignments(item, definition, bindings)) {
              reactivatableSlots.push(slot);
            }
          }
          return {
            id,
            kind: 'effect',
            enabled,
            slot,
            opcode,
            definitionKey: definitionKey(definition, opcode, bindings),
            definition,
            stereo: item.getNumOuts() > 1,
            inputs: item.getNumIns(),
            outputs: item.getNumOuts(),
            numericBindings,
            stringBindings,
          };
        },
      );
      sites.push({ channelId: channel.getRuntimeIdentity(), chain, entries });
    }
  }

  const automation = mixerChains(channels).map((chain) =>
    chain.map((entry) => entry.getParameters().map(parameterAutomation)),
  );
  const stripControls = channels.map((channel) =>
    [
      channel.getStereoPanMode(),
      channel.getLevelParameter(),
      channel.getPanParameter(),
      channel.getPanWidthParameter(),
      channel.getDualPanLeftParameter(),
      channel.getDualPanRightParameter(),
    ].map((value) => (typeof value === 'string' ? value : parameterAutomation(value))),
  );
  return {
    manifest: {
      channelCount,
      sites,
      reactivatableSlots,
      coldInstrumentBank: coldBank && coldInstrumentBank,
      fingerprint: JSON.stringify([sites, automation, stripControls, mixerControls]),
    },
    sites: sitesByChannel,
    sends,
    coldBank,
  };
}

export function getLiveMixerStartupMarkers(plan: LiveMixerPlan): string {
  const effects = plan.manifest.sites.flatMap(({ entries }) =>
    entries.filter(
      (entry): entry is Extract<LiveMixerEntry, { kind: 'effect' }> =>
        entry.kind === 'effect' && entry.slot !== null,
    ),
  );
  const lines = [';@blue-live-mixer-v1'];
  if (plan.coldBank) lines.push(';@blue-live-mixer-cold-bank-v1');
  if (plan.manifest.coldInstrumentBank) lines.push(';@blue-live-mixer-instr-v1');
  if (plan.manifest.reactivatableSlots.length) {
    lines.push([';@blue-live-mixer-reactivate', ...plan.manifest.reactivatableSlots].join(' '));
  }

  const routeSends = new Map(plan.manifest.routing?.sends.map(({ id, token }) => [id, token]));
  for (const site of plan.manifest.sites) {
    const slots = site.entries.flatMap((entry) => {
      const slot = entry.slot ?? (entry.kind === 'send' ? routeSends.get(entry.id) : undefined);
      return slot === undefined ? [] : [slot];
    });
    lines.push([';@blue-live-mixer-site', ...slots].join(' '));
  }
  lines.push(
    [
      ';@blue-live-mixer-stereo',
      ...effects.flatMap((entry) => (entry.stereo ? [entry.slot] : [])),
    ].join(' '),
  );
  for (const { slot, numericBindings, stringBindings } of effects) {
    if (numericBindings.length) {
      lines.push(
        [';@blue-live-mixer-controls', slot, ...numericBindings.map(({ channel }) => channel)].join(
          ' ',
        ),
      );
    }
    if (stringBindings.length) {
      lines.push(
        [';@blue-live-mixer-strings', slot, ...stringBindings.map(({ channel }) => channel)].join(
          ' ',
        ),
      );
    }
  }
  return lines.join('\n');
}

export const liveMixerEffectCapacity = MAX_EFFECT_SLOTS;
export const liveMixerColdSlots = 16;
