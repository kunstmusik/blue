import type { BlueData } from '../blue-data';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { Track } from '../score/track/track';
import { AudioClip } from '../score/audio/audio-clip';
import { Mixer, buildSubChannelMeterKeys, mixerSubChannelAlias } from '../mixer/mixer';
import { OpcodeList } from '../opcodes/opcode-list';
import { UDOStyle } from '../opcodes/udo-style';
import type { Parameter } from '../automation/parameter';
import { CompileData } from '../compile-data';
import type {
  CompiledMeterChannelBinding,
  CompiledMixerGateBinding,
  CompiledMixerGateBindings,
  CompiledMixerGateLocator,
  CompiledChannelPannerBinding,
  CompiledPannerBindings,
  MeterBindingMap,
} from '../compile-data';
import {
  buildMixerRouteGraph,
  computeMixerGateState,
  getMixerRouteSignature,
  sortSubChannelsForRendering,
  type MixerGateState,
  type MixerRouteGraph,
} from '../mixer/mute-solo-policy';
import { Effect } from '../mixer/effect';
import { EffectsChain } from '../mixer/effects-chain';
import { Channel } from '../mixer/channel';
import { Send } from '../mixer/send';
import {
  buildLiveMixerPlan,
  getLiveMixerStartupMarkers,
  liveMixerColdSlots,
  liveMixerEffectCapacity,
  type LiveMixerManifest,
  type LiveMixerPlan,
  type prepareLiveMixerBindings,
} from '../mixer/live-mixer-plan';
import {
  hasEnabledStereoGeneratingEffect,
  resolveEffectiveTrackLayout,
  type AudioLayoutManifest,
  type EffectiveTrackLayout,
} from '../score/audio/audio-layout';
import {
  getDualPanGains,
  getMonoPanGains,
  getStereoBalanceGains,
  getStereoPanGains,
  stereoPanModeToNumber,
  type PanLawDb,
} from '../mixer/channel-pan';
import { formatBlueNumber } from '../utilities/number-format';
import type { PerformedMixerProgram } from './csd-performed-mixer';
import {
  buildLiveRoutingManifest,
  fitsRoutingScratch,
  emitRoutingInput,
  emitRoutingOutput,
  emitRoutingSend,
  emitRoutingSendBindings,
  liveRoutingStartupMarkers,
} from './csd-live-routing';

const SCORE_PAN_LAW_CHANNEL = 'gk_blue_score_pan_law';
const SCORE_PAN_BOOST_CHANNEL = 'gk_blue_score_pan_boost';
const PAN_MODE_CHANNEL_PREFIX = 'gk_blue_pan_mode_';

export function generateMixerOrchestra(
  blueData: BlueData,
  channelIdAssignments: Map<Channel, number>,
  nchnls: number,
  udos: OpcodeList,
  compileData: CompileData,
  mixer: Mixer = blueData.getMixer(),
  emitMetering = false,
  gateContext: BlueMixerGateContext | null = null,
  prunedTrackIds?: ReadonlySet<string>,
  liveBindings?: ReturnType<typeof prepareLiveMixerBindings>,
  performed?: PerformedMixerProgram,
  coldBank = false,
  coldInstrumentBank = false,
  scheduledRouting = false,
): {
  effectUDOs: string[];
  instrumentsText: string;
  structuralInstrumentsText: string;
  effectIdMap: Map<Effect, number>;
  liveMixer?: LiveMixerManifest;
} {
  const instrBuffer: string[] = [];
  const sourceChannels = mixer.getAllSourceChannels();
  const subChannels = sortSubChannelsForRendering(Array.from(mixer.getSubChannels()));

  let livePlan =
    liveBindings && gateContext
      ? buildLiveMixerPlan(
          [...sourceChannels, ...subChannels, mixer.getMaster()],
          nchnls,
          gateContext.sendGateOrdinals,
          liveBindings,
          {
            initialGates: gateContext.state.gates,
            panning: [
              compileData.isPanningEnabled(),
              mixer.getPanLawDb(),
              mixer.isPanOffCenterBoost(),
            ],
            sourceLayouts: sourceChannels.map((channel) =>
              resolveChannelLayout(blueData, channel, compileData.getAudioLayoutManifest(), true),
            ),
          },
          coldBank,
          coldInstrumentBank,
        )
      : undefined;

  if (
    scheduledRouting &&
    livePlan &&
    gateContext &&
    fitsRoutingScratch(
      sourceChannels.length + subChannels.length + 1,
      nchnls,
      Number(blueData.getProjectProperties().ksmps),
    )
  ) {
    const routing = buildLiveRoutingManifest(mixer, livePlan, gateContext, channelIdAssignments);
    if (routing) {
      const fingerprint = JSON.stringify([livePlan.manifest.fingerprint, routing]);
      livePlan = { ...livePlan, manifest: { ...livePlan.manifest, routing, fingerprint } };
    }
  }

  let effectId = 0;
  const effectUDOs: string[] = [];
  const effectIdMap = new Map<Effect, number>();

  const registerEffects = (chain: EffectsChain) => {
    for (const item of chain) {
      if (!(item instanceof Effect) || !item.isEnabled() || effectIdMap.has(item)) {
        continue;
      }
      const udo = item.generateUDO(effectId, item.getParameters(), udos);
      if (!udo) {
        continue;
      }
      effectUDOs.push(udo);
      effectIdMap.set(item, effectId);
      effectId++;
    }
  };

  if (performed) {
    effectUDOs.push(...performed.definitions());
  } else if (livePlan) {
    for (const { entries } of livePlan.manifest.sites) {
      for (const entry of entries) {
        if (entry.kind === 'effect' && entry.slot !== null) effectUDOs.push(entry.definition);
      }
    }
  } else {
    for (const channel of [...sourceChannels, ...subChannels, mixer.getMaster()]) {
      registerEffects(channel.getPreEffects());
      registerEffects(channel.getPostEffects());
    }
  }

  // Generate BlueMixer instrument
  const blueMixerCode = generateBlueMixer(
    blueData,
    sourceChannels,
    subChannels,
    channelIdAssignments,
    nchnls,
    effectIdMap,
    compileData,
    mixer,
    emitMetering,
    gateContext,
    prunedTrackIds,
    livePlan,
    performed,
  );
  if (compileData.isPanningEnabled() && nchnls === 2) {
    instrBuffer.push(BLUE_MIXER_CALC_PAN_GAINS_MACRO, '');
  }
  if (livePlan?.coldBank) {
    // Scalar global object references can be installed into an unused native slot
    // without adding new definitions to the already-running mixer instrument.
    for (let slot = 0; slot < liveMixerColdSlots; slot++) {
      instrBuffer.push(`blueMixerCold${slot}@global:Opcode = create(opcoderef("abs"))`);
    }
  }
  if (livePlan?.manifest.coldInstrumentBank) {
    for (let slot = 0; slot < liveMixerColdSlots; slot++) {
      for (let lane = 1; lane <= nchnls; lane++) {
        instrBuffer.push(
          `gaBlueMixerColdIn${lane}_${slot} init 0`,
          `gaBlueMixerColdOut${lane}_${slot} init 0`,
        );
      }
      const runner = `blueMixerColdRunner${slot}`;
      const instance = `blueMixerColdInstr${slot}`;
      const definition = `blueMixerColdDef${slot}`;
      // Csound assigns ordinary named instruments the first free number. Reserve
      // helpers after those names so Score voices, automation and BlueMixer keep
      // their original order within each control block.
      instrBuffer.push(
        `instr +${runner}\nendin`,
        `${definition}:InstrDef init nstrnum("${runner}")`,
        `${instance}@global:Instr = create(${definition})`,
        `iBlueMixerColdReady${slot} init ${instance}`,
        `instr +blueMixerColdCleanup${slot}\nxtratim 0\ndelete ${instance}\nblueMixerColdReleased ${slot}\nendin`,
      );
    }
  }
  instrBuffer.push(blueMixerCode);
  const structuralInstrumentsText = instrBuffer.join('\n');
  const instrumentsText = livePlan
    ? [
        getLiveMixerStartupMarkers(livePlan),
        ...(livePlan.manifest.routing
          ? [liveRoutingStartupMarkers(livePlan.manifest.routing, nchnls)]
          : []),
        structuralInstrumentsText.replace(
          /^([\t ]*instr BlueMixer[^\n]*\n)/m,
          (_, header: string) => header + emitLiveMixerStorage(livePlan),
        ),
      ].join('\n')
    : structuralInstrumentsText;

  return {
    effectUDOs,
    instrumentsText,
    structuralInstrumentsText,
    effectIdMap,
    liveMixer: livePlan?.manifest,
  };
}

