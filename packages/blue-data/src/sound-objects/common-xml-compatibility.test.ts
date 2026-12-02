import { describe, expect, it } from 'vite-plus/test';
import { Element } from '../serialization/xml-reader';
import { GenericScore } from './generic-score';
import { readResourceXml } from '../resource-xml-policy';
import { readProjectXml } from '../blue-data/xml-policy';
import { Machine } from './machine';
import { loadSoundObjectFromXML } from './sound-object-registry';
import { TimeBehavior } from './time-behavior';
import { BSBDropdown } from '../instruments/blue-synth-builder/bsb-dropdown';
import { collectBsbWidgets } from '../instruments/blue-synth-builder/bsb-identity';

describe('SL-H05 local SoundObject time normalization', () => {
  it.each([
    ['BeatTime', '<csoundBeats>2.5</csoundBeats>', 'BEATS', 'csoundBeats', '2.5'],
    [
      'TimeValue',
      '<hours>1</hours><minutes>2</minutes><seconds>3</seconds><milliseconds>4</milliseconds>',
      'TIME',
      'hours',
      '1',
    ],
    ['FrameValue', '<frameNumber>123</frameNumber>', 'FRAME', 'frameNumber', '123'],
  ])(
    'normalizes direct %s position and duration without converting units',
    (type, fields, base, member, value) => {
      const xml = `<soundObject type="blue.soundObject.GenericScore"><startTimeUnit type="${type}">${fields}</startTimeUnit><durationUnit type="${type}">${fields}</durationUnit><score>  i1 0 2\n</score></soundObject>`;
      const direct = GenericScore.loadFromXML(Element.parse(xml));
      const result = readResourceXml('soundObject', xml, {
        kind: 'soundObject',
        label: 'time.xml',
      });
      expect(result.ok).toBe(true);
      if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
      expect(result.value.saveAsXML().toXml()).toBe(direct.saveAsXML().toXml());
      const canonical = direct.saveAsXML();
      expect(canonical.getElement('startTime')!.getAttribute('type')).toBe(base);
      expect(canonical.getElement('startTime')!.getElement(member)!.getTextString()).toBe(value);
      expect(canonical.getElement('subjectiveDuration')!.getAttribute('type')).toBe(base);
      expect(
        canonical
          .getElement('subjectiveDuration')!
          .getElement(base === 'FRAME' ? 'frameCount' : member)!
          .getTextString(),
      ).toBe(value);
      expect(canonical.hasElement('durationUnit')).toBe(false);
    },
  );

  it.each([
    '<startTimeUnit type="MeasureBeatsTime"><measureNumber>1</measureNumber><beatNumber>1.5</beatNumber></startTimeUnit>',
    '<durationUnit type="SMPTEValue"><hours>0</hours><minutes>0</minutes><seconds>1</seconds><frames>12</frames></durationUnit>',
    '<startTimeUnit><timeUnit type="BeatTime"><csoundBeats>2</csoundBeats></timeUnit></startTimeUnit>',
    '<startTime>1junk</startTime>',
    '<subjectiveDuration>-1</subjectiveDuration>',
    '<repeatPoint>-2</repeatPoint>',
    '<timeBehavior>9</timeBehavior>',
    '<timeBehavior>0junk</timeBehavior>',
    '<startTime>1</startTime><startTimePosition type="BEATS"><csoundBeats>2</csoundBeats></startTimePosition>',
    '<startTime>1</startTime><startTime>1</startTime>',
  ])('rejects unsupported, invalid or conflicting common timing %s', (fields) => {
    const result = readResourceXml(
      'soundObject',
      `<soundObject type="blue.soundObject.GenericScore">${fields}</soundObject>`,
      { kind: 'soundObject', label: 'time.xml' },
    );
    expect(result.ok).toBe(false);
    expect(result).not.toHaveProperty('value');
    expect(result.diagnostics[0].source.label).toBe('time.xml');
  });

  it('coalesces equal time aliases and preserves code whitespace and explicit empty names', () => {
    const object = GenericScore.loadFromXML(
      Element.parse(
        '<soundObject type="GenericScore"><name></name><startTime>2</startTime><startTimePosition type="BEATS"><csoundBeats>2</csoundBeats></startTimePosition><score>  \ni1 0 2\n </score></soundObject>',
      ),
    );
    expect(object.getName()).toBe('');
    expect(object.getStartTime().getCsoundBeats()).toBe(2);
    expect(object.getScoreText()).toBe('  \ni1 0 2\n ');
  });
});

