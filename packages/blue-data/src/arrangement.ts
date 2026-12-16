/**
 * Arrangement — maps instruments to instrument IDs for CSD generation.
 * Mirrors the Java Arrangement class.
 *
 * The Arrangement holds a list of InstrumentAssignments, each linking an
 * instrument from the InstrumentLibrary to a specific instrument ID in the
 * generated CSD.
 */
import { InstrumentAssignment } from './instruments/instrument-assignment';
import { Instrument } from './instruments/instrument';
import { JavaScriptInstrument } from './instruments/javascript-instrument';
import { CompileData } from './compile-data';
import { Parameter } from './automation/parameter';
import { replaceAll } from './utilities/text';
import { Element } from './serialization/xml-reader';
import { XmlLoadContext } from './serialization/xml-load';
import { checkRoot, checkShape } from './utilities/xml';
import { Mixer } from './mixer/mixer';
import { Channel } from './mixer/channel';
import { Tables } from './tables';
import {
  compiledClipTargets,
  generateJavaScriptInstrument,
  compiledNamedPerformanceTargets,
  isRuntimeScoreGeneration,
  sharedPlaybackCompilations,
} from './score/runtime-score-provenance';
import type { CopyMode } from './deep-copyable';
import {
  blueMixerInLine,
  maskMixerComments,
  parseBlueMixerOut,
  parseOutputArguments,
} from './blue-data/blue-mixer-out';
import { capturedLiveOrchestraBodies } from './blue-data/live-orchestra-plan';
import {
  captureLiveOrchestraSourceBindings,
  type LiveOrchestraSourceBindings,
} from './blue-data/live-orchestra-source-bindings';

/** Ordered assignments mapping Csound instrument IDs to project instruments. */
export class Arrangement {
  private arrangement: InstrumentAssignment[] = [];

  /** Creates an empty arrangement or copies the supplied assignments according to the identity policy. */
  constructor(other?: Arrangement, mode: CopyMode = 'duplication') {
    if (other) {
      for (const ia of other.arrangement) {
        this.arrangement.push(new InstrumentAssignment(ia, mode));
      }
    }
  }

  /** Copies all assignments and the instruments they own using the requested identity policy. */
  deepCopy(mode: CopyMode = 'duplication'): Arrangement {
    return new Arrangement(this, mode);
  }

  // ─── Instrument management ───

  /** Adds and sorts an assignment, choosing a numeric ID when none is supplied. Returns the new assignment count. */
  addInstrument(instrument: Instrument, instrumentId?: string): number {
    const id = instrumentId || this.getNextInstrumentId();
    const ia = new InstrumentAssignment();
    ia.arrangementId = id;
    ia.instr = instrument;
    this.arrangement.push(ia);
    this.sort();
    return this.arrangement.length;
  }

  /** Appends an assignment using one more than the largest existing numeric ID and returns that number. */
  addInstrumentAtEnd(instrument: Instrument): number {
    let max = 0;

    for (const ia of this.arrangement) {
      const numericId = parseNumericArrangementId(ia.arrangementId);
      if (numericId !== null && numericId > max) {
        max = numericId;
      }
    }

    const nextId = max + 1;
    const ia = new InstrumentAssignment();
    ia.arrangementId = String(nextId);
    ia.instr = instrument;
    this.arrangement.push(ia);

    return nextId;
  }

  /** Appends an assignment with the supplied ID and sorts it by default. The caller owns ID uniqueness. */
  addInstrumentWithId(instrument: Instrument, instrumentId: string, sort = true): void {
    const ia = new InstrumentAssignment();
    ia.arrangementId = instrumentId;
    ia.instr = instrument;
    this.arrangement.push(ia);

    if (sort) {
      this.sort();
    }
  }

  /** Inserts at the given zero-based index, clamped to the list bounds, and returns the assigned ID. */
  addInstrumentAtIndex(instrument: Instrument, index: number, instrumentId?: string): string {
    const assignmentId = instrumentId ?? this.getNextInstrumentId();
    const assignment = new InstrumentAssignment();
    assignment.arrangementId = assignmentId;
    assignment.instr = instrument;
    const boundedIndex = Math.max(0, Math.min(index, this.arrangement.length));
    this.arrangement.splice(boundedIndex, 0, assignment);
    return assignmentId;
  }

  /** Returns the number of assignments, including disabled ones. */
  size(): number {
    return this.arrangement.length;
  }