export function emitMeterTaps(
  csdKey: string,
  signalVars: string[],
  lines: string[],
  nextVarId: () => number,
): void {
  for (let ch = 0; ch < signalVars.length; ch++) {
    const vid = nextVarId();
    lines.push(`kMeter_rms_${vid} rms ${signalVars[ch]}`);
    lines.push(`kMeter_peak_${vid} maxk ${signalVars[ch]}, kMeterTrig, 1`);
    lines.push('if kMeterTrig == 1 then');
    lines.push(`  chnset kMeter_rms_${vid}, "bm_meter_rms_${csdKey}_${ch}"`);
    lines.push(`  chnset kMeter_peak_${vid}, "bm_meter_peak_${csdKey}_${ch}"`);
    lines.push('endif');
  }
}

export function buildMeterBindingMap(
  mixer: Mixer,
  channelIdAssignments: Map<Channel, number>,
  nchnls: number,
): MeterBindingMap {
  const entries: CompiledMeterChannelBinding[] = [];

  let sourceIndex = 0;
  for (const channel of mixer.getAllSourceChannels()) {
    const id = channelIdAssignments.get(channel);
    if (id === undefined) continue;
    const csdKey = String(id);
    const stripId = channel.getAssociation().trim() || csdKey;
    entries.push({
      kind: 'source',
      csdKey,
      stripId,
      displayName: channel.getName(),
      channel,
      channelIndex: sourceIndex++,
    });
  }

  const subMeterKeys = buildSubChannelMeterKeys(Array.from(mixer.getSubChannels()));
  let subIndex = 0;
  for (const subChannel of mixer.getSubChannels()) {
    const name = subChannel.getName();
    const csdKey = subMeterKeys.get(subChannel) ?? `sub_${mixerSubChannelAlias(name)}`;
    const stripId = subChannel.getAssociation().trim() || name;
    entries.push({
      kind: 'sub',
      csdKey,
      stripId,
      displayName: name,
      channel: subChannel,
      channelIndex: subIndex++,
    });
  }

  const master = mixer.getMaster();
  entries.push({
    kind: 'master',
    csdKey: 'sub_Master',
    stripId: 'master',
    displayName: 'Master',
    channel: master,
  });

  return {
    entries,
    nchnls,
  };
}

// ─── Mixer mute/solo audio gates (Spec 111) ───

export const MIXER_GATE_SYMBOL_PREFIX = 'gk_blue_mixgate_';
export const MIXER_GATE_COMMIT_CHANNEL = `${MIXER_GATE_SYMBOL_PREFIX}commit`;
export const MIXER_GATE_APPLIED_CHANNEL = `${MIXER_GATE_SYMBOL_PREFIX}applied`;
/** Shared transition ramp duration in seconds; initial values bypass the ramp. */
export const MIXER_GATE_RAMP_SECONDS = 0.005;

const GATE_RAMP_VAR = 'kMixGateStep';
const GATE_COMMIT_VAR = 'kMixGateCommit';
const GATE_BANK_VAR = 'kMixGateBank';

export interface BlueMixerGateContext {
  /** `live` emits engine-addressable two-bank gates; `fixed` bakes constants (disk). */
  readonly mode: 'live' | 'fixed';
  /** Runtime Score can change saved gate values without recompiling the mixer instrument. */
  readonly initializeFromBank?: boolean;
  readonly state: MixerGateState;
  readonly graph: MixerRouteGraph;
  readonly signature: string;
  /** Cloned Send object -> gate ordinal, aligned with graph edge walk order. */
  readonly sendGateOrdinals: Map<Send, number>;
  /** Route node ordinal -> final-output gate ordinal. */
  readonly outputGateOrdinals: Map<number, number>;
  /** Cloned channels in graph ordinal order (sources, render-ordered subs, master). */
  readonly orderedChannels: Channel[];
  /** Cloned channel -> graph ordinal. */
  readonly channelOrdinals: ReadonlyMap<Channel, number>;
}

/**
 * Builds the compile-time gate context for a mixer: route graph, gate state,
 * and the send/output ordinal maps the BlueMixer emitter uses. Returns null
 * when the mixer is disabled (no gates exist).
 */
export function buildBlueMixerGateContext(
  mixer: Mixer,
  mode: 'live' | 'fixed',
  initializeFromBank = false,
  ignoreEffectPositions = false,
): BlueMixerGateContext | null {
  if (!mixer.isEnabled()) return null;
  const graph = buildMixerRouteGraph(mixer);
  const state = computeMixerGateState(graph);

  const orderedChannels = [
    ...mixer.getAllSourceChannels(),
    ...sortSubChannelsForRendering(Array.from(mixer.getSubChannels())),
    mixer.getMaster(),
  ];
  const sendGateOrdinals = new Map<Send, number>();
  const outputGateOrdinals = new Map<number, number>();
  for (const edge of graph.edges) {
    const channel = orderedChannels[edge.sourceOrdinal];
    if (!channel) continue;
    if (edge.kind === 'send') {
      const chain = edge.chainKind === 'pre' ? channel.getPreEffects() : channel.getPostEffects();
      const item = chain[edge.chainIndex];
      if (item instanceof Send) sendGateOrdinals.set(item, edge.gateOrdinal);
    } else {
      outputGateOrdinals.set(edge.sourceOrdinal, edge.gateOrdinal);
    }
  }

  return {
    mode,
    initializeFromBank,
    state,
    graph,
    signature: getMixerRouteSignature(graph, ignoreEffectPositions),
    sendGateOrdinals,
    outputGateOrdinals,
    orderedChannels,
    channelOrdinals: new Map(orderedChannels.map((channel, ordinal) => [channel, ordinal])),
  };
}

export function buildCompiledMixerGateBindings(
  context: BlueMixerGateContext,
): CompiledMixerGateBindings {
  const nodes = context.graph.nodes;
  const gates: CompiledMixerGateBinding[] = context.graph.edges.map((edge) => {
    const node = nodes[edge.sourceOrdinal];
    const association = context.orderedChannels[edge.sourceOrdinal]?.getAssociation().trim() ?? '';
    let locator: CompiledMixerGateLocator;
    const channelIdentity = node.identity;
    if (edge.kind === 'send') {
      locator = {
        route: 'send',
        channelOrdinal: edge.sourceOrdinal,
        channelKind: node.kind,
        channelIdentity,
        entryIdentity: edge.entryIdentity,
        chainKind: edge.chainKind,
        chainIndex: edge.chainIndex,
        targetName: edge.targetName,
        association,
      };
    } else {
      locator = {
        route: 'output',
        channelOrdinal: edge.sourceOrdinal,
        channelKind: node.kind,
        channelIdentity,
        entryIdentity: edge.entryIdentity,
        association,
      };
    }
    return {
      ordinal: edge.gateOrdinal,
      bankSymbols: [
        `${MIXER_GATE_SYMBOL_PREFIX}${edge.gateOrdinal}_0`,
        `${MIXER_GATE_SYMBOL_PREFIX}${edge.gateOrdinal}_1`,
      ],
      initial: context.state.gates[edge.gateOrdinal] ?? 1,
      locator,
    };
  });
  return {
    signature: context.signature,
    commitChannel: MIXER_GATE_COMMIT_CHANNEL,
    appliedChannel: MIXER_GATE_APPLIED_CHANNEL,
    gates,
  };
}

/**
 * Engine-addressable channel declarations for both gate banks and the
 * commit/applied tokens. Both banks start at the desired initial targets so
 * bank selection (commit token modulo two) is audible-safe from the first
 * control cycle.
 */
export function buildMixerGateInitStatements(bindings: CompiledMixerGateBindings): string {
  const lines: string[] = [];
  const declare = (name: string, value: number) => {
    lines.push(`${name} init ${formatBlueNumber(value)}`);
    lines.push(`${name} chnexport "${name}", 3`);
  };
  for (const gate of bindings.gates) {
    declare(gate.bankSymbols[0], gate.initial);
    declare(gate.bankSymbols[1], gate.initial);
  }
  declare(MIXER_GATE_COMMIT_CHANNEL, 0);
  declare(MIXER_GATE_APPLIED_CHANNEL, 0);
  return lines.join('\n');
}

/**
 * Emits the per-cycle gate preamble for the BlueMixer instrument: the shared
 * 5 ms ramp step, one-per-cycle bank selection from the commit token, and
 * per-gate clamped linear transitions. Per-gate states are i-time
 * initialized at their targets, so startup never ramps or leaks muted audio.
 */
