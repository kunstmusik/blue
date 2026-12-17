import {
  generatePlacementNotes,
  generatePlacementNotesAsync,
  recordRuntimeClipScoreNotes,
} from '../score/runtime-score-provenance';
import type { CopyMode } from '../deep-copyable';
import { PythonProcessor } from '../note-processors/python-processor';
import { CompileData } from '../compile-data';
import { getJavaRuntimeClient, type JavaRuntimeError } from '../java-runtime';
import type { ScoreGenerationOptions } from '../score/score-generation-options';
import { Element } from '../serialization/xml-reader';
import type { ObjRefLoadMap, ObjRefSaveMap } from '../serialization/obj-ref-map';
import type { XmlDiagnosticSink, XmlLoadContext } from '../serialization/xml-load';
import { TimeContext } from '../time/time-context';
import {
  applyNoteProcessorChain,
  applyNoteProcessorChainAsync,
  applyTimeBehavior,
  getNotes,
  getTotalDuration,
  parseMachineNoteText,
  setScoreStart,
} from '../utilities/score';
import { BSBCompilationUnit } from '../instruments/blue-synth-builder/bsb-compilation-unit';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { BSBGraphicInterface } from '../instruments/blue-synth-builder/bsb-graphic-interface';
import { collectBsbWidgets } from '../instruments/blue-synth-builder/bsb-identity';
import { PresetGroup } from '../instruments/blue-synth-builder/preset-group';
import { AbstractSoundObject } from './abstract-sound-object';
import { getExternalCommandExecutor, getScopedMachineExecutor } from './external';
import { executeJavaScriptCode } from './javascript-object';
import { loadMachineFromXML, saveMachineAsXML } from './machine-xml';
import { Note } from './note';
import { NoteList } from './note-list';
import { withSoundOccurrences, withSoundOccurrencesAsync } from './sound-occurrences';
import type { ObjectBuilder, ObjectBuilderLanguageType } from './object-builder';
import type { Sound } from './sound';
import { TimeBehavior } from './time-behavior';

/** Selects the private instrument, custom score, or both output paths. */
export type MachineOutputMode = 'AUDIO' | 'SCORE' | 'BOTH';
/** Selects literal Csound events or a script that emits Csound score text. */
export type MachineScoreMode = 'CSOUND_SCORE' | 'SCRIPT';

/** Authored Machine state shared by its serialization and generation paths. */
export class Machine extends AbstractSoundObject {
  private template: BlueSynthBuilder;
  private outputMode: MachineOutputMode = 'AUDIO';
  private scoreMode: MachineScoreMode = 'SCRIPT';
  private languageType: ObjectBuilderLanguageType = 'PYTHON';
  private code = '';
  private noteText = '';
  private commandLine = '';
  private comment = '';

  /** Creates an Audio Machine or copies the supplied Machine using the requested identity policy. */
  constructor(other?: Machine, mode: CopyMode = 'duplication') {
    super();
    this.setName('Machine');
    this.template = other ? other.template.deepCopy(mode) : new BlueSynthBuilder();
    if (other) {
      this.copyFrom(other);
      this.outputMode = other.outputMode;
      this.scoreMode = other.scoreMode;
      this.languageType = other.languageType;
      this.code = other.code;
      this.noteText = other.noteText;
      this.commandLine = other.commandLine;
      this.comment = other.comment;
    } else {
      this.template.setPresetGroup(new PresetGroup());
    }
  }

  /** Copies a legacy Sound into a Machine while preserving persistent IDs. */
  static fromLegacySound(sound: Sound): Machine {
    return new Machine(sound, 'history');
  }

  /** Copies a legacy ObjectBuilder into a Machine while preserving persistent IDs. */
  static fromLegacyObjectBuilder(builder: ObjectBuilder): Machine {
    return new Machine(builder, 'history');
  }

  /** Returns the editable BlueSynthBuilder model owned by the Machine. */
  getBlueSynthBuilder(): BlueSynthBuilder {
    return this.template;
  }

  /** Installs the supplied BlueSynthBuilder model directly. */
  setBlueSynthBuilder(template: BlueSynthBuilder): void {
    this.template = template;
  }

