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
import type { PianoRollAuditionRequest, ProjectInputOutcome } from '../shared/project-performance';
import type { ProjectPerformance } from './project-performance';

/** Resolve the sounding placement separately from a potentially shared library definition. */
export function resolveRollNote(
  data: BlueData,
  request: PianoRollAuditionRequest,
  targets: readonly CompiledMidiInstrumentTarget[],
): PreparedLiveNote {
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
  const installed =
    track && targets.find((t) => t.kind === 'track' && t.trackId === track.getUniqueId());
  if (track?.getInstrument() && !installed)
    throw new Error('The Track instrument is unavailable in Project Audio.');
  // The raw pitch uses the embedded scale. External tuning processors belong
  // to the whole-list pass and must not run during a single-note audition.
  const note = roll.prepareAudition(octave, scaleDegree, noteIndex, installed?.runtimeInstrumentId);
  const instrument = note.instrument;
  const id = typeof instrument === 'number' ? Math.trunc(instrument) : instrument;
  if (
    !targets.some(
      (t) => t.runtimeInstrumentId === id && (installed ? t === installed : t.kind === 'orchestra'),
    )
  )
    throw new Error(`Piano Roll instrument ${instrument} is unavailable in Project Audio.`);
  return note;
}

interface Press {
  sequence: number;
  token?: bigint;
  epoch: string;
}
const silent = { ok: true };
/** One table per installed graph. Replacing the record invalidates queued begins immediately. */
export class PianoRollAuditions {
  private readonly presses = new Map<bigint, Map<string, Press>>();
  constructor(private readonly input: ProjectPerformance) {}
  disconnect(owner: bigint) {
    this.presses.delete(owner);
  }
  clear() {
    this.presses.clear();
  }
  async handle(
    owner: bigint,
    request: PianoRollAuditionRequest,
    current: () => boolean,
    prepare: () => PreparedLiveNote | Promise<PreparedLiveNote>,
  ): Promise<ProjectInputOutcome> {
    const { gestureId, sequence, type, inputEpoch } = request;
    // Validate before replacing a press or releasing its token. End is valid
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
      return previous?.token === undefined ? silent : this.input.release(owner, previous.token);
    }
    const press: Press = { sequence, epoch: inputEpoch };
    table.set(gestureId, press);
    this.presses.set(owner, table);
    const latest = () => this.presses.get(owner)?.get(gestureId) === press;
    const valid = () =>
      latest() && current() && String(this.input.cancellationEpoch) === inputEpoch;
    const done = this.input.retainInput();
    try {
      if (previous?.token !== undefined) {
        const released = await this.input.release(owner, previous.token);
        if (!released.ok) {
          if (latest()) retire();
          return released;
        }
      }
      if (!done || !valid()) {
        if (latest()) retire();
        return silent;
      }
      const note = await prepare();
      if (!valid()) {
        if (latest()) retire();
        return silent;
      }
      press.token = this.input.allocateToken();
      const outcome = await this.input.submit([note], owner, valid, press.token);
      if (!latest()) return silent;
      if (!outcome.ok) retire();
      return outcome;
    } catch (error) {
      if (!latest()) return silent;
      retire();
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    } finally {
      done?.();
    }
  }
}