it('normalizes existing unsigned TypeScript ARGB output to the same signed bit pattern', () => {
  const object = GenericScore.loadFromXML(
    Element.parse(
      '<soundObject type="blue.soundObject.GenericScore"><backgroundColor>4281558681</backgroundColor></soundObject>',
    ),
  );
  expect(object.getBackgroundColor()).toBe(-13408615);
  expect(object.saveAsXML().getTextString('backgroundColor')).toBe('-13408615');
  expect(() =>
    GenericScore.loadFromXML(
      Element.parse(
        '<soundObject type="blue.soundObject.GenericScore"><backgroundColor>4294967296</backgroundColor></soundObject>',
      ),
    ),
  ).toThrow();
});

const LEGACY_MACHINE_SOUND = `<soundObject type="blue.soundObject.Sound">
  <name>Outer Sound</name>
  <startTimeUnit type="BeatTime"><csoundBeats>2.5</csoundBeats></startTimeUnit>
  <durationUnit type="FrameValue"><frameNumber>123</frameNumber></durationUnit>
  <timeBehavior>3</timeBehavior><repeatPoint>1.25</repeatPoint>
  <instrument type="blue.orchestra.BlueSynthBuilder" enabled="false" editEnabled="false">
    <name>Inner instrument</name><comment>  inner comment\n </comment>
    <instrumentText>  instr 1\n    out 0\n  endin\n </instrumentText>
    <graphicInterface editEnabled="true">
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="root-id">
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="gain-widget">
          <objectName>gain</objectName><minimum>0</minimum><maximum>1</maximum><value>0.5</value><automationAllowed>true</automationAllowed>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBXYController" version="2" uniqueId="pad-widget">
          <objectName>pad</objectName><xValue>0.25</xValue><yValue>0.75</yValue><automationAllowed>true</automationAllowed>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank" uniqueId="bank-widget">
          <objectName>bank</objectName><minimum>0</minimum><maximum>1</maximum><automationAllowed>true</automationAllowed>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" version="2" uniqueId="bank-slider"><objectName>bank_0</objectName><value>0.3</value></bsbObject>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" version="2" uniqueId="choice-widget">
          <objectName>choice</objectName><selectedIndex>1</selectedIndex><automationAllowed>true</automationAllowed>
          <bsbDropdownItemList><bsbDropdownItem uniqueId="item-a"><name>A</name><value>0</value></bsbDropdownItem><bsbDropdownItem uniqueId="item-b"><name>B</name><value>1</value></bsbDropdownItem></bsbDropdownItemList>
        </bsbObject>
      </bsbObject>
    </graphicInterface>
    <parameterList>
      <parameter uniqueId="orphan-param" name="orphan" min="0" max="2" bdresolution="0.0100" automationEnabled="true" value="1"><line min="0" max="2" bdresolution="0.0100" version="2"><linePoint x="0" y="1"/><linePoint x="1" y="1.5"/></line></parameter>
      <parameter uniqueId="gain-param" name="gain" min="0" max="1" bdresolution="0.0100" automationEnabled="true" value="0.5"><line min="0" max="1" bdresolution="0.0100" version="2"><linePoint x="0" y="0.5"/></line></parameter>
      <parameter uniqueId="pad-x-param" name="padX" min="0" max="1" automationEnabled="false" value="0.25"/>
      <parameter uniqueId="bank-param" name="bank_0" min="0" max="1" automationEnabled="false" value="0.3"/>
    </parameterList>
    <presetGroup name="Presets" currentPresetUniqueId="preset-id"><preset name="Selected" uniqueId="preset-id"><setting name="choice">id:item-b</setting></preset></presetGroup>
    <opcodeList/>
  </instrument>
  <comment>  outer comment\n </comment>
</soundObject>`;