  /** Returns the editable widget layout of the embedded builder. */
  getGraphicInterface(): BSBGraphicInterface {
    return this.template.getGraphicInterface();
  }

  /** Replaces the embedded builder’s widget layout. */
  setGraphicInterface(graphicInterface: BSBGraphicInterface): void {
    this.template.setGraphicInterface(graphicInterface);
  }

  /** Returns the embedded preset hierarchy, or null if none is stored. */
  getPresetGroup(): PresetGroup | null {
    return this.template.getPresetGroup();
  }

  /** Sets the embedded preset hierarchy. Pass null to clear it. */
  setPresetGroup(group: PresetGroup | null): void {
    this.template.setPresetGroup(group);
  }

  /** Reports whether the embedded interface allows editing. */
  isEditEnabled(): boolean {
    return this.template.isEditEnabled();
  }

  /** Enables or disables editing of the embedded interface. */
  setEditEnabled(enabled: boolean): void {
    this.template.setEditEnabled(enabled);
  }

  /** Returns the active output mode. */
  getOutputMode(): MachineOutputMode {
    return this.outputMode;
  }

  /** Selects the active output paths. Throws if Both would conflict with a widget named MACHINE_ID. */
  setOutputMode(mode: MachineOutputMode): void {
    if (mode !== 'AUDIO' && mode !== 'SCORE' && mode !== 'BOTH') {
      throw new Error(`Unsupported Machine output mode: ${mode}`);
    }
    if (mode === 'BOTH' && this.hasReservedMachineIdControl()) {
      throw new Error('Machine BOTH output reserves the MACHINE_ID control name');
    }
    if (mode !== 'AUDIO' && this._timeBehavior === TimeBehavior.NOT_SUPPORTED) {
      this._timeBehavior = TimeBehavior.SCALE;
    }
    this.outputMode = mode;
  }

  /** Reports whether a widget already uses the name reserved for self-targeting score events. */
  hasReservedMachineIdControl(): boolean {
    return collectBsbWidgets(this.getGraphicInterface().getRootGroup()).some(
      (widget) => widget.objectName === 'MACHINE_ID',
    );
  }

  /** Reports whether the active mode generates a private instrument. */
  hasPrivateInstrument(): boolean {
    return this.outputMode !== 'SCORE';
  }

  /** Reports whether the active mode generates custom score events. */
  hasCustomScore(): boolean {
    return this.outputMode !== 'AUDIO';
  }

  /** Returns the stored custom score source kind. */
  getScoreMode(): MachineScoreMode {
    return this.scoreMode;
  }

  /** Selects the source kind and retains the stored text for both kinds. */
  setScoreMode(mode: MachineScoreMode): void {
    if (mode !== 'CSOUND_SCORE' && mode !== 'SCRIPT') {
      throw new Error(`Unsupported Machine score mode: ${mode}`);
    }
    this.scoreMode = mode;
  }

  /** Returns the stored execution backend for script mode. */
  getLanguageType(): ObjectBuilderLanguageType {
    return this.languageType;
  }

  /** Selects the execution backend for script mode. */
  setLanguageType(language: ObjectBuilderLanguageType): void {
    if (!['PYTHON', 'JAVASCRIPT', 'CLOJURE', 'EXTERNAL'].includes(language)) {
      throw new Error(`Unsupported Machine script language: ${language}`);
    }
    this.languageType = language;
  }

  /** Reports whether the active script or note processor chain requires a Java runtime. */
  usesJavaRuntime(): boolean {
    return (
      this.hasCustomScore() &&
      (this.getNoteProcessorChain()
        .getProcessors()
        .some((processor) => processor instanceof PythonProcessor) ||
        (this.scoreMode === 'SCRIPT' &&
          (this.languageType === 'PYTHON' || this.languageType === 'CLOJURE')))
    );
  }

  /** Returns the stored custom score generator source. */
  getCode(): string {
    return this.code;
  }

  /** Replaces the custom score generator source. */
  setCode(code: string): void {
    this.code = code;
  }

  /** Returns the stored literal Csound score text. */
  getNoteText(): string {
    return this.noteText;
  }

  /** Replaces the literal Csound score text. */
  setNoteText(noteText: string): void {
    this.noteText = noteText;
  }

