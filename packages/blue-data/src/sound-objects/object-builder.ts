import type { CopyMode } from '../deep-copyable';
import { BSBGraphicInterface } from '../instruments/blue-synth-builder/bsb-graphic-interface';
import { PresetGroup } from '../instruments/blue-synth-builder/preset-group';
import type { ObjRefLoadMap } from '../serialization/obj-ref-map';
import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from '../serialization/xml-load';
import { Element } from '../serialization/xml-reader';
import { checkShape, readText, readBoolean, readEnum, parseXmlBoolean } from '../utilities/xml';
import { Machine } from './machine';
import { BASIC_SOUND_OBJECT_CHILDREN, initBasicFromXML } from './sound-object-utilities';

/** Script or external execution backends supported by ObjectBuilder. */
export type ObjectBuilderLanguageType = 'PYTHON' | 'JAVASCRIPT' | 'CLOJURE' | 'EXTERNAL';

const OBJECT_BUILDER_LANGUAGE_TYPES: ReadonlySet<string> = new Set([
  'PYTHON',
  'JAVASCRIPT',
  'CLOJURE',
  'EXTERNAL',
]);

/** @deprecated Use Machine for new objects. */
export class ObjectBuilder extends Machine {
  /** Creates a Score Machine with the legacy ObjectBuilder defaults or copies the supplied Machine. */
  constructor(other?: Machine, mode: CopyMode = 'duplication') {
    super(other, mode);
    if (!other) {
      this.setName('ObjectBuilder');
      this.setOutputMode('SCORE');
    }
  }

  /** Returns the preset hierarchy, creating an empty group if necessary. */
  override getPresetGroup(): PresetGroup {
    let group = super.getPresetGroup();
    if (!group) {
      group = new PresetGroup();
      super.setPresetGroup(group);
    }
    return group;
  }

  /** Sets the custom score generator source. */
  override setCode(code: string): void {
    super.setCode(code ?? '');
  }

  /** Sets the command line used for external script execution. */
  override setCommandLine(commandLine: string): void {
    super.setCommandLine(commandLine ?? '');
  }

  /** Replaces the comment on the ObjectBuilder. */
  override setComment(comment: string): void {
    super.setComment(comment ?? '');
  }

  /** Selects a backend by name, ignoring case and surrounding spaces. Unrecognized names select Python. */
  override setLanguageType(languageType: string): void {
    const normalized = (languageType ?? '').trim().toUpperCase();
    super.setLanguageType(
      OBJECT_BUILDER_LANGUAGE_TYPES.has(normalized)
        ? (normalized as ObjectBuilderLanguageType)
        : 'PYTHON',
    );
  }

  /** Reports whether this ObjectBuilder uses the Python backend. */
  isPythonLanguage(): boolean {
    return this.getLanguageType() === 'PYTHON';
  }

  /** Reconstructs the object builder from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(
    data: Element,
    _objRefMap?: ObjRefLoadMap,
    context?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): ObjectBuilder {
    const ctx = context ?? new XmlLoadContext(data);
    const type = data.getAttribute('type');
    if (
      data.getName() === 'soundObject' &&
      (type === 'Machine' || type === 'blue.soundObject.Machine')
    ) {
      const machine = Machine.loadFromXML(data, _objRefMap, ctx);
      const builder = new ObjectBuilder(machine, 'history');
      return context ? builder : requireXmlValue(ctx.result(builder), sink);
    }
    if (
      data.getName() !== 'soundObject' ||
      type === null ||
      !['ObjectBuilder', 'blue.soundObject.ObjectBuilder'].includes(type)
    )
      throw ctx.at(data).error({
        code: 'type',
        member: '@type',
        value: type ?? '',
        message: 'Unsupported ObjectBuilder type.',
        recovery: 'Supply a supported concrete SoundObject type.',
      });
    checkShape(
      data,
      ['type', 'editEnabled'],
      [
        ...BASIC_SOUND_OBJECT_CHILDREN,
        'code',
        'commandLine',
        'graphicInterface',
        'presetGroup',
        'comment',
        'languageType',
        'isExternal',
        'syntaxType',
      ],
      ctx,
    );
    const builder = new ObjectBuilder();
    const syntaxTypeElement = data.getElement('syntaxType');
    if (syntaxTypeElement) readText(syntaxTypeElement, ctx);
    const isExternalElement = data.getElement('isExternal');
    if (isExternalElement) readText(isExternalElement, ctx);
    const languageTypeElement = data.getElement('languageType');
    if (languageTypeElement) readText(languageTypeElement, ctx);
    const commentElement = data.getElement('comment');
    if (commentElement) readText(commentElement, ctx);
    const commandLineElement = data.getElement('commandLine');
    if (commandLineElement) readText(commandLineElement, ctx);
    const codeElement = data.getElement('code');
    if (codeElement) readText(codeElement, ctx);
    initBasicFromXML(builder, data, ctx);

    const editEnabled = data.getAttribute('editEnabled');
    if (editEnabled !== null)
      builder.setEditEnabled(parseXmlBoolean(editEnabled, ctx, '@editEnabled'));
    const language = data.getElement('languageType');
    const external = data.getElement('isExternal');
    const current = language
      ? readEnum(language, ['PYTHON', 'JAVASCRIPT', 'CLOJURE', 'EXTERNAL'], ctx)
      : undefined;
    const historical = external ? (readBoolean(external, ctx) ? 'EXTERNAL' : 'PYTHON') : undefined;
    if (current && historical && current !== historical)
      throw ctx.at(language!).error({
        code: 'conflict',
        message: 'Conflicting ObjectBuilder language representations.',
        recovery: 'Keep one equivalent language setting.',
      });
    builder.setLanguageType(current ?? historical ?? 'PYTHON');
    const syntax = data.getElement('syntaxType');
    if (syntax) {
      const value = readText(syntax, ctx);
      if (value !== 'Python')
        throw ctx.at(syntax).error({
          code: 'value',
          value,
          message: 'Unsupported historical editor syntax choice.',
          recovery: 'Convert this editor choice with a compatible historical editor.',
        });
      ctx.at(syntax).diagnostic({
        code: 'SL-H02',
        severity: 'warning',
        member: 'syntaxType',
        value,
        message: 'Redundant historical Python editor setting normalized.',
        recovery:
          'The editor hint is omitted; the canonical language setting preserves execution mode.',
      });
    }
    for (const child of data.getElements()) {
      switch (child.getName()) {
        case 'code':
          builder.setCode(readText(child, ctx));
          break;
        case 'commandLine':
          builder.setCommandLine(readText(child, ctx));
          break;
        case 'comment':
          builder.setComment(readText(child, ctx));
          break;
        case 'graphicInterface': {
          const gi = new BSBGraphicInterface();
          gi.loadFromXML(child, ctx);
          builder.setGraphicInterface(gi);
          break;
        }
        case 'presetGroup':
          builder.setPresetGroup(PresetGroup.loadFromXML(child, ctx));
          break;
      }
    }

    return context ? builder : requireXmlValue(ctx.result(builder), sink);
  }

  override deepCopy(mode: CopyMode = 'duplication'): ObjectBuilder {
    return new ObjectBuilder(this, mode);
  }
}
