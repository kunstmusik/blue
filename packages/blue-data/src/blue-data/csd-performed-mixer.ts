import type { BlueData } from '../blue-data';
import type { Parameter } from '../automation/parameter';
import { getEngineAutomationPoints } from '../automation/parameter-runtime';
import { Effect } from '../mixer/effect';
import type { Mixer } from '../mixer/mixer';
import type { Channel } from '../mixer/channel';
import { buildLiveRoutingPlan, projectLiveRoutingMixer } from '../mixer/live-routing-plan';
import { formatCsoundStringLiteral } from '../utilities/csd-render';
import { getEffectFileSelectors } from '../mixer/live-mixer-plan';
import {
  buildMixerRouteGraph,
  computeMixerGateState,
  getMixerRouteSignature,
  sortSubChannelsForRendering,
} from '../mixer/mute-solo-policy';
import { Send } from '../mixer/send';
import { OpcodeList } from '../opcodes/opcode-list';
import type { AudioLayoutManifest } from '../score/audio/audio-layout';
import { buildPerformedMixerCSD } from './csd-policy';
import { copyMixerRuntimeIdentities } from './csd-parameter-score';

/** An authored mixer snapshot accepted at the supplied block and acceptance order. */
export interface PerformedMixerAction {
  /** Zero-based frame in the performance, before any reference warmup. */
  readonly frame: number;
  /** Unique acceptance order within the frame. */
  readonly order: number;
  /** Detached accepted mixer snapshot retaining the playback session's entry identities. */
  readonly mixer: Mixer;
  /** Startup owners observed reusing their original history-free storage after removal. */
  readonly reactivated?: readonly string[];
}

/** Playback clock used to evaluate numeric controls in the performed reference. */
export interface PerformedMixerAutomationClock {
  /** Project beat applied before performing each block. Use the whole-CSD clock when omitted. */
  readonly beatAtFrame: (frame: number) => number;
  /** Exclusive comparison boundary, in frames from the playback origin. */
  readonly endFrame: number;
}

interface Processor {
  readonly index: number;
  readonly id: string;
  readonly opcode: string;
  readonly definition: string;
  readonly start: number;
  readonly initial: boolean;
  readonly controls: readonly { channel: string; value: number }[];
  readonly strings: readonly { objectName: string; channel: string; value: string }[];
}
interface ActiveEffect {
  readonly owner: Processor;
  readonly mode: 'active' | 'restore';
  readonly desired: readonly Parameter[];
  readonly strings: readonly string[];
  readonly start: number;
  readonly gain: number;
}
interface FadingEffect {
  readonly owner: Processor;
  readonly mode: 'fadeOut';
  readonly start: number;
  readonly gain: number;
  readonly site: number;
  readonly successors: readonly string[];
}
type Operation = ActiveEffect | FadingEffect | Send;
interface Interval {
  readonly start: number;
  readonly rows: readonly (readonly Operation[])[];
  readonly gates: readonly number[];
  readonly freshGates: ReadonlyMap<number, number>;
  readonly channels?: readonly Channel[];
}

function entryId(operation: Operation): string {
  return operation instanceof Send ? operation.getRuntimeIdentity() : operation.owner.id;
}

function editableChannels(mixer: Mixer) {
  return [
    ...mixer.getAllSourceChannels(),
    ...sortSubChannelsForRendering(Array.from(mixer.getSubChannels())),
    mixer.getMaster(),
  ];
}

function editableRows(mixer: Mixer) {
  return editableChannels(mixer).flatMap((strip) => [
    strip.getPreEffects(),
    strip.getPostEffects(),
  ]);
}

function routeGateOwners(channels: readonly Channel[]): Set<string> {
  return new Set(
    channels.flatMap((channel) => [
      `output:${channel.getRuntimeIdentity()}`,
      ...channel.getSends().map((send) => `send:${send.getRuntimeIdentity()}`),
    ]),
  );
}

function movedChainEntries(
  before: readonly (readonly (Effect | Send)[])[],
  after: readonly (readonly (Effect | Send)[])[],
): boolean {
  const enabledIds = (row: readonly (Effect | Send)[]) =>
    row.flatMap((entry) =>
      entry.isEnabled() && (entry instanceof Send || entry.getCode())
        ? [entry.getRuntimeIdentity()]
        : [],
    );
  const oldRows = before.map(enabledIds);
  const newRows = after.map(enabledIds);
  const oldIds = new Set(oldRows.flat());
  const newIds = new Set(newRows.flat());
  return oldRows.some((row, site) => {
    const oldOrder = row.filter((id) => newIds.has(id));
    const newOrder = newRows[site]!.filter((id) => oldIds.has(id));
    return oldOrder.length !== newOrder.length || oldOrder.some((id, i) => newOrder[i] !== id);
  });
}