  /** Returns the command line used for external script execution. */
  getCommandLine(): string {
    return this.commandLine;
  }

  /** Sets the command line used for external script execution. */
  setCommandLine(commandLine: string): void {
    this.commandLine = commandLine;
  }

  /** Returns the Machine comment. */
  getComment(): string {
    return this.comment;
  }

  /** Replaces the Machine comment. */
  setComment(comment: string): void {
    this.comment = comment;
  }

  override getTimeBehavior(): TimeBehavior {
    return this.outputMode === 'AUDIO' ? TimeBehavior.NOT_SUPPORTED : this._timeBehavior;
  }

  /** Returns the stored timing behavior, including while Audio mode suppresses it. */
  getAuthoredTimeBehavior(): TimeBehavior {
    return this._timeBehavior;
  }

  /** Returns the Audio placement start in Csound beats, null for an invalid Audio duration, or undefined for custom score output. */
  getRangeOriginBeats(context: TimeContext): number | null | undefined {
    if (this.outputMode !== 'AUDIO') return undefined;
    const duration = this.getSubjectiveDuration().toBeats(context);
    return Number.isFinite(duration) && duration > 0 ? this.getStartTime().toBeats(context) : null;
  }

  private audioNotes(
    context: TimeContext,
    compileData: CompileData,
    startTime: number,
    endTime: number,
    options?: ScoreGenerationOptions,
  ): NoteList {
    const objectStart = this._startTime.toBeats(context);
    return withSoundOccurrences(
      compileData,
      0,
      objectStart + startTime,
      endTime > startTime ? objectStart + endTime : -1,
      () => {
        const notes = new NoteList();
        const duration = this._subjectiveDuration.toBeats(context);
        const end = endTime > 0 && endTime < duration ? endTime : duration;
        const noteDuration = end - startTime;
        if (!Number.isFinite(noteDuration) || noteDuration <= 0) return notes;
        const instrumentNumber = compileData.reserveInstrumentNumber();
        const note = new Note();
        note.setPField(String(instrumentNumber), 1);
        note.setStartTime(objectStart + startTime);
        note.setSubjectiveDuration(noteDuration);
        note.setSoundOccurrence({
          instrument: this.template,
          machine: this,
          instrumentNumber,
          trackId: options?.trackId,
          envelopeStart: objectStart,
          envelopeDuration: duration,
        });
        notes.add(note);
        recordRuntimeClipScoreNotes(compileData, this, notes);
        return notes;
      },
    );
  }

  private compiledSource(): string {
    if (this.outputMode === 'BOTH' && this.hasReservedMachineIdControl()) {
      throw new Error('Machine BOTH output reserves the MACHINE_ID control name');
    }
    const unit = new BSBCompilationUnit();
    this.getGraphicInterface().collectReplacements(unit);
    return unit.replaceBSBValues(this.scoreMode === 'SCRIPT' ? this.code : this.noteText);
  }

  private executeExternal(code: string): string {
    if (!this.commandLine.trim() && !code.trim()) return '';
    const executor = getExternalCommandExecutor();
    if (!executor)
      throw new Error('Machine EXTERNAL execution requires an external command executor');
    return executor.execute(this.commandLine, code, null);
  }

