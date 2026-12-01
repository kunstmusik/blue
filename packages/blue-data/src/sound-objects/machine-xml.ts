import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from '../serialization/xml-load';
import type { ObjRefLoadMap } from '../serialization/obj-ref-map';
import { Element } from '../serialization/xml-reader';
import { checkShape, readEnum, readText } from '../utilities/xml';
import { Machine } from './machine';
import type { Sound } from './sound';
import type { ObjectBuilder } from './object-builder';
import {
  BASIC_SOUND_OBJECT_CHILDREN,
  getBasicXML,
  initBasicFromXML,
} from './sound-object-utilities';

const outputs = ['AUDIO', 'SCORE', 'BOTH'] as const;
const scoreModes = ['CSOUND_SCORE', 'SCRIPT'] as const;
const languages = ['PYTHON', 'JAVASCRIPT', 'CLOJURE', 'EXTERNAL'] as const;

function requiredChild(parent: Element, name: string, context: XmlLoadContext): Element {
  const child = parent.getElement(name);
  if (!child) {
    throw context.at(parent).error({
      code: 'cardinality',
      member: name,
      message: `Missing required ${name} element.`,
      recovery: 'Supply exactly one supported element.',
    });
  }
  return child;
}

function requiredAttribute<T extends string>(
  parent: Element,
  name: string,
  values: readonly T[],
  context: XmlLoadContext,
): T {
  const value = parent.getAttribute(name);
  if (value === null || !values.includes(value as T)) {
    throw context.at(parent).error({
      code: value === null ? 'cardinality' : 'value',
      member: `@${name}`,
      value: value ?? '',
      message: `Expected ${name} to be one of ${values.join(', ')}.`,
      recovery: 'Supply a supported attribute value.',
    });
  }
  return value as T;
}

export function saveMachineAsXML(machine: Machine): Element {
  const element = getBasicXML(
    machine,
    'blue.soundObject.Machine',
    machine.getAuthoredTimeBehavior(),
  );
  element.addElement('outputMode').setText(machine.getOutputMode());
  element.addElement(machine.getBlueSynthBuilder().saveAsXML());
  const score = element.addElement('scoreGeneration');
  score.setAttribute('mode', machine.getScoreMode());
  score.setAttribute('languageType', machine.getLanguageType());
  score.addElement('code').setText(machine.getCode());
  score.addElement('noteText').setText(machine.getNoteText());
  score.addElement('commandLine').setText(machine.getCommandLine());
  element.addElement('comment').setText(machine.getComment());
  return element;
}

export function loadMachineFromXML(
  data: Element,
  objRefMap?: ObjRefLoadMap,
  context?: XmlLoadContext,
  sink?: XmlDiagnosticSink,
): Machine {
  const ctx = context ?? new XmlLoadContext(data);
  const type = data.getAttribute('type');
  if (
    data.getName() !== 'soundObject' ||
    !['Machine', 'blue.soundObject.Machine'].includes(type ?? '')
  ) {
    throw ctx.at(data).error({
      code: 'type',
      member: '@type',
      value: type ?? '',
      message: 'Unsupported Machine type.',
      recovery: 'Supply a supported exact Machine type.',
    });
  }
  checkShape(
    data,
    ['type'],
    [...BASIC_SOUND_OBJECT_CHILDREN, 'outputMode', 'instrument', 'scoreGeneration', 'comment'],
    ctx,
  );
  const output = requiredChild(data, 'outputMode', ctx);
  const instrument = requiredChild(data, 'instrument', ctx);
  const score = requiredChild(data, 'scoreGeneration', ctx);
  const comment = requiredChild(data, 'comment', ctx);
  checkShape(score, ['mode', 'languageType'], ['code', 'noteText', 'commandLine'], ctx);
  const mode = requiredAttribute(score, 'mode', scoreModes, ctx);
  const language = requiredAttribute(score, 'languageType', languages, ctx);
  const machine = new Machine();
  const outputMode = readEnum(output, outputs, ctx);
  machine.setBlueSynthBuilder(BlueSynthBuilder.loadFromXML(instrument, objRefMap, ctx));
  if (outputMode === 'BOTH' && machine.hasReservedMachineIdControl()) {
    throw ctx.at(instrument).error({
      code: 'conflict',
      member: 'objectName',
      value: 'MACHINE_ID',
      message: 'Machine BOTH output reserves the MACHINE_ID control name.',
      recovery: 'Rename the control or choose Audio or Score output.',
    });
  }
  machine.setOutputMode(outputMode);
  initBasicFromXML(machine, data, ctx);
  machine.setScoreMode(mode);
  machine.setLanguageType(language);
  machine.setCode(readText(requiredChild(score, 'code', ctx), ctx));
  machine.setNoteText(readText(requiredChild(score, 'noteText', ctx), ctx));
  machine.setCommandLine(readText(requiredChild(score, 'commandLine', ctx), ctx));
  machine.setComment(readText(comment, ctx));
  return context ? machine : requireXmlValue(ctx.result(machine), sink);
}

type LegacyReader<T> = (data: Element, objRefMap?: ObjRefLoadMap, context?: XmlLoadContext) => T;

export interface LegacyMachineReaders {
  sound: LegacyReader<Sound>;
  objectBuilder: LegacyReader<ObjectBuilder>;
}

/** Convert only after the concrete legacy reader has accepted its entire payload. */
export function loadLegacyMachineFromXML(
  data: Element,
  readers: LegacyMachineReaders,
  objRefMap?: ObjRefLoadMap,
  context?: XmlLoadContext,
  sink?: XmlDiagnosticSink,
): Machine {
  const ctx = context ?? new XmlLoadContext(data);
  const type = data.getAttribute('type');
  let machine: Machine;
  if (data.getName() === 'soundObject' && (type === 'Sound' || type === 'blue.soundObject.Sound')) {
    machine = Machine.fromLegacySound(readers.sound(data, objRefMap, ctx));
  } else if (
    data.getName() === 'soundObject' &&
    (type === 'ObjectBuilder' || type === 'blue.soundObject.ObjectBuilder')
  ) {
    machine = Machine.fromLegacyObjectBuilder(readers.objectBuilder(data, objRefMap, ctx));
  } else {
    throw ctx.at(data).error({
      code: 'type',
      member: '@type',
      value: type ?? '',
      message: 'Unsupported legacy Machine type.',
      recovery: 'Supply a supported exact Sound or ObjectBuilder type.',
    });
  }
  return context ? machine : requireXmlValue(ctx.result(machine), sink);
}