function emitGatePreamble(
  context: BlueMixerGateContext,
  lines: string[],
  routing?: LiveMixerPlan,
): void {
  if (context.mode !== 'live') return;
  lines.push(`${GATE_RAMP_VAR} init ksmps / (${MIXER_GATE_RAMP_SECONDS} * sr)`);
  lines.push(`${GATE_COMMIT_VAR} = ${MIXER_GATE_COMMIT_CHANNEL}`);
  lines.push(`${GATE_BANK_VAR} = (${GATE_COMMIT_VAR} % 2)`);
  for (const edge of context.graph.edges) {
    const stateVar = gateStateVar(edge.gateOrdinal);
    const initial = context.initializeFromBank
      ? `i(${MIXER_GATE_SYMBOL_PREFIX}${edge.gateOrdinal}_0)`
      : (context.state.gates[edge.gateOrdinal] ?? 1);
    lines.push(`${stateVar} init ${initial}`);
    const bankTarget =
      `(${GATE_BANK_VAR} == 0 ? ` +
      `${MIXER_GATE_SYMBOL_PREFIX}${edge.gateOrdinal}_0 : ` +
      `${MIXER_GATE_SYMBOL_PREFIX}${edge.gateOrdinal}_1)`;
    if (routing) {
      if (edge.kind === 'output') {
        const slot = routing.sites.get(context.orderedChannels[edge.sourceOrdinal]!)! / 2;
        lines.push(
          `kMixGateKind, kMixGateLevel, kMixGatePan, kMixGateTarget blueMixerRouteControls ${slot}`,
        );
      } else {
        const token = liveMixerEffectCapacity + edge.gateOrdinal;
        lines.push(
          `kMixGateDestination, kMixGateAmount, kMixGateTarget blueMixerRouteSend ${token}`,
        );
      }
      lines.push(`kMixGateTarget = kMixRouteChanged == 0 ? ${bankTarget} : kMixGateTarget`);
    }
    lines.push(
      `${stateVar} += limit(${routing ? 'kMixGateTarget' : bankTarget} - ${stateVar}, ` +
        `-${GATE_RAMP_VAR}, ${GATE_RAMP_VAR})`,
    );
  }
}

export function buildCompiledPannerBindings(mixer: Mixer): CompiledPannerBindings {
  const orderedChannels = [
    ...mixer.getAllSourceChannels(),
    ...sortSubChannelsForRendering(Array.from(mixer.getSubChannels())),
    mixer.getMaster(),
  ];
  const channels: CompiledChannelPannerBinding[] = orderedChannels.map((channel, ordinal) => {
    const kind: 'source' | 'sub' | 'master' =
      channel === mixer.getMaster()
        ? 'master'
        : mixer.getSubChannels().includes(channel)
          ? 'sub'
          : 'source';
    const channelIdentity = channel.getRuntimeIdentity();
    return {
      channelIdentity,
      channelOrdinal: ordinal,
      channelKind: kind,
      modeChannel: `gk_blue_pan_mode_${ordinal}`,
      widthVar: channel.getPanWidthParameter().getCompilationVarName() || undefined,
      dualLeftVar: channel.getDualPanLeftParameter().getCompilationVarName() || undefined,
      dualRightVar: channel.getDualPanRightParameter().getCompilationVarName() || undefined,
    };
  });

  return {
    signature: 'panner-signature',
    scoreLawChannel: SCORE_PAN_LAW_CHANNEL,
    scoreBoostChannel: SCORE_PAN_BOOST_CHANNEL,
    channels,
  };
}

export function buildPannerInitStatements(
  blueData: BlueData,
  bindings: CompiledPannerBindings,
  mixer: Mixer = blueData.getMixer(),
): string {
  const lines: string[] = [];
  const lawDb = mixer.getPanLawDb();
  const boost = mixer.isPanOffCenterBoost() ? 1 : 0;

  lines.push(`${bindings.scoreLawChannel} init ${formatBlueNumber(lawDb)}`);
  lines.push(`${bindings.scoreLawChannel} chnexport "${bindings.scoreLawChannel}", 3`);
  lines.push(`${bindings.scoreBoostChannel} init ${boost}`);
  lines.push(`${bindings.scoreBoostChannel} chnexport "${bindings.scoreBoostChannel}", 3`);

  const orderedChannels = [
    ...mixer.getAllSourceChannels(),
    ...sortSubChannelsForRendering(Array.from(mixer.getSubChannels())),
    mixer.getMaster(),
  ];

  for (const b of bindings.channels) {
    const ch = orderedChannels[b.channelOrdinal];
    const initialMode = ch ? stereoPanModeToNumber(ch.getStereoPanMode()) : 0;
    lines.push(`${b.modeChannel} init ${initialMode}`);
    lines.push(`${b.modeChannel} chnexport "${b.modeChannel}", 3`);
  }

  return lines.join('\n');
}

function gateStateVar(ordinal: number): string {
  return `kMixGateState_${ordinal}`;
}

/** Signal multiplier expression for a gate; empty string when ungated. */
function gateMultiplierExpr(
  context: BlueMixerGateContext,
  gateOrdinal: number,
  performed = false,
): string {
  if (performed && gateOrdinal >= 0) return ` * kRefGate${gateOrdinal}`;
  if (context.mode === 'live') {
    return ` * ${gateStateVar(gateOrdinal)}`;
  }
  // Fixed (disk) gates: bake the constant, and only when it silences the
  // route so ordinary projects keep their exact legacy CSD text.
  return (context.state.gates[gateOrdinal] ?? 1) === 1 ? '' : ' * 0';
}

/** In-place output gate lines; empty when the output route stays open. */
function emitOutputGate(
  context: BlueMixerGateContext,
  channelOrdinal: number,
  signalVars: string[],
  lines: string[],
  performed = false,
): void {
  const gateOrdinal = context.outputGateOrdinals.get(channelOrdinal);
  if (gateOrdinal === undefined) return;
  const multiplier = gateMultiplierExpr(context, gateOrdinal, performed);
  if (multiplier === '') return;
  for (const signalVar of signalVars) {
    lines.push(`${signalVar} = ${signalVar}${multiplier}`);
  }
}

// A move may change the input of a stateful processor. Evaluate it exactly
// once, then cancel the output step and ramp that correction to zero in 10 ms.
// Consecutive edits start at the last corrected sample, including across blocks.
function smoothMixerOutput(signals: string[], lines: string[]): void {
  lines.push(
    'iBlueRampLast = max(1, round(sr * 0.010) - 1)',
    'kBlueRampAge init iBlueRampLast',
    'aBlueRampPhase phasor sr / ksmps',
  );
  for (const lane of signals.keys()) {
    lines.push(`kBlueLast${lane} init 0`, `kBlueOffset${lane} init 0`);
  }
  lines.push('if kBlueSmoothTopology == 1 then', 'kBlueRampAge = 0');
  for (const [lane, signal] of signals.entries())
    lines.push(`kBlueOffset${lane} = kBlueLast${lane} - ${signal}[0]`);
  lines.push(
    'endif',
    'if kBlueRampAge < iBlueRampLast then',
    'aBlueRampIndex = int(aBlueRampPhase * ksmps + 0.5) % ksmps',
    'aBlueRamp = limit((iBlueRampLast - kBlueRampAge - aBlueRampIndex) / iBlueRampLast, 0, 1)',
  );
  for (const [lane, signal] of signals.entries())
    lines.push(`${signal} += kBlueOffset${lane} * aBlueRamp`);
  lines.push('kBlueRampAge += ksmps', 'endif');
  for (const [lane, signal] of signals.entries())
    lines.push(`kBlueLast${lane} = ${signal}[ksmps - 1]`);
}

// The channel can switch pan laws as the last stereo processor fades out.
function observePanLayout(site: number, stereo: string, lines: string[]): void {
  const last = `kBlueStereoLast${site}`;
  lines.push(
    `${last} init -1`,
    `kBlueStereoNow = (${stereo}) ? 1 : 0`,
    `if ${last} >= 0 && ${last} != kBlueStereoNow then`,
    'kBlueSmoothTopology = 1',
    'endif',
    `${last} = kBlueStereoNow`,
  );
}

/**
 * Rebuild the performed routing from authored snapshots in one stock orchestra.
 * Each interval gets its saved strip order. Processor calls stay in their one
 * persistent block, shared by all placement sites via the reference jumps.
 */
