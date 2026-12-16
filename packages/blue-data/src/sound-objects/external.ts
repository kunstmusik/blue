import { AbstractSoundObject } from './abstract-sound-object';
import { NoteList } from './note-list';
import { TimeContext } from '../time/time-context';
import { CompileData } from '../compile-data';
import { Element } from '../serialization/xml-reader';
import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from '../serialization/xml-load';
import { checkShape, readText } from '../utilities/xml';
import { BASIC_SOUND_OBJECT_CHILDREN } from './sound-object-utilities';
import { ObjRefSaveMap, ObjRefLoadMap } from '../serialization/obj-ref-map';
import { SoundObject } from './sound-object';
import { initBasicFromXML, getBasicXML } from './sound-object-utilities';
import {
  getNotes,
  applyNoteProcessorChain,
  applyNoteProcessorChainAsync,
  applyTimeBehavior,
  setScoreStart,
} from '../utilities/score';

/** Host adapter that executes an external score generator and returns its output. */
export interface ExternalCommandExecutor {
  /** Runs the configured command with the score source and optional working directory, returning generated score text. */
  execute(commandLine: string, textBody: string, projectDir: string | null): string;
}

/** Source passed to the host for one request-local external Machine evaluation. */
export interface ExternalMachineRequest {
  /** Authored command with the normal Blue input and output file placeholders. */
  readonly commandLine: string;
  /** Expanded UTF-8 input source delivered to the command. */
  readonly text: string;
}

/** Host-owned asynchronous generation, using the project and cancellation authority captured for the request. */
export type ExternalMachineExecutor = (request: ExternalMachineRequest) => Promise<string>;

const machineExecutors = new WeakMap<CompileData, { execute?: ExternalMachineExecutor }>();

export function setExternalMachineExecutor(
  compileData: CompileData,
  execute?: ExternalMachineExecutor,
): void {
  machineExecutors.set(compileData, { execute });
}

export function getScopedMachineExecutor(compileData: CompileData) {
  return machineExecutors.get(compileData);
}

let _executor: ExternalCommandExecutor | null = null;

/** Registers the host adapter used to run external score commands. */
export function setExternalCommandExecutor(executor: ExternalCommandExecutor | null): void {
  _executor = executor;
}

/** Returns the registered host adapter for external score commands. */
export function getExternalCommandExecutor(): ExternalCommandExecutor | null {
  return _executor;
}

export class External extends AbstractSoundObject {
  private _commandLine = '';
  private _text = '';
  private _syntaxType = 'Python';

  /** Creates a default external or copies a supplied instance. */
  constructor(other?: External) {
    super();
    this.setName('External');
    this._syntaxType = 'Python';
    this._backgroundColor = 0x404040;
    if (other) {
      this.copyFrom(other);
      this._commandLine = other._commandLine;
      this._text = other._text;
      this._syntaxType = other._syntaxType;
    }
  }

  /** Returns the command-line text supplied to the generator. */
  getCommandLine(): string {
    return this._commandLine;
  }
  /** Sets the command-line text supplied to the generator. */
  setCommandLine(cmd: string): void {
    this._commandLine = cmd;
  }

  /** Returns the authored text. */
  getText(): string {
    return this._text;
  }
  /** Sets the authored text. */
  setText(text: string): void {
    this._text = text;
  }

  /** Returns the syntax type stored on the external score object. */
  getSyntaxType(): string {
    return this._syntaxType;
  }
  /** Sets the syntax type stored on the external score object. */
  setSyntaxType(type: string): void {
    this._syntaxType = type;
  }

  /**
   * Generates and processes notes from the external command.
   * @throws If the configured executor fails.
   */
  override generateForCSD(
    context: TimeContext,
    _compileData: CompileData,
    _startTime: number,
    _endTime: number,
  ): NoteList {
    if (this._commandLine.trim().length === 0 && this._text.trim().length === 0) {
      return new NoteList();
    }

    const executor = _executor;
    if (!executor) {
      return new NoteList();
    }

    const rawScore = executor.execute(this._commandLine, this._text, null);

    return this.processRawScore(rawScore, context);
  }

  private processRawScore(rawScore: string, context: TimeContext): NoteList {
    const noteList = getNotes(rawScore);
    const processed = applyNoteProcessorChain(noteList, this.getNoteProcessorChain());
    const duration = this.getSubjectiveDuration().toBeats(context);
    const startTime = this.getStartTime().toBeats(context);
    const repeatPoint = this.getRepeatPoint();
    const repeatPointBeats = repeatPoint ? repeatPoint.toBeats(context) : -1;

    applyTimeBehavior(processed, this.getTimeBehavior(), duration, repeatPointBeats);
    setScoreStart(processed, startTime);

    return processed;
  }

  /**
   * Generates external Csound notes and awaits asynchronous note processors.
   * @throws If the configured executor fails.
   */
  async generateForCSDAsync(
    context: TimeContext,
    compileData: CompileData,
    _startTime: number,
    _endTime: number,
  ): Promise<NoteList> {
    if (this._commandLine.trim().length === 0 && this._text.trim().length === 0) {
      return new NoteList();
    }

    const executor = _executor;
    if (!executor) {
      return new NoteList();
    }

    const rawScore = executor.execute(this._commandLine, this._text, null);

    const noteList = getNotes(rawScore);
    const processed = await applyNoteProcessorChainAsync(
      noteList,
      this.getNoteProcessorChain(),
      compileData,
    );
    const duration = this.getSubjectiveDuration().toBeats(context);
    const startTimeOffset = this.getStartTime().toBeats(context);
    const repeatPoint = this.getRepeatPoint();
    const repeatPointBeats = repeatPoint ? repeatPoint.toBeats(context) : -1;

    applyTimeBehavior(processed, this.getTimeBehavior(), duration, repeatPointBeats);
    setScoreStart(processed, startTimeOffset);

    return processed;
  }

  override saveAsXML(_objRefMap?: ObjRefSaveMap): Element {
    const elem = getBasicXML(this, 'blue.soundObject.External');
    elem.addElement('text').setText(this._text);
    elem.addElement('commandLine').setText(this._commandLine);
    elem.addElement('syntaxType').setText(this._syntaxType);
    return elem;
  }

  /** Reconstructs the external score object from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(
    data: Element,
    _objRefMap?: ObjRefLoadMap,
    providedContext?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): External {
    const context = providedContext ?? new XmlLoadContext(data);
    if (
      data.getName() !== 'soundObject' ||
      !['External', 'blue.soundObject.External'].includes(data.getAttribute('type') ?? '')
    )
      throw context.at(data).error({
        code: 'type',
        member: '@type',
        value: data.getAttribute('type') ?? '',
        message: 'Unsupported External root/type.',
        recovery: 'Supply the declared concrete SoundObject root and type.',
      });
    checkShape(
      data,
      ['type'],
      [...BASIC_SOUND_OBJECT_CHILDREN, 'text', 'commandLine', 'syntaxType'],
      context,
    );
    const object = new External();
    initBasicFromXML(object, data, context);
    const text = data.getElement('text');
    if (text) object._text = readText(text, context);
    const commandLine = data.getElement('commandLine');
    if (commandLine) object._commandLine = readText(commandLine, context);
    const syntaxType = data.getElement('syntaxType');
    if (syntaxType) object._syntaxType = readText(syntaxType, context);
    return providedContext ? object : requireXmlValue(context.result(object), sink);
  }

  override deepCopy(): SoundObject {
    return new External(this);
  }
}
