import { replaceTrackInstrumentP1 } from './score-generation-options';
import type { JavaScriptInstrument } from '../instruments/javascript-instrument';
import type { CompileData } from '../compile-data';
import type { Note } from '../sound-objects/note';
import type { PianoRoll } from '../sound-objects/piano-roll';
import type { PianoNote } from '../sound-objects/piano-roll/piano-note';
import type { NoteList } from '../sound-objects/note-list';

// Numeric targets emitted into this transient Clips orchestra. Named helpers still compile normally.
export const compiledClipTargets = new WeakMap<CompileData, Set<number>>();
export const sharedPlaybackCompilations = new WeakSet<CompileData>();
// Authored named definitions get captured by the same callback as numeric
// shared voices. Absence from the map identifies generated helpers.
export const compiledNamedPerformanceTargets = new WeakMap<CompileData, Map<string, boolean>>();

export const MAX_RUNTIME_SCORE_EVENTS = 8192;
export const MAX_RUNTIME_SCORE_PFIELDS = 32_767;
// An entire 4 MiB revision cannot carry more than this many binary64 values.
export const MAX_RUNTIME_SCORE_TOTAL_PFIELDS = (4 * 1024 * 1024) / Float64Array.BYTES_PER_ELEMENT;

export const RUNTIME_SCORE_NUMBER = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;

export interface RuntimePianoRollSource {
  readonly placementKey: string;
  readonly noteKeys: ReadonlyMap<PianoNote, string>;
  readonly budget: { remainingFields: number };
  readonly owner?: SharedScoreOwner;
}

export interface SharedScoreOwner {
  readonly trackId: string | null;
  readonly reader: boolean;
  readonly automation?: boolean;
  readonly machineId?: string;
  readonly placementKey?: string;
}

export interface SharedScoreSource {
  readonly placementKey: string;
  readonly owner: SharedScoreOwner;
  readonly machineName?: string;
  /** Unprocessed notes for compilation retries and extensions of the same revision. */
  generated?: NoteList;
  piano?: RuntimePianoRollSource;
}

export interface SharedScoreScope {
  readonly sources: Map<object, SharedScoreSource>;
  readonly instances: Map<object, SharedScoreScope>;
}

/** Original target recorded before applying a Track instrument assignment. */
export interface RuntimeTrackTarget {
  /** Original p1 token, including any fractional instance tag. */
  readonly originalP1: string;
  /** Whether the Track's embedded instrument may retarget this note. */
  readonly assignable: boolean;
}

const ORIGINAL_TRACK_TARGETS = new WeakMap<Note, RuntimeTrackTarget>();

export function recordOriginalTrackTargets(compileData: CompileData, notes: NoteList): void {
  if (
    !SHARED_SOURCES.has(compileData) &&
    !CLIP_SCORE_BUDGETS.has(compileData) &&
    !PERFORMED_SOURCES.has(compileData)
  )
    return;
  for (const note of notes) {
    const originalP1 = note.getPField(1);
    if (originalP1 !== undefined && !ORIGINAL_TRACK_TARGETS.has(note))
      ORIGINAL_TRACK_TARGETS.set(note, {
        originalP1,
        assignable: note.getTrackInstrumentTarget() === 'assignable',
      });
  }
}

export function getOriginalTrackTarget(note: Note): RuntimeTrackTarget | undefined {
  return ORIGINAL_TRACK_TARGETS.get(note);
}

interface PerformedTrackNote {
  trackId: string;
  placement?: object;
}

const PERFORMED_SOURCES = new WeakMap<CompileData, WeakMap<Note, PerformedTrackNote>>();

export function collectPerformedTrackNotes(compileData: CompileData) {
  const notes = new WeakMap<Note, PerformedTrackNote>();
  PERFORMED_SOURCES.set(compileData, notes);
  return notes;
}

export function recordPerformedTrackNotes(
  compileData: CompileData,
  trackId: string,
  notes: Iterable<Note>,
  placement?: object,
): void {
  const sources = PERFORMED_SOURCES.get(compileData);
  if (!sources) return;
  for (const note of notes) {
    if (!sources.has(note)) sources.set(note, { trackId, placement });
  }
}

const SOURCE_KEYS = new WeakMap<CompileData, ReadonlyMap<PianoRoll, RuntimePianoRollSource>>();
const SHARED_SOURCES = new WeakMap<
  CompileData,
  {
    scope: SharedScoreScope;
    budget: RuntimePianoRollSource['budget'];
    instruments: Map<string, string>;
    reuseOnly: boolean;
  }