  private parseScore(
    score: string,
    compileData: CompileData,
    options?: ScoreGenerationOptions,
  ): NoteList {
    const notes = this.scoreMode === 'CSOUND_SCORE' ? parseMachineNoteText(score) : getNotes(score);
    const targetError = (index: number, message: string): never => {
      let noteIndex = 0;
      let line = 1;
      if (this.scoreMode === 'CSOUND_SCORE') {
        parseMachineNoteText(score, (_note, sourceLine) => {
          if (noteIndex++ === index) line = sourceLine;
        });
      } else {
        getNotes(score, (_note, offset) => {
          if (noteIndex++ === index) line = score.slice(0, offset).split('\n').length;
        });
      }
      throw new Error(
        `Machine ${this.scoreMode === 'SCRIPT' ? 'script output' : 'note text'} line ${line}: ${message}`,
      );
    };
    const targets = notes.map((note, index) => {
      if (
        !Number.isFinite(note.getStartTime()) ||
        !Number.isFinite(note.getSubjectiveDuration()) ||
        !Number.isFinite(Number(note.getPField(2))) ||
        !Number.isFinite(Number(note.getPField(3)))
      ) {
        targetError(index, 'Invalid generated note timing');
      }
      const p1 = note.getPField(1) ?? '';
      const self = /^(-?)<MACHINE_ID>(\.\d+)?$/.exec(p1);
      if (!self && p1.includes('<MACHINE_ID>')) {
        targetError(index, `Invalid self target: ${p1}`);
      }
      if (self && this.outputMode !== 'BOTH') {
        targetError(index, 'Self targets require Both output');
      }
      return self;
    });
    const groupId = targets.some(Boolean) ? {} : undefined;
    const instrumentNumber = groupId ? compileData.reserveInstrumentNumber() : undefined;
    notes.map((note, index) => {
      const self = targets[index];
      if (!self || !groupId || instrumentNumber === undefined) {
        note.setTrackInstrumentTarget('assignable');
        return;
      }
      note.setPField(`${self[1]}${instrumentNumber}${self[2] ?? ''}`, 1);
      note.setTrackInstrumentTarget('preserve');
      note.setSoundOccurrence({
        groupId,
        instrument: this.template,
        machine: this,
        instrumentNumber,
        trackId: options?.trackId,
        envelopeStart: 0,
        envelopeDuration: 0,
      });
    });
    return notes;
  }

  private finishNotes(notes: NoteList, context: TimeContext): NoteList {
    const behavior = this.getTimeBehavior();
    const hasSelf = notes.map((note) => !!note.getSoundOccurrence()?.groupId).some(Boolean);
    const duration = this.getSubjectiveDuration().toBeats(context);
    const sourceSpan = getTotalDuration(notes);
    const envelopeDuration = behavior === TimeBehavior.NONE ? duration : sourceSpan;
    if (
      hasSelf &&
      behavior !== TimeBehavior.NONE &&
      (!Number.isFinite(sourceSpan) || sourceSpan <= 0)
    ) {
      throw new Error('Machine private envelope requires a finite positive source span');
    }
    for (const note of notes) {
      const occurrence = note.getSoundOccurrence();
      if (occurrence?.groupId) note.setSoundOccurrence({ ...occurrence, envelopeDuration });
    }
    const repeatPoint = this.getRepeatPoint();
    applyTimeBehavior(notes, behavior, duration, repeatPoint ? repeatPoint.toBeats(context) : -1);
    setScoreStart(notes, this.getStartTime().toBeats(context));
    return notes;
  }

  override generateForCSD(
    context: TimeContext,
    compileData: CompileData,
    startTime: number,
    endTime: number,
    options?: ScoreGenerationOptions,
  ): NoteList {
    if (this.outputMode === 'AUDIO')
      return this.audioNotes(context, compileData, startTime, endTime, options);
    const objectStart = this._startTime.toBeats(context);
    return withSoundOccurrences(
      compileData,
      0,
      objectStart + startTime,
      endTime > startTime ? objectStart + endTime : -1,
      () => this.generateCustomScore(context, compileData, options),
    );
  }

  private generateCustomScore(
    context: TimeContext,
    compileData: CompileData,
    options?: ScoreGenerationOptions,
  ): NoteList {
    if (
      this.getNoteProcessorChain()
        .getProcessors()
        .some((processor) => processor instanceof PythonProcessor)
    ) {
      throw new Error(
        'Machine Python note processor requires an asynchronous Java runtime session',
      );
    }
    const notes = generatePlacementNotes(compileData, this, (reserve) => {
      const raw = this.generateRawScore(context, compileData, options);
      for (const note of raw) reserve?.(note.getPCount());
      return raw;
    });
    return this.finishNotes(applyNoteProcessorChain(notes, this.getNoteProcessorChain()), context);
  }

