import { mapMidiTrigger, type BlueData } from '@blue/data';
import type {
  BlueLiveNoteTriggerRequest,
  BlueLiveNoteTriggerResult,
} from '../shared/project-editor';
import type { ProjectPerformance } from './project-performance';

/** Release the exact press after focus, instrument definition, or channel changes. */
export class LiveNoteAdapter {
  private held = new Map<string, bigint>();
  constructor(private readonly input: ProjectPerformance) {}
  clear() {
    this.held.clear();
  }
  clearOwner(owner: bigint) {
    for (const key of this.held.keys()) {
      if (key.startsWith(`${owner}:`)) this.held.delete(key);
    }
  }
  async trigger(
    data: BlueData,
    owner: bigint,
    request: BlueLiveNoteTriggerRequest,
    current: () => boolean,
  ): Promise<BlueLiveNoteTriggerResult> {
    if (
      !this.input.isRunning() ||
      (request.liveSessionId !== undefined &&
        request.liveSessionId !== this.input.getStatus().sessionId)
    )
      return { ok: false, message: 'Project audio changed.' };
    if (request.inputEpoch !== this.input.cancellationEpoch.toString())
      return { ok: false, message: 'Project Audio input changed.' };
    const key = `${owner}:${request.pressId}`;
    const previous = this.held.get(key);
    if (request.type === 'noteOff') {
      if (previous === undefined) return { ok: true };
      this.held.delete(key);
      return this.input.release(owner, previous);
    }
    if (previous !== undefined) return { ok: true };
    const target = request.target;
    const id =
      target?.kind === 'orchestra'
        ? target.assignmentId
        : data.getArrangement().getArrangement()[request.channel]?.arrangementId;
    const compiled = this.input.targets.find((t) =>
      target?.kind === 'track'
        ? t.kind === 'track' && t.trackId === target.trackId
        : t.kind === 'orchestra' && t.assignmentId === id,
    );
    if (!compiled) return { ok: false, message: 'Unresolved MIDI target' };
    const mapped = mapMidiTrigger(data.getMidiInputProcessor(), request);
    const instrument = compiled.runtimeInstrumentId;
    const token = this.input.allocateToken();
    this.held.set(key, token);
    const result = await this.input.submit(
      [
        {
          liveObjectId: 'keyboard',
          instrument:
            typeof instrument === 'number'
              ? instrument + mapped.originalMidiNote / 1000
              : instrument,
          startSeconds: 0,
          durationSeconds: -1,
          pfields: [Number(mapped.mappedPitchValue), Number(mapped.mappedAmplitudeValue)],
        },
      ],
      owner,
      () => current() && this.held.get(key) === token,
      token,
    );
    if (!result.ok && this.held.get(key) === token) this.held.delete(key);
    return result;
  }
}
