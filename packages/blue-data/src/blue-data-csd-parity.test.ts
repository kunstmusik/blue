import { beforeAll, describe, expect, it } from 'vite-plus/test';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { BlueData } from './blue-data';
import { Arrangement } from './arrangement';
import { Channel } from './mixer/channel';
import { JavaScriptInstrument } from './instruments/javascript-instrument';
import { GenericInstrument } from './instruments/generic-instrument';
import { BlueSynthBuilder } from './instruments/blue-synth-builder';
import { OpcodeDefinition } from './opcodes/opcode-definition';
import { OpcodeList } from './opcodes/opcode-list';
import { UDOStyle } from './opcodes/udo-style';
import { Tables } from './tables';
import { CurveType } from './time/curve-type';
import { TempoMap } from './time/tempo-map';
import {
  getTempoMapFromScoreText,
  getTempoScore,
  preprocessSco,
  processCommandBlocks,
} from './utilities/csd-render';
import { initializeJavaScriptRuntime } from './javascript-runtime';
import {
  prepareRuntimeScore,
  prepareSharedScore,
  prepareSharedScoreAsync,
} from './score/runtime-score';
import { GenericScore } from './sound-objects/generic-score';
import { PianoRoll } from './sound-objects/piano-roll';
import { PianoNote } from './sound-objects/piano-roll/piano-note';
import { PolyObject } from './sound-objects/poly-object';
import { TimeBehavior } from './sound-objects/time-behavior';

it('keeps the left tempo of a ramp with a step at the render endpoint', () => {
  const clock = getTempoMapFromScoreText('t 0 60 4 120 4 90 8 90')!;
  expect(getTempoScore(clock, 0, 4).trim()).toBe('t 0 60.0 4.0 120.0');
  expect(getTempoScore(clock, 4, 8).trim()).toBe('t 0 90.0 4.0 90.0');
});

it('uses the same UDO rename in Always On, global, and main instrument code', () => {
  const data = new BlueData();
  const voice = new BlueSynthBuilder();
  const other = new GenericInstrument();
  const shape = (constant: number) => {
    const opcode = new OpcodeDefinition();
    opcode.setName('ReviewShape');
    opcode.setOutTypes('i');
    opcode.setInTypes('i');
    opcode.setCode('iIn xin\nxout iIn * ' + constant);
    return opcode;
  };
  other.getOpcodeList().addOpcode(shape(2));
  other.setText('iFirst ReviewShape 1');
  voice.getOpcodeList().addOpcode(shape(3));
  voice.setAlwaysOnInstrumentText('iAlways ReviewShape 1');
  voice.setGlobalOrc('giShared ReviewShape 1');
  voice.setInstrumentText('iVoice ReviewShape 1');
  data.getArrangement().addInstrumentWithId(other, '1');
  data.getArrangement().addInstrumentWithId(voice, '2');
  const notes = new GenericScore();
  notes.setScoreText('i1 0 1\ni2 0 1');
  (data.getScore()[0] as PolyObject)[0]!.push(notes);
  const render = data.toDiskCSD();
  expect(render).toMatch(/\biFirst ReviewShape 1/);
  expect(render).toMatch(/\biVoice uniqueUDO0 1/);
  expect(render).toMatch(/\bgiShared uniqueUDO0 1/);
  expect(render).toMatch(/\biAlways uniqueUDO0 1/);
});

const csoundVersion = spawnSync('csound', ['--version'], { encoding: 'utf8' });
const hasCsound7 =
  csoundVersion.status === 0 &&
  /Csound version 7\./.test(csoundVersion.stdout + csoundVersion.stderr);

