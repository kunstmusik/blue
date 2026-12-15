import {
  Instance,
  PianoRoll,
  ScoreTrack,
  TrackLayerGroup,
  type BlueData,
  type CompiledMidiInstrumentTarget,
  type PreparedLiveNote,
} from '@blue/data';
import {
  resolveEditorTarget,
  resolveTimelineTargetWithSelectionId,
} from '../shared/project-editor/snapshot-score-editor';
import {
  overlapsRollNote,
  type PianoRollAuditionRequest,
  type ProjectInputOutcome,
} from '../shared/project-performance';
import type { ProjectPerformance } from './project-performance';

const GENERATE_MIDI = 2;

/** Resolve the sounding placement separately from a potentially shared library definition. */
export function resolveRollNotes(
  data: BlueData,
  request: PianoRollAuditionRequest,
  targets: readonly CompiledMidiInstrumentTarget[],
): PreparedLiveNote[] {
  const { target, octave, scaleDegree, noteIndex } = request;
  const object = resolveEditorTarget(data, target)?.sObj;
  const roll = object instanceof Instance ? object.getSoundObject() : object;
  if (!(roll instanceof PianoRoll))
    throw new Error('The Piano Roll editor is no longer available.');
  const loc = target.sourceInstanceLocation ?? target.location;
  let track: ScoreTrack | undefined;
  if (target.clips) {
    const { trackId, groupId } = target.clips;
    const group = data
      .getScore()
      .find((g) => g instanceof TrackLayerGroup && g.getUniqueId() === groupId);
    if (group instanceof TrackLayerGroup) track = group.find((t) => t.getUniqueId() === trackId);
    if (!track) throw new Error('The Clip Track is no longer available.');
  } else if (loc) {
    const placement = resolveTimelineTargetWithSelectionId(data, loc, target.selectionId);
    const placed = placement?.sObj;
    if ((placed instanceof Instance ? placed.getSoundObject() : placed) !== roll)
      throw new Error('The Piano Roll placement changed.');
    if (placement?.layer instanceof ScoreTrack) track = placement.layer;
  }
  // Keep using the sounding Track through pending or refused authored edits.
  // After the applied catalog withdraws it, an empty Track uses the roll's target.
  const installed =
    track && targets.find((t) => t.kind === 'track' && t.trackId === track.getUniqueId());
  if (track?.getInstrument() && !installed)
    throw new Error('The Track instrument is unavailable in Project Audio.');
  const prepare = (index: number | undefined, oct: number, degree: number) => {
    const note = roll.prepareAudition(oct, degree, index, installed?.runtimeInstrumentId);
    const instrument = note.instrument;
    const id = typeof instrument === 'number' ? Math.trunc(instrument) : instrument;
    if (
      !targets.some(
        (t) =>
          t.runtimeInstrumentId === id && (installed ? t === installed : t.kind === 'orchestra'),
      )
    )
      throw new Error(`Piano Roll instrument ${instrument} is unavailable in Project Audio.`);
    return note;
  };

  const notes = [prepare(noteIndex, octave, scaleDegree)];
  if (!request.companionIndices?.length) return notes;

  // Only the grabbed pitch crosses IPC. Derive the same clamped movement
  // for the other notes from the roll before the edit is committed.
  const source = roll.getNotes();
  const grabbed = noteIndex === undefined ? undefined : source[noteIndex];
  if (!grabbed) throw new Error('The Piano Roll note changed.');
  const size =
    roll.getPchGenerationMethod() === GENERATE_MIDI ? 12 : roll.getScale().getNumScaleDegrees();
  const delta = (octave - grabbed.octave) * size + scaleDegree - grabbed.scaleDegree;
  for (const index of request.companionIndices) {
    const other = source[index];
    if (!other) throw new Error('The Piano Roll note changed.');
    if (!overlapsRollNote(grabbed, other))
      throw new Error('The selected Piano Roll notes no longer overlap.');
    const pitch = other.octave * size + other.scaleDegree + delta;
    const oct = Math.floor(pitch / size);
    notes.push(prepare(index, oct, pitch - oct * size));
  }
  return notes;
}