function changedDestinations(
  before: ReturnType<typeof buildMixerRouteGraph>,
  after: ReturnType<typeof buildMixerRouteGraph>,
): boolean {
  const nextNodes = new Set(after.nodes.map(({ identity }) => identity));
  if (before.nodes.some(({ identity, kind }) => kind === 'sub' && !nextNodes.has(identity)))
    return true;
  const destinations = (graph: ReturnType<typeof buildMixerRouteGraph>) =>
    graph.edges.map(
      (edge) =>
        [
          edge.kind === 'send'
            ? edge.entryIdentity
            : `output:${graph.nodes[edge.sourceOrdinal]!.identity}`,
          edge.targetOrdinal === null ? null : graph.nodes[edge.targetOrdinal]!.identity,
        ] as const,
    );
  const nextTargets = new Map(destinations(after));
  // The graph only includes enabled Sends. A missing destination therefore
  // includes both disabling and deleting a tap. New taps retain their gate policy.
  return destinations(before).some(([id, target]) => nextTargets.get(id) !== target);
}

function referenceGateKey(
  edge: ReturnType<typeof buildMixerRouteGraph>['edges'][number],
  channels: readonly Channel[],
): string {
  return edge.kind === 'send'
    ? edge.entryIdentity
    : `output:${channels[edge.sourceOrdinal]!.getRuntimeIdentity()}`;
}

function allocateProcessor(
  effect: Effect,
  index: number,
  start: number,
  initial: boolean,
  valueAtStart: (parameter: Parameter) => number,
): Processor {
  const copy = effect.deepCopy('history') as Effect;
  const opcode = `BlueReferenceEffect${index}`;
  const controls = copy.getParameters().map((param, port) => {
    const channel = `gkBlueReferenceEffect${index}_${port}`;
    param.setCompilationVarName(channel);
    const value = valueAtStart(param);
    return { channel, value };
  });
  const strings = getEffectFileSelectors(copy).map((selector, port) => {
    const binding = selector.getStringChannel()!;
    const channel = `gSBlueReferenceEffect${index}_${port}`;
    binding.channelName = channel;
    return { objectName: binding.objectName, channel, value: binding.value };
  });
  const dependencies = new OpcodeList();
  const definition = copy.generateUDO(0, copy.getParameters(), dependencies, opcode);
  return {
    index,
    opcode,
    id: effect.getRuntimeIdentity(),
    definition: [dependencies.toString().trimEnd(), definition].filter(Boolean).join('\n'),
    start,
    initial,
    controls,
    strings,
  };
}

function placementOrder(
  active: readonly Operation[],
  fading: readonly FadingEffect[],
): Operation[] {
  const ordered: Operation[] = [];
  for (const entry of active) {
    for (const effect of fading) {
      const anchor = effect.successors.find((successor) =>
        active.some((next) => entryId(next) === successor),
      );
      if (anchor === entryId(entry)) ordered.push(effect);
    }
    ordered.push(entry);
  }
  for (const effect of fading) {
    if (!effect.successors.some((id) => active.some((operation) => entryId(operation) === id)))
      ordered.push(effect);
  }
  return ordered;
}

export class PerformedMixerProgram {
  readonly #fade: number;
  readonly #processors: Processor[] = [];
  #parameterCount = 0;
  readonly #bindings = new Map<Processor, Map<string, readonly Parameter[]>>();
  readonly #intervals: Interval[] = [];
  readonly #continuations = new Map<Processor, { index: number; label: string }[]>();
  readonly #width: number;
  readonly #warmupFrames: number;
  readonly #clock: PerformedMixerAutomationClock | undefined;
  readonly #sampleRate: number;
  readonly #quantum: number;
  readonly #data: BlueData;
  readonly #stockInitialAutomation: boolean;
  readonly #stockParameters = new Map<string, Map<number, Parameter>>();
  readonly #automationCode: string[] = [];
  readonly #automationTables: string[] = [];
  readonly #routeSlots = new Map<string, number>();
  readonly #routeGates = new Map<string, number>();
  readonly #routeSendControls = new Map<Send, string>();
  readonly #routeParameters = new Map<Parameter, string>();
  readonly #smoothTopologyFrames = new Set<number>();
  readonly routingChanged: boolean;
  #nextContinuation = 0;

