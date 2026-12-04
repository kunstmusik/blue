import type { CompileData } from '../compile-data';
import type { Note } from '../sound-objects/note';
import type { PianoRoll } from '../sound-objects/piano-roll';
import type { PianoNote } from '../sound-objects/piano-roll/piano-note';
import type { NoteList } from '../sound-objects/note-list';

// Numeric targets emitted into this transient Clips orchestra. Named helpers still compile normally.
export const compiledClipTargets = new WeakMap<CompileData, Set<number>>();

export const MAX_RUNTIME_SCORE_EVENTS = 8192;
export const MAX_RUNTIME_SCORE_PFIELDS = 32_767;
// An entire 4 MiB revision cannot carry more than this many binary64 values.
export const MAX_RUNTIME_SCORE_TOTAL_PFIELDS = (4 * 1024 * 1024) / Float64Array.BYTES_PER_ELEMENT;

export const RUNTIME_SCORE_NUMBER = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;

export interface RuntimePianoRollSource {
  readonly placementKey: string;
  readonly noteKeys: ReadonlyMap<PianoNote, string>;
  readonly budget: { remainingFields: number };
}

const SOURCE_KEYS = new WeakMap<CompileData, ReadonlyMap<PianoRoll, RuntimePianoRollSource>>();
const CLIP_SCORE_BUDGETS = new WeakMap<CompileData, RuntimePianoRollSource['budget']>();
const EVENTS = new WeakMap<Note, { key: string; budget: RuntimePianoRollSource['budget'] }>();

function recordEvent(note: Note, key: string, budget: RuntimePianoRollSource['budget']): void {
  if (note.getPCount() > budget.remainingFields) {
    throw new Error('Runtime Score numeric fields exceed the 4 MiB revision capacity.');
  }
  budget.remainingFields -= note.getPCount();
  EVENTS.set(note, { key, budget });
}

export function setRuntimeScoreSources(
  compileData: CompileData,
  sources: ReadonlyMap<PianoRoll, RuntimePianoRollSource>,
): void {
  SOURCE_KEYS.set(compileData, sources);
}

export function beginRuntimeClipScore(compileData: CompileData): void {
  CLIP_SCORE_BUDGETS.set(compileData, { remainingFields: MAX_RUNTIME_SCORE_TOTAL_PFIELDS });
}

export function recordRuntimeClipScoreNotes(compileData: CompileData, notes: NoteList): void {
  const budget = CLIP_SCORE_BUDGETS.get(compileData);
  if (!budget) return;
  let index = 0;
  for (const note of notes) recordEvent(note, String(index++), budget);
}

export function isRuntimeScoreGeneration(compileData: CompileData): boolean {
  return SOURCE_KEYS.has(compileData);
}

export function getRuntimePianoRollSource(
  compileData: CompileData,
  roll: PianoRoll,
): RuntimePianoRollSource | undefined {
  return SOURCE_KEYS.get(compileData)?.get(roll);
}

export function getRuntimeScoreEventKey(note: Note): string | undefined {
  return EVENTS.get(note)?.key;
}

export function recordRuntimeScoreEvent(
  generated: Note | null,
  source: RuntimePianoRollSource,
  note: PianoNote,
): void {
  const noteKey = source.noteKeys.get(note);
  if (!generated || noteKey === undefined) {
    throw new Error('Runtime Score requires one numeric event per PianoRoll note.');
  }
  for (const value of generated.getPFields().values()) {
    if (!RUNTIME_SCORE_NUMBER.test(value) || !Number.isFinite(Number(value))) {
      throw new Error('Runtime Score requires finite numeric PianoRoll fields.');
    }
  }
  recordEvent(generated, JSON.stringify([source.placementKey, noteKey]), source.budget);
}

// Repeat generation replaces its source list with the occurrences it actually emits.
export function releaseRuntimeScoreFields(notes: Iterable<Note>): void {
  for (const note of notes) {
    const event = EVENTS.get(note);
    if (event) event.budget.remainingFields += note.getPCount();
  }
}

export function deriveRuntimeScoreEvent(source: Note, event: Note, repetition: number): void {
  const original = EVENTS.get(source);
  if (original) recordEvent(event, `${original.key}/repeat:${repetition}`, original.budget);
}
