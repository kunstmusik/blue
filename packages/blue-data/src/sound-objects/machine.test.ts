import { describe, expect, it, vi } from 'vite-plus/test';
import { setJavaRuntimeClient, type JavaRuntimeClientContract } from '../java-runtime';
import { CompileData } from '../compile-data';
import { initializeJavaScriptRuntime } from '../javascript-runtime';
import { AddProcessor } from '../note-processors/add-processor';
import { PythonProcessor } from '../note-processors/python-processor';
import { TimeContext } from '../time/time-context';
import { TimePosition } from '../time/time-position';
import { BSBKnob } from '../instruments/blue-synth-builder/bsb-knob';
import { Preset } from '../instruments/blue-synth-builder/preset';
import { Element } from '../serialization/xml-reader';
import { loadXml } from '../serialization/xml-load';
import { TimeDuration } from '../time/time-duration';
import { Machine } from './machine';
import { loadLegacyMachineFromXML } from './machine-xml';
import { Sound } from './sound';
import { ObjectBuilder } from './object-builder';
import { getExternalCommandExecutor, setExternalCommandExecutor } from './external';
import { TimeBehavior } from './time-behavior';

describe('Machine hybrid generation', () => {
  function hybrid(text: string): Machine {
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText(text);
    machine.getBlueSynthBuilder().setInstrumentText('out oscili(0.2, 440)');
    return machine;
  }

  it('emits three self notes and an ordinary note with one private instrument and no automatic note', async () => {
    const machine = hybrid(
      'i<MACHINE_ID> 0 1 10\ni <MACHINE_ID> 1 1 20\ni -<MACHINE_ID>.25 2 1 30\ni1 0 3 40',
    );
    const xml = machine.saveAsXML().toXml();
    for (const asyncMode of [false, true]) {
      const data = new CompileData();
      const notes = asyncMode
        ? await machine.generateForCSDAsync(new TimeContext(), data, 0, -1)
        : machine.generateForCSD(new TimeContext(), data, 0, -1);
      expect(notes).toHaveLength(4);
      expect(data.getArrangement().getArrangement()).toHaveLength(1);
      expect(notes.map((note) => note.getTrackInstrumentTarget())).toEqual([
        'preserve',
        'preserve',
        'preserve',
        'assignable',
      ]);
      expect(notes.map((note) => note.getPField(1))).toEqual(['1', '1', '-1.25', '1']);
      expect(notes.map((note) => note.getPField(4))).toEqual(['10', '20', '30', '40']);
    }
    expect(machine.saveAsXML().toXml()).toBe(xml);
  });

  it.each([
    ['', 0, 0],
    ['i1 0 1', 1, 0],
    ['i<MACHINE_ID> 0 1', 1, 1],
  ])('allocates only resources required by generated text %j', (text, noteCount, instruments) => {
    const data = new CompileData();
    const notes = hybrid(text).generateForCSD(new TimeContext(), data, 0, -1);
    expect(notes).toHaveLength(noteCount);
    expect(data.getArrangement().getArrangement()).toHaveLength(instruments);
  });

  it('rejects unresolved and malformed self targets without rewriting ordinary targets', () => {
    const machine = hybrid('i <MACHINE_ID> 0 1');
    machine.setOutputMode('SCORE');
    expect(() => machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toThrow(
      /self|MACHINE_ID/i,
    );
    machine.setOutputMode('BOTH');
    for (const target of ['+<MACHINE_ID>', '<MACHINE_ID>.', '<MACHINE_ID>.2e3', '"<MACHINE_ID>"']) {
      machine.setNoteText(`i ${target} 0 1`);
      expect(() => machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toThrow(
        /MACHINE_ID/i,
      );
    }
  });

  it('reports a malformed script self target at its generated score line', async () => {
    await initializeJavaScriptRuntime();
    const machine = hybrid('');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('JAVASCRIPT');
    machine.setCode('score = "i1 0 1\\n; comment\\ni +<MACHINE_ID> 1 1";');
    expect(() => machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toThrow(
      /script output line 3.*MACHINE_ID/i,
    );
  });

  it.each(['JAVASCRIPT', 'PYTHON', 'CLOJURE', 'EXTERNAL'] as const)(
    'recognizes per-note self targets in %s output without changing script filtering',
    async (language) => {
      await initializeJavaScriptRuntime();
      const machine = hybrid('');
      machine.setScoreMode('SCRIPT');
      machine.setLanguageType(language);
      const output = 'f1 0 1024 10\ni<MACHINE_ID> 0 1\ni7 1 1';
      machine.setCode(language === 'JAVASCRIPT' ? `score = ${JSON.stringify(output)};` : 'source');
      const evaluate = vi.fn(async () => ({ ok: true, result: { scoreText: output } }));
      const runtime = {
        evaluateJythonObjectBuilder: evaluate,
        evaluateClojureScoreObject: evaluate,
      } as unknown as JavaRuntimeClientContract;
      const compileData = new CompileData();
      setJavaRuntimeClient(compileData, runtime);
      const previous = getExternalCommandExecutor();
      const external = vi.fn(() => output);
      setExternalCommandExecutor({ execute: external });
      try {
        const notes = await machine.generateForCSDAsync(new TimeContext(), compileData, 0, -1);
        expect(notes.map((note) => note.getPField(1))).toEqual(['1', '7']);
        expect(notes.map((note) => note.getTrackInstrumentTarget())).toEqual([
          'preserve',
          'assignable',
        ]);
        expect(compileData.getArrangement().getArrangement()).toHaveLength(1);
        if (language === 'PYTHON' || language === 'CLOJURE')
          expect(evaluate).toHaveBeenCalledOnce();
        if (language === 'EXTERNAL') expect(external).toHaveBeenCalledOnce();
      } finally {
        setExternalCommandExecutor(previous);
      }
    },
  );
});

describe('Machine authored state', () => {
  it('defaults to one shared Audio template and retains inactive score settings', () => {
    const machine = new Machine();
    const template = machine.getBlueSynthBuilder();
    expect(machine.getName()).toBe('Machine');
    expect(machine.getOutputMode()).toBe('AUDIO');
    expect(machine.getScoreMode()).toBe('SCRIPT');
    expect(machine.getLanguageType()).toBe('PYTHON');
    expect(machine.hasPrivateInstrument()).toBe(true);
    expect(machine.hasCustomScore()).toBe(false);
    expect(machine.usesJavaRuntime()).toBe(false);
    expect(machine.getGraphicInterface()).toBe(template.getGraphicInterface());
    expect(machine.getPresetGroup()).toBe(template.getPresetGroup());

    machine.setCode('  script\n');
    machine.setNoteText(' i 1 0 1\n');
    machine.setCommandLine(' command --arg ');
    machine.setComment('clip comment');
    template.setComment('instrument comment');
    template.setInstrumentText(' instr code\n');
    machine.setEditEnabled(false);
    machine.getGraphicInterface().setEditEnabled(true);
    machine.setOutputMode('SCORE');
    expect(machine.hasPrivateInstrument()).toBe(false);
    expect(machine.hasCustomScore()).toBe(true);
    expect(machine.usesJavaRuntime()).toBe(true);
    machine.setScoreMode('CSOUND_SCORE');
    expect(machine.usesJavaRuntime()).toBe(false);
    machine.setOutputMode('BOTH');
    expect(machine.hasPrivateInstrument()).toBe(true);
    expect(machine.hasCustomScore()).toBe(true);
    machine.setOutputMode('AUDIO');
    expect(machine.getScoreMode()).toBe('CSOUND_SCORE');
    expect(machine.getCode()).toBe('  script\n');
    expect(machine.getNoteText()).toBe(' i 1 0 1\n');
    expect(machine.getCommandLine()).toBe(' command --arg ');
    expect(machine.getComment()).toBe('clip comment');
    expect(template.getComment()).toBe('instrument comment');
    expect(template.getInstrumentText()).toBe(' instr code\n');
    expect(machine.isEditEnabled()).toBe(false);
    expect(machine.getGraphicInterface().isEditEnabled()).toBe(true);
  });

  it('retains authored timing independently of Audio effective timing', () => {
    const machine = new Machine();
    machine.setTimeBehavior(TimeBehavior.REPEAT);
    machine.setRepeatPoint(TimeDuration.beats(1.25));
    expect(machine.getTimeBehavior()).toBe(TimeBehavior.NOT_SUPPORTED);
    expect(machine.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    machine.setOutputMode('BOTH');
    expect(machine.getTimeBehavior()).toBe(TimeBehavior.REPEAT);
    machine.setOutputMode('AUDIO');
    expect(machine.getRepeatPoint()?.saveAsXML().toXml()).toBe(
      TimeDuration.beats(1.25).saveAsXML().toXml(),
    );
    const history = machine.deepCopy('history');
    expect(history.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    history.setOutputMode('SCORE');
    expect(history.getTimeBehavior()).toBe(TimeBehavior.REPEAT);

    machine.setTimeBehavior(TimeBehavior.NOT_SUPPORTED);
    machine.setOutputMode('SCORE');
    expect(machine.getTimeBehavior()).toBe(TimeBehavior.SCALE);
  });

  it('rejects invalid modes without mutating other authored settings', () => {
    const machine = new Machine();
    machine.setTimeBehavior(TimeBehavior.NOT_SUPPORTED);
    expect(() => machine.setOutputMode('INVALID' as never)).toThrow();
    expect(() => machine.setScoreMode('INVALID' as never)).toThrow();
    expect(() => machine.setLanguageType('INVALID' as never)).toThrow();
    expect(machine.getOutputMode()).toBe('AUDIO');
    expect(machine.getAuthoredTimeBehavior()).toBe(TimeBehavior.NOT_SUPPORTED);
    expect(machine.getScoreMode()).toBe('SCRIPT');
    expect(machine.getLanguageType()).toBe('PYTHON');
  });

  it('copies templates without aliases, preserving history IDs and rekeying duplicates', () => {
    const machine = new Machine();
    const knob = new BSBKnob();
    knob.id = 'gain-widget';
    knob.objectName = 'gain';
    machine.getGraphicInterface().getRootGroup().addChild(knob);
    const originalParameter = machine.getBlueSynthBuilder().getParameters()[0];
    const preset = new Preset();
    preset.setPresetName('Default');
    preset.setValue('gain', 'ver2:0.5');
    const presets = machine.getPresetGroup()!;
    presets.presets.push(preset);
    presets.setCurrentPresetUniqueId(preset.getUniqueId());

    const history = machine.deepCopy('history');
    const duplicate = machine.deepCopy();
    expect(history.getBlueSynthBuilder()).not.toBe(machine.getBlueSynthBuilder());
    expect(history.getGraphicInterface().getRootGroup().getChildren()[0].id).toBe('gain-widget');
    expect(history.getBlueSynthBuilder().getParameters()[0].getUniqueId()).toBe(
      originalParameter.getUniqueId(),
    );
    expect(history.getPresetGroup()?.getCurrentPresetUniqueId()).toBe(preset.getUniqueId());
    expect(duplicate.getGraphicInterface().getRootGroup().getChildren()[0].id).not.toBe(
      'gain-widget',
    );
    expect(duplicate.getBlueSynthBuilder().getParameters()[0].getUniqueId()).not.toBe(
      originalParameter.getUniqueId(),
    );
    expect(duplicate.getPresetGroup()?.getCurrentPresetUniqueId()).not.toBe(preset.getUniqueId());
    expect(duplicate.getPresetGroup()?.getCurrentPresetUniqueId()).toBe(
      duplicate.getPresetGroup()?.getPresets()[0].getUniqueId(),
    );
    history.getBlueSynthBuilder().setInstrumentText('changed');
    expect(machine.getBlueSynthBuilder().getInstrumentText()).toBe('');
  });

  it('round-trips inactive timing and source fields through direct canonical XML', () => {
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('SCRIPT');
    machine.setCode('  score source\n');
    machine.setNoteText(' i1 0 1\n');
    machine.setTimeBehavior(TimeBehavior.REPEAT);
    machine.setRepeatPoint(TimeDuration.beats(1.25));
    machine.setOutputMode('AUDIO');
    const xml = machine.saveAsXML();
    expect(xml.getAttribute('type')).toBe('blue.soundObject.Machine');
    expect(xml.getTextString('timeBehavior')).toBe('3');
    const reloaded = Machine.loadFromXML(Element.parse(xml.toXml()));
    expect(reloaded.getOutputMode()).toBe('AUDIO');
    expect(reloaded.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    expect(reloaded.getRepeatPoint()?.equals(TimeDuration.beats(1.25))).toBe(true);
    expect(reloaded.getCode()).toBe('  score source\n');
    expect(reloaded.getNoteText()).toBe(' i1 0 1\n');
    reloaded.setOutputMode('BOTH');
    expect(reloaded.getTimeBehavior()).toBe(TimeBehavior.REPEAT);
  });

  it('round-trips an inactive unsupported timing sentinel and repeat point', () => {
    const machine = new Machine();
    machine.setTimeBehavior(TimeBehavior.NOT_SUPPORTED);
    machine.setRepeatPoint(TimeDuration.beats(2));
    const reloaded = Machine.loadFromXML(Element.parse(machine.saveAsXML().toXml()));
    expect(reloaded.getAuthoredTimeBehavior()).toBe(TimeBehavior.NOT_SUPPORTED);
    expect(reloaded.getRepeatPoint()?.equals(TimeDuration.beats(2))).toBe(true);
  });

  it('plays Audio as one clipped note without running the retained generator', () => {
    const machine = new Machine();
    machine.setStartTime(TimePosition.beats(2));
    machine.setSubjectiveDuration(TimeDuration.beats(8));
    machine.setCode('throw new Error("must remain inactive")');
    machine.setLanguageType('JAVASCRIPT');
    const compileData = new CompileData();
    const notes = machine.generateForCSD(new TimeContext(), compileData, 1.5, 5);
    expect(notes).toHaveLength(1);
    expect(notes.getNote(0).getStartTime()).toBe(3.5);
    expect(notes.getNote(0).getSubjectiveDuration()).toBe(3.5);
    expect(compileData.getArrangement().size()).toBe(1);
  });

  it('runs a Score script with literal shared control values and no private instrument', async () => {
    await initializeJavaScriptRuntime();
    const machine = new Machine();
    machine.setOutputMode('SCORE');
    machine.setLanguageType('JAVASCRIPT');
    machine.setCode('score = "i1 0 1 <amp>";');
    const knob = new BSBKnob();
    knob.objectName = 'amp';
    knob.setValue(3);
    machine.getGraphicInterface().getRootGroup().addChild(knob);
    const compileData = new CompileData();
    const notes = machine.generateForCSD(new TimeContext(), compileData, 0, -1);
    expect(notes).toHaveLength(1);
    expect(notes.getNote(0).getPField(4)).toBe('3');
    expect(compileData.getArrangement().size()).toBe(0);
  });

  it('reports a missing Java runtime for active scripts but not retained Audio scripts', async () => {
    const machine = new Machine();
    expect(machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toHaveLength(1);
    machine.setOutputMode('SCORE');
    expect(() => machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toThrow(
      /runtime/i,
    );
    await expect(
      machine.generateForCSDAsync(new TimeContext(), new CompileData(), 0, -1),
    ).rejects.toThrow(/runtime/i);
  });

  it('rejects missing, duplicate, unknown and invalid canonical fields at direct load', () => {
    const missing = new Machine().saveAsXML();
    missing.removeElement('outputMode');
    expect(() => Machine.loadFromXML(missing)).toThrow(/outputMode/);
    const duplicate = new Machine().saveAsXML();
    duplicate.addElement('comment').setText('another');
    expect(() => Machine.loadFromXML(duplicate)).toThrow(/comment/);
    const unknown = new Machine().saveAsXML();
    unknown.addElement('unrecognized').setText('meaningful');
    expect(() => Machine.loadFromXML(unknown)).toThrow(/unrecognized/);
    const mode = new Machine().saveAsXML();
    mode.getElement('scoreGeneration')!.setAttribute('mode', 'UNSUPPORTED');
    expect(() => Machine.loadFromXML(mode)).toThrow(/mode/);
    const missingSource = new Machine().saveAsXML();
    missingSource.getElement('scoreGeneration')!.removeElement('noteText');
    expect(() => Machine.loadFromXML(missingSource)).toThrow(/noteText/);
  });

  it('converts a validated legacy Sound without losing hidden timing or sharing its template', () => {
    const old = Sound.loadFromXML(
      Element.parse(`<soundObject type="Sound">
      <name>Clip</name><timeBehavior>3</timeBehavior><repeatPoint>1.25</repeatPoint>
      <instrument type="blue.orchestra.BlueSynthBuilder" enabled="false" editEnabled="false">
        <name>Private</name><comment> inner </comment><instrumentText> code\n</instrumentText>
        <graphicInterface editEnabled="true"><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="knob" version="2"><objectName>gain</objectName><value>0.5</value><minimum>0</minimum><maximum>1</maximum></bsbObject></graphicInterface>
        <parameterList><parameter uniqueId="unmatched" name="retained" label="Retained" min="0" max="2" bdresolution="0.0100" automationEnabled="false" value="1"><line min="0" max="2" version="2"><linePoint x="0" y="1"/></line></parameter></parameterList>
        <presetGroup name="Presets" currentPresetUniqueId="preset-1"><preset name="First" uniqueId="preset-1"><setting name="gain">ver2:0.5</setting></preset></presetGroup>
      </instrument><comment> outer </comment></soundObject>`),
    );
    const converted = Machine.fromLegacySound(old);
    expect(converted.getOutputMode()).toBe('AUDIO');
    expect(converted.getName()).toBe('Clip');
    expect(converted.getComment()).toBe(' outer ');
    expect(converted.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    expect(converted.getRepeatPoint()?.equals(TimeDuration.beats(1.25))).toBe(true);
    expect(converted.getBlueSynthBuilder().getName()).toBe('Private');
    expect(converted.getBlueSynthBuilder().getComment()).toBe(' inner ');
    expect(converted.getBlueSynthBuilder().isEnabled()).toBe(false);
    expect(converted.isEditEnabled()).toBe(false);
    expect(converted.getGraphicInterface().isEditEnabled()).toBe(true);
    expect(converted.getGraphicInterface().getRootGroup().getChildren()[0].id).toBe('knob');
    expect(
      converted
        .getBlueSynthBuilder()
        .getParameters()
        .find((p) => p.getName() === 'retained')
        ?.getUniqueId(),
    ).toBe('unmatched');
    expect(
      converted
        .getBlueSynthBuilder()
        .getParameters()
        .find((p) => p.getName() === 'retained')
        ?.getResolutionText(),
    ).toBe('0.0100');
    expect(converted.getPresetGroup()?.getCurrentPresetUniqueId()).toBe('preset-1');
    converted.getBlueSynthBuilder().setInstrumentText('changed');
    expect(old.getBlueSynthBuilder().getInstrumentText()).toBe(' code\n');
    const reloaded = Machine.loadFromXML(Element.parse(converted.saveAsXML().toXml()));
    expect(reloaded.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    expect(reloaded.getRepeatPoint()?.equals(TimeDuration.beats(1.25))).toBe(true);
  });

  it('converts a validated ObjectBuilder with preserved control and preset identities', () => {
    const old = ObjectBuilder.loadFromXML(
      Element.parse(`<soundObject type="ObjectBuilder" editEnabled="false">
      <name>Pattern</name><timeBehavior>2</timeBehavior><code> score = 'i1 0 1'\n</code><commandLine> cmd </commandLine><languageType>JAVASCRIPT</languageType><comment> outer </comment>
      <graphicInterface editEnabled="true"><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="builder-knob" version="2"><objectName>gain</objectName><value>0.5</value><minimum>0</minimum><maximum>1</maximum><automationAllowed>true</automationAllowed></bsbObject></graphicInterface>
      <presetGroup name="Presets" currentPresetUniqueId="preset-1"><preset name="First" uniqueId="preset-1"><setting name="gain">ver2:0.5</setting></preset></presetGroup>
    </soundObject>`),
    );
    const converted = Machine.fromLegacyObjectBuilder(old);
    expect(converted.getOutputMode()).toBe('SCORE');
    expect(converted.getScoreMode()).toBe('SCRIPT');
    expect(converted.getLanguageType()).toBe('JAVASCRIPT');
    expect(converted.getAuthoredTimeBehavior()).toBe(TimeBehavior.NONE);
    expect(converted.getCode()).toBe(" score = 'i1 0 1'\n");
    expect(converted.getCommandLine()).toBe(' cmd ');
    expect(converted.getComment()).toBe(' outer ');
    expect(converted.isEditEnabled()).toBe(false);
    expect(converted.getGraphicInterface().isEditEnabled()).toBe(true);
    expect(converted.getGraphicInterface().getRootGroup().getChildren()[0].id).toBe('builder-knob');
    expect(converted.getPresetGroup()?.getCurrentPresetUniqueId()).toBe('preset-1');
    const parameterId = converted.getBlueSynthBuilder().getParameters()[0].getUniqueId();
    const reloaded = Machine.loadFromXML(Element.parse(converted.saveAsXML().toXml()));
    expect(reloaded.getBlueSynthBuilder().getParameters()[0].getUniqueId()).toBe(parameterId);
    converted.getGraphicInterface().getRootGroup().getChildren()[0].objectName = 'changed';
    expect(old.getGraphicInterface().getRootGroup().getChildren()[0].objectName).toBe('gain');
  });

  it('does not reserve private resources for an empty Audio window', () => {
    const machine = new Machine();
    machine.setSubjectiveDuration(TimeDuration.beats(2));
    const compileData = new CompileData();
    expect(machine.generateForCSD(new TimeContext(), compileData, 3, -1)).toHaveLength(0);
    expect(compileData.getArrangement().size()).toBe(0);
    expect(compileData.reserveInstrumentNumber()).toBe(1);
  });

  it('determines Audio range origin without running or inspecting retained local processors', () => {
    const machine = new Machine();
    machine.setStartTime(TimePosition.beats(2));
    machine.getNoteProcessorChain().addProcessor(new AddProcessor());
    expect(machine.getRangeOriginBeats(new TimeContext())).toBe(2);
  });

  it('requires Java for an active Python processor while leaving it dormant in Audio', () => {
    const machine = new Machine();
    machine.getNoteProcessorChain().addProcessor(new PythonProcessor());
    expect(machine.usesJavaRuntime()).toBe(false);
    expect(machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toHaveLength(1);
    machine.setOutputMode('SCORE');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setNoteText('i1 0 1');
    expect(machine.usesJavaRuntime()).toBe(true);
    expect(() => machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toThrow(
      /processor.*runtime/i,
    );
  });

  it.each(['PYTHON', 'CLOJURE'] as const)(
    'uses the existing %s host binding for active score scripts',
    async (language) => {
      const evaluate = vi.fn(async () => ({
        ok: true as const,
        result: { scoreText: 'i1 0 4 440' },
      }));
      const client = {
        evaluateJythonObjectBuilder: evaluate,
        evaluateClojureScoreObject: evaluate,
      } as unknown as JavaRuntimeClientContract;
      const data = new CompileData();
      setJavaRuntimeClient(data, client);
      const machine = new Machine();
      machine.setOutputMode('SCORE');
      machine.setLanguageType(language);
      machine.setCode(' score source ');
      machine.setCommandLine(' render --fast ');
      const notes = await machine.generateForCSDAsync(new TimeContext(), data, 0, -1);
      expect(evaluate).toHaveBeenCalledOnce();
      expect(evaluate).toHaveBeenCalledWith({
        code: ' score source ',
        blueDuration: 4,
        commandline: ' render --fast ',
      });
      expect(notes).toHaveLength(1);
      expect(notes.getNote(0).getPField(1)).toBe('1');
      expect(data.getArrangement().size()).toBe(0);
    },
  );

  it.each([
    ['Sound', 'AUDIO'],
    ['blue.soundObject.Sound', 'AUDIO'],
    ['ObjectBuilder', 'SCORE'],
    ['blue.soundObject.ObjectBuilder', 'SCORE'],
  ])('validates legacy %s exactly once before conversion', (type, output) => {
    const sound = vi.fn(Sound.loadFromXML);
    const objectBuilder = vi.fn(ObjectBuilder.loadFromXML);
    const input = Element.parse(
      `<soundObject type="${type}"><name>Legacy clip</name></soundObject>`,
    );
    const machine = loadLegacyMachineFromXML(input, { sound, objectBuilder });
    expect(machine.getName()).toBe('Legacy clip');
    expect(machine.getOutputMode()).toBe(output);
    expect(sound).toHaveBeenCalledTimes(output === 'AUDIO' ? 1 : 0);
    expect(objectBuilder).toHaveBeenCalledTimes(output === 'SCORE' ? 1 : 0);
    expect(machine.saveAsXML().getAttribute('type')).toBe('blue.soundObject.Machine');
  });

  it.each([
    [
      '<soundObject type="ObjectBuilder"><isExternal>true</isExternal><languageType>PYTHON</languageType></soundObject>',
      'languageType',
    ],
    ['<soundObject type="ObjectBuilder"><syntaxType>Java</syntaxType></soundObject>', 'syntaxType'],
    [
      '<soundObject type="Sound"><instrument type="blue.orchestra.BlueSynthBuilder"><instrumentText>one</instrumentText></instrument><instrumentText>different</instrumentText></soundObject>',
      'instrumentText',
    ],
  ])('preserves legacy validation errors before conversion', (xml, field) => {
    const source = { kind: 'soundObject' as const, label: 'legacy.xml' };
    const result = loadXml(xml, source, (root, context) =>
      loadLegacyMachineFromXML(
        root,
        { sound: Sound.loadFromXML, objectBuilder: ObjectBuilder.loadFromXML },
        undefined,
        context,
      ),
    );
    expect(result.ok).toBe(false);
    expect(result).not.toHaveProperty('value');
    expect(result.diagnostics[0].source).toEqual(source);
    expect(result.diagnostics[0].severity).toBe('error');
    expect(result.diagnostics[0].path).toContain(field);
    expect(result.diagnostics[0].recovery).toBeTruthy();
  });

  it('preserves accepted historical warnings on a detached candidate', () => {
    const source = { kind: 'soundObject' as const, label: 'legacy.xml' };
    const result = loadXml(
      '<soundObject type="ObjectBuilder"><syntaxType>Python</syntaxType></soundObject>',
      source,
      (root, context) =>
        loadLegacyMachineFromXML(
          root,
          { sound: Sound.loadFromXML, objectBuilder: ObjectBuilder.loadFromXML },
          undefined,
          context,
        ),
    );
    expect(result.ok).toBe(true);
    if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
    expect(result.value.getOutputMode()).toBe('SCORE');
    expect(result.diagnostics).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ code: 'SL-H02', severity: 'warning', source }),
      ]),
    );
  });

  it('rejects arbitrary legacy aliases before invoking either reader', () => {
    const sound = vi.fn(Sound.loadFromXML);
    const objectBuilder = vi.fn(ObjectBuilder.loadFromXML);
    expect(() =>
      loadLegacyMachineFromXML(Element.parse('<soundObject type="foreign.Sound"/>'), {
        sound,
        objectBuilder,
      }),
    ).toThrow(/type/i);
    expect(sound).not.toHaveBeenCalled();
    expect(objectBuilder).not.toHaveBeenCalled();
  });

  it('rejects BOTH with a reserved control before mutating output or timing', () => {
    const machine = new Machine();
    const knob = new BSBKnob();
    knob.objectName = 'MACHINE_ID';
    machine.getGraphicInterface().getRootGroup().addChild(knob);
    machine.setTimeBehavior(TimeBehavior.NOT_SUPPORTED);
    expect(() => machine.setOutputMode('BOTH')).toThrow(/MACHINE_ID/);
    expect(machine.getOutputMode()).toBe('AUDIO');
    expect(machine.getAuthoredTimeBehavior()).toBe(TimeBehavior.NOT_SUPPORTED);
    machine.setOutputMode('SCORE');
    expect(machine.getOutputMode()).toBe('SCORE');
    const saved = machine.saveAsXML().toXml();
    const invalid = saved.replace(
      '<outputMode>SCORE</outputMode>',
      '<outputMode>BOTH</outputMode>',
    );
    const source = { kind: 'soundObject' as const, label: 'reserved.xml' };
    const result = loadXml(invalid, source, (root, context) =>
      Machine.loadFromXML(root, undefined, context),
    );
    expect(result.ok).toBe(false);
    expect(result.diagnostics[0]).toMatchObject({
      source,
      severity: 'error',
      member: 'objectName',
      value: 'MACHINE_ID',
    });
  });
});
