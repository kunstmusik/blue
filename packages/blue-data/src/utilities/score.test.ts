import { describe, it, expect } from 'vite-plus/test';
import { CompileData } from '../compile-data';
import { GenericScore } from '../sound-objects/generic-score';
import { TimeContext } from '../time/time-context';
import { getNotes, NoteParseException, parseMachineNoteText } from './score';

describe('ScoreUtilities.getNotes', () => {
  it('preserves a long unmatched ramp and expands the next complete run', () => {
    const unmatched = Array.from({ length: 12_000 }, (_, i) => `i1 ${i} 1 >`);
    const notes = getNotes(
      [...unmatched, 'i1 12000 1 0', 'i1 12001 1 <', 'i1 12002 1 2'].join('\n'),
    );
    expect(notes.getNote(0).getPField(4)).toBe('>');
    expect(notes.getNote(11_999).getPField(4)).toBe('>');
    expect(notes.getNote(12_001).getPField(4)).toBe('1');
  });

  it('should parse simple score text', () => {
    const scoreText = 'i1 0 1 440';
    const notes = getNotes(scoreText);
    expect(notes.length).toBe(1);
    expect(notes.getNote(0).toScoreText()).toBe('i1\t0.0\t1\t440');
  });

  it('should parse score text with comments', () => {
    const scoreText = '; comment\ni1 0 1 440 ; another comment';
    const notes = getNotes(scoreText);
    expect(notes.length).toBe(1);
    expect(notes.getNote(0).toScoreText()).toBe('i1\t0.0\t1\t440');
  });

  it('retains authored offsets and quoted p-fields while consuming real comments', () => {
    const text = [
      '/* " */ i1 0 1 "/* in field */" /* outside */ 440 ; i9 0 1',
      'i2 1 1 "http://samples" // i8 0 1',
      String.raw`i3 2 1 "a\";b" /* across`,
      'two lines */ i4 3 1',
    ].join('\n');
    const offsets: number[] = [];
    const notes = getNotes(text, (_note, offset) => offsets.push(offset));
    expect(offsets).toEqual(['i1', 'i2', 'i3', 'i4'].map((event) => text.indexOf(event)));
    expect(notes.getNote(0).getPField(4)).toBe('"/* in field */"');
    expect(notes.getNote(0).getPField(5)).toBe('440');
    expect(notes.getNote(1).getPField(4)).toBe('"http://samples"');
    expect(notes.getNote(2).getPField(4)).toBe(String.raw`"a\";b"`);
  });

  it('should handle leading/trailing whitespace', () => {
    const scoreText = '   \ni1 0 1 440   \n';
    const notes = getNotes(scoreText);
    expect(notes.length).toBe(1);
  });

  it('should reject a too-short i event with its line and text', () => {
    let error: unknown;
    try {
      getNotes('i1 0 1 440\nf1 0 1024 10\ni1 0\nf2 0 1024 20');
    } catch (caught) {
      error = caught;
    }

    expect(error).toBeInstanceOf(NoteParseException);
    expect(error).toMatchObject({ lineNumber: 3 });
    expect((error as Error).message).toContain(
      'NoteParseException\nLine Number: 3\nNote Text: i1 0',
    );
  });

  it('should preserve supported shorthand while ignoring non-i statements', () => {
    const notes = getNotes(
      'f1 0 1024 10\n' +
        'i1 0 1 100\n' +
        '0.5\n' +
        'i1 + 1 . [300 + 100]\n' +
        'i1 + 1 >\n' +
        'i1 + 1 200',
    );

    expect(notes.length).toBe(4);
    expect(notes.getNote(1).getStartTime()).toBe(1);
    expect(notes.getNote(1).getPField(4)).toBe('100');
    expect(notes.getNote(1).getPField(5)).toBe('400');
    expect(notes.getNote(2).getStartTime()).toBe(2);
    expect(notes.getNote(2).getPField(4)).toBe('150');
    expect(notes.getNote(3).getStartTime()).toBe(3);
  });

  it('should surface score parse errors from GenericScore generation', async () => {
    const score = new GenericScore();
    score.setScoreText('i1 0');

    expect(() => score.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toThrow(
      NoteParseException,
    );
    await expect(
      score.generateForCSDAsync(new TimeContext(), new CompileData(), 0, -1),
    ).rejects.toThrow(NoteParseException);
  });
});

describe('Machine authored note text', () => {
  it('retains self and ordinary targets, quoted comments, shorthand and continuation', () => {
    const notes = parseMachineNoteText(
      '; f1 in a comment\n' +
        'i<MACHINE_ID> 0 1 "f1; // not a directive"\n' +
        'i -<MACHINE_ID>.25 + 1 . [300 + 100]\n' +
        '  0.5\n' +
        '/* t 0 60\n f1 0 1 */\n' +
        'i 7 + 1 200 // s\n',
    );
    expect(notes).toHaveLength(3);
    expect(notes.map((note) => note.getPField(1))).toEqual([
      '<MACHINE_ID>',
      '-<MACHINE_ID>.25',
      '7',
    ]);
    expect(notes.map((note) => note.getStartTime())).toEqual([0, 1, 2]);
    expect(notes.getNote(0).getPField(4)).toBe('"f1; // not a directive"');
    expect(notes.getNote(1).getPField(5)).toBe('400');
    expect(notes.getNote(1).getPField(6)).toBe('0.5');
  });

  it.each([
    ['f1 0 1024 10', 2],
    ['t 0 60', 2],
    ['s', 2],
    ['e', 2],
    ['#define A #1#', 2],
    ['<CsScore>', 2],
    ['i1 0', 2],
    ['i1 + 1', 1],
    ['i1 0 nan', 1],
    ['i1 0 1bad', 1],
    ['i1 0 [bad]', 1],
    ['i1 0 [1 / 0]', 1],
    ['i1 0 [1 +]', 1],
    ['i1 0 [1 + [2]]', 1],
    ['i1 0 [1 + 2', 1],
    ['i1 0 1 ]', 1],
    ['i1 0 1 "unterminated', 1],
    ['i +<MACHINE_ID> 0 1', 1],
    ['i "<MACHINE_ID>" 0 1', 1],
  ])('reports unsupported or malformed input on its source line: %s', (line, expectedLine) => {
    const prefix = expectedLine === 2 ? '; header\n' : '';
    expect(() => parseMachineNoteText(prefix + line)).toThrow(
      new RegExp(`line ${expectedLine}`, 'i'),
    );
  });

  it('leaves legacy script parsing permissive for non-note statements', () => {
    expect(getNotes('f1 0 1024 10\ni1 0 1').length).toBe(1);
  });
});