function generatePerformedRouting(
  data: BlueData,
  mixer: Mixer,
  ids: ReadonlyMap<Channel, number>,
  width: number,
  compileData: CompileData,
  program: PerformedMixerProgram,
): string {
  const lines = [
    '\tinstr BlueMixer\t;Blue Mixer Instrument',
    ...program.preamble(),
    ...program.gatePreamble(MIXER_GATE_RAMP_SECONDS),
  ];
  const startup = [...mixer.getAllSourceChannels(), ...mixer.getSubChannels(), mixer.getMaster()];
  const startupById = new Map(startup.map((channel) => [channel.getRuntimeIdentity(), channel]));
  const master = mixer.getMaster().getRuntimeIdentity();
  const ingress = new Map<number, string[]>();
  const known = new Map<string, number>();
  for (const channel of startup) {
    const id = channel.getRuntimeIdentity();
    // Render-time source generation can allocate a new empty strip. It has no
    // authored route changes or direct ingress in the accepted history.
    if (!program.hasRouteSlot(channel)) continue;
    const slot = program.routeSlot(channel);
    const channelId = ids.get(channel);
    const signals =
      id === master || mixer.getSubChannels().includes(channel)
        ? getSubChannelSignalVars(data, id === master ? 'Master' : channel.getName(), width)
        : channelId === undefined
          ? []
          : getSourceSignalVars(data, channelId, width);
    ingress.set(slot, signals);
    known.set(id, slot);
  }
  const signals = (slot: number) =>
    Array.from({ length: width }, (_, lane) => `aRefBus${slot}_${lane}`);

  for (let slot = 0; slot < program.routeSlotCount; slot++) {
    for (const [lane, signal] of signals(slot).entries()) {
      lines.push(`${signal} = ${ingress.get(slot)?.[lane] ?? 0}`);
    }
  }
  program.visitRouteIntervals((channels, index, condition) => {
    lines.push(`if ${condition} then`);
    const returns = new Map(
      channels
        .filter(
          (channel) =>
            !startupById.has(channel.getRuntimeIdentity()) ||
            mixer.getSubChannels().includes(startupById.get(channel.getRuntimeIdentity())!),
        )
        .map((channel) => [channel.getName(), program.routeSlot(channel)]),
    );
    returns.set('Master', known.get(master)!);
    returns.set('master', known.get(master)!);
    const addTo = (name: string, inputs: readonly string[], gain?: string) => {
      const target = returns.get(name || 'Master');
      if (target === undefined)
        throw new Error('The performed reference lost a mixer destination.');
      for (const [lane, destination] of signals(target).entries()) {
        lines.push(`${destination} += ${inputs[lane]}${gain ? ` * ${gain}` : ''}`);
      }
    };

    for (const channel of channels) {
      const id = channel.getRuntimeIdentity();
      const existing = startupById.get(id);
      const slot = program.routeSlot(channel);
      const bus = signals(slot);
      const chain = (post: boolean) => {
        program.emitSite(
          slot * 2 + (post ? 1 : 0),
          bus,
          lines,
          (send) => {
            addTo(send.getSendChannel(), bus, program.routeSendGain(send));
          },
          index,
        );
      };
      chain(false);
      const level = channel.getLevelParameter();
      const fixedLevel = level.isAutomationEnabled() ? level.getFixedValue() : channel.getLevel();
      const levelControl =
        (level.isAutomationEnabled() && existing?.getLevelParameter().getCompilationVarName()) ||
        String(fixedLevel === -Infinity ? -10000 : fixedLevel);
      // The live mixer uses the k-rate Csound ampdb implementation, which
      // can round differently from a gain precomputed by JavaScript.
      lines.push('kRefLevel = ' + levelControl, 'kRefLevelGain = ampdb(kRefLevel)');
      for (const signal of bus) lines.push(`${signal} *= kRefLevelGain`);
      chain(true);

      if (compileData.isPanningEnabled() && width === 2) {
        const source = existing && mixer.getAllSourceChannels().includes(existing);
        const layout = source
          ? resolveChannelLayout(data, existing, compileData.getAudioLayoutManifest(), true)
          : 'stereo-or-unknown';
        const bindings = { startup: existing };
        if (layout === 'mono') {
          const pre = slot * 2;
          observePanLayout(pre, `kRefStereo${pre} != 0 || kRefStereo${pre + 1} != 0`, lines);
          lines.push(`if kRefStereo${pre} == 0 && kRefStereo${pre + 1} == 0 then`);
          applyChannelPan(data, bus, channel, 'mono', lines, false, null, bindings);
          lines.push('else');
          applyChannelPan(data, bus, channel, 'stereo-or-unknown', lines, false, null, bindings);
          lines.push('endif');
        } else {
          applyChannelPan(data, bus, channel, layout, lines, false, null, bindings);
        }
      }
      const gate = program.routeOutputGate(channel);
      for (const signal of bus) lines.push(`${signal} *= ${gate}`);
      if (id !== master) addTo(channel.getOutChannel(), bus);
    }
    lines.push('endif');
  });
  const output = signals(known.get(master)!);
  smoothMixerOutput(output, lines);
  lines.push(`outc ${output.join(', ')}`);
  const cleared = [...ingress.values()].flat();
  for (let first = 0; first < cleared.length; first += 1998) {
    lines.push(`clear ${cleared.slice(first, first + 1998).join(', ')}`);
  }
  program.wrapInstrument(lines);
  return [...lines, '', '\tendin', ''].join('\n');
}

/**
 * Generate the BlueMixer instrument.
 * Routes audio through volumes, sends, effect UDOs, and outputs via outc.
 * With a gate context (Spec 111), every send tap and every channel output is
 * gated after local processing, and output meters read the gated signal.
 */
