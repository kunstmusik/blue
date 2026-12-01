import type { CopyMode } from '../deep-copyable';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import type { ObjRefLoadMap } from '../serialization/obj-ref-map';
import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from '../serialization/xml-load';
import { Element } from '../serialization/xml-reader';
import { checkShape, readText } from '../utilities/xml';
import { Machine } from './machine';
import { BASIC_SOUND_OBJECT_CHILDREN, initBasicFromXML } from './sound-object-utilities';

/** @deprecated Use Machine for new objects. */
export class Sound extends Machine {
  /** Creates an Audio Machine with the legacy Sound defaults or copies the supplied Machine. */
  constructor(other?: Machine, mode: CopyMode = 'duplication') {
    super(other, mode);
    if (!other) this.setName('Sound');
  }

  private static loadBlueSynthBuilderFromText(source: string): BlueSynthBuilder {
    const trimmed = source.trim();
    if (!trimmed) return new BlueSynthBuilder();
    try {
      const root = Element.parse(trimmed);
      if (root.getName() === 'instrument') return BlueSynthBuilder.loadFromXML(root);
      const nestedInstrument = root.getElement('instrument');
      if (nestedInstrument) return BlueSynthBuilder.loadFromXML(nestedInstrument);
    } catch {
      // Fall through to legacy plain-text migration behavior.
    }
    const legacy = new BlueSynthBuilder();
    legacy.setInstrumentText(source);
    return legacy;
  }

  /** Returns the embedded instrument as serialized BlueSynthBuilder XML. */
  getBSBInstrumentText(): string {
    return this.getBlueSynthBuilder().saveAsXML().toXml();
  }

  /** Replaces the embedded instrument from XML or legacy plain Csound orchestra text. */
  setBSBInstrumentText(text: string): void {
    this.setBlueSynthBuilder(Sound.loadBlueSynthBuilderFromText(text));
  }

  /** Reconstructs the scripted Sound object from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(
    data: Element,
    _objRefMap?: ObjRefLoadMap,
    context?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): Sound {
    const ctx = context ?? new XmlLoadContext(data);
    const type = data.getAttribute('type');
    if (
      data.getName() === 'soundObject' &&
      (type === 'Machine' || type === 'blue.soundObject.Machine')
    ) {
      const machine = Machine.loadFromXML(data, _objRefMap, ctx);
      const sound = new Sound(machine, 'history');
      return context ? sound : requireXmlValue(ctx.result(sound), sink);
    }
    if (
      data.getName() !== 'soundObject' ||
      type === null ||
      !['Sound', 'blue.soundObject.Sound'].includes(type)
    )
      throw ctx.at(data).error({
        code: 'type',
        member: '@type',
        value: type ?? '',
        message: 'Unsupported Sound type.',
        recovery: 'Supply a supported concrete SoundObject type.',
      });
    checkShape(
      data,
      ['type'],
      [...BASIC_SOUND_OBJECT_CHILDREN, 'instrument', 'instrumentText', 'comment'],
      ctx,
    );
    const obj = new Sound();
    const commentElement = data.getElement('comment');
    if (commentElement) readText(commentElement, ctx);
    const instrumentTextElement = data.getElement('instrumentText');
    if (instrumentTextElement) readText(instrumentTextElement, ctx);
    initBasicFromXML(obj, data, ctx);

    const instrElem = data.getElement('instrument');
    if (instrElem !== null) {
      obj.setBlueSynthBuilder(BlueSynthBuilder.loadFromXML(instrElem, _objRefMap, ctx));
    } else {
      const instrText = data.getTextString('instrumentText');
      if (instrText !== null) {
        const migratedInstrument = new BlueSynthBuilder();
        migratedInstrument.setInstrumentText(instrText);
        obj.setBlueSynthBuilder(migratedInstrument);
      }
    }

    const oldText = data.getElement('instrumentText');
    if (instrElem && oldText) {
      const historical = new BlueSynthBuilder();
      historical.setInstrumentText(readText(oldText, ctx));
      if (historical.saveAsXML().toXml() !== obj.getBlueSynthBuilder().saveAsXML().toXml())
        throw ctx.at(oldText).error({
          code: 'conflict',
          message: 'Competing Sound instrument representations.',
          recovery: 'Keep one equivalent instrument representation.',
        });
    }
    const comment = data.getTextString('comment');
    if (comment !== null) obj.setComment(comment);

    return context ? obj : requireXmlValue(ctx.result(obj), sink);
  }

  override deepCopy(mode: CopyMode = 'duplication'): Sound {
    return new Sound(this, mode);
  }
}
