import {
  deriveRuntimeScoreEvent,
  getRuntimeScoreEventKey,
  releaseRuntimeScoreFields,
  MAX_RUNTIME_SCORE_EVENTS,
} from '../score/runtime-score-provenance';
import type { CompileData } from '../compile-data';
import { NoteList } from '../sound-objects/note-list';
import { NoteProcessorChain } from '../note-processors/note-processor-chain';
import { isValidBracketExpression, Note } from '../sound-objects/note';
import { TimeBehavior } from '../sound-objects/time-behavior';

/** Reports a malformed Csound instrument event with its source line and text. */
export class NoteParseException extends Error {
  /** Creates a parse error for the supplied line number and original note text. */
  constructor(
    /** One-based source line containing the unparseable note. */
    readonly lineNumber: number,
    /** Original text of the malformed note statement. */
    readonly noteText: string,
  ) {
    super(
      `NoteParseException\nLine Number: ${lineNumber}\nNote Text: ${noteText}\nDetails:\nInvalid note text: ${noteText}`,
    );
    this.name = 'NoteParseException';
  }
}

/** Runs the supplied processor chain over the notes and returns the final list. */
export function applyNoteProcessorChain(nl: NoteList, npc: NoteProcessorChain): NoteList {
  return npc.apply(nl);
}

export async function applyNoteProcessorChainAsync(
  nl: NoteList,
  npc: NoteProcessorChain,
  compileData?: CompileData,
): Promise<NoteList> {
  return npc.applyAsync(nl, compileData);
}

/** Offsets note starts by the specified position in Csound beats. */
export function setScoreStart(nl: NoteList, offset: number): void {
  for (const note of nl) {
    note.shiftForPlacement(offset);
  }
}

/** Convert absolute score times to the performance-relative render origin. */
export function rebaseScoreToRenderStart(nl: NoteList, renderStart: number): void {
  if (renderStart <= 0) return;
  setScoreStart(nl, -renderStart);
  nl.removeIf(
    (note) => note.getStartTime() < 0 && !note.getSoundOccurrence() && !note.getDeferredFileSeek(),
  );
}

/** Returns the latest note end in Csound beats, with zero as the minimum. */
export function getTotalDuration(notes: NoteList): number {
  let max = 0;
  for (let i = 0; i < notes.length; i++) {
    const n = notes.getNote(i);
    const end = n.getStartTime() + n.getObjectiveDuration();
    if (end > max) max = end;
  }
  return max;
}

function scaleScore(notes: NoteList, multiplier: number): void {
  for (let i = 0; i < notes.length; i++) {
    const n = notes.getNote(i);
    const occurrence = n.getSoundOccurrence();
    n.setStartTime(n.getStartTime() * multiplier);
    n.setSubjectiveDuration(n.getObjectiveDuration() * multiplier);
    if (occurrence) {
      n.setSoundOccurrence({
        ...occurrence,
        envelopeStart: occurrence.envelopeStart * multiplier,
        envelopeDuration: occurrence.envelopeDuration * multiplier,
      });
    }
  }
}

function forkNoteSoundOccurrence(note: Note, groups: Map<object, object>): void {
  const occurrence = note.getSoundOccurrence();
  if (!occurrence?.groupId) return;
  let groupId = groups.get(occurrence.groupId);
  if (!groupId) {
    groupId = {};
    groups.set(occurrence.groupId, groupId);
  }
  note.setSoundOccurrence({ ...occurrence, groupId });
}

export function forkSoundOccurrenceGroups(notes: NoteList): void {
  const groups = new Map<object, object>();
  for (const note of notes) forkNoteSoundOccurrence(note, groups);
}