  /** Looks up the ID at a zero-based index. Returns an empty string when the index has no assignment. */
  getInstrumentId(index: number): string {
    return this.arrangement[index]?.arrangementId ?? '';
  }

  /** Returns the live instrument at a valid zero-based assignment index. Use {@link Arrangement.getInstrumentById} for an optional ID lookup. */
  getInstrument(index: number): Instrument {
    return this.arrangement[index]?.instr;
  }

  /** Returns the first instrument assigned to the given ID, or `undefined` when there is no match. */
  getInstrumentById(id: string): Instrument | undefined {
    return this.arrangement.find((ia) => ia.arrangementId === id)?.instr;
  }

  /** Returns a shallow snapshot of the assignment order. The assignment objects remain shared. */
  getArrangement(): InstrumentAssignment[] {
    return [...this.arrangement];
  }

  /** Removes disabled assignments from this arrangement. */
  clearUnusedInstrAssignments(): void {
    this.arrangement = this.arrangement.filter((ia) => ia.enabled);
  }

  /** Removes the assignment at the given index and returns its instrument, or `null` if none was removed. Negative indices count from the end. */
  removeInstrument(index: number): Instrument | null {
    return this.arrangement.splice(index, 1)[0]?.instr ?? null;
  }

  /** Removes the first assignment with the given ID and returns its instrument, or `null` if the ID is absent. */
  removeInstrumentById(arrangementId: string): Instrument | null {
    const index = this.arrangement.findIndex((ia) => ia.arrangementId === arrangementId);
    if (index < 0) return null;
    return this.removeInstrument(index);
  }

  /** Replaces the instrument for the given ID while preserving its assignment. Returns whether the assignment exists. */
  replaceInstrument(arrangementId: string, instrument: Instrument): boolean {
    const assignment = this.arrangement.find((ia) => ia.arrangementId === arrangementId);
    if (!assignment) return false;
    assignment.instr = instrument;
    return true;
  }

  /**
   * Atomically changes the enabled flag and/or ID, trimming the proposed ID.
   * Returns false without mutation for a missing assignment, a blank or duplicate ID, or an unchanged assignment.
   */
  updateAssignment(
    arrangementId: string,
    patch: { enabled?: boolean; nextArrangementId?: string },
  ): boolean {
    const assignment = this.arrangement.find((ia) => ia.arrangementId === arrangementId);
    if (!assignment) return false;

    const nextId = patch.nextArrangementId?.trim();
    const renumber = nextId !== undefined && nextId !== assignment.arrangementId;
    if (nextId === '' || (renumber && this.arrangement.some((ia) => ia.arrangementId === nextId))) {
      return false;
    }

    const enabled = patch.enabled ?? assignment.enabled;
    const changed = assignment.enabled !== enabled || renumber;
    assignment.enabled = enabled;
    if (renumber) {
      assignment.arrangementId = nextId;
      this.sort();
    }
    return changed;
  }

  /** Returns one more than the largest numeric assignment ID as a string. */
  getNextInstrumentId(): string {
    let max = 0;
    for (const ia of this.arrangement) {
      const numericId = parseNumericArrangementId(ia.arrangementId);
      if (numericId !== null) {
        max = Math.max(max, numericId);
      }
    }
    return String(max + 1);
  }

  private sort(): void {
    this.arrangement.sort((a, b) => a.compareTo(b));
  }

  // ─── CSD Generation ───