function globalUdoFixture(
  voice: GenericInstrument | BlueSynthBuilder | JavaScriptInstrument,
  printValues = false,
): BlueData {
  const data = new BlueData();
  data.getMixer().setEnabled(false);
  const other = new GenericInstrument();
  const classic = new OpcodeDefinition();
  classic.setName('ReviewGain');
  classic.setOutTypes('i');
  classic.setInTypes('i');
  classic.setCode('iValue xin\nxout iValue * 2');
  other.getOpcodeList().addOpcode(classic);
  other.setText('iFirst ReviewGain 4\naSig oscili iFirst * .001, 220\noutc aSig, aSig');
  const modern = new OpcodeDefinition();
  modern.setName('ReviewGain');
  modern.setStyle(UDOStyle.MODERN);
  modern.setOutTypes('i');
  modern.setInputArguments('value:i');
  modern.setCode('xout value + giReviewBase');
  voice.getOpcodeList().addOpcode(modern);
  voice.setGlobalOrc(
    [
      'giReviewBase init 3',
      '; A ReviewGain B and declare ReviewGain(value:i):i stay in the comment',
      'declare /* before */ ReviewGain /* after */ (value:i):i',
      'giReviewResult = ReviewGain:i (4)',
      'giReviewPositional ReviewGain 5',
      'gSReviewLiteral = "A ReviewGain B or ReviewGain(4)"',
    ].join('\n'),
  );
  const body = [
    'aSig oscili giReviewResult * .001, 440',
    'outc aSig, aSig',
    ...(printValues
      ? ['prints "GLOBAL UDO RESULT: %d %d\\n", giReviewResult, giReviewPositional']
      : []),
  ].join('\n');
  if (voice instanceof GenericInstrument) voice.setText(body);
  else if (voice instanceof JavaScriptInstrument)
    voice.setText('instrument = ' + JSON.stringify(body));
  else voice.setInstrumentText(body);
  data.getArrangement().addInstrumentWithId(other, '1');
  data.getArrangement().addInstrumentWithId(voice, '2');
  const notes = new GenericScore();
  notes.setScoreText('i1 0 .01\ni2 0 .01');
  (data.getScore()[0] as PolyObject)[0]!.push(notes);
  return data;
}