export function applyTimeBehavior(
  notes: NoteList,
  timeBehavior: TimeBehavior,
  subjectiveDuration: number,
  repeatPointBeats: number,
  durationForScale: number = -1,
): void {
  if (notes.length === 0) return;

  if (timeBehavior === TimeBehavior.SCALE) {
    let dur = durationForScale;
    if (dur < 0) dur = getTotalDuration(notes);
    if (dur > 0) {
      const multiplier = subjectiveDuration / dur;
      scaleScore(notes, multiplier);
    }
  } else if (timeBehavior === TimeBehavior.REPEAT || timeBehavior === TimeBehavior.REPEAT_CLASSIC) {
    const objDur = durationForScale >= 0 ? durationForScale : getTotalDuration(notes);
    const repeatDur = objDur > 0 && repeatPointBeats > 0 ? repeatPointBeats : objDur;
    if (repeatDur <= 0) return;

    if (getRuntimeScoreEventKey(notes.getNote(0)) !== undefined) {
      if (Math.ceil(subjectiveDuration / repeatDur) * notes.length > MAX_RUNTIME_SCORE_EVENTS) {
        throw new Error('Runtime Score repetition exceeds the available event capacity.');
      }
      releaseRuntimeScoreFields(notes);
    }
    const sourceNotes = Array.from(notes).sort((a, b) => a.getStartTime() - b.getStartTime());
    notes.clear();

    if (timeBehavior === TimeBehavior.REPEAT) {
      let windowStart = 0;
      let repetition = 0;
      let windowEnd = Math.min(repeatDur, subjectiveDuration);

      while (windowStart < subjectiveDuration) {
        const groups = new Map<object, object>();
        for (let i = 0; i < sourceNotes.length; i++) {
          const origNote = sourceNotes[i]!;
          const shiftedStart = origNote.getStartTime() + windowStart;
          if (shiftedStart >= windowEnd) break;
          const note = Note.fromOther(origNote);
          deriveRuntimeScoreEvent(origNote, note, repetition);
          note.shiftForPlacement(windowStart);
          if (shiftedStart + note.getSubjectiveDuration() > windowEnd) {
            note.setSubjectiveDuration(windowEnd - shiftedStart);
          }
          forkNoteSoundOccurrence(note, groups);
          notes.add(note);
        }
        repetition++;
        windowStart += repeatDur;
        windowEnd = Math.min(windowStart + repeatDur, subjectiveDuration);
      }
      return;
    }

    let startVal = 0;
    let repetition = 0;
    while (startVal + repeatDur < subjectiveDuration) {
      const groups = new Map<object, object>();
      for (let i = 0; i < sourceNotes.length; i++) {
        const origNote = sourceNotes[i]!;
        const note = Note.fromOther(origNote);
        deriveRuntimeScoreEvent(origNote, note, repetition);
        note.shiftForPlacement(startVal);
        forkNoteSoundOccurrence(note, groups);
        notes.add(note);
      }
      repetition++;
      startVal += repeatDur;
    }

    const remainingDur = subjectiveDuration - startVal;
    const groups = new Map<object, object>();
    for (let i = 0; i < sourceNotes.length; i++) {
      const origNote = sourceNotes[i]!;
      if (origNote.getStartTime() + origNote.getSubjectiveDuration() <= remainingDur) {
        const note = Note.fromOther(origNote);
        deriveRuntimeScoreEvent(origNote, note, repetition);
        note.shiftForPlacement(startVal);
        forkNoteSoundOccurrence(note, groups);
        notes.add(note);
      } else {
        break;
      }
    }
  }
}