>();
const CLIP_SCORE_BUDGETS = new WeakMap<CompileData, RuntimePianoRollSource['budget']>();
const EVENTS = new WeakMap<
  Note,
  {
    key: string;
    budget: RuntimePianoRollSource['budget'];
    owner?: SharedScoreOwner;
    repeatPath: readonly number[];
  }
>();

function recordEvent(
  note: Note,
  key: string,
  budget: RuntimePianoRollSource['budget'],
  owner?: SharedScoreOwner,
  repeatPath: readonly number[] = [],
): void {
  if (note.getPCount() > budget.remainingFields) {
    throw new Error('Runtime Score numeric fields exceed the 4 MiB revision capacity.');
  }
  budget.remainingFields -= note.getPCount();
  EVENTS.set(note, { key, budget, owner, repeatPath });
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

export function setSharedScoreSources(
  compileData: CompileData,
  scope: SharedScoreScope,
  budget: RuntimePianoRollSource['budget'],
  instruments: Map<string, string>,
  reuseOnly: boolean,
): void {
  SHARED_SOURCES.set(compileData, { scope, budget, instruments, reuseOnly });
}

export function enterSharedScoreInstance(compileData: CompileData, instance: object): () => void {
  const state = SHARED_SOURCES.get(compileData);
  const parent = state?.scope;
  const scope = parent?.instances.get(instance);
  if (!state || !parent || !scope) return () => {};
  state.scope = scope;
  return () => {
    state.scope = parent;
  };
}

/** Retain raw bodies before ID and mixer substitutions. Each compile clones the instruments. */
export function generateJavaScriptInstrument(
  compileData: CompileData,
  instrument: JavaScriptInstrument,
  arrangementId: string,
): string {
  const shared = SHARED_SOURCES.get(compileData);
  if (!shared) return instrument.generateInstrument(compileData);

  const trackId = compileData.getInstrSourceId(instrument);
  const key = trackId === undefined ? `arrangement:${arrangementId}` : `track:${trackId}`;
  const body = shared.instruments.get(key);
  if (body !== undefined) return body;
  if (shared.reuseOnly)
    throw new Error('The installed Score has no generation for this JavaScript instrument.');
  const generated = instrument.generateInstrument(compileData);
  shared.instruments.set(key, generated);
  return generated;
}

/**
 * Generate each placement once per shared preparation, even if optional Orchestra
 * capacity requires a second pass. Never let processing, repeats or Track retargeting
 * mutate the retained notes. The ordinary renderer has no shared capacity limits.
 */
export function generatePlacementNotes(
  compileData: CompileData,
  placement: object,
  generate: (reserve?: (fieldCount: number, noteCount?: number) => void) => NoteList,
): NoteList {
  const shared = SHARED_SOURCES.get(compileData);
  const source = shared?.scope.sources.get(placement);
  if (!shared || !source) return generate();

  try {
    source.generated ??= generate(reservePlacementFields(shared, source));
  } catch (error) {
    throw generationError(source, error);
  }
  return clonePlacementNotes(compileData, placement, source.generated);
}

export async function generatePlacementNotesAsync(
  compileData: CompileData,
  placement: object,
  generate: () => Promise<NoteList>,
): Promise<NoteList> {
  const shared = SHARED_SOURCES.get(compileData);
  const source = shared?.scope.sources.get(placement);
  if (!shared || !source) return generate();
  if (!source.generated) {
    const reserve = reservePlacementFields(shared, source);
    try {
      const generated = await generate();
      for (const note of generated) reserve(note.getPCount());
      source.generated = generated;
    } catch (error) {
      throw generationError(source, error);
    }
  }
  return clonePlacementNotes(compileData, placement, source.generated);
}

function generationError(source: SharedScoreSource, error: unknown) {
  if (!source.machineName) return error;
  const prefix = `Machine "${source.machineName}"`;
  const message = error instanceof Error ? error.message : String(error);
  return message.startsWith(prefix) ? error : new Error(`${prefix}: ${message}`, { cause: error });
}

function reservePlacementFields(
  state: NonNullable<ReturnType<typeof SHARED_SOURCES.get>>,
  source: SharedScoreSource,
) {
  if (!source.generated && state.reuseOnly)
    throw new Error('The installed Score has no generation for this placement.');
  let events = MAX_RUNTIME_SCORE_EVENTS;
  let fields = state.budget.remainingFields;
  return (fieldCount: number, noteCount = 1): void => {
    events -= noteCount;
    fields -= fieldCount;
    if (events < 0) throw new Error('Generated notes exceed the available event capacity.');
    if (fields < 0) throw new Error('Generated notes exceed the available numeric field capacity.');
  };
}

function clonePlacementNotes(
  compileData: CompileData,
  placement: object,
  generated: NoteList,
): NoteList {
  const notes = generated.deepCopy();
  const remapped = new Map<number, number>();
  for (const note of notes) {
    const occurrence = note.getSoundOccurrence();
    if (!occurrence) continue;
    let instrumentNumber = remapped.get(occurrence.instrumentNumber);
    if (instrumentNumber === undefined) {
      instrumentNumber = compileData.reserveInstrumentNumber();
      remapped.set(occurrence.instrumentNumber, instrumentNumber);
    }
    note.setSoundOccurrence(undefined);
    note.setPField(replaceTrackInstrumentP1(note.getPField(1), instrumentNumber)!, 1);
    note.setSoundOccurrence({ ...occurrence, instrumentNumber });
  }
  recordRuntimeClipScoreNotes(compileData, placement, notes);
  return notes;
}

export function recordSharedAutomation(
  compileData: CompileData,
  channel: string,
  notes: NoteList,
): void {
  const shared = SHARED_SOURCES.get(compileData);
  if (!shared) return;
  let order = 0;
  for (const note of notes)
    recordEvent(note, JSON.stringify(['automation', channel, order++]), shared.budget, {
      trackId: null,
      reader: false,
      automation: true,
    });
}

export function recordSharedScoreReader(compileData: CompileData, clip: object, note: Note): void {
  const shared = SHARED_SOURCES.get(compileData);
  const source = shared?.scope.sources.get(clip);
  if (shared && source) recordEvent(note, source.placementKey, shared.budget, source.owner);
}

export function isExcludedSharedScoreReader(compileData: CompileData, clip: object): boolean {
  const shared = SHARED_SOURCES.get(compileData);
  return shared !== undefined && !shared.scope.sources.has(clip);
}

export function recordRuntimeClipScoreNotes(
  compileData: CompileData,
  placement: object,
  notes: NoteList,
): void {
  const shared = SHARED_SOURCES.get(compileData);
  const source = shared?.scope.sources.get(placement);
  if (shared && source) {
    let index = 0;
    for (const note of notes) {
      recordEvent(
        note,
        JSON.stringify([source.placementKey, index++]),
        shared.budget,
        source.owner,
      );
    }
    return;
  }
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
  return (
    SHARED_SOURCES.get(compileData)?.scope.sources.get(roll)?.piano ??
    SOURCE_KEYS.get(compileData)?.get(roll)
  );
}

export function getRuntimeScoreEventKey(note: Note): string | undefined {
  return EVENTS.get(note)?.key;
}

export function getSharedScoreEventOwner(note: Note): SharedScoreOwner | undefined {
  return EVENTS.get(note)?.owner;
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
  recordEvent(
    generated,
    JSON.stringify([source.placementKey, noteKey]),
    source.budget,
    source.owner,
  );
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
  if (original) {
    recordEvent(event, `${original.key}/repeat:${repetition}`, original.budget, original.owner, [
      ...original.repeatPath,
      repetition,
    ]);
  }
}

export function restoreRuntimeScoreEvent(source: Note, restored: Note, copyIndex: number): void {
  const event = EVENTS.get(source);
  if (!event) return;
  if (copyIndex === 0) event.budget.remainingFields += source.getPCount();
  recordEvent(
    restored,
    copyIndex === 0 ? event.key : `${event.key}/copy:${copyIndex}`,
    event.budget,
    event.owner,
    event.repeatPath,
  );
  const target = ORIGINAL_TRACK_TARGETS.get(source);
  const restoredP1 = restored.getPField(1);
  if (target && restoredP1 !== undefined) {
    ORIGINAL_TRACK_TARGETS.set(
      restored,
      restoredP1 === source.getPField(1) ? target : { originalP1: restoredP1, assignable: false },
    );
  }
}

export function getSharedMachineOccurrenceId(note: Note): string | undefined {
  const event = EVENTS.get(note);
  if (!event || !event.owner?.machineId) return undefined;
  return note.getSoundOccurrence()?.groupId
    ? JSON.stringify([event.owner.placementKey, event.repeatPath])
    : event.key;
}
