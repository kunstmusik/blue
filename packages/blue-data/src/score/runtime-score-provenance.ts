import type { CompileData } from '../compile-data';
import type { Note } from '../sound-objects/note';
import type { PianoRoll } from '../sound-objects/piano-roll';
import type { PianoNote } from '../sound-objects/piano-roll/piano-note';

export const MAX_RUNTIME_SCORE_EVENTS = 8192;
export const MAX_RUNTIME_SCORE_PFIELDS = 64;

export const RUNTIME_SCORE_NUMBER = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;

export interface RuntimePianoRollSource {
  readonly placementKey: string;
  readonly noteKeys: ReadonlyMap<PianoNote, string>;
}

const SOURCE_KEYS = new WeakMap<CompileData, ReadonlyMap<PianoRoll, RuntimePianoRollSource>>();
const EVENT_KEYS = new WeakMap<Note, string>();

export function setRuntimeScoreSources(
  compileData: CompileData,
  sources: ReadonlyMap<PianoRoll, RuntimePianoRollSource>,
): void {
  SOURCE_KEYS.set(compileData, sources);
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
  return EVENT_KEYS.get(note);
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
  EVENT_KEYS.set(generated, JSON.stringify([source.placementKey, noteKey]));
}

export function deriveRuntimeScoreEvent(source: Note, event: Note, repetition: number): void {
  const key = EVENT_KEYS.get(source);
  if (key !== undefined) EVENT_KEYS.set(event, `${key}/repeat:${repetition}`);
}