export function generateBlueMixer(
  blueData: BlueData,
  sourceChannels: Channel[],
  subChannels: Channel[],
  channelIdAssignments: Map<Channel, number>,
  nchnls: number,
  effectIdMap: Map<Effect, number>,
  compileData: CompileData,
  mixer: Mixer = blueData.getMixer(),
  emitMetering = false,
  gateContext: BlueMixerGateContext | null = null,
  prunedTrackIds?: ReadonlySet<string>,
  livePlan?: LiveMixerPlan,
  performed?: PerformedMixerProgram,
): string {
  if (performed?.routingChanged)
    return generatePerformedRouting(
      blueData,
      mixer,
      channelIdAssignments,
      nchnls,
      compileData,
      performed,
    );
  const lines: string[] = [];
  const panningEnabled = compileData.isPanningEnabled();
  const layoutManifest = compileData.getAudioLayoutManifest();
  const routing = livePlan?.manifest.routing ? livePlan : undefined;
  const routedSignals = liveMixerAudioVars('Route', nchnls);
  const stripSlot = (channel: Channel) => routing!.sites.get(channel)! / 2;
  let routeBranch = 'if';
  const openRoutedStrip = (channel: Channel) => {
    lines.push(`${routeBranch} kMixRouteSlot == ${stripSlot(channel)} then`);
    routeBranch = 'elseif';
  };

  lines.push('\tinstr BlueMixer\t;Blue Mixer Instrument');
  if (performed) lines.push(...performed.preamble());
  if (livePlan) lines.push('kBlueSmoothTopology blueMixerTopologyChanged');
  if (livePlan?.manifest.coldInstrumentBank) lines.push('kMixColdOk = 1');
  const performedChannels = performed ? [...sourceChannels, ...subChannels, mixer.getMaster()] : [];
  const performedSends = new Map<string, Send>();
  for (const channel of performedChannels) {
    for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
      if (entry instanceof Send) performedSends.set(entry.getRuntimeIdentity(), entry);
    }
  }

  const applyChain = (channel: Channel, chain: 'pre' | 'post', signalVars: string[]) => {
    const entries = chain === 'pre' ? channel.getPreEffects() : channel.getPostEffects();
    if (performed) {
      const site = performedChannels.indexOf(channel) * 2 + (chain === 'post' ? 1 : 0);
      performed.emitSite(site, signalVars, lines, (send) => {
        const startup = performedSends.get(send.getRuntimeIdentity());
        if (!startup) throw new Error('The performed mixer send was not in the startup graph.');
        emitSend(blueData, startup, signalVars, lines, gateContext, true);
      });
    } else if (livePlan) {
      const site = livePlan.sites.get(channel)! + (chain === 'post' ? 1 : 0);
      emitLiveEffectsChain(
        blueData,
        site,
        entries,
        signalVars,
        lines,
        livePlan,
        gateContext!,
        routing !== undefined,
      );
    } else {
      applyEffectsChain(blueData, entries, signalVars, effectIdMap, lines, gateContext);
    }
  };

  let meterVarCounter = 0;
  const nextMeterVarId = () => meterVarCounter++;

  if (emitMetering) {
    lines.push('kMeterSamples init 0');
    lines.push('kMeterWindow = sr / 30');
    lines.push('kMeterSamples += ksmps');
    lines.push('if kMeterSamples >= kMeterWindow then');
    lines.push('  kMeterTrig = 1');
    lines.push('  kMeterSamples = 0');
    lines.push('else');
    lines.push('  kMeterTrig = 0');
    lines.push('endif');
  }

  if (routing) lines.push('kMixRouteChanged blueMixerRouteBegin');
  if (performed) lines.push(...performed.gatePreamble(MIXER_GATE_RAMP_SECONDS));
  else if (gateContext) emitGatePreamble(gateContext, lines, routing);

  if (routing) {
    const gatesBySend = new Map(
      [...gateContext!.sendGateOrdinals].map(
        ([send, ordinal]) => [send.getRuntimeIdentity(), gateStateVar(ordinal)] as const,
      ),
    );
    emitRoutingSendBindings(
      routing.manifest.routing!,
      lines,
      (id) => gatesBySend.get(id),
      GATE_RAMP_VAR,
    );
    for (const channel of sourceChannels) {
      const channelId = channelIdAssignments.get(channel);
      if (channelId !== undefined)
        emitRoutingInput(
          stripSlot(channel),
          getSourceSignalVars(blueData, channelId, nchnls),
          lines,
        );
    }
    for (const channel of [...subChannels, mixer.getMaster()]) {
      emitRoutingInput(
        stripSlot(channel),
        getSubChannelSignalVars(
          blueData,
          channel === mixer.getMaster() ? 'Master' : channel.getName(),
          nchnls,
        ),
        lines,
      );
    }
    lines.push('kMixRouteCount blueMixerRouteCount', 'kMixRouteOrdinal = 0');
    lines.push('while kMixRouteOrdinal < kMixRouteCount do');
    lines.push('kMixRouteSlot blueMixerRouteSlot kMixRouteOrdinal');
    for (const [lane, signal] of routedSignals.entries()) {
      lines.push(`${signal} blueMixerRouteRead kMixRouteSlot, ${lane}`);
    }
  }

  // Process each source channel
  for (const channel of sourceChannels) {
    const channelId = channelIdAssignments.get(channel);
    if (channelId === undefined) continue;
    if (gateContext?.mode === 'fixed' && prunedTrackIds?.has(channel.getAssociation())) continue;
    const signalVars = routing ? routedSignals : getSourceSignalVars(blueData, channelId, nchnls);
    if (routing) openRoutedStrip(channel);

    applyChain(channel, 'pre', signalVars);
    applyChannelLevel(blueData, signalVars, channel.getLevelParameter(), channel.getLevel(), lines);
    applyChain(channel, 'post', signalVars);
    if (panningEnabled && nchnls === 2) {
      const layout = resolveChannelLayout(
        blueData,
        channel,
        layoutManifest,
        livePlan !== undefined || performed !== undefined,
      );
      const mode = gateContext
        ? `${PAN_MODE_CHANNEL_PREFIX}${channelOrdinalOf(gateContext, channel)}`
        : null;
      if (livePlan && layout === 'mono') {
        const pre = livePlan.sites.get(channel)!;
        lines.push(`kMixStereo blueMixerStereo ${pre}, ${pre + 1}`);
        observePanLayout(pre, 'kMixStereo != 0', lines);
        lines.push('if kMixStereo == 0 then');
        applyChannelPan(blueData, signalVars, channel, 'mono', lines, true, mode);
        lines.push('else');
        applyChannelPan(blueData, signalVars, channel, 'stereo-or-unknown', lines, true, mode);
        lines.push('endif');
      } else if (performed && layout === 'mono') {
        const pre = performedChannels.indexOf(channel) * 2;
        observePanLayout(pre, `kRefStereo${pre} != 0 || kRefStereo${pre + 1} != 0`, lines);
        lines.push(`if kRefStereo${pre} == 0 && kRefStereo${pre + 1} == 0 then`);
        applyChannelPan(blueData, signalVars, channel, 'mono', lines);
        lines.push('else');
        applyChannelPan(blueData, signalVars, channel, 'stereo-or-unknown', lines);
        lines.push('endif');
      } else {
        applyChannelPan(
          blueData,
          signalVars,
          channel,
          layout,
          lines,
          gateContext?.mode === 'live',
          mode,
        );
      }
    }
    if (gateContext) {
      emitOutputGate(
        gateContext,
        channelOrdinalOf(gateContext, channel),
        signalVars,
        lines,
        performed !== undefined,
      );
    }
    if (emitMetering) {
      emitMeterTaps(String(channelId), signalVars, lines, nextMeterVarId);
    }
    if (routing) emitRoutingOutput(signalVars, lines);
    else
      routeChannelOutput(blueData, signalVars, channel.getOutChannel(), channel.getName(), lines);
  }

  // Process sub-channels
  const subMeterKeys = emitMetering
    ? buildSubChannelMeterKeys(routing ? Array.from(mixer.getSubChannels()) : subChannels)
    : null;
  for (const subChannel of subChannels) {
    const signalVars = routing
      ? routedSignals
      : getSubChannelSignalVars(blueData, subChannel.getName(), nchnls);
    if (routing) openRoutedStrip(subChannel);

    applyChain(subChannel, 'pre', signalVars);
    applyChannelLevel(
      blueData,
      signalVars,
      subChannel.getLevelParameter(),
      subChannel.getLevel(),
      lines,
    );
    applyChain(subChannel, 'post', signalVars);
    if (panningEnabled && nchnls === 2) {
      applyChannelPan(
        blueData,
        signalVars,
        subChannel,
        'stereo-or-unknown',
        lines,
        gateContext?.mode === 'live',
        gateContext
          ? `${PAN_MODE_CHANNEL_PREFIX}${channelOrdinalOf(gateContext, subChannel)}`
          : null,
      );
    }
    if (gateContext) {
      emitOutputGate(
        gateContext,
        channelOrdinalOf(gateContext, subChannel),
        signalVars,
        lines,
        performed !== undefined,
      );
    }
    if (emitMetering) {
      const subKey =
        subMeterKeys?.get(subChannel) ?? `sub_${mixerSubChannelAlias(subChannel.getName())}`;
      emitMeterTaps(subKey, signalVars, lines, nextMeterVarId);
    }
    if (routing) emitRoutingOutput(signalVars, lines);
    else
      routeChannelOutput(
        blueData,
        signalVars,
        subChannel.getOutChannel(),
        subChannel.getName(),
        lines,
      );
  }

  const masterChannel = mixer.getMaster();
  const masterIngress = getSubChannelSignalVars(blueData, 'Master', nchnls);
  const masterVars = routing ? routedSignals : masterIngress;
  if (routing) openRoutedStrip(masterChannel);
  applyChain(masterChannel, 'pre', masterVars);
  applyChannelLevel(
    blueData,
    masterVars,
    masterChannel.getLevelParameter(),
    masterChannel.getLevel(),
    lines,
  );
  applyChain(masterChannel, 'post', masterVars);
  if (panningEnabled && nchnls === 2) {
    applyChannelPan(
      blueData,
      masterVars,
      masterChannel,
      'stereo-or-unknown',
      lines,
      gateContext?.mode === 'live',
      gateContext
        ? `${PAN_MODE_CHANNEL_PREFIX}${channelOrdinalOf(gateContext, masterChannel)}`
        : null,
    );
  }
  if (gateContext) {
    emitOutputGate(
      gateContext,
      channelOrdinalOf(gateContext, masterChannel),
      masterVars,
      lines,
      performed !== undefined,
    );
  }
  if (livePlan || performed) smoothMixerOutput(masterVars, lines);
  if (emitMetering) {
    emitMeterTaps('sub_Master', masterVars, lines, nextMeterVarId);
  }
  lines.push(`outc ${masterVars.join(', ')}`);

  if (routing) {
    lines.push('else');
    const emitReturnChain = (post: boolean) => {
      const chainSite = post ? 'kMixRouteSlot * 2 + 1' : 'kMixRouteSlot * 2';
      lines.push(`kMixRouteSite = ${chainSite}`);
      emitLiveEffectsChain(
        blueData,
        'kMixRouteSite',
        new EffectsChain(),
        routedSignals,
        lines,
        routing,
        gateContext!,
        true,
      );
    };
    emitReturnChain(false);
    lines.push(
      'kMixRouteKind, kMixRouteLevel, kMixRoutePan, kMixRouteGate blueMixerRouteControls kMixRouteSlot',
    );
    lines.push('kMixRouteLevelGain = ampdb(kMixRouteLevel)');
    for (const signal of routedSignals) lines.push(`${signal} *= kMixRouteLevelGain`);
    emitReturnChain(true);
    if (panningEnabled && nchnls === 2) {
      emitDynamicStereoModePanLines(routedSignals, '0', 'kMixRoutePan', '1', '0', '1', lines);
    }
    for (const [lane, signal] of routedSignals.entries()) {
      lines.push(`${signal} *= kMixRouteGate`);
      if (emitMetering)
        lines.push(`blueMixerRouteMeter kMixRouteSlot, ${lane}, ${signal}, kMeterTrig`);
    }
    emitRoutingOutput(routedSignals, lines);
    lines.push('endif', 'kMixRouteOrdinal += 1', 'od');
  }

  if (gateContext && gateContext.mode === 'live') {
    // Echo the sampled commit token after bank selection so the engine can
    // observe which values this control cycle actually used.
    lines.push(`${MIXER_GATE_APPLIED_CHANNEL} = ${GATE_COMMIT_VAR}`);
  }

  // Clear all audio variables: one batched clear over the exact ordered set
  // the per-variable loops previously reset (Spec 118). Includes sources
  // skipped by disk pruning; an empty collection emits no statement; lists
  // beyond the supported-runtime argument limit split into deterministic
  // bounded groups preserving order.
  const clearVars: string[] = [];
  for (const channel of sourceChannels) {
    const channelId = channelIdAssignments.get(channel);
    if (channelId === undefined) continue;
    clearVars.push(...getSourceSignalVars(blueData, channelId, nchnls));
  }
  for (const subChannel of subChannels) {
    clearVars.push(...getSubChannelSignalVars(blueData, subChannel.getName(), nchnls));
  }
  clearVars.push(...masterIngress);
  // Csound 7.1 rejects input counts >= VARGMAX (1999).
  const CLEAR_MAX_ARGS = 1998;
  for (let start = 0; start < clearVars.length; start += CLEAR_MAX_ARGS) {
    lines.push(`clear ${clearVars.slice(start, start + CLEAR_MAX_ARGS).join(', ')}`);
  }

  if (lines.some((line) => line.includes('$BLUE_MIXER_CALC_PAN_GAINS('))) {
    const lawExpr =
      gateContext?.mode === 'live' ? SCORE_PAN_LAW_CHANNEL : String(mixer.getPanLawDb());
    const boostExpr =
      gateContext?.mode === 'live'
        ? SCORE_PAN_BOOST_CHANNEL
        : mixer.isPanOffCenterBoost()
          ? '1'
          : '0';
    lines.splice(
      1,
      0,
      `if ${boostExpr} != 0 && ${lawExpr} != 0 then`,
      `  k_pan_boost_amount = pow(10, abs(${lawExpr}) / 20) - 1`,
      'else',
      '  k_pan_boost_amount = 0',
      'endif',
    );
  }

  if (livePlan?.manifest.coldInstrumentBank) {
    lines.push('if kMixColdOk == 1 then', 'kMixComplete blueMixerEnd', 'endif');
  } else if (livePlan) {
    lines.push('kMixComplete blueMixerEnd');
  }
  if (performed) performed.wrapInstrument(lines);
  lines.push('');
  lines.push('\tendin');
  lines.push('');

  return lines.join('\n');
}

