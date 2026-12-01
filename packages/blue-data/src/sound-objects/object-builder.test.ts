import { describe, expect, it } from 'vite-plus/test';
import { Element } from '../serialization/xml-reader';
import { CompileData } from '../compile-data';
import { initializeJavaScriptRuntime } from '../javascript-runtime';
import { BSBKnob } from '../instruments/blue-synth-builder/bsb-knob';
import { AddProcessor } from '../note-processors/add-processor';
import { MultiplyProcessor } from '../note-processors/multiply-processor';
import { TimeContext } from '../time/time-context';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { getBasicXML } from './sound-object-utilities';
import { TimeBehavior } from './time-behavior';
import { createSoundObject, loadSoundObjectFromXML } from './sound-object-registry';
import { ObjectBuilder } from './object-builder';
import './register-sound-object-types';

describe('ObjectBuilder', () => {
  it('loads legacy external configuration and preserves it on save', () => {
    const xml = Element.parse(`
      <soundObject type="blue.soundObject.ObjectBuilder" editEnabled="false">
        <subjectiveDuration>4.0</subjectiveDuration>
        <startTime>1.0</startTime>
        <name>Legacy ObjectBuilder</name>
        <backgroundColor>-12566464</backgroundColor>
        <timeBehavior>0</timeBehavior>
        <noteProcessorChain/>
        <code>score = &quot;i1 0 1 440&quot;</code>
        <commandLine>python $infile</commandLine>
        <isExternal>true</isExternal>
        <graphicInterface editEnabled="true">
          <gridSettings>
            <width>10</width>
            <height>10</height>
            <gridStyle>NONE</gridStyle>
            <snapGridEnabled>false</snapGridEnabled>
          </gridSettings>
        </graphicInterface>
        <presetGroup name="Presets" currentPresetModified="false"/>
      </soundObject>
    `);

    const objectBuilder = ObjectBuilder.loadFromXML(xml);

    expect(objectBuilder.getLanguageType()).toBe('EXTERNAL');
    expect(objectBuilder.isEditEnabled()).toBe(false);
    expect(objectBuilder.getCommandLine()).toBe('python $infile');

    const saved = objectBuilder.saveAsXML();
    expect(saved.getAttribute('type')).toBe('blue.soundObject.Machine');
    expect(saved.getTextString('outputMode')).toBe('SCORE');
    expect(saved.getElement('instrument')?.getAttribute('editEnabled')).toBe('false');
    expect(saved.getElement('scoreGeneration')?.getTextString('commandLine')).toBe(
      'python $infile',
    );
    expect(saved.getElement('scoreGeneration')?.getAttribute('languageType')).toBe('EXTERNAL');
  });

  it('deep copies non-python language settings and code', () => {
    const objectBuilder = new ObjectBuilder();
    objectBuilder.setCode('score = "i1 0 1 440"');
    objectBuilder.setCommandLine('cmask $infile $outfile');
    objectBuilder.setLanguageType('EXTERNAL');
    objectBuilder.setEditEnabled(false);

    const copy = objectBuilder.deepCopy() as ObjectBuilder;

    expect(copy).not.toBe(objectBuilder);
    expect(copy.getCode()).toBe('score = "i1 0 1 440"');
    expect(copy.getCommandLine()).toBe('cmask $infile $outfile');
    expect(copy.getLanguageType()).toBe('EXTERNAL');
    expect(copy.isEditEnabled()).toBe(false);
  });

  it('registers a sound-object factory', () => {
    const created = createSoundObject('ObjectBuilder');

    expect(created).toBeInstanceOf(ObjectBuilder);
  });

  it('matches baseline 8c88872e for converted generation, processor order, repeat and placement', async () => {
    await initializeJavaScriptRuntime();
    const builder = new ObjectBuilder();
    builder.setLanguageType('JAVASCRIPT');
    builder.setCode('score = "i1 0 1 <amp>\\ni1 1 1 <amp>";');
    builder.setStartTime(TimePosition.beats(2));
    builder.setSubjectiveDuration(TimeDuration.beats(5));
    builder.setTimeBehavior(TimeBehavior.REPEAT);
    builder.setRepeatPoint(TimeDuration.beats(1.5));
    const knob = new BSBKnob();
    knob.objectName = 'amp';
    knob.setValue(4);
    builder.getGraphicInterface().getRootGroup().addChild(knob);
    const add = new AddProcessor();
    add.setVal('2');
    const multiply = new MultiplyProcessor();
    multiply.setVal('3');
    builder.getNoteProcessorChain().addProcessor(add);
    builder.getNoteProcessorChain().addProcessor(multiply);

    const legacyXml = getBasicXML(builder, 'blue.soundObject.ObjectBuilder');
    legacyXml.setAttribute('editEnabled', 'true');
    legacyXml.addElement('code').setText(builder.getCode());
    legacyXml.addElement('commandLine').setText(builder.getCommandLine());
    legacyXml.addElement(builder.getGraphicInterface().saveAsXML());
    legacyXml.addElement(builder.getPresetGroup().saveAsXML());
    legacyXml.addElement('comment').setText(builder.getComment());
    legacyXml.addElement('languageType').setText(builder.getLanguageType());
    const converted = loadSoundObjectFromXML(legacyXml);
    const summarize = (notes: Awaited<ReturnType<ObjectBuilder['generateForCSDAsync']>>) =>
      [...notes].map((note) => [
        note.getPField(1),
        note.getStartTime(),
        note.getSubjectiveDuration(),
        note.getPField(4),
      ]);
    const expected = [
      ['1', 2, 1, '18'],
      ['1', 3, 0.5, '18'],
      ['1', 3.5, 1, '18'],
      ['1', 4.5, 0.5, '18'],
      ['1', 5, 1, '18'],
      ['1', 6, 0.5, '18'],
      ['1', 6.5, 0.5, '18'],
    ];
    expect(
      summarize(converted.generateForCSD(new TimeContext(), new CompileData(), 0, -1)),
    ).toEqual(expected);
    expect(
      summarize(await converted.generateForCSDAsync!(new TimeContext(), new CompileData(), 0, -1)),
    ).toEqual(expected);
  });
});