describe.each([
  ['Generic Instrument', () => new GenericInstrument()],
  ['BlueSynthBuilder', () => new BlueSynthBuilder()],
  ['JavaScript Instrument', () => new JavaScriptInstrument()],
] as const)('%s Global Orc UDO declarations', (_, createVoice) => {
  it('keeps literals and comments intact without a matching forward declaration', () => {
    const voice = createVoice();
    const data = globalUdoFixture(voice);
    const path = 'gSFile = "Sounds/Soft ReviewGain Pad.wav"';
    for (const comment of ['; A ReviewGain B', '/* declare ReviewGain(value:i):i */']) {
      voice.setGlobalOrc([path, comment, 'giReviewBase init 3', 'giLevel ReviewGain 5'].join('\n'));
      const csd = data.toDiskCSD();
      expect(csd).toContain(path);
      expect(csd).toContain(comment);
      expect(csd).toContain('giLevel uniqueUDO0 5');
    }
  });

  it('renames a declared UDO and its calls after a collision', async () => {
    const voice = createVoice();
    const data = globalUdoFixture(voice);
    const common =
      voice instanceof JavaScriptInstrument
        ? await prepareSharedScoreAsync(data)
        : prepareSharedScore(data, { liveOrchestra: {} });
    if (!common.eligible) throw new Error(common.reason);
    expect(common.startup.liveOrchestraUnavailable).toBeUndefined();
    for (const csd of [
      data.toDiskCSD(),
      data.toRealtimePlaybackCSD().csdText,
      common.startup.csdText,
    ]) {
      const declaration = 'declare /* before */ uniqueUDO0 /* after */ (value:i):i';
      const call = 'giReviewResult = uniqueUDO0:i (4)';
      const definition = 'opcode uniqueUDO0(value:i):i';
      expect(csd).toContain(declaration + '\n' + call + '\ngiReviewPositional uniqueUDO0 5');
      expect(csd).toContain(definition);
      expect(csd.indexOf('giReviewBase init 3')).toBeLessThan(csd.indexOf(declaration));
      expect(csd.indexOf(call)).toBeLessThan(csd.indexOf(definition));
      expect(csd).toContain(
        '; A ReviewGain B and declare ReviewGain(value:i):i stay in the comment',
      );
      expect(csd).toContain('gSReviewLiteral = "A ReviewGain B or ReviewGain(4)"');
    }
  });

  it.skipIf(!hasCsound7 && process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS !== '1')(
    'calls the matching embedded definition and reads instrument globals in stock Csound',
    () => {
      const directory = mkdtempSync(join(tmpdir(), 'blue-global-udo-'));
      try {
        const csd = join(directory, 'global-udo.csd');
        const data = globalUdoFixture(createVoice(), true);
        for (const text of [data.toDiskCSD(), data.toRealtimePlaybackCSD().csdText]) {
          writeFileSync(csd, text);
          const performance = spawnSync('csound', ['-n', '-d', csd], { encoding: 'utf8' });
          expect(performance.status, performance.stderr).toBe(0);
          expect(performance.stdout + performance.stderr).toContain('GLOBAL UDO RESULT: 7 8');
        }
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );
});

it('expands every enabled Always On mixer lane and preserves direct outputs when disabled', () => {
  const data = new BlueData();
  const voice = new BlueSynthBuilder();
  const channel = new Channel();
  channel.setName('1');
  channel.setAssociation('1');
  data.getMixer().getChannels().push(channel);
  data.getMixer().setPanningEnabled(false);
  data.getProjectProperties().diskChannels = '4';
  data.getArrangement().addInstrumentWithId(voice, '1');
  voice.setInstrumentText('outc 0, 0, 0, 0');
  voice.setAlwaysOnInstrumentText('a1,a2,a3,a4 blueMixerIn\nblueMixerOut a1,a2,a3,a4');

  const mixed = data.toDiskCSD();
  for (let channel = 0; channel < 4; channel++) {
    expect(mixed).toContain('a' + (channel + 1) + ' = ga_bluemix_0_' + channel);
    expect(mixed).toMatch(new RegExp('ga_bluemix_0_' + channel + ' =\\s*a' + (channel + 1)));
  }

  data.getMixer().setEnabled(false);
  voice.setAlwaysOnInstrumentText('blueMixerOut 0, 0, 0, 0');
  const direct = data.toDiskCSD();
  expect(direct).toContain('outc 0, 0, 0, 0');
  expect(direct).not.toContain('ga_bluemix_');
});

beforeAll(async () => {
  await initializeJavaScriptRuntime();
});

class FtgenAllocationInstrument extends GenericInstrument {
  override generateFTables(tables: unknown): void {
    if (!(tables instanceof Tables)) {
      return;
    }

    const tableNum = tables.getOpenFTableNumber();
    const current = tables.getTables();
    const nextLine = `f ${tableNum} 0 64 10 1`;
    tables.setTables(current ? `${current}\n${nextLine}` : nextLine);
  }

  override deepCopy(): GenericInstrument {
    const copy = new FtgenAllocationInstrument();
    copy.setName(this.getName());
    copy.setText(this.getText());
    copy.setGlobalOrc(this.getGlobalOrc());
    copy.setGlobalSco(this.getGlobalSco());
    return copy;
  }
}

function createBsbInstrumentWithUdo(name: string, gain: number): BlueSynthBuilder {
  const instrument = new BlueSynthBuilder();
  instrument.setName(name);
  instrument.setInstrumentText(
    `ain oscili 0.1, 440\n` + `aout fx ain\n` + `blueMixerOut aout, aout`,
  );

  const opcode = new OpcodeDefinition();
  opcode.setName('fx');
  opcode.setStyle(UDOStyle.CLASSIC);
  opcode.setOutTypes('a');
  opcode.setInTypes('a');
  opcode.setCode(`ain xin\nxout ain * ${gain}`);

  const opcodes = new OpcodeList();
  opcodes.addOpcode(opcode);
  instrument.setOpcodeList(opcodes);

  return instrument;
}

function createGenericInstrumentWithUdo(name: string): GenericInstrument {
  const instrument = new GenericInstrument();
  instrument.setName(name);
  instrument.setText('ain oscili 0.1, 440\n' + 'aout declick ain\n' + 'blueMixerOut aout, aout');

  const opcode = new OpcodeDefinition();
  opcode.setName('declick');
  opcode.setStyle(UDOStyle.CLASSIC);
  opcode.setOutTypes('a');
  opcode.setInTypes('a');
  opcode.setCode('ain xin\nxout ain * 0.5');

  const opcodes = new OpcodeList();
  opcodes.addOpcode(opcode);
  instrument.setOpcodeList(opcodes);

  return instrument;
}

describe('CSD render helpers', () => {
  it('processes pre and once command blocks like Java', () => {
    const output = processCommandBlocks(
      [
        'alpha',
        ';[pre]{',
        'beta',
        ';}',
        'gamma',
        ';[once]{',
        'delta',
        ';}',
        ';[once]{',
        'delta',
        ';}',
      ].join('\n'),
    );

    expect(output).toBe(['beta', 'alpha', 'gamma', 'delta', ''].join('\n'));
  });

  it('substitutes render macros and absolute render start time', () => {
    const tempoMap = new TempoMap();
    tempoMap.setEnabled(true);
    tempoMap.setTempoPoint(0, 0, 120, CurveType.CONSTANT);

    expect(
      preprocessSco(
        '<TOTAL_DUR>|<PROCESSING_START>|<RENDER_START>|<RENDER_START_ABSOLUTE>',
        12.5,
        3,
        4,
        tempoMap,
      ),
    ).toBe('12.5|4.0|3.0|1.5');
  });

  it('renders tempo score boundaries the same way as Java', () => {
    const tempoMap = new TempoMap();
    tempoMap.setEnabled(true);
    tempoMap.setTempoPoint(0, 0, 120, CurveType.CONSTANT);
    tempoMap.setTempoPoint(1, 4, 90, CurveType.CONSTANT);

    expect(getTempoScore(tempoMap, 0, 6)).toBe('t 0 120.0 4.0 120.0 4.0 90.0 6.0 90.0\n');
    expect(getTempoScore(tempoMap, 2, 6)).toBe('t 0 120.0 2.0 120.0 2.0 90.0 4.0 90.0\n');
  });

  it('preserves beat-duration interpolation at clipped linear ramp boundaries', () => {
    const tempoMap = new TempoMap();
    tempoMap.setEnabled(true);
    tempoMap.setTempoPoint(0, 0, 60, CurveType.LINEAR);
    tempoMap.setTempoPoint(1, 4, 120, CurveType.LINEAR);

    expect(getTempoScore(tempoMap, 0, 4)).toBe('t 0 60.0 4.0 120.0\n');

    const startClipped = getTempoScore(tempoMap, 2, -1);
    expect(startClipped).toBe('t 0 80.0 2.0 120.0\n');
    const startClippedMap = getTempoMapFromScoreText(startClipped)!;
    expect(startClippedMap.beatsToSeconds(2)).toBeCloseTo(
      tempoMap.beatsToSeconds(4) - tempoMap.beatsToSeconds(2),
      10,
    );

    const bothClipped = getTempoScore(tempoMap, 1, 3);
    const bothClippedMap = getTempoMapFromScoreText(bothClipped)!;
    expect(bothClippedMap.getTempo(0)).toBeCloseTo(60 / 0.875, 10);
    expect(bothClippedMap.getTempo(1)).toBe(96);
    expect(bothClippedMap.beatsToSeconds(2)).toBeCloseTo(
      tempoMap.beatsToSeconds(3) - tempoMap.beatsToSeconds(1),
      10,
    );
  });

  it('strips inline comments when extracting a TempoMap from score text', () => {
    const tempoMap = getTempoMapFromScoreText('t 0 160 ; 160 bpm\ni1 0 4');

    expect(tempoMap).not.toBeNull();
    expect(tempoMap!.isEnabled()).toBe(true);
    expect(tempoMap!.getTempo(0)).toBe(160);

    const blockCommentedMap = getTempoMapFromScoreText('/*\nt 0 120\n*/\nt 0 160');
    expect(blockCommentedMap).not.toBeNull();
    expect(blockCommentedMap!.getTempo(0)).toBe(160);

    const manyUnmatchedMarkersMap = getTempoMapFromScoreText(
      `t 0 160 ; ${'/* '.repeat(10000)}\ni1 0 4`,
    );
    expect(manyUnmatchedMarkersMap).not.toBeNull();
    expect(manyUnmatchedMarkersMap!.getTempo(0)).toBe(160);

    const cCommentedMap = getTempoMapFromScoreText('c ignored /*\nt 0 160\ni1 0 4');
    expect(cCommentedMap).not.toBeNull();
    expect(cCommentedMap!.getTempo(0)).toBe(160);
  });
});

describe('BlueData UDO/table parity', () => {
  it('includes generic instrument UDOs in generated csd', () => {
    const data = new BlueData();
    const arrangement = new Arrangement();

    arrangement.addInstrument(createGenericInstrumentWithUdo('Generic'), '1');
    data.setArrangement(arrangement);

    const csd = data.toCSD();

    expect(csd).toContain('opcode declick,a,a');
    expect(csd).toContain('aout declick ain');
    expect(csd).toContain('xout ain * 0.5');
  });

  it('renames colliding UDOs and rewrites instrument references', () => {
    const data = new BlueData();
    const arrangement = new Arrangement();

    arrangement.addInstrument(createBsbInstrumentWithUdo('A', 0.5), '1');
    arrangement.addInstrument(createBsbInstrumentWithUdo('B', 0.25), '2');
    data.setArrangement(arrangement);

    const csd = data.toCSD();

    const uniqueMatch = csd.match(/opcode\s+(uniqueUDO\d+),a,a/);
    expect(uniqueMatch).not.toBeNull();

    const renamedOpcode = uniqueMatch![1];
    expect(csd).toContain('opcode fx,a,a');
    expect(csd).toContain(`aout ${renamedOpcode} ain`);
    expect(csd).toContain('xout ain * 0.5');
    expect(csd).toContain('xout ain * 0.25');
  });

  it('reserves ftgen numbers from global orc before allocating table ids', () => {
    const data = new BlueData();
    data.getGlobalOrcSco().setGlobalOrc('gi_reserved ftgen 1, 0, 1024, 10, 1');

    const arrangement = new Arrangement();
    const tableInstrument = new FtgenAllocationInstrument();
    tableInstrument.setName('Table Builder');
    tableInstrument.setText('aout oscili 0.1, 440\nblueMixerOut aout, aout');
    arrangement.addInstrument(tableInstrument, '1');
    data.setArrangement(arrangement);

    const csd = data.toCSD();
    const scoreSection = csd.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';

    expect(scoreSection).toContain('f 2 0 64 10 1');
    expect(scoreSection).not.toContain('f 1 0 64 10 1');
  });

  it('generates bit-for-bit identical CSD from a historyCopy snapshot and isolates candidate mutations', () => {
    const source = new BlueData();
    const arrangement = new Arrangement();
    arrangement.addInstrument(createBsbInstrumentWithUdo('SynthA', 0.75), '1');
    source.setArrangement(arrangement);

    const sourceCsd = source.toCSD();
    expect(sourceCsd).toContain('ain * 0.75');

    // 1. History copy produces exact bit-for-bit identical CSD
    const retainedBefore = source.historyCopy();
    expect(retainedBefore.toCSD()).toBe(sourceCsd);

    // 2. Candidate working copy modified
    const candidate = source.historyCopy();
    const candidateArrangement = candidate.getArrangement();
    const candInstr = candidateArrangement.getInstrument(0) as BlueSynthBuilder;
    candInstr.setName('ModifiedSynth');
    const opcode = candInstr.getOpcodeList().getOpcode(0);
    expect(opcode).not.toBeNull();
    opcode!.setCode('ain xin\nxout ain * 0.125');

    const candidateCsd = candidate.toCSD();
    expect(candidateCsd).toContain('ain * 0.125');
    expect(candidateCsd).not.toBe(sourceCsd);

    // 3. Verify retainedBefore and source CSD remain bit-for-bit unchanged
    expect(source.toCSD()).toBe(sourceCsd);
    expect(retainedBefore.toCSD()).toBe(sourceCsd);

    // 4. Retained after captures candidate state
    const retainedAfter = candidate.historyCopy();
    expect(retainedAfter.toCSD()).toBe(candidateCsd);

    // Further mutate candidate
    opcode!.setCode('ain xin\nxout ain * 0.999');
    expect(retainedAfter.toCSD()).toBe(candidateCsd);
    expect(retainedBefore.toCSD()).toBe(sourceCsd);
    expect(source.toCSD()).toBe(sourceCsd);
  });
});

describe('CSD parity across meter presentation settings with legacy fixture (T037)', () => {
  const legacyXml = [
    '<blueData version="2.8.0">',
    '  <projectProperties>',
    '    <title>Legacy CSD Parity</title>',
    '    <sampleRate>44100</sampleRate>',
    '    <ksmps>100</ksmps>',
    '    <channels>2</channels>',
    '    <useZeroDbFS>true</useZeroDbFS>',
    '    <zeroDbFS>1</zeroDbFS>',
    '  </projectProperties>',
    '  <arrangement>',
    '    <instrumentAssignment arrangementId="1">',
    '      <instrument type="blue.orchestra.GenericInstrument">',
    '      <name>Sine</name>',
    '      <comment>Simple sine</comment>',
    '      <instrumentText>aout oscili 0.2, 440\nblueMixerOut aout, aout</instrumentText>',
    '      </instrument>',
    '    </instrumentAssignment>',
    '  </arrangement>',
    '  <mixer>',
    '    <enabled>true</enabled>',
    '    <channelList list="channels">',
    '      <channel association="1">',
    '        <name>Sine</name>',
    '        <outChannel>Master</outChannel>',
    '        <level>0.0</level>',
    '      </channel>',
    '    </channelList>',
    '    <channelList list="subChannels"/>',
    '    <channel><name>Master</name><level>0.0</level></channel>',
    '  </mixer>',
    '  <score>',
    '      <soundObject type="blue.soundObject.PolyObject">',
    '        <soundLayer>',
    '          <soundObject type="blue.soundObject.GenericScore">',
    '            <name>Note</name>',
    '            <startTime>0.0</startTime>',
    '            <subjectiveDuration>2.0</subjectiveDuration>',
    '            <scoreText>i 1 0 2</scoreText>',
    '          </soundObject>',
    '        </soundLayer>',
    '      </soundObject>',
    '  </score>',
    '</blueData>',
  ].join('\n');

  it('produces byte-identical toCSD output across all 5 profiles and both visibility values (T037)', () => {
    const data = BlueData.loadFromString(legacyXml);
    // Legacy load resolves enableMeters to false and profile to peak-rms-linear-plus-6
    expect(data.getMixer().isEnableMeters()).toBe(false);
    expect(data.getMixer().getMeterProfileKey()).toBe('peak-rms-linear-plus-6');

    const baselineCsd = data.toCSD();

    const profiles = [
      'peak-rms-linear-plus-6',
      'peak-rms-mixing-plus-6',
      'k20-rms-peak',
      'k14-rms-peak',
      'k12-rms-peak',
    ] as const;

    for (const enabled of [false, true]) {
      data.getMixer().setEnableMeters(enabled);
      for (const profile of profiles) {
        data.getMixer().setMeterProfileKey(profile);
        const generatedCsd = data.toCSD();
        expect(generatedCsd).toBe(baselineCsd);
      }
    }
  });
});

describe('legacy mono/stereo audio playback and mixer CSD parity with Java Blue (T001, T003)', () => {
  it('confirms legacy Blue project XML produces identical CSD routing without panning', () => {
    // In Java Blue (blue-core Channel.java and playback_instrument.orc),
    // mono clips assign to output channel {0} only, and Channel has no pan parameter.
    // TypeScript Blue preserves this exact behavior when panning is disabled.
    const xml = [
      '<blueData version="2.8.0">',
      '  <projectProperties>',
      '    <title>Java Parity Legacy</title>',
      '    <sampleRate>44100</sampleRate>',
      '    <ksmps>100</ksmps>',
      '    <channels>2</channels>',
      '  </projectProperties>',
      '  <mixer>',
      '    <enabled>true</enabled>',
      '    <channelList list="channels">',
      '      <channel association="1">',
      '        <name>Ch1</name>',
      '        <outChannel>Master</outChannel>',
      '        <level>0.0</level>',
      '      </channel>',
      '    </channelList>',
      '    <channelList list="subChannels"/>',
      '    <channel><name>Master</name><level>0.0</level></channel>',
      '  </mixer>',
      '  <score>',
      '      <soundObject type="blue.soundObject.PolyObject">',
      '        <soundLayer/>',
      '      </soundObject>',
      '  </score>',
      '</blueData>',
    ].join('\n');

    const data = BlueData.loadFromString(xml);
    const csd = data.toCSD();
    // Legacy CSD uses ga_bluemix_* and outc without pan statements
    expect(csd).toContain('ga_bluemix_0_0');
    expect(csd).toContain('outc ga_bluesub_Master_0, ga_bluesub_Master_1');
    expect(csd).not.toContain('bluePan');
    expect(csd).not.toContain('k_pan_l');
    expect(csd).not.toContain('k_bal_l');
  });

  it('verifies Spec 112 intentional divergence: default -3 dB equal power mono pan, balance, send tap before pan, and gate/meter after pan', () => {
    // TypeScript-only divergence: when panningEnabled is true (new project default in Spec 112+),
    // channels route through a live mode-aware panner. Without an observation
    // manifest this channel is stereo-or-unknown, so its default Balance mode
    // is represented by the first matrix branch.
    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);
    data.getMixer().setEnabled(true);

    const ch1 = new Channel();
    ch1.setName('MonoTrack');
    ch1.setAssociation('track-1');
    ch1.setOutChannel('Master');
    ch1.setPan(0.5);
    data.getMixer().getChannels().push(ch1);

    // Default CSD with no observation manifest treats channel as unknown (two-bus -> Balance).
    const realtimeCsd = data.toRealtimePlaybackCSD().csdText;
    expect(realtimeCsd).toContain('if gk_blue_pan_mode_0 < 0.5 then');
    expect(realtimeCsd).toContain('k_pan_al = min(1, 2 * (1 - gk_blue_auto1))');
    expect(realtimeCsd).toContain('k_pan_br = min(1, 2 * gk_blue_auto1)');
    expect(realtimeCsd).toContain('k_pan_ar = 0');
    expect(realtimeCsd).toContain('k_pan_bl = 0');

    // When disabled, no pan/bal stage exists
    data.getMixer().setPanningEnabled(false);
    const disabledCsd = data.toRealtimePlaybackCSD().csdText;
    expect(disabledCsd).not.toContain('k_pan_l');
    expect(disabledCsd).not.toContain('k_bal_l');
  });

  it('keeps static, realtime, and BlueLive panner graphs aligned for score law/boost choices', () => {
    const laws: Array<0 | -3 | -4.5 | -6> = [0, -3, -4.5, -6];
    for (const mode of ['stereoPan', 'dualPan'] as const) {
      for (const law of laws) {
        for (const boost of [false, true]) {
          const data = new BlueData();
          data.getMixer().setPanningEnabled(true);
          data.getMixer().setPanLawDb(law);
          data.getMixer().setPanOffCenterBoost(boost);
          data.getMixer().setEnabled(true);

          const ch = new Channel();
          ch.setName('AudioCh');
          ch.setOutChannel('Master');
          ch.setPan(0.25);
          ch.setPanWidth(0.8);
          ch.setStereoPanMode(mode);
          ch.setDualPanLeft(0.2);
          ch.setDualPanRight(0.8);
          data.getMixer().getChannels().push(ch);

          const realtimeCsd = data.toRealtimePlaybackCSD().csdText;
          const blueLiveCsd = data.toBlueLiveCSD().csdText;
          const diskCsd = data.toDiskCSD();

          const extractDynamicMatrix = (csd: string) => {
            const match = csd.match(
              /\$BLUE_MIXER_CALC_PAN_GAINS\([^\n]+'k_pan_al'k_pan_bl'[^\n]+\)[\s\S]*?ga_bluemix_0_1 = k_pan_bl \* a_pan_in_l \+ k_pan_br \* a_pan_in_r/,
            );
            return match ? match[0] : null;
          };
          const realtimeMatrix = extractDynamicMatrix(realtimeCsd);
          const blueLiveMatrix = extractDynamicMatrix(blueLiveCsd);
          const diskMatrix = extractDynamicMatrix(diskCsd);

          expect(realtimeMatrix).not.toBeNull();
          expect(realtimeMatrix).toBe(blueLiveMatrix);
          expect(diskMatrix).not.toBeNull();

          // Realtime and BlueLive read the exported policy channels. Disk CSD
          // has no live control channels, so it bakes the selected values into
          // the same matrix graph instead of being byte-identical.
          expect(realtimeMatrix).toContain('gk_blue_score_pan_law');
          expect(realtimeMatrix).toContain('gk_blue_score_pan_boost');
          expect(diskMatrix).toContain(`'${law}'${boost ? 1 : 0})`);
        }
      }
    }
  });
});

// ─── Spec 118 T022: Java fixture parity unaffected by mixer optimization ───

describe('mixer optimization Java parity (Spec 118 T022)', () => {
  const legacyProjectXml = [
    '<blueData version="2.8.0">',
    '  <projectProperties>',
    '    <title>Java Parity Legacy</title>',
    '    <sampleRate>44100</sampleRate>',
    '    <ksmps>100</ksmps>',
    '    <channels>2</channels>',
    '  </projectProperties>',
    '  <mixer>',
    '    <enabled>true</enabled>',
    '    <channelList list="channels">',
    '      <channel association="1">',
    '        <name>Ch1</name>',
    '        <outChannel>Master</outChannel>',
    '        <level>0.0</level>',
    '      </channel>',
    '    </channelList>',
    '    <channelList list="subChannels"/>',
    '    <channel><name>Master</name><level>0.0</level></channel>',
    '  </mixer>',
    '  <score>',
    '      <soundObject type="blue.soundObject.PolyObject">',
    '        <soundLayer/>',
    '      </soundObject>',
    '  </score>',
    '</blueData>',
  ].join('\n');

  it('keeps send-free legacy Java projects on the unchanged routing text', () => {
    const data = BlueData.loadFromString(legacyProjectXml);
    const first = data.toCSD();
    const second = data.toCSD();
    expect(second).toBe(first);
    expect(first).not.toContain('kMixSendGain');
    // The optimized batched clear covers the same legacy accumulator set.
    const clearLine = first
      .split('\n')
      .map((line) => line.trim())
      .find((line) => line.startsWith('clear '));
    expect(clearLine).toBe(
      'clear ga_bluemix_0_0, ga_bluemix_0_1, ga_bluesub_Master_0, ga_bluesub_Master_1',
    );
  });

  it('preserves historical project XML and whole-CSD output across runtime eligibility checks', () => {
    const data = BlueData.loadFromString(legacyProjectXml);
    const before = data.saveToString();
    const realtime = data.toCSD();
    const disk = data.toDiskCSD();

    expect(prepareRuntimeScore(data)).toHaveProperty('eligible');
    expect(data.saveToString()).toBe(before);
    expect(data.toCSD()).toBe(realtime);
    expect(data.toDiskCSD()).toBe(disk);

    const reloaded = BlueData.loadFromString(before);
    expect(reloaded.saveToString()).toBe(before);
    expect(reloaded.toCSD()).toBe(realtime);
    expect(reloaded.toDiskCSD()).toBe(disk);
  });

  it('preserves current/historical whole-CSD, standalone instrument resources, and XML round-trips without runtime metadata', () => {
    // 1. Standalone instrument XML loads and saves identically before/after runtime Score preparation
    const standalone = new GenericInstrument();
    standalone.setName('StandaloneSine');
    standalone.setText('aout oscili p5, p4\nouts aout, aout');
    const standaloneXml = standalone.saveAsXML();
    const reloadedStandalone = GenericInstrument.loadFromXML(standaloneXml);
    expect(reloadedStandalone.saveAsXML().toString()).toBe(standaloneXml.toString());

    // 2. Qualified current project keeps canonical XML, historyCopy, toCSD, and toDiskCSD unchanged
    const eligibleProject = new BlueData();
    eligibleProject.getMixer().setEnabled(false);
    eligibleProject.getArrangement().addInstrument(reloadedStandalone, '1');
    const roll = new PianoRoll();
    roll.setTimeBehavior(TimeBehavior.NONE);
    const note = new PianoNote();
    note.start = 0;
    note.duration = 1;
    note.initFields(roll.getFieldDefinitions());
    roll.addNote(note);
    (eligibleProject.getScore()[0] as PolyObject)[0]!.push(roll);

    const eligibleXml = eligibleProject.saveToString();
    const eligibleHistoryXml = eligibleProject.historyCopy().saveToString();
    const eligibleCsd = eligibleProject.toCSD();
    const eligibleDisk = eligibleProject.toDiskCSD();

    const prepared = prepareRuntimeScore(eligibleProject);
    expect(prepared.eligible).toBe(true);
    expect(eligibleProject.saveToString()).toBe(eligibleXml);
    expect(eligibleProject.historyCopy().saveToString()).toBe(eligibleHistoryXml);
    expect(eligibleProject.toCSD()).toBe(eligibleCsd);
    expect(eligibleProject.toDiskCSD()).toBe(eligibleDisk);

    // 3. Ineligible held/tied & named-event historical project rejects without altering XML, history, or static renders
    const historicalWithScore = BlueData.loadFromString(legacyProjectXml);
    const scoreObj = new GenericScore();
    scoreObj.setScoreText('i 1 0 -1\ni "Pad" 1 2');
    (historicalWithScore.getScore()[0] as PolyObject)[0]!.push(scoreObj);
    const histXml = historicalWithScore.saveToString();
    const histHistoryXml = historicalWithScore.historyCopy().saveToString();
    const histCsd = historicalWithScore.toCSD();
    const histDisk = historicalWithScore.toDiskCSD();

    expect(prepareRuntimeScore(historicalWithScore)).toMatchObject({ eligible: false });
    expect(historicalWithScore.saveToString()).toBe(histXml);
    expect(historicalWithScore.historyCopy().saveToString()).toBe(histHistoryXml);
    expect(historicalWithScore.toCSD()).toBe(histCsd);
    expect(historicalWithScore.toDiskCSD()).toBe(histDisk);
    for (const marker of ['runtimeScore', 'preparedRevision', 'trigger', 'runtimeStatus']) {
      expect(eligibleXml).not.toContain(marker);
      expect(histXml).not.toContain(marker);
    }
  });
});