/** Graph ordinal of a cloned channel within the gate context. */
function channelOrdinalOf(context: BlueMixerGateContext, channel: Channel): number {
  return context.channelOrdinals.get(channel) ?? -1;
}

function liveMixerAudioVars(prefix: string, count: number): string[] {
  return Array.from({ length: count }, (_, index) => `aMix${prefix}${index + 1}`);
}

function emitLiveMixerStorage(plan: LiveMixerPlan): string {
  const { manifest } = plan;
  const inputs = liveMixerAudioVars('In', manifest.channelCount);
  const outputs = liveMixerAudioVars('Wet', manifest.channelCount);
  const lines = [
    'igoto LiveMixerStartup',
    'kgoto LiveMixerStarted',
    'LiveMixerStartup:',
    'iMixAttached blueMixerBind',
    `objects:Opcode[] init ${liveMixerEffectCapacity}`,
    ...inputs.map((input) => `${input} init 0`),
  ];
  for (const { entries } of manifest.sites) {
    for (const entry of entries) {
      if (entry.kind !== 'effect' || entry.slot === null) continue;
      lines.push(`objects[${entry.slot}] create opcoderef("${entry.opcode}")`);
      lines.push(`${outputs.join(', ')} init objects[${entry.slot}], ${inputs.join(', ')}`);
    }
  }
  lines.push('LiveMixerStarted:');
  return lines.join('\n') + '\n';
}

function emitLiveEffectsChain(
  blueData: BlueData,
  site: number | string,
  chain: EffectsChain,
  signalVars: string[],
  lines: string[],
  livePlan: LiveMixerPlan,
  gateContext: BlueMixerGateContext,
  scheduledRouting = false,
): void {
  const inputs = liveMixerAudioVars('In', signalVars.length);
  const outputs = liveMixerAudioVars('Wet', signalVars.length);
  const sends = chain.filter(
    (entry): entry is Send => entry instanceof Send && livePlan.sends.has(entry),
  );

  if (scheduledRouting && typeof site === 'number') lines.push(`kMixRouteSite = ${site}`);
  const address = scheduledRouting ? 'kMixRouteSite' : site;
  lines.push(
    `kMixCount ${scheduledRouting ? 'blueMixerRouteChainCount' : 'blueMixerCount'} ${address}`,
  );
  lines.push('kMixOrdinal = 0');
  lines.push('while kMixOrdinal < kMixCount do');
  const entryOp = scheduledRouting ? 'blueMixerRouteChainEntry' : 'blueMixerEntry';
  lines.push(`kMixEntry, kMixMode, kMixElapsed, kMixHeldGain ${entryOp} ${address}, kMixOrdinal`);
  const warm = `kMixEntry >= 0 && kMixEntry < ${liveMixerEffectCapacity}`;
  const cold = `kMixEntry <= -2 && kMixEntry >= -${1 + liveMixerColdSlots}`;
  const coldInstrOffset = 2 + liveMixerColdSlots;
  const coldInstr = `kMixEntry <= -${coldInstrOffset} && kMixEntry >= -${1 + 2 * liveMixerColdSlots}`;
  const effectEntries = [
    livePlan.coldBank && cold,
    livePlan.manifest.coldInstrumentBank && coldInstr,
  ].filter(Boolean);
  lines.push(
    `if ${effectEntries.length ? [warm, ...effectEntries].map((part) => `(${part})`).join(' || ') : warm} then`,
  );

  // Both paths must see the same live input throughout a wet/dry transition.
  for (const [channel, input] of inputs.entries()) lines.push(`${input} = ${signalVars[channel]}`);
  if (livePlan.coldBank) lines.push('if kMixEntry >= 0 then');
  lines.push(`${outputs.join(', ')} perf objects[kMixEntry], ${inputs.join(', ')}`);
  if (livePlan.coldBank) {
    lines.push(
      livePlan.manifest.coldInstrumentBank ? `elseif ${cold} then` : 'else',
      'kMixColdSlot = -2 - kMixEntry',
    );
    for (let slot = 0; slot < liveMixerColdSlots; slot++) {
      lines.push(
        `${slot === 0 ? 'if' : 'elseif'} kMixColdSlot == ${slot} then`,
        `${outputs.join(', ')} perf blueMixerCold${slot}, ${inputs.join(', ')}`,
      );
    }
    lines.push('endif');
    if (livePlan.manifest.coldInstrumentBank) {
      lines.push('else', `kMixColdSlot = -${coldInstrOffset} - kMixEntry`);
      for (let slot = 0; slot < liveMixerColdSlots; slot++) {
        lines.push(`${slot === 0 ? 'if' : 'elseif'} kMixColdSlot == ${slot} then`);
        for (const [lane, input] of inputs.entries())
          lines.push(`gaBlueMixerColdIn${lane + 1}_${slot} = ${input}`);
        lines.push(`kMixColdStatus perf blueMixerColdInstr${slot}`);
        for (const [lane, output] of outputs.entries())
          lines.push(`${output} = gaBlueMixerColdOut${lane + 1}_${slot}`);
      }
      lines.push('endif', 'if kMixColdStatus != 0 then', 'kMixColdOk = 0');
      for (const [lane, output] of outputs.entries()) lines.push(`${output} = ${inputs[lane]}`);
      lines.push('endif');
    }
    lines.push('endif');
  }

  lines.push('if kMixMode == 0 then');
  for (const [channel, output] of outputs.entries())
    lines.push(`${signalVars[channel]} = ${output}`);
  lines.push('else');
  lines.push('aMixGain blueMixerGain kMixMode, kMixElapsed, kMixHeldGain');
  for (const [channel, output] of outputs.entries()) {
    const dry = signalVars[channel];
    lines.push(`${dry} = ${dry} + (${output} - ${dry}) * aMixGain`);
  }
  lines.push('endif');

  if (scheduledRouting) {
    lines.push(`elseif kMixEntry >= ${liveMixerEffectCapacity} then`);
    emitRoutingSend(Boolean(livePlan.manifest.routing?.sends.length), signalVars, lines);
  } else if (sends.length) {
    for (const send of sends) {
      lines.push(`elseif kMixEntry == ${livePlan.sends.get(send)} then`);
      emitSend(blueData, send, signalVars, lines, gateContext);
    }
  }
  lines.push('endif', 'kMixOrdinal += 1', 'od');
}

function applyEffectsChain(
  blueData: BlueData,
  chain: EffectsChain,
  signalVars: string[],
  effectIdMap: Map<Effect, number>,
  lines: string[],
  gateContext: BlueMixerGateContext | null = null,
): void {
  for (const item of chain) {
    if (item instanceof Effect) {
      if (!item.isEnabled()) {
        continue;
      }

      const effectId = effectIdMap.get(item);
      if (effectId === undefined) {
        continue;
      }

      if (item.getStyle() === UDOStyle.MODERN) {
        lines.push(`${signalVars.join(', ')} = blueEffect${effectId}(${signalVars.join(', ')})`);
      } else {
        lines.push(`${signalVars.join(', ')}\tblueEffect${effectId}\t${signalVars.join(', ')}`);
      }
      continue;
    }

    if (item.isEnabled()) emitSend(blueData, item, signalVars, lines, gateContext);
  }
}

