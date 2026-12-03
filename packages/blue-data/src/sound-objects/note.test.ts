import { describe, expect, it, vi } from 'vite-plus/test';
import { Note } from './note';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';

describe('Note', () => {
  it('keeps self ownership for sign and fraction changes, but never infers it from a number', () => {
    const self = Note.createNoteFromText('i5 0 1')!;
    const groupId = {};
    self.setTrackInstrumentTarget('preserve');
    self.setSoundOccurrence({
      groupId,
      instrument: new BlueSynthBuilder(),
      instrumentNumber: 5,
      envelopeStart: 0,
      envelopeDuration: 4,
    });
    self.setPField('-5.25', 1);
    expect(self.getSoundOccurrence()?.groupId).toBe(groupId);
    self.setStartTime(2);
    expect(self.getSoundOccurrence()?.envelopeStart).toBe(0);
    self.shiftForPlacement(3);
    expect(self.getSoundOccurrence()?.envelopeStart).toBe(3);
    const copy = Note.fromOther(self);
    copy.setPField('6', 1);
    expect(copy.getSoundOccurrence()).toBeUndefined();
    expect(copy.getTrackInstrumentTarget()).toBe('preserve');
    expect(self.getSoundOccurrence()?.groupId).toBe(groupId);

    const ordinary = Note.createNoteFromText('i5 0 1')!;
    ordinary.setTrackInstrumentTarget('assignable');
    expect(ordinary.getSoundOccurrence()).toBeUndefined();
  });

  it('evaluates score arithmetic when the host disables dynamic code generation', () => {
    vi.stubGlobal('Function', () => {
      throw new Error('dynamic evaluation disabled');
    });
    try {
      const note = Note.createNoteFromText('i1 [1+2] [-(2 - 3) * 4 / 2] [1e-3 + 2**3**2]');
      expect(note?.getStartTime()).toBe(3);
      expect(note?.getSubjectiveDuration()).toBe(2);
      expect(note?.getPField(4)).toBe('512.001');
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('seeds blank notes with Java-compatible zero-based pfields', () => {
    const note = Note.createNote(4);

    expect(note.getPField(1)).toBe('0');
    expect(note.getPField(2)).toBe('1');
    expect(note.getPField(3)).toBe('2');
    expect(note.getPField(4)).toBe('3');
  });

  it('keeps p2 in sync when the start time changes', () => {
    const note = Note.createNote(4);

    note.setStartTime(12.5);

    expect(note.getStartTime()).toBe(12.5);
    expect(note.getPField(2)).toBe('12.5');
  });

  it('rejects uppercase I note text', () => {
    expect(Note.createNoteFromText('I1 0 1 440')).toBeNull();
    expect(Note.createNoteFromText('i1 0 1 440')).not.toBeNull();
  });
});