  private emitInstrument(
    compileData: CompileData,
    ia: InstrumentAssignment,
    transformed: string,
    mixer?: Mixer,
    bindings?: LiveOrchestraSourceBindings,
    generatedMixerWrites?: ReadonlySet<number>,
  ): string {
    if (/[\r\n]/.test(ia.arrangementId)) {
      throw new Error('Arrangement instrument IDs must occupy one line.');
    }
    const name = ia.instr!.getName().replace(/\r\n?|\n/g, ' ');
    // Keep Java's intervening blank line before endin.
    if (!transformed.endsWith('\n')) transformed += '\n';
    if (!transformed.endsWith('\n\n')) transformed += '\n';
    let entry = '',
      exit = '';
    const targets = compiledClipTargets.get(compileData);
    if (targets) {
      const namedTargets = compiledNamedPerformanceTargets.get(compileData);
      let dispatchable = false;
      for (const label of ia.arrangementId.split(',')) {
        const id = label.trim();
        if (/^[1-9]\d*$/.test(id)) {
          targets.add(Number(id));
          dispatchable = true;
        } else if (namedTargets?.has(id.replace(/^\+/, ''))) {
          namedTargets.set(id.replace(/^\+/, ''), true);
          dispatchable = true;
        }
      }
      if (dispatchable && sharedPlaybackCompilations.has(compileData)) {
        entry =
          'iBlueSharedClock = p2\niBlueSharedDuration = p3\np2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n';
        exit = 'p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\n';
      } else if (dispatchable) {
        entry = 'blueClipVoice p1\n';
      }
    } else if (isRuntimeScoreGeneration(compileData)) {
      entry = `;@blue-score-voice ${ia.arrangementId}\n`;
      exit = ';@blue-score-end\n';
    }
    const text = `\tinstr ${ia.arrangementId}\t;${name}\n${entry}${transformed}${exit}\tendin\n\n`;
    const bodies = capturedLiveOrchestraBodies.get(compileData);
    if (bodies) {
      const channel = mixer?.isEnabled()
        ? this.getChannelForArrangementId(mixer, ia.arrangementId, compileData)
        : undefined;
      bodies.push({
        assignment: ia,
        expanded: transformed,
        bindings,
        generatedMixerWrites,
        route: mixer?.isEnabled()
          ? Array.from({ length: compileData.getNchnls() }, (_, index) =>
              this.getMixerVariable(compileData, mixer, channel, index),
            )
          : null,
        text,
      });
    }
    return text;
  }

  /**
   * Generate the orchestra section from all enabled instruments.
   * Skips assignments where the instrument reference is not resolved
   * (this happens when loading from XML without a library second-pass).
   *
   * @param compileData - Shared compilation context
   * @param parameterMap - Optional map from instrument to its Parameter[] for automation
   */
  generateOrchestra(
    compileData: CompileData,
    mixer?: Mixer,
    nchnls = 2,
    parameterMap?: Map<Instrument, Parameter[]>,
  ): string {
    const buffer: string[] = [];

    for (const ia of this.arrangement) {
      if (!ia.enabled) continue;
      if (!ia.instr) continue; // Skip unresolved instrument references

      // Get parameters for this instrument if available
      const instrParams = parameterMap?.get(ia.instr);
      const generatedMixerWrites = capturedLiveOrchestraBodies.has(compileData)
        ? new Set<number>()
        : undefined;
      const bindings = generatedMixerWrites
        ? captureLiveOrchestraSourceBindings(ia.instr, instrParams)
        : undefined;

      // Use parameter-aware generateInstrument if parameters are available
      let instrumentText: string;
      if (ia.instr instanceof JavaScriptInstrument) {
        instrumentText = generateJavaScriptInstrument(compileData, ia.instr, ia.arrangementId);
      } else if (instrParams && typeof (ia.instr as any).generateInstrument === 'function') {
        instrumentText = (ia.instr as any).generateInstrument(instrParams);
      } else {
        instrumentText = ia.instr.generateInstrument();
      }
      if (!instrumentText) continue;

      // Transform instrument text with arrangement ID substitution
      let transformed = this.replaceInstrumentId(ia.arrangementId, instrumentText);

      // Handle blueMixerOut → outc conversion
      transformed = this.convertBlueMixerOut(
        compileData,
        mixer,
        ia.arrangementId,
        transformed,
        nchnls,
        generatedMixerWrites,
      );

      buffer.push(
        this.emitInstrument(compileData, ia, transformed, mixer, bindings, generatedMixerWrites),
      );
    }

    return buffer.join('');
  }

  /** Generates orchestra text for enabled assignments, awaiting each instrument's generator so it can use host-backed runtimes. */
  async generateOrchestraAsync(
    compileData: CompileData,
    mixer?: Mixer,
    nchnls = 2,
    parameterMap?: Map<Instrument, Parameter[]>,
  ): Promise<string> {
    const buffer: string[] = [];

    for (const ia of this.arrangement) {
      if (!ia.enabled) continue;
      if (!ia.instr) continue;

      const instrParams = parameterMap?.get(ia.instr);
      const generatedMixerWrites = capturedLiveOrchestraBodies.has(compileData)
        ? new Set<number>()
        : undefined;
      const bindings = generatedMixerWrites
        ? captureLiveOrchestraSourceBindings(ia.instr, instrParams)
        : undefined;
      let instrumentText = await ia.instr.generateInstrumentAsync(compileData, instrParams);
      if (!instrumentText) continue;

      let transformed = this.replaceInstrumentId(ia.arrangementId, instrumentText);

      transformed = this.convertBlueMixerOut(
        compileData,
        mixer,
        ia.arrangementId,
        transformed,
        nchnls,
        generatedMixerWrites,
      );

      buffer.push(
        this.emitInstrument(compileData, ia, transformed, mixer, bindings, generatedMixerWrites),
      );
    }

    return buffer.join('');
  }