function emitSend(
  blueData: BlueData,
  item: Send,
  signalVars: string[],
  lines: string[],
  gateContext: BlueMixerGateContext | null,
  performed = false,
): void {
  const targetName = item.getSendChannel() || 'Master';
  const amountExpr = getSendAmountExpression(blueData, item);
  const gateExpr = gateContext
    ? gateMultiplierExpr(gateContext, gateContext.sendGateOrdinals.get(item) ?? -1, performed)
    : '';

  if (
    (gateContext?.mode === 'live' || performed) &&
    gateExpr !== '' &&
    amountExpr !== '1' &&
    amountExpr !== '1.0'
  ) {
    // Spec 118: compute the amount × live-gate product once at k-rate at the
    // send tap and share it across the send's channels. The product is
    // emitted immediately before its accumulations, so it expires before any
    // later authored execution or the next send's reuse of the symbol.
    // Fixed (disk) gates keep their original baked text.
    lines.push(`kMixSendGain = ${amountExpr}${gateExpr}`);
    for (let i = 0; i < signalVars.length; i++) {
      const targetVar = getSubChannelVar(blueData, targetName, i);
      lines.push(`${targetVar}\t+=\t${signalVars[i]} * kMixSendGain`);
    }
    return;
  }

  for (let i = 0; i < signalVars.length; i++) {
    const targetVar = getSubChannelVar(blueData, targetName, i);
    lines.push(`${targetVar}\t+=\t${scaleSignal(blueData, signalVars[i], amountExpr)}${gateExpr}`);
  }
}

function applyChannelLevel(
  blueData: BlueData,
  signalVars: string[],
  levelParam: Parameter,
  fallbackLevel: number,
  lines: string[],
): void {
  const compilationVarName = levelParam.getCompilationVarName();
  if (compilationVarName) {
    lines.push(`ktempdb = ampdb(${compilationVarName})`);
    for (const signalVar of signalVars) {
      lines.push(`${signalVar} *= ktempdb`);
    }
    return;
  }

  const multiplier = Math.pow(10, fallbackLevel / 20);
  if (Math.abs(multiplier - 1.0) <= 0.0001) {
    return;
  }

  for (const signalVar of signalVars) {
    lines.push(`${signalVar} *= ${multiplier}`);
  }
}

function resolveChannelLayout(
  blueData: BlueData,
  channel: Channel,
  manifest?: AudioLayoutManifest | null,
  ignoreEffects = false,
): EffectiveTrackLayout {
  const hasEffects =
    !ignoreEffects &&
    (hasEnabledStereoGeneratingEffect(channel.getPreEffects()) ||
      hasEnabledStereoGeneratingEffect(channel.getPostEffects()));
  if (hasEffects) {
    return 'stereo-or-unknown';
  }

  const trackId = channel.getAssociation().trim();
  if (!trackId) {
    return 'stereo-or-unknown';
  }

  let matchedTrack: Track | undefined;
  let hasOtherItems = false;
  const score = blueData.getScore();
  for (const layerGroup of score) {
    if (layerGroup instanceof TrackLayerGroup) {
      for (const track of layerGroup) {
        if (track.getUniqueId() === trackId) {
          matchedTrack = track;
          break;
        }
      }
    }
    if (matchedTrack) break;
  }

  if (!matchedTrack) {
    return 'stereo-or-unknown';
  }

  if (matchedTrack.getInstrument() && matchedTrack.getInstrument()!.isEnabled()) {
    return 'stereo-or-unknown';
  }

  const clipPaths: string[] = [];
  for (const item of matchedTrack) {
    if (item instanceof AudioClip) {
      clipPaths.push(item.getAudioFile());
    } else {
      hasOtherItems = true;
    }
  }

  return resolveEffectiveTrackLayout(clipPaths, manifest, {
    hasStereoOrUnclassifiedSource: hasOtherItems,
    hasUpstreamEffects: hasEffects,
  });
}

function generateCsoundSourceLegGainExprs(
  posExpr: string,
  lawDb: PanLawDb,
  boost: boolean,
): [leftGainExpr: string, rightGainExpr: string] {
  let leftExpr: string;
  let rightExpr: string;
  switch (lawDb) {
    case 0:
      leftExpr = `min(1, 2 * (1 - ${posExpr}))`;
      rightExpr = `min(1, 2 * ${posExpr})`;
      break;
    case -3:
      leftExpr = `cos(1.5707963267948966 * ${posExpr})`;
      rightExpr = `sin(1.5707963267948966 * ${posExpr})`;
      break;
    case -4.5:
      leftExpr = `(0.46189768862683755 * cos(1.5707963267948966 * ${posExpr}) + 0.5381023113731624 * (1 - ${posExpr}))`;
      rightExpr = `(0.46189768862683755 * sin(1.5707963267948966 * ${posExpr}) + 0.5381023113731624 * ${posExpr})`;
      break;
    case -6:
      leftExpr = `(1 - ${posExpr})`;
      rightExpr = `${posExpr}`;
      break;
  }
  if (boost && lawDb !== 0) {
    const boostMult = Math.pow(10, Math.abs(lawDb) / 20) - 1.0;
    const boostExpr = `(1 + ${boostMult * 2} * abs(${posExpr} - 0.5))`;
    leftExpr = `(${leftExpr} * ${boostExpr})`;
    rightExpr = `(${rightExpr} * ${boostExpr})`;
  }
  return [leftExpr, rightExpr];
}

function emitStereoPanMatrixLines(
  signalVars: string[],
  aL: number,
  bL: number,
  aR: number,
  bR: number,
  lines: string[],
): void {
  if (
    Math.abs(aL - 1.0) < 0.0001 &&
    Math.abs(bL) < 0.0001 &&
    Math.abs(aR) < 0.0001 &&
    Math.abs(bR - 1.0) < 0.0001
  ) {
    return;
  }
  const inL = signalVars[0];
  const inR = signalVars[1];
  lines.push(`a_pan_in_l = ${inL}`);
  lines.push(`a_pan_in_r = ${inR}`);
  lines.push(`${inL} = ${aL} * a_pan_in_l + ${aR} * a_pan_in_r`);
  lines.push(`${inR} = ${bL} * a_pan_in_l + ${bR} * a_pan_in_r`);
}

function emitDynamicSourceLegGainLines(
  posExpr: string,
  leftVar: string,
  rightVar: string,
  lines: string[],
  lawExpr = SCORE_PAN_LAW_CHANNEL,
  boostExpr = SCORE_PAN_BOOST_CHANNEL,
): void {
  lines.push(
    `$BLUE_MIXER_CALC_PAN_GAINS(${posExpr}'${leftVar}'${rightVar}'${lawExpr}'${boostExpr})`,
  );
}

const BLUE_MIXER_CALC_PAN_GAINS_MACRO = `#define BLUE_MIXER_CALC_PAN_GAINS(POS'LEFT'RIGHT'LAW'BOOST) #
$LEFT = ($LAW == 0 ? min(1, 2 * (1 - ($POS))) : $LAW == -3 ? cos(1.5707963267948966 * ($POS)) : $LAW == -4.5 ? (0.46189768862683755 * cos(1.5707963267948966 * ($POS)) + 0.5381023113731624 * (1 - ($POS))) : (1 - ($POS)))
$RIGHT = ($LAW == 0 ? min(1, 2 * ($POS)) : $LAW == -3 ? sin(1.5707963267948966 * ($POS)) : $LAW == -4.5 ? (0.46189768862683755 * sin(1.5707963267948966 * ($POS)) + 0.5381023113731624 * ($POS)) : ($POS))
if $BOOST != 0 && $LAW != 0 then
  k_pan_boost = 1 + k_pan_boost_amount * 2 * abs(($POS) - 0.5)
  $LEFT *= k_pan_boost
  $RIGHT *= k_pan_boost
endif
#`;

function emitDynamicPanGains(
  leftExpr: string,
  rightExpr: string,
  lines: string[],
  lawExpr = SCORE_PAN_LAW_CHANNEL,
  boostExpr = SCORE_PAN_BOOST_CHANNEL,
): void {
  lines.push(`k_pan_pl = ${leftExpr}`);
  lines.push(`k_pan_pr = ${rightExpr}`);
  emitDynamicSourceLegGainLines('k_pan_pl', 'k_pan_al', 'k_pan_bl', lines, lawExpr, boostExpr);
  emitDynamicSourceLegGainLines('k_pan_pr', 'k_pan_ar', 'k_pan_br', lines, lawExpr, boostExpr);
}

function emitDynamicPanMatrixLines(
  signalVars: string[],
  leftExpr: string,
  rightExpr: string,
  lines: string[],
  lawExpr: string,
  boostExpr: string,
): void {
  emitDynamicPanGains(leftExpr, rightExpr, lines, lawExpr, boostExpr);
  lines.push(`a_pan_in_l = ${signalVars[0]}`);
  lines.push(`a_pan_in_r = ${signalVars[1]}`);
  lines.push(`${signalVars[0]} = k_pan_al * a_pan_in_l + k_pan_ar * a_pan_in_r`);
  lines.push(`${signalVars[1]} = k_pan_bl * a_pan_in_l + k_pan_br * a_pan_in_r`);
}