  constructor(
    data: BlueData,
    actions: readonly PerformedMixerAction[],
    warmupFrames: number,
    clock?: PerformedMixerAutomationClock,
    stockInitialAutomation = false,
  ) {
    this.#data = data;
    this.#clock = clock;
    this.#stockInitialAutomation = stockInitialAutomation;
    this.#warmupFrames = warmupFrames;
    const props = data.getProjectProperties();
    const sampleRate = Number(props.diskSampleRate);
    const quantum = Number(props.diskKsmps);
    this.#sampleRate = sampleRate;
    this.#quantum = quantum;
    this.#width = Number(props.diskChannels);
    if (
      !Number.isSafeInteger(sampleRate) ||
      sampleRate < 1 ||
      !Number.isSafeInteger(quantum) ||
      quantum < 1 ||
      !Number.isSafeInteger(this.#width) ||
      this.#width < 1
    ) {
      throw new Error('A performed mixer reference requires a valid Disk synthesis profile.');
    }
    if (
      clock &&
      (!Number.isSafeInteger(clock.endFrame) || clock.endFrame <= 0 || clock.endFrame % quantum)
    ) {
      throw new Error('The performed automation clock requires an exact final control block.');
    }
    this.#fade = Math.max(2, Math.round(sampleRate * 0.01));

    const ordered = [...actions].sort((a, b) => a.frame - b.frame || a.order - b.order);
    const startup = data.getMixer();
    const routeSignature = (mixer: Mixer) =>
      JSON.stringify([
        getMixerRouteSignature(buildMixerRouteGraph(mixer), true),
        editableChannels(mixer).map((channel) => [
          channel.getLevel(),
          channel.getStereoPanMode(),
          channel.getPan(),
          channel.getPanWidth(),
          channel.getDualPanLeft(),
          channel.getDualPanRight(),
          channel.getSends().map((send) => {
            const level = send.getLevelParameter();
            // With no topology edit, a changed curve still needs an interval
            // with its own authored gain instead of the startup Send binding.
            return [
              send.getRuntimeIdentity(),
              send.getLevel(),
              level.isAutomationEnabled()
                ? [level.getCurve(), level.getResolutionText(), level.getPoints()]
                : undefined,
            ];
          }),
        ]),
      ]);
    const initialRouting = routeSignature(startup);
    this.routingChanged = ordered.some(({ mixer }) => routeSignature(mixer) !== initialRouting);
    const initialRouteGates: number[] = [];
    if (this.routingChanged) {
      const installed = new Set(
        editableChannels(startup).map((channel) => channel.getRuntimeIdentity()),
      );
      const sources = startup.getAllSourceChannels().map((channel) => channel.getRuntimeIdentity());
      for (const { mixer } of [{ mixer: startup }, ...ordered]) {
        if (
          !mixer.isEnabled() ||
          JSON.stringify(
            mixer.getAllSourceChannels().map((channel) => channel.getRuntimeIdentity()),
          ) !== JSON.stringify(sources) ||
          mixer.getMaster().getRuntimeIdentity() !== startup.getMaster().getRuntimeIdentity()
        )
          throw new Error('A performed route edit must keep its installed sources and Master.');
        buildLiveRoutingPlan(projectLiveRoutingMixer(mixer));
        for (const channel of editableChannels(mixer)) {
          const id = channel.getRuntimeIdentity();
          if (!this.#routeSlots.has(id)) this.#routeSlots.set(id, this.#routeSlots.size);
          if (!installed.has(id)) {
            for (const parameter of [channel.getLevelParameter(), channel.getPanParameter()]) {
              if (parameter.isAutomationEnabled()) this.#compileRouteParameter(parameter);
            }
          }
          for (const send of channel.getSends()) {
            if (this.#routeSendControls.has(send)) continue;
            // A disabled tap has no audible graph edge at startup, but it
            // owns a closed gate before any subsequent enable action.
            const sendKey = 'send:' + send.getRuntimeIdentity();
            if (!send.isEnabled() && !this.#routeGates.has(sendKey)) {
              this.#routeGates.set(sendKey, this.#routeGates.size);
              initialRouteGates.push(0);
            }
            const parameter = send.getLevelParameter();
            if (!parameter.isAutomationEnabled()) {
              this.#routeSendControls.set(send, String(send.getLevel()));
              continue;
            }
            this.#routeSendControls.set(send, this.#compileRouteParameter(parameter));
          }
        }
        const channels = editableChannels(mixer);
        const routeGraph = buildMixerRouteGraph(mixer);
        const gateState = computeMixerGateState(routeGraph);
        for (const edge of routeGraph.edges) {
          const key = referenceGateKey(edge, channels);
          if (this.#routeGates.has(key)) continue;
          this.#routeGates.set(key, this.#routeGates.size);
          initialRouteGates.push(gateState.gates[edge.gateOrdinal]!);
        }
      }
    }
    let previousFrame = -1;
    let previousOrder = -1;
    let sounding: readonly (readonly Operation[])[] = [];
    let fading: readonly FadingEffect[] = [];
    let active = new Map<string, ActiveEffect>();
    let bypassed = new Map<string, FadingEffect>();
    let previousRows: readonly (readonly (Effect | Send)[])[] | undefined;
    let previousGraph: ReturnType<typeof buildMixerRouteGraph> | undefined;
    const compiledGates = routeGateOwners(editableChannels(startup));
    let previousGateOwners = compiledGates;
    const startupOwners = new Map<string, Processor>();
    for (const { frame, order, mixer, reactivated } of [
      { frame: -warmupFrames, order: -1, mixer: data.getMixer() },
      ...ordered,
    ]) {
      if (
        !Number.isSafeInteger(frame) ||
        frame < -warmupFrames ||
        frame % quantum ||
        !Number.isSafeInteger(order) ||
        order < -1 ||
        (this.#intervals.length > 0 && (order < 0 || frame < 0)) ||
        (this.#intervals.length > 0 && frame === previousFrame && order === previousOrder)
      ) {
        throw new Error(
          'Performed mixer actions must identify a distinct order in a native control block.',
        );
      }
      previousFrame = frame;
      previousOrder = order;

      const channels = editableChannels(mixer);
      const rows = this.routingChanged
        ? Array.from({ length: this.#routeSlots.size * 2 }, () => [] as readonly (Effect | Send)[])
        : editableRows(mixer);
      const liveSlots = this.routingChanged
        ? new Set(channels.map((channel) => this.routeSlot(channel)))
        : undefined;
      if (this.routingChanged) {
        for (const channel of channels) {
          const pre = this.routeSlot(channel) * 2;
          rows[pre] = channel.getPreEffects();
          rows[pre + 1] = channel.getPostEffects();
        }
      }
      const authored = new Map<string, Effect>();
      for (const row of rows) {
        for (const entry of row) {
          if (entry instanceof Effect && entry.getCode()) {
            if (authored.has(entry.getRuntimeIdentity()))
              throw new Error(
                'A performed mixer action cannot process the same effect owner twice.',
              );
            authored.set(entry.getRuntimeIdentity(), entry);
          }
        }
      }
      const nextFading: FadingEffect[] = [];
      const nextBypassed = new Map(
        [...bypassed].filter(([id]) => authored.get(id)?.isEnabled() === false),
      );
      for (const [site, row] of sounding.entries()) {
        const stripPresent = !liveSlots || liveSlots.has(Math.floor(site / 2));
        const before = previousRows?.[site] ?? [];
        for (const operation of row) {
          if (operation instanceof Send) continue;
          const id = operation.owner.id;
          const entry = authored.get(id);
          if (entry?.isEnabled()) continue;
          if (operation.mode === 'fadeOut') {
            if (stripPresent && this.#fadeAlive(operation, frame)) nextFading.push(operation);
            continue;
          }
          const transition: FadingEffect = {
            owner: operation.owner,
            mode: 'fadeOut',
            start: frame,
            gain: stripPresent ? this.#gainAt(operation, frame) : 0,
            site,
            successors: before
              .slice(before.findIndex((entry) => entry.getRuntimeIdentity() === id) + 1)
              .filter((successor) => successor instanceof Send || successor.isEnabled())
              .map((entry) => entry.getRuntimeIdentity()),
          };
          if (stripPresent) nextFading.push(transition);
          if (entry) nextBypassed.set(id, transition);
        }
      }

      const nextActive = new Map<string, ActiveEffect>();
      for (const [id, effect] of authored.entries()) {
        if (!effect.isEnabled()) continue;
        const continued = active.get(id);
        if (continued) {
          nextActive.set(id, {
            ...continued,
            desired: this.#desired(continued.owner, effect),
            strings: this.#strings(continued.owner, effect),
          });
          continue;
        }
        const detached = bypassed.get(id);
        if (detached) {
          const gain = this.#gainAt(detached, frame);
          nextActive.set(id, {
            owner: detached.owner,
            mode: gain === 1 ? 'active' : 'restore',
            desired: this.#desired(detached.owner, effect),
            strings: this.#strings(detached.owner, effect),
            start: frame,
            gain,
          });
          continue;
        }
        if (effect.getNumIns() !== this.#width || effect.getNumOuts() !== this.#width)
          throw new Error('A performed mixer effect must match the Disk bus width.');
        let owner = reactivated?.includes(id) ? startupOwners.get(id) : undefined;
        if (reactivated?.includes(id) && !owner) {
          throw new Error('A reactivated owner must have an original startup processor.');
        }
        const removed = fading.find(({ owner }) => owner.id === id);
        // Reusing history-free storage can reverse a still-running fade in
        // place. A new processor replaces the output at the edit boundary.
        let gain = order === -1 ? 1 : 0;
        if (removed && this.#fadeAlive(removed, frame)) {
          if (owner) gain = this.#gainAt(removed, frame);
          else this.#smoothTopologyFrames.add(frame + warmupFrames);
        }
        if (!owner) {
          owner = allocateProcessor(
            effect,
            this.#processors.length,
            frame,
            order === -1,
            (parameter) => this.#controlClock(parameter).valueAt(frame),
          );
          this.#processors.push(owner);
          if (owner.initial) startupOwners.set(id, owner);
        }
        nextActive.set(id, {
          owner,
          mode: gain === 1 ? 'active' : 'restore',
          desired: this.#desired(owner, effect),
          strings: this.#strings(owner, effect),
          start: frame,
          gain,
        });
      }

      sounding = rows.map((row, site) =>
        placementOrder(
          row.flatMap<Operation>((entry) => {
            // A disabled Send stays in the chain as a placement anchor.
            if (entry instanceof Send) return [entry];
            const operation = nextActive.get(entry.getRuntimeIdentity());
            return operation ? [operation] : [];
          }),
          nextFading.filter((effect) => effect.site === site),
        ),
      );
      const graph = buildMixerRouteGraph(mixer);
      if (
        (previousRows && movedChainEntries(previousRows, rows)) ||
        (previousGraph && changedDestinations(previousGraph, graph))
      ) {
        this.#smoothTopologyFrames.add(frame + warmupFrames);
      }
      previousRows = rows;
      previousGraph = graph;
      const state = computeMixerGateState(graph);
      const priorGates = this.#intervals.at(-1)?.gates;
      const gates = this.routingChanged
        ? Array.from(
            { length: this.#routeGates.size },
            (_, index) => priorGates?.[index] ?? initialRouteGates[index]!,
          )
        : state.gates;
      const freshGates = new Map<number, number>();
      if (this.routingChanged) {
        // Disabled taps leave the audible graph but their gate keeps moving
        // towards zero. Re-enabling a tap starts from its actual ramp position.
        for (const channel of channels) {
          for (const send of channel.getSends()) {
            if (send.isEnabled()) continue;
            const index = this.#routeGates.get('send:' + send.getRuntimeIdentity());
            if (index !== undefined) (gates as number[])[index] = 0;
          }
        }
        for (const edge of graph.edges) {
          (gates as number[])[this.#routeGates.get(referenceGateKey(edge, channels))!] =
            state.gates[edge.gateOrdinal]!;
        }
        const gateOwners = routeGateOwners(channels);
        for (const owner of gateOwners) {
          if (!compiledGates.has(owner) && !previousGateOwners.has(owner)) {
            const ordinal = this.#routeGates.get(owner)!;
            freshGates.set(ordinal, owner.startsWith('send:') ? 0 : gates[ordinal]!);
          }
        }
        previousGateOwners = gateOwners;
      }
      this.#intervals.push({
        start: frame + warmupFrames,
        rows: sounding,
        gates,
        freshGates,
        channels: this.routingChanged ? channels : undefined,
      });
      active = nextActive;
      fading = nextFading;
      bypassed = nextBypassed;
    }
  }

  hasRouteSlot(channel: Channel): boolean {
    return this.#routeSlots.has(channel.getRuntimeIdentity());
  }

  routeSlot(channel: Channel): number {
    const id = channel.getRuntimeIdentity();
    const slot = this.#routeSlots.get(id);
    if (slot === undefined) throw new Error('The performed reference lost a mixer strip identity.');
    return slot;
  }

  get routeSlotCount(): number {
    return this.#routeSlots.size;
  }

  visitRouteIntervals(
    emit: (channels: readonly Channel[], index: number, condition: string) => void,
  ): void {
    for (const [index, interval] of this.#intervals.entries()) {
      const next = this.#intervals[index + 1]?.start;
      if (next === interval.start) continue;
      const condition = `kRefFrame >= ${interval.start}${next === undefined ? '' : ` && kRefFrame < ${next}`}`;
      emit(interval.channels!, index, condition);
    }
  }

  routeOutputGate(channel: Channel): string {
    const gate = this.#routeGates.get(`output:${channel.getRuntimeIdentity()}`);
    if (gate === undefined) throw new Error('The performed reference lost a mixer output gate.');
    return `kRefGate${gate}`;
  }

  #compileRouteParameter(parameter: Parameter): string {
    const existing = this.#routeParameters.get(parameter);
    if (existing) return existing;
    const index = this.#parameterCount++;
    const name = `gkBlueReferenceDesired${index}`;
    const copy = parameter.deepCopy('history') as Parameter;
    copy.setCompilationVarName(name);
    this.#compileControl(copy, index);
    this.#routeParameters.set(parameter, name);
    return name;
  }

  routeParameter(parameter: Parameter): string | undefined {
    return this.#routeParameters.get(parameter);
  }

  routeSendGain(send: Send): string {
    const gate = this.#routeGates.get(`send:${send.getRuntimeIdentity()}`);
    const amount = this.#routeSendControls.get(send);
    if (gate === undefined || amount === undefined)
      throw new Error('The performed reference lost a Send control.');
    return amount === '1' ? `kRefGate${gate}` : `(${amount} * kRefGate${gate})`;
  }

  #desired(owner: Processor, effect: Effect): readonly Parameter[] {
    const authored = effect.getParameters();
    if (authored.length !== owner.controls.length) {
      throw new Error('The performed mixer owner changed its control binding count.');
    }
    const controls = JSON.stringify(
      authored.map((parameter) => [
        parameter.getUniqueId(),
        parameter.getCurve(),
        parameter.getResolution(),
        parameter.getPoints(),
        parameter.isAutomationEnabled(),
        parameter.getFixedValue(),
      ]),
    );
    const versions = this.#bindings.get(owner) ?? new Map<string, readonly Parameter[]>();
    let parameters = versions.get(controls);
    if (!parameters) {
      parameters = authored.map((parameter, port) => {
        const copy = parameter.deepCopy('history') as Parameter;
        if (
          this.#stockInitialAutomation &&
          owner.initial &&
          versions.size === 0 &&
          parameter.isAutomationEnabled() &&
          parameter.getPointCount() >= 2
        ) {
          const ports = this.#stockParameters.get(owner.id) ?? new Map<number, Parameter>();
          ports.set(port, copy);
          this.#stockParameters.set(owner.id, ports);
          return copy;
        }
        const index = this.#parameterCount++;
        copy.setCompilationVarName(`gkBlueReferenceDesired${index}`);
        this.#compileControl(copy, index);
        return copy;
      });
      versions.set(controls, parameters);
      this.#bindings.set(owner, versions);
    }
    return parameters;
  }

  bindStockAutomation(source: Mixer, mixer: Mixer): void {
    if (!this.#stockParameters.size && !this.routingChanged) return;
    copyMixerRuntimeIdentities(source, mixer, {});
    let bound = 0;
    for (const row of editableRows(mixer)) {
      for (const effect of row) {
        if (!(effect instanceof Effect)) continue;
        const ports = this.#stockParameters.get(effect.getRuntimeIdentity());
        if (!ports) continue;
        const compiled = effect.getParameters();
        for (const [index, copy] of ports) {
          const channel = compiled[index]?.getCompilationVarName();
          if (!channel)
            throw new Error('The stock reference lost an initial effect automation lane.');
          copy.setCompilationVarName(channel);
        }
        bound++;
      }
    }
    if (bound !== this.#stockParameters.size) {
      throw new Error('The stock reference lost an initially automated effect.');
    }
  }

  #strings(owner: Processor, effect: Effect): readonly string[] {
    const bindings = new Map(
      getEffectFileSelectors(effect).map((selector) => [
        selector.objectName,
        selector.getStringChannel()!.value,
      ]),
    );
    return owner.strings.map(({ objectName }) => {
      const value = bindings.get(objectName);
      if (value === undefined) throw new Error('The performed mixer lost an owned string binding.');
      return value;
    });
  }

  #controlClock(parameter: Parameter): { end: number; valueAt: (frame: number) => number } {
    const initialBeat = this.#data.getRenderStartTime();
    const clock = this.#clock;
    const fixed = parameter.getValue(initialBeat);
    const constant = { end: 0, valueAt: () => fixed };
    if (!parameter.isAutomationEnabled() || parameter.getPointCount() < 2) return constant;
    if (clock) {
      return {
        end: clock.endFrame - this.#quantum,
        valueAt: (frame) => parameter.getValue(clock.beatAtFrame(frame)),
      };
    }
    const rate = this.#sampleRate;
    const tempo = this.#data.getScore().getTimeContext().getTempoMap();
    const points = getEngineAutomationPoints(parameter, initialBeat, tempo);
    if (points.length < 2) return constant;
    const elapsed = parameter.deepCopy('history') as Parameter;
    elapsed.setPoints(points);
    return {
      end: points.at(-1)!.time * rate,
      valueAt: (frame) => elapsed.getValue(Math.max(0, frame) / rate),
    };
  }

  #compileControl(parameter: Parameter, index: number): void {
    const name = parameter.getCompilationVarName();
    const q = this.#quantum;
    const { end, valueAt } = this.#controlClock(parameter);
    const blockCount = 1 + Math.ceil((end + this.#warmupFrames) / q);
    let value = valueAt(-this.#warmupFrames);
    this.#automationTables.push(`${name} init ${value}`);
    if (blockCount === 1) return;

    const tableWidth = 128;
    for (let start = 0; start < blockCount; start += tableWidth) {
      const count = Math.min(tableWidth, blockCount - start);
      const values = Array.from({ length: count }, (_, offset) => {
        const frame = (start + offset) * q - this.#warmupFrames;
        return valueAt(frame);
      });
      const condition = `kRefAutomationBlock >= ${start}${
        start + count < blockCount ? ` && kRefAutomationBlock < ${start + count}` : ''
      }`;
      const last = values.at(-1)!;
      if (values.every((sample) => sample === value)) continue;
      if (values.every((sample) => sample === last)) {
        this.#automationCode.push(`if ${condition} then`, `${name} = ${last}`, 'endif');
      } else {
        const table = `giBlueReferenceLane${index}_${start}`;
        this.#automationTables.push(`${table} ftgen 0, 0, -${count}, -2, ${values.join(', ')}`);
        this.#automationCode.push(
          `if ${condition} then`,
          `${name} table min(kRefAutomationBlock - ${start}, ${count - 1}), ${table}`,
          'endif',
        );
      }
      value = last;
    }
  }

  #fadeAlive(effect: FadingEffect, frame: number): boolean {
    return frame < effect.start + this.#fade;
  }

  #gainAt(operation: ActiveEffect | FadingEffect, frame: number): number {
    if (operation.mode === 'active') return 1;
    const relative = frame - operation.start;
    if (operation.mode === 'restore')
      return (
        operation.gain +
        (1 - operation.gain) * (Math.min(relative, this.#fade - 1) / (this.#fade - 1))
      );
    return operation.gain * Math.max(0, (this.#fade - 1 - relative) / (this.#fade - 1));
  }

  globalOrchestra(): string {
    return [
      ...this.#automationTables,
      ...this.#processors.flatMap((owner) => [
        ...owner.controls.map(({ channel, value }) => `${channel} init ${value}`),
        ...owner.strings.map(
          ({ channel, value }) => `${channel} = ${formatCsoundStringLiteral(value)}`,
        ),
      ]),
    ].join('\n');
  }

  definitions(): string[] {
    return [
      `opcode BlueReferenceFadeOut, a, aii\n` +
        `setksmps 1\naOrdinal, iLast, iStart xin\nkOrdinal downsamp aOrdinal\n` +
        `kRemaining = iLast - kOrdinal\n` +
        `aGain = iStart * limit(kRemaining / ${this.#fade - 1}, 0, 1)\nxout aGain\nendop`,
      `opcode BlueReferenceFadeIn, a, aii\n` +
        `setksmps 1\naOrdinal, iFirst, iStart xin\nkOrdinal downsamp aOrdinal\n` +
        `kElapsed = kOrdinal - iFirst\n` +
        `aGain = iStart + (1 - iStart) * limit(kElapsed / ${this.#fade - 1}, 0, 1)\nxout aGain\nendop`,
      ...this.#processors.map(({ definition }) => definition),
    ];
  }

  preamble(): string[] {
    const boundary = [...this.#smoothTopologyFrames].map((frame) => `kRefFrame == ${frame}`);
    const lines = [
      'kRefFrame = (timeinstk() - 1) * ksmps',
      `kBlueSmoothTopology = ${boundary.length ? `(${boundary.join(' || ')}) ? 1 : 0` : 0}`,
      'kRefReturn init 0',
      'aRefPhase phasor sr / ksmps',
      'aRefSample = int(aRefPhase * ksmps + 0.5) % ksmps',
    ];
    for (let lane = 1; lane <= this.#width; lane++) lines.push(`aRefIn${lane} init 0`);
    lines.push('kgoto ReferenceStart');
    return lines;
  }

  gatePreamble(rampSeconds: number): string[] {
    const first = this.#intervals[0];
    if (!first) return [];
    const lines = [`kRefGateStep init ksmps / (${rampSeconds} * sr)`];
    for (const [ordinal, initial] of first.gates.entries()) {
      lines.push(`kRefGate${ordinal} init ${initial}`, `kRefTarget${ordinal} init ${initial}`);
    }
    for (const [index, interval] of this.#intervals.entries()) {
      if (index === 0) continue;
      const previous = this.#intervals[index - 1]!;
      const changed = interval.gates.flatMap((value, ordinal) => {
        // A dynamic route reattached by Undo has a new gate lifetime. A
        // still-present route, including a bypassed Send, keeps its ramp.
        const initial = interval.freshGates.get(ordinal);
        if (initial !== undefined) {
          return [`kRefGate${ordinal} = ${initial}`, `kRefTarget${ordinal} = ${value}`];
        }
        return previous.gates[ordinal] === value ? [] : [`kRefTarget${ordinal} = ${value}`];
      });
      if (changed.length) {
        lines.push(`if kRefFrame == ${interval.start} then`, ...changed, 'endif');
      }
    }
    for (const [ordinal] of first.gates.entries()) {
      const gate = `kRefGate${ordinal}`;
      lines.push(`${gate} += limit(kRefTarget${ordinal} - ${gate}, -kRefGateStep, kRefGateStep)`);
    }
    return lines;
  }

  emitSite(
    site: number,
    signals: readonly string[],
    lines: string[],
    emitSend: (send: Send) => void,
    intervalIndex?: number,
  ): void {
    for (const [index, interval] of this.#intervals.entries()) {
      if (intervalIndex !== undefined && index !== intervalIndex) continue;
      const next = this.#intervals[index + 1]?.start;
      if (next === interval.start) continue;
      if (intervalIndex === undefined) {
        lines.push(
          `if kRefFrame >= ${interval.start}${next === undefined ? '' : ` && kRefFrame < ${next}`} then`,
        );
      }
      lines.push(`kRefStereo${site} = 0`);
      for (const effect of interval.rows[site] ?? []) {
        if (effect instanceof Send) {
          if (effect.isEnabled()) emitSend(effect);
          continue;
        }

        const operationFrame = effect.start + this.#warmupFrames;
        if (effect.mode === 'fadeOut') {
          lines.push(`if kRefFrame < ${operationFrame + this.#fade} then`);
        } else {
          for (const [port, value] of effect.strings.entries()) {
            lines.push(
              `${effect.owner.strings[port]!.channel} strcpyk ${formatCsoundStringLiteral(value)}`,
            );
          }
          for (const [port, parameter] of effect.desired.entries()) {
            lines.push(
              `${effect.owner.controls[port]!.channel} = ${parameter.getCompilationVarName()}`,
            );
          }
        }
        if (this.#width > 1) lines.push(`kRefStereo${site} = 1`);
        for (const [lane, signal] of signals.entries()) lines.push(`aRefIn${lane + 1} = ${signal}`);

        const continuation = this.#nextContinuation++;
        const label = `ReferenceSiteReturn${continuation}`;
        const destinations = this.#continuations.get(effect.owner) ?? [];
        destinations.push({ index: continuation, label });
        this.#continuations.set(effect.owner, destinations);
        lines.push(
          `kRefReturn = ${continuation}`,
          `kgoto ReferenceProcessor${effect.owner.index}`,
          `${label}:`,
        );

        if (effect.mode === 'fadeOut') {
          const end = operationFrame + this.#fade - 1;
          lines.push(
            `aRefGain BlueReferenceFadeOut kRefFrame + aRefSample, ${end}, ${effect.gain}`,
          );
        } else if (effect.mode === 'restore') {
          lines.push(
            `if kRefFrame < ${operationFrame + this.#fade} then`,
            `aRefGain BlueReferenceFadeIn kRefFrame + aRefSample, ${operationFrame}, ${effect.gain}`,
          );
        }
        for (const [lane, signal] of signals.entries()) {
          const wet = `aRefWet${lane + 1}`;
          lines.push(
            effect.mode === 'active'
              ? `${signal} = ${wet}`
              : `${signal} = ${signal} + (${wet} - ${signal}) * aRefGain`,
          );
        }
        if (effect.mode === 'restore') {
          lines.push('else');
          for (const [lane, signal] of signals.entries())
            lines.push(`${signal} = aRefWet${lane + 1}`);
        }
        if (effect.mode !== 'active') lines.push('endif');
      }
      if (intervalIndex === undefined) lines.push('endif');
    }
  }

  wrapInstrument(lines: string[]): void {
    const input = Array.from({ length: this.#width }, (_, index) => `aRefIn${index + 1}`).join(
      ', ',
    );
    const output = Array.from({ length: this.#width }, (_, index) => `aRefWet${index + 1}`).join(
      ', ',
    );
    const definitions: string[] = [];
    for (const processor of this.#processors) {
      const label = `ReferenceProcessor${processor.index}`;
      const cold = processor.start + this.#warmupFrames > 0;
      const initialize = `ReferenceInitialize${processor.index}`;
      const skip = `ReferenceSkipCold${processor.index}`;
      const ready = `kRefReady${processor.index}`;
      if (cold) definitions.push(`${ready} init 0`, `igoto ${skip}`);
      definitions.push(`${label}:`);
      if (cold) {
        definitions.push(
          `if ${ready} == 0 then`,
          `reinit ${initialize}`,
          `${ready} = 1`,
          'endif',
          `${initialize}:`,
        );
      }
      definitions.push(`${output} ${processor.opcode} ${input}`);
      if (cold) definitions.push('rireturn');
      for (const { index, label: destination } of this.#continuations.get(processor) ?? []) {
        definitions.push(`if kRefReturn == ${index} kgoto ${destination}`);
      }
      definitions.push('kgoto ReferenceEnd');
      if (cold) definitions.push(`${skip}:`);
    }
    // A direct call has one state. k-rate jumps enter that call from each
    // routing position. An initially absent processor initializes on first use.
    const start = lines.indexOf('kgoto ReferenceStart');
    lines.splice(start + 1, 0, ...definitions, 'ReferenceStart:');
    if (this.#automationCode.length) {
      const label = lines.indexOf('ReferenceStart:');
      lines.splice(
        label + 1,
        0,
        'kRefAutomationBlock = kRefFrame / ksmps',
        ...this.#automationCode,
      );
    }
    lines.push('ReferenceEnd:');
  }
}

/** Renders accepted mixer arrangements in one stock Csound Disk CSD with persistent direct calls. */
export function buildLiveMixerReference(
  data: BlueData,
  actions: readonly PerformedMixerAction[],
  layoutManifest?: AudioLayoutManifest | null,
  clock?: PerformedMixerAutomationClock,
): string {
  return buildPerformedMixerCSD(
    data,
    new PerformedMixerProgram(data, actions, 0, clock),
    layoutManifest,
  ).csdText;
}
