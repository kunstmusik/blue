import { describe, test, expect } from 'vite-plus/test';
import {
  getTextBetweenTags,
  convertCSDtoBlue,
  convertOrcScoToBlue,
  parseCsOrc,
  parseCsScore,
  CSDImportMode,
} from './csd-utility';
import { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { PolyObject } from '../sound-objects/poly-object';
import { GenericScore } from '../sound-objects/generic-score';
import { CurveType } from '../time/curve-type';

describe('CSDUtility', () => {
  describe('getTextBetweenTags', () => {
    test('extracts content between matching tags', () => {
      const input = '<CsInstruments>\n  instr 1\n  endin\n</CsInstruments>';
      expect(getTextBetweenTags('CsInstruments', input)).toBe('\n  instr 1\n  endin\n');
    });

    test('returns null if start tag is missing', () => {
      expect(getTextBetweenTags('CsInstruments', 'instr 1\nendin')).toBeNull();
    });

    test('returns null if end tag is missing', () => {
      expect(getTextBetweenTags('CsInstruments', '<CsInstruments>instr 1')).toBeNull();
    });
  });

  describe('parseCsOrc', () => {
    test('parses header settings sr, kr, ksmps, nchnls', () => {
      const data = new BlueData();
      const orc = `
sr = 48000
kr = 4800
nchnls = 2
ksmps = 10
`;
      parseCsOrc(data, orc);
      expect(data.getProjectProperties().sampleRate).toBe('48000');
      expect(data.getScore().getTimeContext().getSampleRate()).toBe(48000);
      expect(data.getProjectProperties().channels).toBe('2');
      expect(data.getProjectProperties().ksmps).toBe('10');
    });

    test('calculates ksmps from sr and kr if ksmps is omitted', () => {
      const data = new BlueData();
      const orc = `
sr = 44100
kr = 4410
`;
      parseCsOrc(data, orc);
      expect(data.getProjectProperties().sampleRate).toBe('44100');
      expect(data.getProjectProperties().ksmps).toBe('10');
    });

    test('parses single instrument with comment name', () => {
      const data = new BlueData();
      const orc = `
instr 1 ; Sine Synth
  aOut oscili 0.5, 440
endin
`;
      parseCsOrc(data, orc);
      const arr = data.getArrangement();
      expect(arr.size()).toBe(1);

      const instr = arr.getInstrumentById('1') as GenericInstrument;
      expect(instr).toBeDefined();
      expect(instr.getName()).toBe('Sine Synth');
      expect(instr.getText()).toBe('  aOut oscili 0.5, 440\n');
    });

    test('parses multiple instrument IDs comma-separated', () => {
      const data = new BlueData();
      const orc = `
instr 1, 2, 3
  aOut oscili 0.1, 440
endin
`;
      parseCsOrc(data, orc);
      const arr = data.getArrangement();
      expect(arr.size()).toBe(3);
      expect(arr.getInstrumentById('1')).toBeDefined();
      expect(arr.getInstrumentById('2')).toBeDefined();
      expect(arr.getInstrumentById('3')).toBeDefined();
    });

    test('parses classic and modern UDOs into OpcodeList', () => {
      const data = new BlueData();
      const orc = `
opcode myAdd, i, ii
  i1, i2 xin
  xout i1 + i2
endop

opcode mySub(i1, i2) : i
  xout i1 - i2
endop
`;
      parseCsOrc(data, orc);
      const opcodes = data.getOpcodeList();
      expect(opcodes.size()).toBe(2);

      const udo1 = opcodes.getOpcode(0);
      expect(udo1?.getName()).toBe('myAdd');

      const udo2 = opcodes.getOpcode(1);
      expect(udo2?.getName()).toBe('mySub');
    });

    test('recovers from broken modern UDO header boundary', () => {
      const data = new BlueData();
      const orc = `
opcode broken(aSig)
instr 1
  aOut oscili 0.1, 440
endin
`;
      parseCsOrc(data, orc);
      expect(data.getOpcodeList().size()).toBe(0);
      const arr = data.getArrangement();
      expect(arr.size()).toBe(1);
      const instr = arr.getInstrumentById('1') as GenericInstrument;
      expect(instr).toBeDefined();
      expect(instr.getText()).toBe('  aOut oscili 0.1, 440\n');
    });

    test('accumulates global orchestra code', () => {
      const data = new BlueData();
      const orc = `
giGlobal = 100
gaBus init 0
`;
      parseCsOrc(data, orc);
      expect(data.getGlobalOrcSco().getGlobalOrc()).toContain('giGlobal = 100');
      expect(data.getGlobalOrcSco().getGlobalOrc()).toContain('gaBus init 0');
    });
  });

  describe('parseCsScore', () => {
    test('parses f-tables including continuation lines', () => {
      const data = new BlueData();
      const sco = `
f1 0 10 1
 f2 0 10 .5 .3 .1
i1 0 2 3 4 5
`;
      parseCsScore(data, sco, CSDImportMode.IMPORT_GLOBAL);
      expect(data.getTableSet().getTables()).toBe('f1 0 10 1\n f2 0 10 .5 .3 .1\n');
    });

    test('parses multiline score i-statements and continuation lines', () => {
      const data = new BlueData();
      const score1 = 'i1 0 2 3 4 5\n6 7 8 9\n8.8 8\ni1 2 3 4 5\ni1 2 3 4 5\n"test" 1 2 3 4 5\n';
      const score2 = 'f1 0 3 4\n   5 6 7\n';
      const score = score1 + score2;

      parseCsScore(data, score, CSDImportMode.IMPORT_GLOBAL);

      expect(data.getGlobalOrcSco().getGlobalSco()).toBe(score1);
      expect(data.getTableSet().getTables()).toBe(score2);
    });

    test('parses tempo t statements into TempoMap with linear curves by default', () => {
      const data = new BlueData();
      const sco = 't 0 60 4 120\ni1 0 2';

      parseCsScore(data, sco, CSDImportMode.IMPORT_GLOBAL);

      const tempoMap = data.getScore().getTimeContext().getTempoMap();
      expect(tempoMap.isEnabled()).toBe(true);
      expect(tempoMap.size()).toBe(2);
      expect(tempoMap.getTempoPoint(0).tempo).toBe(60);
      expect(tempoMap.getTempoPoint(0).curveType).toBe(CurveType.LINEAR);
      expect(tempoMap.getTempoPoint(1).tempo).toBe(120);
      expect(tempoMap.getTempoPoint(1).beat).toBe(4);
      expect(tempoMap.getTempoPoint(1).curveType).toBe(CurveType.LINEAR);

      const scoreSection = data.toDiskCSD().match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';
      expect(scoreSection).toContain('t 0 60.0 4.0 120.0');
    });

    test('parses Csound step tempo changes as constant segments and round-trips XML', () => {
      const data = new BlueData();
      const sco = 't 0 60 4 60 4 120 8 120 8 90\ni1 0 10';

      parseCsScore(data, sco, CSDImportMode.IMPORT_SINGLE_SOUNDOBJECT);

      const tempoMap = data.getScore().getTimeContext().getTempoMap();
      expect(tempoMap.size()).toBe(3);
      expect(tempoMap.getTempoPoint(0)).toMatchObject({
        beat: 0,
        tempo: 60,
        curveType: CurveType.CONSTANT,
      });
      expect(tempoMap.getTempoPoint(1)).toMatchObject({
        beat: 4,
        tempo: 120,
        curveType: CurveType.CONSTANT,
      });
      expect(tempoMap.getTempoPoint(2)).toMatchObject({
        beat: 8,
        tempo: 90,
        curveType: CurveType.LINEAR,
      });

      expect(tempoMap.beatsToSeconds(4)).toBeCloseTo(4, 10);
      expect(tempoMap.beatsToSeconds(8)).toBeCloseTo(6, 10);
      expect(tempoMap.beatsToSeconds(10)).toBeCloseTo(6 + 2 * (60 / 90), 10);

      const scoreSection = data.toDiskCSD().match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';
      expect(scoreSection).toContain('t 0 60.0 4.0 60.0 4.0 120.0 8.0 120.0 8.0 90.0');

      const reloaded = BlueData.loadFromString(data.saveAsXML().toXml());
      expect(reloaded.getScore().getTimeContext().getTempoMap().equals(tempoMap)).toBe(true);
    });

    test('strips inline comments from tempo t statements', () => {
      const semiData = new BlueData();
      parseCsScore(semiData, 't 0 160 ; 160 bpm\ni1 0 2', CSDImportMode.IMPORT_GLOBAL);
      const semiTempoMap = semiData.getScore().getTimeContext().getTempoMap();
      expect(semiTempoMap.isEnabled()).toBe(true);
      expect(semiTempoMap.getTempo(0)).toBe(160);

      const slashData = new BlueData();
      parseCsScore(slashData, 't 0 60 4 120 // ramp\ni1 0 2', CSDImportMode.IMPORT_GLOBAL);
      const slashTempoMap = slashData.getScore().getTimeContext().getTempoMap();
      expect(slashTempoMap.isEnabled()).toBe(true);
      expect(slashTempoMap.size()).toBe(2);
      expect(slashTempoMap.getTempoPoint(1)).toMatchObject({ beat: 4, tempo: 120 });

      const blockData = new BlueData();
      parseCsScore(
        blockData,
        't 0 /* start */ 60 4 120 /* end */\ni1 0 2',
        CSDImportMode.IMPORT_GLOBAL,
      );
      const blockTempoMap = blockData.getScore().getTimeContext().getTempoMap();
      expect(blockTempoMap.isEnabled()).toBe(true);
      expect(blockTempoMap.size()).toBe(2);

      const commentOnlyData = new BlueData();
      parseCsScore(commentOnlyData, 't ; ignore\ni1 0 2', CSDImportMode.IMPORT_GLOBAL);
      expect(commentOnlyData.getScore().getTimeContext().getTempoMap().isEnabled()).toBe(false);
    });

    test('retains block-comment state across score lines and ignores quoted markers', () => {
      const multilineOpenData = new BlueData();
      parseCsScore(
        multilineOpenData,
        't 0 60 /*\nt 0 120\n*/\ni1 0 4',
        CSDImportMode.IMPORT_GLOBAL,
      );
      const multilineTempoMap = multilineOpenData.getScore().getTimeContext().getTempoMap();
      expect(multilineTempoMap.isEnabled()).toBe(true);
      expect(multilineTempoMap.getTempo(0)).toBe(60);
      expect(multilineOpenData.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 4\n');

      const headerBlockData = new BlueData();
      parseCsScore(
        headerBlockData,
        '/* header\nt 0 120\n*/ t 0 140\ni1 0 4',
        CSDImportMode.IMPORT_GLOBAL,
      );
      expect(headerBlockData.getScore().getTimeContext().getTempoMap().getTempo(0)).toBe(140);
      expect(headerBlockData.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 4\n');

      const quotedMarkerData = new BlueData();
      parseCsScore(quotedMarkerData, 'i1 0 4 "foo /* bar"\nt 0 140', CSDImportMode.IMPORT_GLOBAL);
      expect(quotedMarkerData.getScore().getTimeContext().getTempoMap().getTempo(0)).toBe(140);
      expect(quotedMarkerData.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 4 "foo /* bar"\n');

      const manyMarkersData = new BlueData();
      parseCsScore(
        manyMarkersData,
        `t 0 160 ; ${'/* '.repeat(10000)}\ni1 0 4`,
        CSDImportMode.IMPORT_GLOBAL,
      );
      expect(manyMarkersData.getScore().getTimeContext().getTempoMap().getTempo(0)).toBe(160);

      const cCommentData = new BlueData();
      parseCsScore(cCommentData, 'c ignored /*\nt 0 160\ni1 0 4', CSDImportMode.IMPORT_GLOBAL);
      expect(cCommentData.getScore().getTimeContext().getTempoMap().getTempo(0)).toBe(160);
      expect(cCommentData.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 4\n');

      const cCommentAfterBlockData = new BlueData();
      parseCsScore(
        cCommentAfterBlockData,
        '  /* lead */ c ignored /*\nt 0 140\ni1 0 4',
        CSDImportMode.IMPORT_GLOBAL,
      );
      expect(cCommentAfterBlockData.getScore().getTimeContext().getTempoMap().getTempo(0)).toBe(
        140,
      );
      expect(cCommentAfterBlockData.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 4\n');

      const namedInstrData = new BlueData();
      parseCsScore(namedInstrData, 'i clarinet 0 4\nt 0 160', CSDImportMode.IMPORT_GLOBAL);
      expect(namedInstrData.getScore().getTimeContext().getTempoMap().getTempo(0)).toBe(160);
      expect(namedInstrData.getGlobalOrcSco().getGlobalSco()).toBe('i clarinet 0 4\n');

      const blockContainingCData = new BlueData();
      parseCsScore(
        blockContainingCData,
        '/*\nc does not swallow closing */\nt 0 150',
        CSDImportMode.IMPORT_GLOBAL,
      );
      expect(blockContainingCData.getScore().getTimeContext().getTempoMap().getTempo(0)).toBe(150);
    });

    test('rejects invalid tempo values without mutating existing TempoMap', () => {
      const invalidCases = [
        't bad 120\ni1 0 2',
        't 0 120 4\ni1 0 2',
        't -1 120\ni1 0 2',
        't 0 0\ni1 0 2',
        't 0 -60\ni1 0 2',
        't 4 120 2 90\ni1 0 2',
      ];

      for (const sco of invalidCases) {
        const data = new BlueData();
        const tempoMap = data.getScore().getTimeContext().getTempoMap();
        tempoMap.setTempo(90);
        tempoMap.setEnabled(true);

        expect(() => parseCsScore(data, sco, CSDImportMode.IMPORT_GLOBAL)).toThrow(
          'Invalid tempo statement found',
        );
        expect(tempoMap.isEnabled()).toBe(true);
        expect(tempoMap.size()).toBe(1);
        expect(tempoMap.getTempo(0)).toBe(90);
      }
    });

    test('importMode: IMPORT_GLOBAL', () => {
      const data = new BlueData();
      const sco = 'i1 0 2 100\ni2 2 4 200';

      parseCsScore(data, sco, CSDImportMode.IMPORT_GLOBAL);

      expect(data.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 2 100\ni2 2 4 200\n');
    });

    test('importMode: IMPORT_SINGLE_SOUNDOBJECT per section', () => {
      const data = new BlueData();
      const sco = 'i1 0 2 100\ns\ni2 0 4 200';

      parseCsScore(data, sco, CSDImportMode.IMPORT_SINGLE_SOUNDOBJECT);

      const rootPoly = data.getScore()[0] as PolyObject;
      expect(rootPoly.length).toBe(2);

      const layer1 = rootPoly[0];
      expect(layer1.length).toBe(1);
      const sObj1 = layer1[0] as GenericScore;
      expect(sObj1.getScoreText()).toContain('i1 0 2 100');

      const layer2 = rootPoly[1];
      expect(layer2.length).toBe(1);
      const sObj2 = layer2[0] as GenericScore;
      expect(sObj2.getScoreText()).toContain('i2 0 4 200');
    });

    test('imports notes with leading and inline block comments without changing their p-fields', () => {
      const data = new BlueData();
      parseCsScore(
        data,
        '/* lead */ i1 0 2 440\ni2 0 /* mid */ 3 550',
        CSDImportMode.IMPORT_SOUNDOBJECT_PER_INSTRUMENT,
      );
      const score = data.getScore()[0] as PolyObject;
      expect(score).toHaveLength(2);
      expect((score[0]![0] as GenericScore).getScoreText()).toMatch(/i1\s+0(?:\.0)?\s+2\s+440/);
      expect((score[1]![0] as GenericScore).getScoreText()).toMatch(/i2\s+0(?:\.0)?\s+3\s+550/);
    });

    test('importMode: IMPORT_SOUNDOBJECT_PER_INSTRUMENT', () => {
      const data = new BlueData();
      const sco = 'i1 0 2 100\ni2 0 4 200\ni1 2 2 105';

      parseCsScore(data, sco, CSDImportMode.IMPORT_SOUNDOBJECT_PER_INSTRUMENT);

      const rootPoly = data.getScore()[0] as PolyObject;
      expect(rootPoly.length).toBe(2);

      const layer1 = rootPoly[0];
      const sObj1 = layer1[0] as GenericScore;
      expect(sObj1.getName()).toBe('Instrument 1');

      const layer2 = rootPoly[1];
      const sObj2 = layer2[0] as GenericScore;
      expect(sObj2.getName()).toBe('Instrument 2');
    });
  });

  describe('convertCSDtoBlue', () => {
    test('converts full CSD string to BlueData', () => {
      const csd = `
<CsoundSynthesizer>
<CsInstruments>
sr = 44100
kr = 4410
nchnls = 2

instr 1 ; Simple Sine
  aOut oscili 0.2, 440
  outc aOut, aOut
endin
</CsInstruments>
<CsScore>
f1 0 1024 10 1
i1 0 5
</CsScore>
</CsoundSynthesizer>
`;
      const data = convertCSDtoBlue(csd, CSDImportMode.IMPORT_GLOBAL);

      expect(data.getProjectProperties().sampleRate).toBe('44100');
      expect(data.getArrangement().size()).toBe(1);
      expect(data.getTableSet().getTables()).toBe('f1 0 1024 10 1\n');
      expect(data.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 5\n');
    });

    test('preserves beat-based score times at imported tempo in Single Sound Object mode', () => {
      const csd = `
<CsoundSynthesizer>
<CsInstruments>
sr     = 44100
ksmps  = 32
nchnls = 1
0dbfs  = 1

instr 1
  aenv  linsegr 0, 0.005, 1, 1.5, 1, 0.005, 0
  asig  oscil   0.3, p4
        out     asig * aenv
endin
</CsInstruments>
<CsScore>
t 0 160

i1 0  4 440
i1 16 4 550
i1 32 4 660
</CsScore>
</CsoundSynthesizer>
`;
      const data = convertCSDtoBlue(csd, CSDImportMode.IMPORT_SINGLE_SOUNDOBJECT);
      const scoreSection = data.toDiskCSD().match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';

      expect(scoreSection).toContain('t 0 160.0');
      expect(scoreSection).toContain('i1\t0.0\t4\t440');
      expect(scoreSection).toContain('i1\t16.0\t4\t550');
      expect(scoreSection).toContain('i1\t32.0\t4\t660');
    });
  });

  describe('convertOrcScoToBlue', () => {
    test('converts ORC and SCO files to BlueData', () => {
      const orc = `
instr 1
  aOut oscili 0.1, 880
endin
`;
      const sco = 'i1 0 4';

      const data = convertOrcScoToBlue(orc, sco, CSDImportMode.IMPORT_SINGLE_SOUNDOBJECT);

      expect(data.getArrangement().size()).toBe(1);
      const rootPoly = data.getScore()[0] as PolyObject;
      expect(rootPoly.length).toBe(1);
      const sObj = rootPoly[0][0] as GenericScore;
      expect(sObj.getScoreText()).toContain('i1 0 4');
    });
  });
});