interface RollBatch {
  readonly owner: bigint;
  release?: Promise<ProjectInputOutcome>;
}
interface Press {
  sequence: number;
  batch?: RollBatch;
  epoch: string;
}
const silent = { ok: true };
function failure(error: unknown): ProjectInputOutcome {
  return { ok: false, message: error instanceof Error ? error.message : String(error) };
}

/**
 * One table per installed graph. A replacement invalidates older preparation
 * but retains the sounding batch until its release succeeds. End and disconnect
 * retire that exact batch even when they arrive during a replacement release.
 */
export class PianoRollAuditions {
  private readonly presses = new Map<bigint, Map<string, Press>>();
  constructor(
    private readonly input: Pick<
      ProjectPerformance,
      | 'allocateOwner'
      | 'retainInput'
      | 'submit'
      | 'release'
      | 'releaseRetiredBatch'
      | 'cancellationEpoch'
    >,
  ) {}
  disconnect(owner: bigint) {
    const table = this.presses.get(owner);
    this.presses.delete(owner);
    for (const press of table?.values() ?? []) {
      if (press.batch) void this.finishBatch(press.batch);
    }
  }
  clear() {
    this.presses.clear();
  }
  async handle(
    owner: bigint,
    request: PianoRollAuditionRequest,
    current: () => boolean,
    prepare: () => readonly PreparedLiveNote[] | Promise<readonly PreparedLiveNote[]>,
  ): Promise<ProjectInputOutcome> {
    const { gestureId, sequence, type, inputEpoch } = request;
    // Validate before replacing a press or releasing its batch. End is valid
    // across document edits, but never across a panic or owner replacement.
    if (String(this.input.cancellationEpoch) !== inputEpoch || (type !== 'end' && !current()))
      return silent;
    const table = this.presses.get(owner) ?? new Map<string, Press>();
    const previous = table.get(gestureId);
    if (
      (previous && (inputEpoch !== previous.epoch || sequence <= previous.sequence)) ||
      (!previous && type !== 'begin') ||
      (previous && type === 'begin')
    )
      return silent;
    const retire = () => {
      table.delete(gestureId);
      if (!table.size && this.presses.get(owner) === table) this.presses.delete(owner);
    };
    if (type === 'end') {
      retire();
      return previous?.batch ? this.finishBatch(previous.batch) : silent;
    }
    const press: Press = { sequence, epoch: inputEpoch, batch: previous?.batch };
    table.set(gestureId, press);
    this.presses.set(owner, table);
    const latest = () => this.presses.get(owner)?.get(gestureId) === press;
    const valid = () =>
      latest() && current() && String(this.input.cancellationEpoch) === inputEpoch;
    const done = this.input.retainInput();
    try {
      if (press.batch) {
        const released = await this.releaseBatch(press.batch);
        if (!released.ok) return latest() ? released : silent;
        press.batch = undefined;
      }
      if (!done || !valid()) {
        if (latest()) retire();
        return silent;
      }
      const notes = await prepare();
      if (!valid()) {
        if (latest()) retire();
        return silent;
      }
      // One release command ends this entire chord at the same block. The
      // sender can still own MIDI notes and simultaneous gestures in other rolls.
      const batchOwner = this.input.allocateOwner();
      press.batch = { owner: batchOwner };
      const outcome = await this.input.submit(notes, batchOwner, valid);
      if (!latest()) return silent;
      if (!outcome.ok) retire();
      return outcome;
    } catch (error) {
      if (!latest()) return silent;
      retire();
      return failure(error);
    } finally {
      done?.();
    }
  }

  private releaseBatch(batch: RollBatch): Promise<ProjectInputOutcome> {
    if (!batch.release) {
      batch.release = this.input
        .release(batch.owner)
        .catch(failure)
        .then((released) => {
          if (!released.ok) batch.release = undefined;
          return released;
        });
    }
    return batch.release;
  }

  private finishBatch(batch: RollBatch): Promise<ProjectInputOutcome> {
    return batch.release
      ? batch.release.then((result) =>
          result.ok ? result : this.input.releaseRetiredBatch(batch.owner),
        )
      : this.input.releaseRetiredBatch(batch.owner);
  }
}