  /**
   * Generate global orchestra code from all instruments.
   */
  generateGlobalOrc(compileData: CompileData): string {
    const buffer: string[] = [];
    const seenInstruments = new Set<Instrument>();

    for (const ia of this.arrangement) {
      if (!ia.enabled) continue;
      if (!ia.instr) continue; // Skip unresolved instrument references
      if (seenInstruments.has(ia.instr)) continue;
      const globalOrc = ia.instr.generateGlobalOrc(compileData);
      if (globalOrc) {
        buffer.push(this.replaceInstrumentId(ia.arrangementId, globalOrc));
      }
      seenInstruments.add(ia.instr);
    }

    return buffer.join('\n');
  }

  /**
   * Generate global score code from all enabled instruments.
   */
  generateGlobalSco(_compileData: CompileData): string {
    const buffer: string[] = [];

    for (const ia of this.arrangement) {
      if (!ia.enabled) continue;
      if (!ia.instr) continue;
      const globalSco = ia.instr.generateGlobalSco();
      if (globalSco) {
        buffer.push(this.replaceInstrumentId(ia.arrangementId, globalSco));
      }
    }

    return buffer.join('\n');
  }

  /**
   * Generate any compile-time ftables used by enabled instruments.
   */
  generateFTables(tables: Tables): void {
    for (const ia of this.arrangement) {
      if (!ia.enabled) continue;
      if (!ia.instr) continue;
      ia.instr.generateFTables(tables);
    }
  }

  /** Lets enabled instruments append their user-defined opcodes to the supplied collection. */
  generateUserDefinedOpcodes(udoList: unknown): void {
    for (const ia of this.arrangement) {
      if (!ia.enabled) continue;
      if (!ia.instr) continue;
      ia.instr.generateUserDefinedOpcodes(udoList);
    }
  }

  private replaceInstrumentId(arrangementId: string, input: string): string {
    let replacementId: string;
    const numId = parseInt(arrangementId, 10);
    if (!isNaN(numId)) {
      replacementId = numId.toString();
    } else {
      replacementId = `"${arrangementId}"`;
    }

    let transformed = replaceAll(input, '<INSTR_ID>', replacementId);
    transformed = replaceAll(transformed, '<INSTR_NAME>', arrangementId);
    return transformed;
  }

