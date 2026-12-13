/**
 * GenericInstrument — an instrument defined by raw Csound orchestra text.
 * Mirrors the Java GenericInstrument class.
 */
import { Instrument } from './instrument';
import { Element } from '../serialization/xml-reader';
import { XmlLoadContext, requireXmlValue } from '../serialization/xml-load';
import type { XmlDiagnosticSink } from '../serialization/xml-load';
import { checkShape, readText, parseXmlBoolean } from '../utilities/xml';
import { ObjRefSaveMap } from '../serialization/obj-ref-map';
import { DeepCopyable } from '../deep-copyable';
import { OpcodeList } from '../opcodes/opcode-list';
import {
  appendUserDefinedOpcodes,
  compiledInstrumentOpcodeRenames,
} from '../opcodes/udo-utilities';
import { replaceGlobalOrcOpcodeNames, replaceOpcodeNames } from '../utilities/text';

/** Csound instrument written directly as orchestra text, with optional global source and user-defined opcodes. */
export class GenericInstrument extends Instrument implements DeepCopyable<GenericInstrument> {
  private _text = '';
  private _globalOrc = '';
  private _globalSco = '';
  private _opcodeList = new OpcodeList();

  /** Creates an untitled instrument with empty source text. */
  constructor() {
    super();
    this.setName('untitled');
  }

  /** Returns the authored instrument body before opcode renaming. */
  getText(): string {
    return this._text;
  }

  /** Sets the instrument body. Supply code to go inside the generated `instr` and `endin` wrapper. */
  setText(text: string): void {
    this._text = text ?? '';
  }

  /** Returns the orchestra source contributed to the global orchestra section. */
  getGlobalOrc(): string {
    return this._globalOrc;
  }

  /** Sets the global orchestra source associated with this instrument. */
  setGlobalOrc(globalOrc: string): void {
    this._globalOrc = globalOrc ?? '';
  }

  /** Returns the score source contributed to the global score section. */
  getGlobalSco(): string {
    return this._globalSco;
  }

  /** Sets the global score source associated with this instrument. */
  setGlobalSco(globalSco: string): void {
    this._globalSco = globalSco ?? '';
  }

  /** Returns the live collection of user-defined opcodes owned by the instrument. */
  getOpcodeList(): OpcodeList {
    return this._opcodeList;
  }

  /** Replaces this instrument's opcode list with the supplied instance. */
  setOpcodeList(opcodeList: OpcodeList): void {
    this._opcodeList = opcodeList;
  }

  /** Appends the instrument's opcodes to the shared list and records renamed entries for the next generation. */
  override generateUserDefinedOpcodes(udoList: unknown): void {
    if (!(udoList instanceof OpcodeList)) {
      return;
    }

    compiledInstrumentOpcodeRenames.set(
      this,
      appendUserDefinedOpcodes(new OpcodeList(this._opcodeList), udoList),
    );
  }

  /** Returns the global orchestra contribution, or `null` if empty. */
  override generateGlobalOrc(): string | null {
    return this._globalOrc
      ? this.applyCompiledOpcodeRenames(this._globalOrc, replaceGlobalOrcOpcodeNames)
      : null;
  }

  /** Returns the global score contribution, or `null` if empty. */
  override generateGlobalSco(): string | null {
    return this._globalSco || null;
  }

  /** Returns the source body with the pending user-defined opcode renames applied for this compilation. */
  override generateInstrument(): string {
    return this.applyCompiledOpcodeRenames(this._text);
  }

  private applyCompiledOpcodeRenames(text: string, replaceNames = replaceOpcodeNames): string {
    const renames = compiledInstrumentOpcodeRenames.get(this);
    return renames?.size ? replaceNames(renames, text) : text;
  }

  // ─── XML ───

  /** Serializes the authored instrument, including its global code and opcodes. */
  saveAsXML(_objRefMap?: ObjRefSaveMap): Element {
    const elem = new Element('instrument');
    elem.setAttribute('type', 'blue.orchestra.GenericInstrument');
    elem.setAttribute('enabled', this._enabled.toString());
    elem.addElement('name').setText(this._name);
    elem.addElement('comment').setText(this._comment);
    elem.addElement('globalOrc').setText(this._globalOrc);
    elem.addElement('globalSco').setText(this._globalSco);
    elem.addElement('instrumentText').setText(this._text);
    elem.addElement(this._opcodeList.saveAsXML());
    return elem;
  }

  /** Loads and validates a generic instrument from an XML element. */
  static loadFromXML(
    data: Element,
    context?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): GenericInstrument {
    const ctx = context ?? new XmlLoadContext(data);
    checkShape(
      data,
      ['type', 'enabled'],
      ['name', 'comment', 'globalOrc', 'globalSco', 'instrumentText', 'opcodeList'],
      ctx,
    );
    if (
      data.getName() !== 'instrument' ||
      data.getAttribute('type') !== 'blue.orchestra.GenericInstrument'
    )
      throw ctx.at(data).error({
        code: 'type',
        member: '@type',
        value: data.getAttribute('type') ?? '',
        message: 'Expected GenericInstrument instrument type.',
        recovery: 'Use the matching instrument loader.',
      });
    const text = (field: string): string | null => {
      const child = data.getElement(field);
      return child ? readText(child, ctx) : null;
    };
    const instr = new GenericInstrument();
    const name = text('name');
    if (name !== null) {
      instr.setName(name);
    }
    instr.setComment(text('comment') ?? '');
    instr.setEnabled(
      parseXmlBoolean(data.getAttribute('enabled') ?? 'true', ctx.at(data), '@enabled'),
    );
    instr.setText(text('instrumentText') ?? '');
    const go = text('globalOrc');
    if (go !== null) instr._globalOrc = go;
    const gs = text('globalSco');
    if (gs !== null) instr._globalSco = gs;
    const opcodeList = data.getElement('opcodeList');
    if (opcodeList) instr._opcodeList = OpcodeList.loadFromXML(opcodeList, ctx);
    return context ? instr : requireXmlValue(ctx.result(instr), sink);
  }

  /** Copies the authored code, metadata, and opcodes into an independent instrument. */
  deepCopy(): GenericInstrument {
    const copy = new GenericInstrument();
    copy._name = this._name;
    copy._enabled = this._enabled;
    copy._comment = this._comment;
    copy._text = this._text;
    copy._globalOrc = this._globalOrc;
    copy._globalSco = this._globalSco;
    copy._opcodeList = OpcodeList.loadFromXML(this._opcodeList.saveAsXML());
    return copy;
  }
}