  private generateRawScore(
    context: TimeContext,
    compileData: CompileData,
    options?: ScoreGenerationOptions,
  ): NoteList {
    const source = this.compiledSource();
    let score: string;
    if (this.scoreMode === 'CSOUND_SCORE') score = source;
    else if (this.languageType === 'JAVASCRIPT')
      score = executeJavaScriptCode(
        source,
        this.getSubjectiveDuration().toBeats(context),
        compileData,
      );
    else if (this.languageType === 'EXTERNAL') {
      if (getScopedMachineExecutor(compileData))
        throw new Error(`Machine "${this.getName()}" EXTERNAL requires asynchronous preparation.`);
      score = this.executeExternal(source);
    } else
      throw new Error(
        `Machine ${this.languageType} execution requires an asynchronous Java runtime session`,
      );
    return this.parseScore(score, compileData, options);
  }

  /** Generates notes for the active output mode, awaiting scripts and processors through the compile context. */
  async generateForCSDAsync(
    context: TimeContext,
    compileData: CompileData,
    startTime: number,
    endTime: number,
    options?: ScoreGenerationOptions,
  ): Promise<NoteList> {
    if (this.outputMode === 'AUDIO')
      return this.audioNotes(context, compileData, startTime, endTime, options);
    const objectStart = this._startTime.toBeats(context);
    return withSoundOccurrencesAsync(
      compileData,
      0,
      objectStart + startTime,
      endTime > startTime ? objectStart + endTime : -1,
      () => this.generateCustomScoreAsync(context, compileData, options),
    );
  }

  private async generateCustomScoreAsync(
    context: TimeContext,
    compileData: CompileData,
    options?: ScoreGenerationOptions,
  ): Promise<NoteList> {
    const notes = await generatePlacementNotesAsync(compileData, this, () =>
      this.generateRawScoreAsync(context, compileData, options),
    );
    const processed = await applyNoteProcessorChainAsync(
      notes,
      this.getNoteProcessorChain(),
      compileData,
    );
    return this.finishNotes(processed, context);
  }

  private async generateRawScoreAsync(
    context: TimeContext,
    compileData: CompileData,
    options?: ScoreGenerationOptions,
  ): Promise<NoteList> {
    const source = this.compiledSource();
    const duration = this.getSubjectiveDuration().toBeats(context);
    let score: string;
    if (this.scoreMode === 'CSOUND_SCORE') score = source;
    else if (this.languageType === 'JAVASCRIPT')
      score = executeJavaScriptCode(source, duration, compileData);
    else if (this.languageType === 'EXTERNAL') {
      const scoped = getScopedMachineExecutor(compileData);
      if (!scoped) score = this.executeExternal(source);
      else if (!this.commandLine.trim() && !source.trim()) score = '';
      else {
        try {
          if (!scoped.execute) throw new Error('An external command host adapter is required.');
          score = await scoped.execute({ commandLine: this.commandLine, text: source });
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          throw new Error(`Machine "${this.getName()}" EXTERNAL: ${message}`, { cause: error });
        }
      }
    } else {
      const runtime = getJavaRuntimeClient(compileData);
      if (!runtime)
        throw new Error(`Machine ${this.languageType} execution requires a Java runtime session`);
      const request = { code: source, blueDuration: duration, commandline: this.commandLine };
      const response =
        this.languageType === 'PYTHON'
          ? await runtime.evaluateJythonObjectBuilder(request)
          : await runtime.evaluateClojureScoreObject(request);
      if (!response.ok) throw new Error(formatRuntimeError(response.error));
      score = response.result?.scoreText ?? '';
    }
    return this.parseScore(score, compileData, options);
  }

  override saveAsXML(_objRefMap?: ObjRefSaveMap): Element {
    return saveMachineAsXML(this);
  }

  /** Loads canonical Machine XML with the supplied reference map and diagnostic context. */
  static loadFromXML(
    data: Element,
    objRefMap?: ObjRefLoadMap,
    context?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): Machine {
    return loadMachineFromXML(data, objRefMap, context, sink);
  }

  override deepCopy(mode: CopyMode = 'duplication'): Machine {
    return new Machine(this, mode);
  }
}

function formatRuntimeError(error?: JavaRuntimeError): string {
  const message = error?.message?.trim() || 'Failed to evaluate Machine';
  if (error?.line == null) return message;
  return error.column == null
    ? `${message} (line ${error.line})`
    : `${message} (line ${error.line}, column ${error.column})`;
}
