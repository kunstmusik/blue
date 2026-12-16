import {
  isValidMidiChannel,
  isValidMidiNote,
  isValidMidiVelocity,
  type MidiNoteEvent,
  type MidiNoteRouteResult,
} from '../../shared/midi-input';
import type { BlueLiveNoteTarget, BlueLiveNoteTriggerRequest } from '../../shared/project-editor';

interface HeldPress {
  sourceId: string;
  request?: BlueLiveNoteTriggerRequest;
}

export type BlueLiveTriggerFn = (
  request: BlueLiveNoteTriggerRequest,
) => Promise<{ ok: boolean; message?: string }>;

export type MidiTargetResolver = (channel: number) => {
  target: BlueLiveNoteTarget;
  liveSessionId: number;
  inputEpoch?: string;
} | null;

export interface MidiNoteRouterDeps {
  trigger: BlueLiveTriggerFn;
  isLiveActive: () => boolean;
  resolveTarget?: MidiTargetResolver;
}

let nextPressId = 1;

/**
 * Own each physical press until release. Overlapping hardware presses on the
 * same source/channel/note release in arrival order because MIDI 1.0 has no
 * per-press ID. Asynchronous admission never blocks a later release.
 */
export class MidiNoteRouter {
  private byKey = new Map<string, HeldPress[]>();

  constructor(private readonly deps: MidiNoteRouterDeps) {}

  async routeNote(event: MidiNoteEvent): Promise<MidiNoteRouteResult> {
    if (!isValidMidiChannel(event.channel))
      return { accepted: false, message: 'Invalid MIDI channel' };
    if (!isValidMidiNote(event.midiNote)) return { accepted: false, message: 'Invalid MIDI note' };
    if (!isValidMidiVelocity(event.velocity))
      return { accepted: false, message: 'Invalid MIDI velocity' };

    // Virtual keys resolve octave/channel on attack. Their panel reports the
    // original key on release, and a routing-mode change never changes its ID.
    const key = JSON.stringify([
      event.sourceId,
      event.sourceKind === 'hardware' ? event.channel : null,
      event.midiNote,
    ]);
    const pending = this.byKey.get(key);
    if (event.type === 'noteOff' || (event.velocity === 0 && event.sourceKind === 'hardware')) {
      const press = pending?.[0];
      if (!press) return { accepted: true };
      this.remove(key, press);
      return this.release(press, event.velocity, event.timestamp);
    }

    if (!this.deps.isLiveActive())
      return { accepted: false, message: 'Project Audio is unavailable' };
    if (pending?.length && event.sourceKind !== 'hardware') return { accepted: true };
    const resolved = this.deps.resolveTarget
      ? this.deps.resolveTarget(event.channel)
      : { target: { kind: 'channel' as const, channel: event.channel }, liveSessionId: 0 };
    if (!resolved) {
      if (event.sourceKind === 'hardware') this.record(key, { sourceId: event.sourceId });
      return { accepted: false, message: 'No resolved MIDI target' };
    }

    const request: BlueLiveNoteTriggerRequest = {
      type: 'noteOn',
      midiNote: event.midiNote,
      velocity: event.velocity,
      channel: event.channel,
      source: event.sourceKind,
      sourceId: event.sourceId,
      deviceId: event.deviceId ?? undefined,
      timestamp: event.timestamp,
      pressId: nextPressId++,
      target: resolved.target,
      liveSessionId: resolved.liveSessionId,
      inputEpoch: resolved.inputEpoch ?? '1',
    };
    const press: HeldPress = { sourceId: event.sourceId, request };
    this.record(key, press);

    const result = await this.send(request);
    if (!result.accepted) {
      if (event.sourceKind === 'hardware') {
        // The device will still send a release for this physical press. Consume
        // it without releasing the next overlapping accepted note.
        press.request = undefined;
      } else {
        this.remove(key, press);
      }
    }
    return result;
  }

  private record(key: string, press: HeldPress) {
    const pending = this.byKey.get(key);
    if (pending) pending.push(press);
    else this.byKey.set(key, [press]);
  }

  private remove(key: string, press: HeldPress) {
    const held = this.byKey.get(key);
    if (!held) return;
    const index = held.indexOf(press);
    if (index === -1) return;
    held.splice(index, 1);
    if (!held.length) this.byKey.delete(key);
  }

  private async send(request: BlueLiveNoteTriggerRequest): Promise<MidiNoteRouteResult> {
    try {
      const result = await this.deps.trigger(request);
      return result.ok ? { accepted: true } : { accepted: false, message: result.message };
    } catch (error) {
      return { accepted: false, message: String(error) };
    }
  }

  private release(press: HeldPress, velocity = 0, timestamp?: number) {
    return press.request
      ? this.send({ ...press.request, type: 'noteOff', velocity, timestamp })
      : Promise.resolve({ accepted: true });
  }

  async releaseSource(sourceId: string): Promise<void> {
    const releases: Promise<MidiNoteRouteResult>[] = [];
    for (const [key, presses] of this.byKey) {
      if (presses[0]?.sourceId !== sourceId) continue;
      this.byKey.delete(key);
      for (const press of presses) releases.push(this.release(press));
    }
    await Promise.all(releases);
  }

  async releaseAll(): Promise<void> {
    const presses = [...this.byKey.values()].flat();
    this.byKey.clear();
    await Promise.all(presses.map((press) => this.release(press)));
  }

  get heldCount(): number {
    let count = 0;
    for (const presses of this.byKey.values())
      for (const press of presses) if (press.request) count++;
    return count;
  }
}