  private convertBlueMixerOut(
    compileData: CompileData,
    mixer: Mixer | undefined,
    arrangementId: string,
    input: string,
    nchnls: number,
    generatedMixerWrites?: Set<number>,
  ): string {
    if (!input.includes('blueMixerOut') && !input.includes('blueMixerIn')) {
      return input;
    }

    const buffer: string[] = [];
    const lines = input.split(/\r?\n/);
    const code = maskMixerComments(input).split(/\r?\n/);
    let blueMixerInFound = false;

    for (const [index, line] of lines.entries()) {
      const activeLine = code[index]!;
      const mixerIn = blueMixerInLine.exec(activeLine);
      const mixerOut = /^[ \t]*blueMixerOut\b/.test(activeLine);
      if (!mixerIn && !mixerOut) {
        buffer.push(line);
        continue;
      }
      const start = activeLine.search(/\S/);
      const prefix = line.slice(0, start);
      if (prefix.trim()) buffer.push(prefix);
      if (mixerIn) {
        if (!mixer?.isEnabled()) {
          throw new Error('Error: Instrument uses blueMixerIn but mixer is not enabled');
        }

        blueMixerInFound = true;
        const { args } = parseOutputArguments(mixerIn[1]!);
        const channel = this.getChannelForArrangementId(mixer, arrangementId, compileData);

        for (let i = 0; i < nchnls && i < args.length; i++) {
          const arg = args[i].trim();
          const variable = this.getMixerVariable(compileData, mixer, channel, i);
          buffer.push(`${arg} = ${variable}`);
        }
        const suffix = line.slice(mixerIn[0].length);
        if (suffix.trim()) buffer.push(suffix);

        continue;
      }

      if (mixerOut) {
        const call = parseBlueMixerOut(line.slice(start));
        const args = call.args;
        const firstArg = args[0]?.trim() ?? '';

        if (/^".*"$/.test(firstArg)) {
          if (!mixer?.isEnabled()) {
            buffer.push(`outc ${args.slice(1).join(',')}${call.comment}`);
            continue;
          }

          const subChannelName = firstArg.substring(1, firstArg.length - 1);
          const subChannel = Array.from(mixer.getSubChannels()).find(
            (channel) => subChannelName === channel.getName(),
          );

          if (!subChannel) {
            throw new Error(`Unable to find subchannel with name: ${subChannelName}`);
          }

          mixer.addSubChannelDependency(subChannelName);

          for (let i = 1; i < nchnls + 1 && i < args.length; i++) {
            const arg = args[i] ?? '';
            const variable = Mixer.getSubChannelVar(subChannelName, i - 1);
            const operator = blueMixerInFound ? '=' : '+=';
            generatedMixerWrites?.add(buffer.length);
            buffer.push(`${variable} ${operator} ${arg}`);
          }

          if (call.comment) buffer.push(call.comment);

          continue;
        }

        if (!mixer?.isEnabled()) {
          buffer.push(`outc ${args.join(',')}${call.comment}`);
          continue;
        }

        const channel = this.getChannelForArrangementId(mixer, arrangementId, compileData);
        for (let i = 0; i < nchnls && i < args.length; i++) {
          const arg = args[i] ?? '';
          const variable = this.getMixerVariable(compileData, mixer, channel, i);
          const operator = blueMixerInFound ? '=' : '+=';
          generatedMixerWrites?.add(buffer.length);
          buffer.push(`${variable} ${operator} ${arg}`);
        }

        if (call.comment) buffer.push(call.comment);

        continue;
      }
    }

    return buffer.join('\n');
  }

  private getChannelForArrangementId(
    mixer: Mixer,
    arrangementId: string,
    compileData?: CompileData,
  ): Channel | undefined {
    const assignedInstrument = this.getInstrumentById(arrangementId);
    const sourceId =
      (assignedInstrument && compileData?.getInstrSourceId(assignedInstrument)) ?? arrangementId;
    const channels = mixer.getAllSourceChannels();
    // Track and arrangement associations survive display-name edits. Java's
    // mixer also accepts the historic numeric channel name without an association.
    return (
      channels.find((channel) => channel.getAssociation() === sourceId) ??
      channels.find((channel) => channel.getName() === arrangementId)
    );
  }

  private getMixerVariable(
    compileData: CompileData,
    mixer: Mixer,
    channel: Channel | undefined,
    outputIndex: number,
  ): string {
    if (!channel) {
      return Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, outputIndex);
    }

    const channelId = compileData.getChannelIdAssignments().get(channel);
    if (typeof channelId !== 'number') {
      throw new Error(`Unable to find mixer channel assignment for channel: ${channel.getName()}`);
    }

    return Mixer.getChannelVar(channelId, outputIndex);
  }

  // ─── XML Serialization ───

  /** Serializes the current assignment order into a new arrangement element. */
  saveAsXML(): Element {
    const elem = new Element('arrangement');
    for (const ia of this.arrangement) {
      elem.addElement(ia.saveAsXML());
    }
    return elem;
  }

  /** Loads an arrangement and validates its assignments using the supplied context. */
  static loadFromXML(data: Element, context = new XmlLoadContext(data)): Arrangement {
    checkRoot(data, 'arrangement', context);
    checkShape(data, [], ['instrumentAssignment'], context, ['instrumentAssignment']);
    const arr = new Arrangement();
    const items = data.getElements('instrumentAssignment');

    while (items.hasMoreElements()) {
      const elem = items.next();
      arr.arrangement.push(InstrumentAssignment.loadFromXML(elem, context));
    }

    return arr;
  }

  /** Compatibility entry point for reading an arrangement. The library argument is unused. */
  static loadFromXMLWithLibrary(data: Element, _iLibrary: unknown): Arrangement {
    return Arrangement.loadFromXML(data);
  }
}

function parseNumericArrangementId(arrangementId: string): number | null {
  const trimmed = arrangementId.trim();
  if (!/^-?\d+$/.test(trimmed)) {
    return null;
  }
  return Number.parseInt(trimmed, 10);
}