function stripMultiLineComments(text: string): string {
  return text.replace(/\/\*[\s\S]*?\*\//g, '');
}

function expandPluses(notes: NoteList): void {
  if (notes.length < 2) return;

  let previousNote = notes.getNote(0);
  for (let i = 1; i < notes.length; i++) {
    const note = notes.getNote(i);
    const p2 = note.getPField(2);
    if (p2 === '+') {
      note.setPField(
        (previousNote.getStartTime() + previousNote.getSubjectiveDuration()).toString(),
        2,
      );
    }
    previousNote = note;
  }
}

function expandRamps(notes: NoteList): void {
  const unmatchedThrough = new Map<number, number>();
  for (let i = 0; i < notes.length; i++) {
    const currentNote = notes.getNote(i);

    for (let j = 0; j < currentNote.getPCount(); j++) {
      const pField = currentNote.getPField(j + 1);
      if (pField === '>' || pField === '<') {
        const field = j + 1;
        if ((unmatchedThrough.get(field) ?? -1) >= i) continue;

        // Earlier notes have already been visited, so the first marker in a
        // run is adjacent to its head. Scan the rest of the run once.
        const headIndex = i - 1;
        let tailIndex = i + 1;
        while (tailIndex < notes.length) {
          const next = notes.getNote(tailIndex).getPField(field);
          if (next !== '>' && next !== '<') break;
          tailIndex++;
        }
        if (headIndex < 0 || tailIndex === notes.length) {
          unmatchedThrough.set(field, tailIndex - 1);
          continue;
        }

        const startNote = notes.getNote(headIndex);
        const endNote = notes.getNote(tailIndex);

        const b = parseFloat(startNote.getPField(j + 1)!);
        const rise = parseFloat(endNote.getPField(j + 1)!) - b;
        const run = endNote.getStartTime() - startNote.getStartTime();
        const m = run !== 0 ? rise / run : 0;

        for (let k = headIndex + 1; k < tailIndex; k++) {
          const tempNote = notes.getNote(k);
          const x = tempNote.getStartTime() - startNote.getStartTime();
          const newVal = m * x + b;
          tempNote.setPField(newVal.toString(), j + 1);
        }
      }
    }
  }
}

/** Parses Csound instrument events into a note list. */
export function getNotes(
  scoreText: string,
  onNote?: (note: Note, offset: number) => void,
): NoteList {
  const notes = new NoteList();
  let previousNote: Note | null = null;

  if (!scoreText || scoreText.length === 0) return notes;

  const len = scoreText.length;
  const lastIndex = len - 1;

  let start = -1;
  let end = -1;
  let collecting = false;

  for (let i = 0; i < len; i++) {
    const c = scoreText.charAt(i);

    if (!collecting) {
      if (c === ';') {
        while (i < lastIndex) {
          i++;
          if (scoreText.charAt(i) === '\n') break;
        }
      } else if (c === '/' && i < len - 2) {
        const next = scoreText.charAt(i + 1);
        if (next === '/') {
          while (i < lastIndex) {
            i++;
            if (scoreText.charAt(i) === '\n') break;
          }
        } else if (next === '*') {
          while (i < lastIndex) {
            i++;
            if (scoreText.charAt(i) === '*' && i < len - 2 && scoreText.charAt(i + 1) === '/') {
              i++;
              break;
            }
          }
        }
      } else if (c > ' ') {
        collecting = true;
        start = i;
      }
    } else {
      if (c === ';') {
        end = i - 1;
      } else if (c === '/' && i < len - 2) {
        const next = scoreText.charAt(i + 1);
        if (next === '/') {
          end = i - 1;
        } else if (next === '*') {
          let j = i;
          while (j < lastIndex) {
            j++;
            if (scoreText.charAt(j) === '\n') {
              end = i - 1;
            }
            if (scoreText.charAt(j) === '*' && j < len - 2 && scoreText.charAt(j + 1) === '/') {
              i = j + 1;
              break;
            }
          }
        }
      } else if (c === '\n') {
        if (i < lastIndex) {
          const nextC = scoreText.charAt(i + 1);
          if ((nextC >= '0' && nextC <= '9') || nextC === '"' || nextC === '.') {
            continue;
          }
          end = i;
        } else {
          end = i;
        }
      } else if (i === lastIndex) {
        end = i;
      }

      if (end >= 0) {
        const noteText = stripMultiLineComments(scoreText.substring(start, end + 1));

        if (noteText.charAt(0) === 'i') {
          const tempNote = Note.createNoteFromText(noteText, previousNote);
          if (tempNote === null) {
            const lineNumber = scoreText.slice(0, start).split('\n').length;
            throw new NoteParseException(lineNumber, noteText);
          }
          notes.add(tempNote);
          onNote?.(tempNote, start);
          previousNote = tempNote;
        }

        collecting = false;
        start = -1;
        end = -1;
      }
    }
  }

  expandPluses(notes);
  expandRamps(notes);

  return notes;
}

/** Parse authored Machine note text without silently discarding non-note statements. */
export function parseMachineNoteText(
  scoreText: string,
  onNote?: (note: Note, line: number) => void,
): NoteList {
  const statements: Array<{ text: string; line: number }> = [];
  let line = 1;
  let lineStart = 1;
  let current = '';
  let quoted = false;
  let blockComment = false;
  let bracketDepth = 0;
  let bracketStart = 0;
  const fail = (at: number, message: string): never => {
    throw new Error(`Machine note text line ${at}: ${message}`);
  };
  const finishLine = (): void => {
    const text = current.trim();
    current = '';
    if (!text) return;
    if (text.startsWith('i')) {
      statements.push({ text, line: lineStart });
    } else if (/^[0-9."\[+\-]/.test(text) && statements.length > 0) {
      statements[statements.length - 1].text += ` ${text}`;
    } else {
      fail(lineStart, `Unsupported score statement: ${text}`);
    }
  };

  for (let index = 0; index < scoreText.length; index++) {
    const char = scoreText[index];
    const next = scoreText[index + 1];
    if (char === '\n') {
      if (quoted) fail(lineStart, 'Unterminated quoted string');
      if (bracketDepth === 0) finishLine();
      else current += ' ';
      line++;
      if (!current.trim()) lineStart = line;
      continue;
    }
    if (blockComment) {
      if (char === '*' && next === '/') {
        blockComment = false;
        current += ' ';
        index++;
      }
      continue;
    }
    if (!quoted && char === '/' && next === '*') {
      blockComment = true;
      current += ' ';
      index++;
      continue;
    }
    if (!quoted && (char === ';' || (char === '/' && next === '/'))) {
      while (index + 1 < scoreText.length && scoreText[index + 1] !== '\n') index++;
      continue;
    }
    if (char === '"') quoted = !quoted;
    if (!quoted && char === '[') {
      if (bracketDepth !== 0) fail(line, 'Nested bracket expression');
      bracketStart = current.length;
      bracketDepth++;
    }
    if (!quoted && char === ']') {
      bracketDepth--;
      if (bracketDepth < 0) fail(line, 'Unexpected closing bracket');
      if (!isValidBracketExpression(current.slice(bracketStart + 1))) {
        fail(lineStart, 'Invalid bracket expression');
      }
    }
    current += char;
  }
  if (quoted) fail(lineStart, 'Unterminated quoted string');
  if (blockComment) fail(line, 'Unterminated block comment');
  if (bracketDepth !== 0) fail(lineStart, 'Unterminated bracket expression');
  finishLine();

  const notes = new NoteList();
  let previous: Note | null = null;
  for (const statement of statements) {
    const note: Note =
      Note.createNoteFromText(statement.text, previous) ??
      fail(statement.line, `Invalid note event: ${statement.text}`);
    notes.add(note);
    onNote?.(note, statement.line);
    previous = note;
  }
  expandPluses(notes);
  expandRamps(notes);
  for (const [index, note] of [...notes].entries()) {
    const target = note.getPField(1) ?? '';
    if (target.includes('<MACHINE_ID>') && !/^-?<MACHINE_ID>(?:\.\d+)?$/.test(target)) {
      fail(statements[index].line, `Invalid self target: ${target}`);
    }
    if (
      !Number.isFinite(note.getStartTime()) ||
      !Number.isFinite(note.getSubjectiveDuration()) ||
      !Number.isFinite(Number(note.getPField(2))) ||
      !Number.isFinite(Number(note.getPField(3)))
    ) {
      fail(statements[index].line, 'Unresolved or invalid note timing');
    }
    for (const field of note.getPFields().values()) {
      if (field === '.' || field === '+' || field === '<' || field === '>') {
        fail(statements[index].line, `Unresolved score shorthand: ${field}`);
      }
    }
  }
  return notes;
}

export function getBaseTen(pch: string): number {
  const index = pch.indexOf('.');
  let octave: number;
  let pitch: number;

  if (index === -1) {
    octave = parseInt(pch, 10);
    pitch = 0;
  } else if (index === 0 || index === pch.length - 1) {
    octave = parseInt('0' + pch.substring(0, index), 10);
    pitch = parseFloat('0' + pch.substring(index));
  } else {
    octave = parseInt(pch.substring(0, index), 10);
    pitch = parseFloat(pch.substring(index));
  }

  pitch = pitch * 100;
  return octave * 12 + pitch;
}

export function normalizeNoteList(notes: NoteList, shiftSharedOccurrences = false): void {
  notes.normalizeNoteList(shiftSharedOccurrences);
}
