import type { BlueData } from '../blue-data';
import type { Parameter } from '../automation/parameter';
import { getEngineAutomationPoints } from '../automation/parameter-runtime';
import { Effect } from '../mixer/effect';
import type { Mixer } from '../mixer/mixer';
import { formatMixerStringLiteral, getEffectFileSelectors } from '../mixer/live-mixer-plan';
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
  /** Startup owners observed reusing their original history-free storage after a completed drain. */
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
interface Tail {
  readonly owner: Processor;
  readonly mode: 'tail';
  readonly start: number;
  readonly gain: number;
  readonly site: number;
  readonly successors: readonly string[];
}
type Operation = ActiveEffect | Tail | Send;
interface Interval {
  readonly start: number;
  readonly rows: readonly (readonly Operation[])[];
  readonly gates: readonly number[];
}

function entryId(operation: Operation): string {
  return operation instanceof Send ? operation.getRuntimeIdentity() : operation.owner.id;
}

function editableRows(mixer: Mixer) {
  return [
    ...mixer.getAllSourceChannels(),
    ...sortSubChannelsForRendering(Array.from(mixer.getSubChannels())),
    mixer.getMaster(),
  ].flatMap((strip) => [strip.getPreEffects(), strip.getPostEffects()]);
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

function placementOrder(active: readonly Operation[], tails: readonly Tail[]): Operation[] {
  const ordered: Operation[] = [];
  for (const entry of active) {
    for (const tail of tails) {
      const anchor = tail.successors.find((successor) =>
        active.some((next) => entryId(next) === successor),
      );
      if (anchor === entryId(entry)) ordered.push(tail);
    }
    ordered.push(entry);
  }
  for (const tail of tails) {
    if (!tail.successors.some((id) => active.some((operation) => entryId(operation) === id)))
      ordered.push(tail);
  }
  return ordered;
}

export class PerformedMixerProgram {
  readonly #length: number;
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
    this.#length = Math.round(sampleRate * 10);
    this.#fade = Math.max(2, Math.round(sampleRate * 0.01));

    const ordered = [...actions].sort((a, b) => a.frame - b.frame || a.order - b.order);
    let previousFrame = -1;
    let gateSignature: string | undefined;
    let previousOrder = -1;
    let sounding: readonly (readonly Operation[])[] = [];
    let tails: readonly Tail[] = [];
    let active = new Map<string, ActiveEffect>();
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

      const rows = editableRows(mixer);
      if (sounding.length && rows.length !== sounding.length) {
        throw new Error('Performed mixer actions must keep the startup strip and return layout.');
      }
      const authored = new Map<string, Effect>();
      for (const row of rows) {
        for (const entry of row) {
          if (entry instanceof Effect && entry.isEnabled() && entry.getCode()) {
            if (authored.has(entry.getRuntimeIdentity()))
              throw new Error(
                'A performed mixer action cannot process the same effect owner twice.',
              );
            authored.set(entry.getRuntimeIdentity(), entry);
          }
        }
      }
      const nextTails: Tail[] = [];
      for (const [site, row] of sounding.entries()) {
        for (const [position, operation] of row.entries()) {
          if (operation instanceof Send || authored.has(operation.owner.id)) continue;
          if (operation.mode === 'tail') {
            if (this.#tailAlive(operation, frame)) nextTails.push(operation);
            continue;
          }
          const gain = this.#gainAt(operation, frame);
          nextTails.push({
            owner: operation.owner,
            mode: 'tail',
            start: frame,
            gain,
            site,
            successors: row
              .slice(position + 1)
              .filter((successor) => successor instanceof Send || successor.mode !== 'tail')
              .map(entryId),
          });
        }
      }

      const nextActive = new Map<string, ActiveEffect>();
      for (const [id, effect] of authored.entries()) {
        const continued = active.get(id);
        const detached = tails.find((tail) => tail.owner.id === id && this.#tailAlive(tail, frame));
        if (continued) {
          nextActive.set(id, {
            ...continued,
            desired: this.#desired(continued.owner, effect),
            strings: this.#strings(continued.owner, effect),
          });
          continue;
        }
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
          mode: 'active',
          desired: this.#desired(owner, effect),
          strings: this.#strings(owner, effect),
          start: frame,
          gain: 1,
        });
      }

      sounding = rows.map((row, site) =>
        placementOrder(
          row.flatMap<Operation>((entry) => {
            if (entry instanceof Send) return entry.isEnabled() ? [entry] : [];
            const operation = nextActive.get(entry.getRuntimeIdentity());
            return operation ? [operation] : [];
          }),
          nextTails.filter((tail) => tail.site === site),
        ),
      );
      const graph = buildMixerRouteGraph(mixer);
      const signature = getMixerRouteSignature(graph, true);
      if (gateSignature !== undefined && gateSignature !== signature) {
        throw new Error('Performed mixer actions must keep the startup sends and output routes.');
      }
      gateSignature = signature;
      this.#intervals.push({
        start: frame + warmupFrames,
        rows: sounding,
        gates: computeMixerGateState(graph).gates,
      });
      active = nextActive;
      tails = nextTails;
    }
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
    if (!this.#stockParameters.size) return;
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

  #tailAlive(tail: Tail, frame: number): boolean {
    return frame < tail.start + this.#length;
  }

  #gainAt(operation: ActiveEffect | Tail, frame: number): number {
    if (operation.mode === 'active') return 1;
    const relative = frame - operation.start;
    if (operation.mode === 'restore')
      return (
        operation.gain +
        (1 - operation.gain) * (Math.min(relative, this.#fade - 1) / (this.#fade - 1))
      );
    return (
      operation.gain * Math.max(0, Math.min(1, (this.#length - 1 - relative) / (this.#fade - 1)))
    );
  }

  globalOrchestra(): string {
    return [
      ...this.#automationTables,
      ...this.#processors.flatMap((owner) => [
        ...owner.controls.map(({ channel, value }) => `${channel} init ${value}`),
        ...owner.strings.map(
          ({ channel, value }) => `${channel} = ${formatMixerStringLiteral(value)}`,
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
    const lines = [
      'kRefFrame = (timeinstk() - 1) * ksmps',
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
      const changed = interval.gates.flatMap((value, ordinal) =>
        previous.gates[ordinal] === value ? [] : [`kRefTarget${ordinal} = ${value}`],
      );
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
  ): void {
    for (const [index, interval] of this.#intervals.entries()) {
      const next = this.#intervals[index + 1]?.start;
      if (next === interval.start) continue;
      lines.push(
        `if kRefFrame >= ${interval.start}${next === undefined ? '' : ` && kRefFrame < ${next}`} then`,
      );
      lines.push(`kRefStereo${site} = 0`);
      for (const effect of interval.rows[site] ?? []) {
        if (effect instanceof Send) {
          emitSend(effect);
          continue;
        }

        const operationFrame = effect.start + this.#warmupFrames;
        if (effect.mode === 'tail') {
          lines.push(`if kRefFrame < ${operationFrame + this.#length} then`);
        } else {
          for (const [port, value] of effect.strings.entries()) {
            lines.push(
              `${effect.owner.strings[port]!.channel} strcpyk ${formatMixerStringLiteral(value)}`,
            );
          }
          for (const [port, parameter] of effect.desired.entries()) {
            lines.push(
              `${effect.owner.controls[port]!.channel} = ${parameter.getCompilationVarName()}`,
            );
          }
        }
        if (this.#width > 1) lines.push(`kRefStereo${site} = 1`);
        for (const [lane, signal] of signals.entries())
          lines.push(`aRefIn${lane + 1} = ${effect.mode === 'tail' ? 0 : signal}`);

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

        if (effect.mode === 'tail') {
          const end = operationFrame + this.#length - 1;
          lines.push(
            `aRefGain BlueReferenceFadeOut kRefFrame + aRefSample, ${end}, ${effect.gain}`,
          );
        } else if (effect.mode === 'restore') {
          lines.push(
            `aRefGain BlueReferenceFadeIn kRefFrame + aRefSample, ${operationFrame}, ${effect.gain}`,
          );
        }
        for (const [lane, signal] of signals.entries()) {
          const wet = `aRefWet${lane + 1}`;
          if (effect.mode === 'tail') lines.push(`${signal} += ${wet} * aRefGain`);
          else if (effect.mode === 'restore')
            lines.push(`${signal} = ${signal} + (${wet} - ${signal}) * aRefGain`);
          else lines.push(`${signal} = ${wet}`);
        }
        if (effect.mode === 'tail') lines.push('endif');
      }
      lines.push('endif');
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