function emitDynamicStereoModePanLines(
  signalVars: string[],
  modeExpr: string,
  panExpr: string,
  widthExpr: string,
  dualLeftExpr: string,
  dualRightExpr: string,
  lines: string[],
): void {
  lines.push(`a_pan_in_l = ${signalVars[0]}`);
  lines.push(`a_pan_in_r = ${signalVars[1]}`);
  lines.push(`if ${modeExpr} < 0.5 then`);
  lines.push(`  k_pan_al = min(1, 2 * (1 - ${panExpr}))`);
  lines.push(`  k_pan_br = min(1, 2 * ${panExpr})`);
  lines.push('  k_pan_ar = 0');
  lines.push('  k_pan_bl = 0');
  lines.push(`elseif ${modeExpr} < 1.5 then`);
  lines.push(`  k_pan_c = ${panExpr}`);
  lines.push(`  k_pan_w = ${widthExpr}`);
  lines.push(`  k_pan_d = k_pan_w * min(k_pan_c, 1 - k_pan_c)`);
  lines.push('  k_pan_pl = k_pan_c - k_pan_d');
  lines.push('  k_pan_pr = k_pan_c + k_pan_d');
  emitDynamicSourceLegGainLines('k_pan_pl', 'k_pan_al', 'k_pan_bl', lines);
  emitDynamicSourceLegGainLines('k_pan_pr', 'k_pan_ar', 'k_pan_br', lines);
  lines.push('else');
  emitDynamicPanGains(dualLeftExpr, dualRightExpr, lines);
  lines.push('endif');
  lines.push(`${signalVars[0]} = k_pan_al * a_pan_in_l + k_pan_ar * a_pan_in_r`);
  lines.push(`${signalVars[1]} = k_pan_bl * a_pan_in_l + k_pan_br * a_pan_in_r`);
}

function applyChannelPan(
  blueData: BlueData,
  signalVars: string[],
  channel: Channel,
  layout: EffectiveTrackLayout,
  lines: string[],
  livePanner = false,
  modeChannel: string | null = null,
  performed?: { startup: Channel | undefined },
): void {
  if (signalVars.length < 2) {
    return;
  }
  const mixer = blueData.getMixer();
  const lawDb = mixer.getPanLawDb();
  const boost = mixer.isPanOffCenterBoost();

  const panParam = channel.getPanParameter();
  const parameterVar = (authored: Parameter, startup: Parameter | undefined) =>
    performed
      ? authored.isAutomationEnabled()
        ? startup?.getCompilationVarName()
        : undefined
      : authored.getCompilationVarName();
  const panVar = parameterVar(panParam, performed?.startup?.getPanParameter());

  if (layout === 'mono') {
    if (livePanner) {
      emitDynamicSourceLegGainLines(
        panVar ?? String(channel.getPan()),
        'k_pan_l',
        'k_pan_r',
        lines,
      );
      lines.push(`${signalVars[0]} *= 1.4142135623730951 * k_pan_l`);
      lines.push(`${signalVars[1]} *= 1.4142135623730951 * k_pan_r`);
    } else if (panVar) {
      if (lawDb === -3 && !boost) {
        lines.push(`k_pan_l = 1.4142135623730951 * cos(1.5707963267948966 * ${panVar})`);
        lines.push(`k_pan_r = 1.4142135623730951 * sin(1.5707963267948966 * ${panVar})`);
      } else {
        const [kLeft, kRight] = generateCsoundSourceLegGainExprs(panVar, lawDb, boost);
        lines.push(`k_pan_l = 1.4142135623730951 * (${kLeft})`);
        lines.push(`k_pan_r = 1.4142135623730951 * (${kRight})`);
      }
      lines.push(`${signalVars[0]} *= k_pan_l`);
      lines.push(`${signalVars[1]} *= k_pan_r`);
    } else {
      const p = channel.getPan();
      const [gainL, gainR] = getMonoPanGains(p, lawDb, boost);
      if (Math.abs(gainL - 1.0) > 0.0001) {
        lines.push(`${signalVars[0]} *= ${gainL}`);
      }
      if (Math.abs(gainR - 1.0) > 0.0001) {
        lines.push(`${signalVars[1]} *= ${gainR}`);
      }
    }
  } else {
    const mode = channel.getStereoPanMode();
    if (livePanner && modeChannel) {
      emitDynamicStereoModePanLines(
        signalVars,
        modeChannel,
        panVar ?? String(channel.getPan()),
        channel.getPanWidthParameter().getCompilationVarName() ?? String(channel.getPanWidth()),
        channel.getDualPanLeftParameter().getCompilationVarName() ??
          String(channel.getDualPanLeft()),
        channel.getDualPanRightParameter().getCompilationVarName() ??
          String(channel.getDualPanRight()),
        lines,
      );
      return;
    }
    if (mode === 'balance') {
      if (panVar) {
        lines.push(`k_bal_l = min(1, 2 * (1 - ${panVar}))`);
        lines.push(`k_bal_r = min(1, 2 * ${panVar})`);
        lines.push(`${signalVars[0]} *= k_bal_l`);
        lines.push(`${signalVars[1]} *= k_bal_r`);
      } else {
        const p = channel.getPan();
        const [balL, balR] = getStereoBalanceGains(p);
        if (Math.abs(balL - 1.0) > 0.0001) {
          lines.push(`${signalVars[0]} *= ${balL}`);
        }
        if (Math.abs(balR - 1.0) > 0.0001) {
          lines.push(`${signalVars[1]} *= ${balR}`);
        }
      }
    } else if (mode === 'stereoPan') {
      const widthParam = channel.getPanWidthParameter();
      const widthVar = parameterVar(widthParam, performed?.startup?.getPanWidthParameter());
      if (!panVar && !widthVar) {
        const [aL, bL, aR, bR] = getStereoPanGains(
          channel.getPan(),
          channel.getPanWidth(),
          lawDb,
          boost,
        );
        emitStereoPanMatrixLines(signalVars, aL, bL, aR, bR, lines);
      } else {
        lines.push(`k_pan_c = ${panVar ?? String(channel.getPan())}`);
        lines.push(`k_pan_w = ${widthVar ?? String(channel.getPanWidth())}`);
        lines.push(`k_pan_d = k_pan_w * min(k_pan_c, 1 - k_pan_c)`);
        emitDynamicPanMatrixLines(
          signalVars,
          'k_pan_c - k_pan_d',
          'k_pan_c + k_pan_d',
          lines,
          String(lawDb),
          boost ? '1' : '0',
        );
      }
    } else if (mode === 'dualPan') {
      const leftParam = channel.getDualPanLeftParameter();
      const rightParam = channel.getDualPanRightParameter();
      const leftVar = parameterVar(leftParam, performed?.startup?.getDualPanLeftParameter());
      const rightVar = parameterVar(rightParam, performed?.startup?.getDualPanRightParameter());
      if (!leftVar && !rightVar) {
        const [aL, bL, aR, bR] = getDualPanGains(
          channel.getDualPanLeft(),
          channel.getDualPanRight(),
          lawDb,
          boost,
        );
        emitStereoPanMatrixLines(signalVars, aL, bL, aR, bR, lines);
      } else {
        emitDynamicPanMatrixLines(
          signalVars,
          leftVar ?? String(channel.getDualPanLeft()),
          rightVar ?? String(channel.getDualPanRight()),
          lines,
          String(lawDb),
          boost ? '1' : '0',
        );
      }
    }
  }
}

function routeChannelOutput(
  blueData: BlueData,
  signalVars: string[],
  outChannel: string,
  channelName: string,
  lines: string[],
): void {
  const resolvedOutChannel = outChannel || 'Master';
  if (resolvedOutChannel === channelName) {
    return;
  }

  for (let i = 0; i < signalVars.length; i++) {
    lines.push(`${getSubChannelVar(blueData, resolvedOutChannel, i)}\t+=\t${signalVars[i]}`);
  }
}

function getSendAmountExpression(blueData: BlueData, send: Send): string {
  const levelParam = send.getLevelParameter();
  const compilationVarName = levelParam.getCompilationVarName();
  if (compilationVarName) {
    return compilationVarName;
  }

  return send.getLevel().toString();
}

function scaleSignal(blueData: BlueData, signalVar: string, amountExpr: string): string {
  if (amountExpr === '1' || amountExpr === '1.0') {
    return signalVar;
  }

  return `(${signalVar} * ${amountExpr})`;
}

function getSourceSignalVars(blueData: BlueData, channelId: number, nchnls: number): string[] {
  const signalVars: string[] = [];
  for (let i = 0; i < nchnls; i++) {
    signalVars.push(`ga_bluemix_${channelId}_${i}`);
  }
  return signalVars;
}

function getSubChannelSignalVars(
  blueData: BlueData,
  channelName: string,
  nchnls: number,
): string[] {
  const signalVars: string[] = [];
  for (let i = 0; i < nchnls; i++) {
    signalVars.push(getSubChannelVar(blueData, channelName, i));
  }
  return signalVars;
}

function getSubChannelVar(blueData: BlueData, channelName: string, outputIndex: number): string {
  return Mixer.getSubChannelVar(channelName, outputIndex);
}