const LEGACY_MACHINE_BUILDER = `<soundObject type="blue.soundObject.ObjectBuilder" editEnabled="false">
  <name>Legacy builder</name><startTime>1</startTime><subjectiveDuration>4</subjectiveDuration>
  <timeBehavior>3</timeBehavior><repeatPoint>1.25</repeatPoint>
  <code>  score = "i1 0 1"\n  # retained\n </code><commandLine>  script --arg\n </commandLine>
  <graphicInterface editEnabled="true"><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="builder-widget"><objectName>gain</objectName><value>0.5</value><minimum>0</minimum><maximum>1</maximum><automationAllowed>true</automationAllowed></bsbObject></graphicInterface>
  <presetGroup name="Presets" currentPresetUniqueId="builder-preset"><preset name="Default" uniqueId="builder-preset"><setting name="gain">ver2:0.5</setting></preset></presetGroup>
  <comment>  builder comment\n </comment><languageType>EXTERNAL</languageType>
</soundObject>`;

describe('Machine local conversion and migration composition', () => {
  it('converts a legacy Sound without losing identities, independent locks, whitespace or authored timing', () => {
    const input = Element.parse(LEGACY_MACHINE_SOUND);
    const originalInput = input.toXml();
    const object = loadSoundObjectFromXML(input);
    expect(object).toBeInstanceOf(Machine);
    const machine = object as Machine;
    const template = machine.getBlueSynthBuilder();

    expect(input.toXml()).toBe(originalInput);
    expect(machine.getOutputMode()).toBe('AUDIO');
    expect(machine.getName()).toBe('Outer Sound');
    expect(machine.getComment()).toBe('  outer comment\n ');
    expect(machine.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    expect(machine.getRepeatPoint()?.getCsoundBeats()).toBe(1.25);
    expect(machine.getStartTime().getTimeBase()).toBe('BEATS');
    expect(machine.getSubjectiveDuration().getTimeBase()).toBe('FRAME');
    expect(template.getName()).toBe('Inner instrument');
    expect(template.getComment()).toBe('  inner comment\n ');
    expect(template.getInstrumentText()).toBe('  instr 1\n    out 0\n  endin\n ');
    expect(template.isEnabled()).toBe(false);
    expect(template.isEditEnabled()).toBe(false);
    expect(template.getGraphicInterface().isEditEnabled()).toBe(true);
    const parameterByName = (name: string) =>
      template.getParameters().find((p) => p.getName() === name)!;
    expect(parameterByName('orphan').getUniqueId()).toBe('orphan-param');
    expect(parameterByName('orphan').getResolutionText()).toBe('0.0100');
    expect(parameterByName('orphan').getPoints()).toEqual([
      { time: 0, value: 1 },
      { time: 1, value: 1.5 },
    ]);
    expect(parameterByName('gain').getUniqueId()).toBe('gain-param');
    expect(parameterByName('padX').getUniqueId()).toBe('pad-x-param');
    expect(parameterByName('bank_0').getUniqueId()).toBe('bank-param');
    expect(parameterByName('padY')).toBeDefined();
    expect(template.getPresetGroup()?.getCurrentPresetUniqueId()).toBe('preset-id');
    expect(template.getPresetGroup()?.getPresets()[0]?.getValue('choice')).toBe('id:item-b');
    const canonical = machine.saveAsXML().toXml();
    expect(canonical).toContain('type="blue.soundObject.Machine"');
    expect(canonical).toContain('<timeBehavior>3</timeBehavior>');
    expect(canonical).toContain('gain-widget');
    expect(canonical).toContain('item-b');
    const reloaded = loadSoundObjectFromXML(Element.parse(canonical)) as Machine;
    expect(reloaded.saveAsXML().toXml()).toBe(canonical);
    const history = reloaded.deepCopy('history') as Machine;
    expect(history.saveAsXML().toXml()).toBe(canonical);
    const duplicate = reloaded.deepCopy() as Machine;
    expect(
      duplicate
        .getBlueSynthBuilder()
        .getParameters()
        .map((p) => p.getUniqueId()),
    ).not.toEqual(
      reloaded
        .getBlueSynthBuilder()
        .getParameters()
        .map((p) => p.getUniqueId()),
    );
    const duplicateDropdown = collectBsbWidgets(
      duplicate.getGraphicInterface().getRootGroup(),
    ).find((widget) => widget instanceof BSBDropdown) as BSBDropdown;
    const duplicatedItem = duplicateDropdown.dropdownItems[1].uniqueId;
    expect(duplicatedItem).not.toBe('item-b');
    expect(duplicate.getPresetGroup()?.getPresets()[0]?.getValue('choice')).toBe(
      `id:${duplicatedItem}`,
    );
    expect(reloaded.saveAsXML().toXml()).toBe(canonical);
  });

  it('converts ObjectBuilder once, preserving source, locks and retained timing when switched through Audio', () => {
    const result = readResourceXml('soundObject', LEGACY_MACHINE_BUILDER, {
      kind: 'soundObject',
      label: 'builder.xml',
    });
    expect(result.ok).toBe(true);
    if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
    expect(result.value).toBeInstanceOf(Machine);
    const machine = result.value as Machine;
    expect(machine.getOutputMode()).toBe('SCORE');
    expect(machine.getScoreMode()).toBe('SCRIPT');
    expect(machine.getLanguageType()).toBe('EXTERNAL');
    expect(machine.getCode()).toBe('  score = "i1 0 1"\n  # retained\n ');
    expect(machine.getCommandLine()).toBe('  script --arg\n ');
    expect(machine.getComment()).toBe('  builder comment\n ');
    expect(machine.isEditEnabled()).toBe(false);
    expect(machine.getGraphicInterface().isEditEnabled()).toBe(true);
    expect(machine.getGraphicInterface().findWidgetById('builder-widget')).not.toBeNull();
    expect(machine.getPresetGroup()?.getCurrentPresetUniqueId()).toBe('builder-preset');
    const initialParameterIds = machine
      .getBlueSynthBuilder()
      .getParameters()
      .map((p) => p.getUniqueId());
    machine.setOutputMode('AUDIO');
    const canonical = machine.saveAsXML().toXml();
    expect(canonical).toContain('<timeBehavior>3</timeBehavior>');
    const reloaded = loadSoundObjectFromXML(Element.parse(canonical)) as Machine;
    expect(reloaded.saveAsXML().toXml()).toBe(canonical);
    expect(
      reloaded
        .getBlueSynthBuilder()
        .getParameters()
        .map((p) => p.getUniqueId()),
    ).toEqual(initialParameterIds);
    reloaded.setOutputMode('BOTH');
    expect(reloaded.getTimeBehavior()).toBe(TimeBehavior.REPEAT);
    expect(reloaded.getRepeatPoint()?.getCsoundBeats()).toBe(1.25);
    expect(reloaded.getCode()).toBe(machine.getCode());
    expect(reloaded.getCommandLine()).toBe(machine.getCommandLine());
  });

  it('does not share mutable XML input or output with the model or history copy', () => {
    const input = Element.parse(LEGACY_MACHINE_SOUND);
    const machine = loadSoundObjectFromXML(input) as Machine;
    expect(machine).toBeInstanceOf(Machine);
    const snapshot = machine.deepCopy('history') as Machine;
    const original = machine.saveAsXML().toXml();
    input.getElement('instrument')!.getElement('name')!.setText('input edit');
    const output = machine.saveAsXML();
    output.getElement('instrument')!.getElement('name')!.setText('output edit');
    expect(machine.saveAsXML().toXml()).toBe(original);
    expect(snapshot.saveAsXML().toXml()).toBe(original);
    machine.getBlueSynthBuilder().setName('model edit');
    expect(snapshot.saveAsXML().toXml()).toBe(original);
  });

  it('composes the old project-root migration with local Machine conversion and stable canonical reload', () => {
    const xml = `<blueData version="2.2.0"><soundObject type="blue.soundObject.PolyObject"><name>Old root</name><soundLayer name="Layer">${LEGACY_MACHINE_SOUND}${LEGACY_MACHINE_BUILDER}</soundLayer></soundObject></blueData>`;
    const result = readProjectXml(xml, { kind: 'project', label: 'machine-composed.blue' });
    expect(result.ok).toBe(true);
    if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
    const canonical = result.value.saveToString();
    expect(canonical.match(/type="blue\.soundObject\.Machine"/g)).toHaveLength(2);
    expect(canonical).toContain('orphan-param');
    expect(canonical).toContain('builder-widget');
    expect(canonical).toContain('  score = "i1 0 1"');
    const reopened = readProjectXml(canonical, { kind: 'project', label: 'machine-composed.blue' });
    expect(reopened.ok).toBe(true);
    if (!reopened.ok) throw new Error(JSON.stringify(reopened.diagnostics));
    expect(reopened.value.saveToString()).toBe(canonical);
    expect(reopened.value.historyCopy().saveToString()).toBe(canonical);
  });
});
