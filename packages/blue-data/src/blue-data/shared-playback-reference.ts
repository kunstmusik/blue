import type { BlueData } from '../blue-data';
import type { Parameter } from '../automation/parameter';
import { appendParameterScoreJava } from '../automation/csd-parameter-automation';
import { cloneTrackItem } from '../clips/clip-copy';
import type { SceneCell } from '../clips/clips';
import type { Mixer } from '../mixer/mixer';
import { AudioClip } from '../score/audio/audio-clip';
import { getAudioClipPlaybackDurationBeats } from '../score/audio/audio-clip-timing';
import type { AudioLayoutManifest } from '../score/audio/audio-layout';
import {
  collectPerformedTrackNotes,
  getOriginalTrackTarget,
} from '../score/runtime-score-provenance';
import { isStartupFunctionTable } from '../score/startup-function-table';
import { readRuntimeScoreTempo } from '../score/runtime-score';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { Note } from '../sound-objects/note';
import { createConstantPlaybackContext } from '../time/time-context';
import { TimePosition } from '../time/time-position';
import { readAudioClipScoreTempo } from '../utilities/csd-render';
import { buildPerformedDiskCSD } from './csd-policy';
import { PerformedMixerProgram, type PerformedMixerAction } from './csd-performed-mixer';
import {
  addPerformedOrchestraDefinitions,
  buildPerformedOrchestra,
  preparePerformedOrchestraTargets,
  type PerformedOrchestraAction,
  type PerformedOrchestraReservation,
} from './csd-performed-orchestra';
import { buildParameterInits, getRenderWindow } from './csd-parameter-score';

export interface PerformedScoreAction {
  /** Applied sample frame in the stock-reference timeline. */
  readonly frame: number;
  /** Musical crossing, before the engine rounds it to a control block. */
  readonly beat?: number;
  readonly changes: readonly {
    readonly trackId: string;
    readonly source:
      | { readonly kind: 'score'; readonly entryBeat?: number }
      | { readonly kind: 'stopped' }
      | {
          readonly kind: 'clip';
          readonly sceneId: string;
          readonly clipId: string;
          readonly entryBeat?: number;
        };
  }[];
}

/** Applied high-level controls. Frames precede any optional warm input. */
export type PerformedTimelineAction = {
  readonly frame: number;
  readonly order: number;
} & (
  | (PerformedScoreAction & { readonly kind: 'source' })
  | {
      readonly kind: 'join-score' | 'seek' | 'wrap';
      readonly beat: number;
      /** The independently mapped musical crossing before control-block rounding. */
      readonly nominalFrame?: number;
    }
  | { readonly kind: 'stop' }
  | { readonly kind: 'revision'; readonly revision: bigint }
  | (PerformedMixerAction & { readonly kind: 'mixer' })
  | PerformedOrchestraAction
);

/** A monotonic performed run with authored project positions and accepted snapshots. */
export interface PerformedScoreTimeline {
  readonly initialBeat: number;
  readonly scoreParticipating: boolean;
  /** Standalone Clips schedules immediate Csound events and uses its own running beat grid. */
  readonly clipTiming?: 'standalone';
  /** Exclusive musical end before the configured mixer tail. */
  readonly endFrame: number;
  readonly actions: readonly PerformedTimelineAction[];
  readonly revisions?: ReadonlyMap<bigint, BlueData>;
  /** Logical source sites declared at startup, without private engine addresses. */
  readonly orchestraReservations?: readonly PerformedOrchestraReservation[];
}

interface ReferenceNote {
  note: Note;
  trackId: string | null;
  target: number;
  startBeat: number;
  duration: number;
  onFrame: number;
  releaseFrame?: number;
  ordinal?: number;
  restoreTiming?: boolean;
  standaloneTiming?: { start: number; duration: number; endFrame: number };
}

function alignStockBeat(
  beat: number,
  frame: number,
  framesPerBeat: number,
  quantum: number,
): number {
  const center = frame / framesPerBeat;
  const distance = Math.abs(Math.abs(beat - center) - quantum / (2 * framesPerBeat));
  // The score reader and tempo warper can straddle an exact half block in
  // different stock builds. Move toward the intended block by more than the
  // decimal duration formatter's precision. The taper preserves nearby order.
  const margin = Math.max(1e-9, Math.abs(beat) * Number.EPSILON * 64);
  return distance < 2 * margin ? beat + Math.sign(center - beat) * (margin - distance / 2) : beat;
}

function replaceStockReaderPhase(body: string, from: string, to: string): string {
  const index = body.indexOf(from);
  if (index === -1 || index !== body.lastIndexOf(from)) {
    throw new Error(`Unexpected stock reader phase template. Expected one occurrence of ${from}.`);
  }
  return body.replace(from, to);
}

/** Evaluate the original-media reader from the first frame of its authored pass. */
function preserveProcessedPassPhase(csd: string): string {
  const readerHeaders = csd.match(/^[ \t]*opcode[ \t]+BlueAudioClip(?:Repitch)?Read\b/gm);
  let readersRewritten = 0;
  const withPhase = csd.replace(
    /^([ \t]*opcode[ \t]+(BlueAudioClip(?:Repitch)?Read)\b[^\n]*\n)([\s\S]*?)(^[ \t]*endop\b)/gm,
    (_match, label: string, name: string, body: string, end: string) => {
      readersRewritten++;
      // Disk can reconstruct the phase from every earlier frame. The realtime
      // graph has the same full-pass history in its prepared reader.
      const clock = name === 'BlueAudioClipRepitchRead' ? 'kOutputFrame' : 'kAnalysisFrame';
      const phase = replaceStockReaderPhase(
        body,
        'kOutputFrame init 0',
        'kOutputFrame init round(iEntrySeconds * sr)',
      );
      return (
        label +
        replaceStockReaderPhase(phase, `iEntrySeconds + ${clock} / sr`, `${clock} / sr`) +
        end
      );
    },
  );
  if (readersRewritten !== (readerHeaders?.length ?? 0)) {
    throw new Error('Unexpected stock reader phase template. The reader definition is incomplete.');
  }

  const condition = (line: string) => {
    const match = line.match(
      /^([ \t]*aBlueClipOut[LR]) = (.+) \* (?:aBlueClipFade|\(aBlueClipFade \* ([^\r\n)]+)\))(\r?\n)$/,
    );
    if (!match) throw new Error('Unexpected stock reader gain template.');
    const [, output, input, gain, newline] = match;
    if (gain === undefined) return line;
    // Match the rounding of source conditioning before the authored fade.
    const signal = input!;
    const raw = signal.endsWith(' / sqrt(2)') ? signal.slice(0, -10) : signal;
    const conditioned = raw === signal ? `(${raw} * ${gain})` : `((${raw} * ${gain}) / sqrt(2))`;
    return `${output} = ${conditioned} * aBlueClipFade${newline}`;
  };
  return withPhase.replace(
    /^([ \t]*aBlueClipFade,[ \t]*aBlueClipInverse[ \t]+blue_fade\b[^\r\n]*\r?\n)([^\r\n]*\r?\n)([ \t]*aBlueClipOutR\b[^\r\n]*\r?\n)?/gm,
    (_match, fade: string, left: string, right?: string) => {
      return fade + condition(left) + (right ? condition(right) : '');
    },
  );
}

function isolateStockStretchReaders(csd: string, notes: readonly ReferenceNote[]): string {
  const stretch = csd.match(/^opcode BlueAudioClipRead,[^\n]*\n[\s\S]*?^endop\b/m)?.[0];
  if (!stretch) return csd;
  const ordinals = new Map<number, number[]>();
  for (const note of notes) {
    const target = Math.trunc(note.target);
    const entries = ordinals.get(target) ?? [];
    entries.push(note.ordinal!);
    ordinals.set(target, entries);
  }
  const opcodes: string[] = [];
  const orchestra = csd.replace(
    /^([ \t]*instr[ \t]+(\d+)\b[^\n]*\n)([\s\S]*?)(^[ \t]*endin\b)/gm,
    (instrument, header: string, target: string, body: string, end: string) => {
      const entries = ordinals.get(Number(target));
      const calls = body.match(/\bBlueAudioClipRead\b/g);
      if (!entries?.length || !calls) return instrument;
      const read = body.match(/^[ \t]*aBlueClipLeft, aBlueClipRight BlueAudioClipRead [^\n]*$/m);
      if (calls.length !== 1 || !read) {
        throw new Error(`Unexpected stock reader activation template for instrument ${target}.`);
      }
      const counter = `giBlueReferenceReader${target}`;
      // An earlier stock mincer can retain analysis state across activations of
      // its compiled UDO. Give each performed reader its own compiled opcode.
      const branches = entries.map((ordinal, index) => {
        const opcode = `BlueReferenceStretch${target}_${ordinal}`;
        opcodes.push(stretch.replace('BlueAudioClipRead', opcode));
        const output = read[0].trimStart().replace('BlueAudioClipRead', opcode);
        return `${index ? 'elseif' : 'if'} iBlueReferenceReaderOrdinal == ${ordinal} then\n    ${output}`;
      });
      branches.push(`else\n    ${read[0].trimStart()}\nendif`);
      const select = `iBlueReferenceReaderOrdinal init ${counter}\n${counter} += 1\n`;
      return `${counter} init 0\n${header}${select}${body.replace(read[0], branches.join('\n'))}${end}`;
    },
  );
  return orchestra.replace(stretch, () => [stretch, ...opcodes].join('\n\n'));
}

function insertStockReleases(
  csd: string,
  notes: readonly ReferenceNote[],
  quantum: number,
  warmupFrames: number,
  secondsPerBeat: number,
): string {
  const schedules = new Map<number, ReferenceNote[]>();
  for (const note of notes) {
    if (note.releaseFrame === undefined && !warmupFrames && !note.restoreTiming) continue;
    const target = Math.trunc(note.target);
    const events = schedules.get(target);
    if (events) events.push(note);
    else schedules.set(target, [note]);
  }
  if (!schedules.size) return csd;

  // Keep ordinary score rows and the instrument number. Each selected voice
  // obtains its own stock Csound reference at init and enters its own release.
  const orchestra = csd.replace(
    /^([ \t]*instr[ \t]+([^;\r\n]+)[^\n]*\n)([\s\S]*?)(^[ \t]*endin\b)/gm,
    (line, label, names: string, instrument: string, end: string) => {
      const targets = names
        .split(',')
        .map(Number)
        .filter((number) => schedules.has(number));
      if (!targets.length) return line;
      let counters = '';
      let body = 'iBlueReferenceRelease init 0\n';
      const restoreTiming =
        warmupFrames ||
        targets.some((target) => schedules.get(target)!.some((row) => row.restoreTiming));
      if (restoreTiming)
        body +=
          'iBlueReferenceClock = p2\niBlueReferenceEnd = p3\niBlueReferenceStart init p2\niBlueReferenceDuration init p3\n';
      for (const target of targets) {
        const counter = `giBlueReferenceCount${target}`;
        counters += `${counter} init 0\n`;
        body += `if int(p1) == ${target} then\n`;
        for (const row of schedules.get(target)!) {
          body += `if ${counter} == ${row.ordinal} then\n`;
          if (row.releaseFrame !== undefined) {
            body += `iBlueReferenceRelease = ${(row.releaseFrame + warmupFrames) / quantum + 1}\n`;
          }
          if (warmupFrames || row.restoreTiming) {
            const nominalStart = row.startBeat * secondsPerBeat;
            const nominalEnd = (row.startBeat + row.duration) * secondsPerBeat;
            const start = row.standaloneTiming?.start ?? nominalStart;
            const duration = row.standaloneTiming?.duration ?? nominalEnd - nominalStart;
            body += `iBlueReferenceStart = ${start}\niBlueReferenceDuration = ${duration}\n`;
          }
          body += 'endif\n';
        }
        body += `${counter} = ${counter} + 1\nendif\n`;
        schedules.delete(target);
      }
      body += 'blueReferenceSelf:Instr = getinstance()\n';
      body += 'kBlueReferenceBlock timek\n';
      body += 'kBlueReferenceRelease = (kBlueReferenceBlock == iBlueReferenceRelease ? 1 : 0)\n';
      body += 'turnoff(blueReferenceSelf, kBlueReferenceRelease)\n';
      if (restoreTiming) body += 'p2 = iBlueReferenceStart\np3 = iBlueReferenceDuration\n';
      return (
        counters +
        label +
        body +
        instrument +
        (restoreTiming ? 'p2 = iBlueReferenceClock\np3 = iBlueReferenceEnd\n' : '') +
        end
      );
    },
  );
  if (schedules.size)
    throw new Error('A released event does not have an ordinary stock orchestra target.');
  return orchestra;
}

function applyReferenceTempo(snapshot: BlueData, bpm: number): void {
  const score = snapshot.getScore();
  score.setTimeContext(createConstantPlaybackContext(score.getTimeContext(), bpm));
  // The project map supplies tempo. Preserve the original table definitions and order.
  const global = snapshot.getGlobalOrcSco();
  global.setGlobalSco(
    global
      .getGlobalSco()
      .split(/\r?\n/)
      .filter((line) => isStartupFunctionTable(line.split(';', 1)[0]!.trim()))
      .join('\n'),
  );
}

/** Builds the stock performed Score from authored notes and applied source controls. */
export function buildSharedPlaybackReference(
  data: BlueData,
  actions: readonly PerformedScoreAction[] | PerformedScoreTimeline,
  layoutManifest?: AudioLayoutManifest | null,
  warmupFrames = 0,
  priorInput: readonly (readonly number[])[] = [],
): { csdText: string; notes: readonly Omit<ReferenceNote, 'note' | 'restoreTiming'>[] } {
  if ('actions' in actions) {
    return buildTimelineReference(data, actions, layoutManifest, warmupFrames, priorInput);
  }
  if (!actions.length && !warmupFrames && !priorInput.length) {
    const global = data.getGlobalOrcSco().getGlobalSco().trim();
    const clock = /^t[ \t]+[+\d.eE \t-]+$/.test(global)
      ? readAudioClipScoreTempo(global)?.clock
      : undefined;
    if (
      clock &&
      !data.getScore().getTimeContext().getTempoMap().isEnabled() &&
      clock.getTempoPoints().every(({ tempo }) => tempo === clock.getTempo())
    ) {
      const snapshot = data.deepCopy('history');
      applyReferenceTempo(snapshot, clock.getTempo());
      return { csdText: snapshot.toDiskCSD(undefined, layoutManifest), notes: [] };
    }
    return { csdText: data.toDiskCSD(undefined, layoutManifest), notes: [] };
  }

  const snapshot = data.deepCopy('history');
  const tempo = readRuntimeScoreTempo(snapshot);
  const bpm = tempo[0]!.bpm;
  if (tempo.some((point) => point.bpm !== bpm))
    throw new Error('The reference requires constant tempo.');
  applyReferenceTempo(snapshot, bpm);
  const properties = snapshot.getProjectProperties();
  const quantum = Number(properties.diskKsmps);
  const sampleRate = Number(properties.diskSampleRate);
  if (
    !Number.isSafeInteger(quantum) ||
    quantum <= 0 ||
    !Number.isSafeInteger(sampleRate) ||
    sampleRate <= 0
  ) {
    throw new Error('The reference requires a valid Disk synthesis profile.');
  }
  const secondsPerBeat = 60 / bpm;
  const framesPerBeat = sampleRate * secondsPerBeat;
  if (!Number.isSafeInteger(warmupFrames) || warmupFrames < 0 || warmupFrames % quantum !== 0) {
    throw new Error('Warm reference input must begin on an exact native control block.');
  }
  const toFrame = (beat: number) =>
    Math.round((beat * secondsPerBeat * sampleRate) / quantum) * quantum;
  const warmupBeats = warmupFrames / framesPerBeat;
  const warmupSeconds = warmupFrames / sampleRate;
  const ordinals = new Map<number, number>();
  const priorRows = priorInput.map((fields) => {
    const [target, onset, duration, ...payload] = fields;
    if (
      fields.length < 3 ||
      fields.some((field) => !Number.isFinite(field)) ||
      target! < 1 ||
      onset! < 0 ||
      duration! <= 0 ||
      onset! + duration! > warmupSeconds
    )
      throw new Error('Prior input must be a finite note wholly within the warm interval.');
    const instrument = Math.trunc(target!);
    ordinals.set(instrument, (ordinals.get(instrument) ?? 0) + 1);
    return `i${target} \t${onset! / secondsPerBeat}\t${duration! / secondsPerBeat}\t${payload.join('\t')}`;
  });
  const { startTime } = getRenderWindow(snapshot, 'disk');
  const score = snapshot.getScore();
  const context = score.getTimeContext();
  const tracks = new Map(
    Array.from(score).flatMap((group) =>
      group instanceof TrackLayerGroup
        ? group.map((track) => [track.getUniqueId(), track] as const)
        : [],
    ),
  );
  type Source = PerformedScoreAction['changes'][number]['source'];
  interface Transition {
    frame: number;
    beat?: number;
    source: Source;
  }
  const transitions = new Map<string, Transition[]>();
  let previousFrame = -1;
  for (const action of actions) {
    if (
      !Number.isSafeInteger(action.frame) ||
      action.frame < 0 ||
      action.frame % quantum !== 0 ||
      action.frame < previousFrame ||
      (action.beat !== undefined && (!Number.isFinite(action.beat) || action.beat < 0))
    ) {
      throw new Error('Applied actions require ordered, exact control-block frames.');
    }
    previousFrame = action.frame;
    const seen = new Set<string>();
    for (const change of action.changes) {
      if (!tracks.has(change.trackId) || seen.has(change.trackId))
        throw new Error('Invalid applied Track change.');
      seen.add(change.trackId);
      let entries = transitions.get(change.trackId);
      if (!entries) transitions.set(change.trackId, (entries = []));
      entries.push({ frame: action.frame, beat: action.beat, source: change.source });
    }
  }

  const placements = new Map<object, Transition>();
  for (const [trackId, entries] of transitions) {
    const track = tracks.get(trackId)!;
    for (const [index, change] of entries.entries()) {
      if (change.source.kind !== 'clip') continue;
      const { sceneId, clipId, entryBeat = 0 } = change.source;
      const cell = snapshot
        .getClips()
        .getScene(sceneId)
        ?.cells.find(
          (cell): cell is Extract<SceneCell, { kind: 'clip' }> =>
            cell.kind === 'clip' && cell.id === clipId && cell.trackId === trackId,
        );
      if (!cell) throw new Error('The applied Clip is missing from the authored revision.');
      const duration =
        cell.item instanceof AudioClip
          ? getAudioClipPlaybackDurationBeats(cell.item, context, secondsPerBeat)
          : cell.item.getSubjectiveDuration().toBeats(context);
      if (
        !(duration > 0) ||
        !Number.isFinite(duration) ||
        !(entryBeat >= 0 && entryBeat < duration)
      ) {
        throw new Error('The applied Clip has an invalid entry or cycle.');
      }
      const exit = entries[index + 1]?.frame;
      if (cell.mode === 'loop' && exit === undefined)
        throw new Error('A repeating Clip requires a captured ending action.');
      const start = change.frame / framesPerBeat - entryBeat;
      for (
        let cycle = 0;
        cycle === 0 || (cell.mode === 'loop' && toFrame(start + cycle * duration) < exit!);
        cycle++
      ) {
        if (placements.size >= 8192)
          throw new Error('The performed reference exceeds the Clip placement limit.');
        const item = cloneTrackItem(cell.item, 'history');
        item.setStartTime(TimePosition.beats(startTime + start + cycle * duration));
        placements.set(item, change);
        track.push(item);
      }
    }
  }

  let origins: ReturnType<typeof collectPerformedTrackNotes>;
  const notes: ReferenceNote[] = [];
  const { csdText } = buildPerformedDiskCSD(
    snapshot,
    (compileData) => {
      origins = collectPerformedTrackNotes(compileData);
    },
    (generated) => {
      const suppressed = new Set<Note>();
      const reopenedReaders: Note[] = [];
      for (const note of generated) {
        const origin = origins.get(note);
        const trackId = origin?.trackId ?? null;
        const rows = trackId ? (transitions.get(trackId) ?? []) : [];
        const startBeat = note.getStartTime();
        const [, durationText] = note.toScoreText().slice(1).split('\t').slice(1, 3);
        const target = Number(note.getPField(1));
        const duration = Number(durationText);
        const onFrame = toFrame(startBeat);
        const nextIndex = rows.findIndex((row) => row.frame > onFrame);
        const current = rows[(nextIndex < 0 ? rows.length : nextIndex) - 1];
        const placement = origin?.placement && placements.get(origin.placement);
        const audio = origin?.placement instanceof AudioClip;
        if (audio && note.getPField(4)?.startsWith('"')) {
          // The ordinary legacy writer passes its offsets in beats. The
          // stock playback opcode consumes seconds, as it does for bounded readers.
          for (const field of [6, 7]) {
            note.setPField(String((Number(note.getPField(field)) * 60) / bpm), field);
          }
        }
        const end = startBeat + duration;
        const endFrame = toFrame(end);
        if (audio && !placement && nextIndex >= 0) {
          for (let i = nextIndex; i < rows.length; i++) {
            const row = rows[i]!;
            if (row.frame >= endFrame) break;
            if (row.source.kind !== 'score' || rows[i - 1]?.source.kind === 'score' || i === 0)
              continue;
            const onsetBeat = row.frame / framesPerBeat;
            const entryBeat = row.beat === undefined ? onsetBeat : row.beat - startTime;
            const remaining = end - entryBeat;
            if (!(remaining > 0)) continue;
            const reopened = Note.fromOther(note);
            const elapsedFrames = Math.round((entryBeat - startBeat) * framesPerBeat);
            const elapsedSeconds = elapsedFrames / sampleRate;
            reopened.setStartTime(onsetBeat);
            reopened.setSubjectiveDuration(remaining);
            reopened.setPField(String(Number(note.getPField(6)) + elapsedSeconds), 6);
            if (note.getPCount() === 14)
              reopened.setPField(String(Number(note.getPField(14)) + elapsedSeconds), 14);
            const release = rows[i + 1]?.frame;
            reopenedReaders.push(reopened);
            notes.push({
              note: reopened,
              trackId,
              target,
              startBeat: onsetBeat,
              duration: remaining,
              onFrame: row.frame,
              releaseFrame: release !== undefined && release < endFrame ? release : undefined,
            });
          }
        }
        if (
          (placement && current !== placement) ||
          (!placement && current && current.source.kind !== 'score')
        ) {
          suppressed.add(note);
          continue;
        }
        let releaseFrame: number | undefined;
        if (nextIndex >= 0 && rows[nextIndex]!.frame < endFrame) {
          releaseFrame = rows[nextIndex]!.frame;
          if (
            !Number.isFinite(target) ||
            target < 1 ||
            !Number.isFinite(duration) ||
            duration <= 0
          ) {
            throw new Error('Stock reference releases require finite numeric instrument events.');
          }
        }
        notes.push({ note, trackId, target, startBeat, duration, onFrame, releaseFrame });
      }
      generated.removeIf((note) => suppressed.has(note));
      for (const reader of reopenedReaders) generated.add(reader);
      for (const row of notes) {
        const start = row.startBeat + warmupBeats;
        const end = row.startBeat + row.duration + warmupBeats;
        const scheduledStart = alignStockBeat(
          start,
          row.onFrame + warmupFrames,
          framesPerBeat,
          quantum,
        );
        const scheduledEnd = alignStockBeat(
          end,
          toFrame(row.startBeat + row.duration) + warmupFrames,
          framesPerBeat,
          quantum,
        );
        if (start === scheduledStart && end === scheduledEnd) continue;
        // Standard Disk generation adds the warm interval after this callback.
        row.note.setStartTime(scheduledStart - warmupBeats);
        row.note.setSubjectiveDuration(scheduledEnd - scheduledStart);
        row.restoreTiming = true;
      }
    },
    layoutManifest,
    warmupBeats,
  );

  const sorted = notes
    .slice()
    .sort(
      (a, b) =>
        a.startBeat - b.startBeat ||
        Math.trunc(a.target) - Math.trunc(b.target) ||
        a.duration - b.duration,
    );
  for (const note of sorted) {
    const target = Math.trunc(note.target);
    const ordinal = ordinals.get(target) ?? 0;
    note.ordinal = ordinal;
    ordinals.set(target, ordinal + 1);
  }
  const withPriorInput = priorRows.length
    ? csdText.replace('<CsScore>', `<CsScore>\n${priorRows.join('\n')}\n`)
    : csdText;
  return {
    csdText: insertStockReleases(
      isolateStockStretchReaders(preserveProcessedPassPhase(withPriorInput), notes),
      notes,
      quantum,
      warmupFrames,
      secondsPerBeat,
    ),
    notes: notes.map(({ note: _note, restoreTiming: _restoreTiming, ...row }) => row),
  };
}

interface TimelineWindow {
  from: number;
  to: number;
  anchorFrame: number;
  anchorBeat: number;
  score: boolean;
  reanchor: boolean;
  project: BlueData;
  bindingFrame: number;
  sources: ReadonlyMap<string, PerformedScoreAction['changes'][number]['source']>;
  readerEntries: ReadonlyMap<string, number>;
}

interface TimelineClipSpan {
  trackId: string;
  from: number;
  to: number;
  source: Extract<PerformedScoreAction['changes'][number]['source'], { kind: 'clip' }>;
}

function authoredTracks(data: BlueData) {
  return new Map(
    Array.from(data.getScore()).flatMap((group) =>
      group instanceof TrackLayerGroup
        ? group.map((track) => [track.getUniqueId(), track] as const)
        : [],
    ),
  );
}

function planTimeline(data: BlueData, timeline: PerformedScoreTimeline, quantum: number) {
  const tracks = authoredTracks(data);
  const windows: TimelineWindow[] = [];
  const clips: TimelineClipSpan[] = [];
  const activeClips = new Map<string, TimelineClipSpan>();
  const sources = new Map<string, PerformedScoreAction['changes'][number]['source']>();
  const readerEntries = new Map<string, number>();
  let project = data;
  let bindingFrame = -1;
  let from = 0;
  let order = -1;
  let anchorFrame = 0;
  let anchorBeat = timeline.initialBeat;
  let score = timeline.scoreParticipating;
  let reanchor = true;
  const validFrame = (frame: number) =>
    Number.isSafeInteger(frame) && frame >= 0 && frame % quantum === 0;
  const validBeat = (beat: number) => Number.isFinite(beat) && beat >= 0;
  if (!validBeat(anchorBeat) || !validFrame(timeline.endFrame) || !timeline.endFrame) {
    throw new Error(
      'The performed timeline requires a valid opening beat and exclusive end block.',
    );
  }

  const closeWindow = (to: number) => {
    if (to === from) return;
    windows.push({
      from,
      to,
      anchorFrame,
      anchorBeat,
      score,
      reanchor,
      project,
      bindingFrame,
      sources: new Map(sources),
      readerEntries: new Map(readerEntries),
    });
    from = to;
    order = -1;
    reanchor = false;
    readerEntries.clear();
  };
  for (const action of timeline.actions) {
    if (
      !validFrame(action.frame) ||
      action.frame < from ||
      action.frame >= timeline.endFrame ||
      !Number.isSafeInteger(action.order) ||
      action.order < 0 ||
      (action.frame === from && action.order <= order)
    ) {
      throw new Error('Timeline actions require ordered exact frame and within-frame positions.');
    }
    closeWindow(action.frame);
    order = action.order;
    if (action.kind === 'revision') {
      const revision = timeline.revisions?.get(action.revision);
      if (!revision)
        throw new Error('The accepted authored revision is missing from the reference.');
      project = revision;
      bindingFrame = action.frame;
    } else if (action.kind === 'source') {
      if (action.beat !== undefined && !validBeat(action.beat)) {
        throw new Error('A performed source crossing requires a valid authored beat.');
      }
      const seen = new Set<string>();
      for (const { trackId, source } of action.changes) {
        if (!tracks.has(trackId) || seen.has(trackId)) {
          throw new Error('A performed source change must identify a distinct authored Track.');
        }
        seen.add(trackId);
        const previous = activeClips.get(trackId);
        if (previous) previous.to = from;
        activeClips.delete(trackId);
        sources.set(trackId, source);
        readerEntries.delete(trackId);
        if (source.kind === 'score') {
          const entry = source.entryBeat ?? action.beat;
          if (entry !== undefined) {
            if (!validBeat(entry)) throw new Error('Track entry requires a valid authored beat.');
            readerEntries.set(trackId, entry);
          }
        }
        if (source.kind === 'clip') {
          const span = { trackId, from, to: timeline.endFrame, source };
          activeClips.set(trackId, span);
          clips.push(span);
        }
      }
    } else if (action.kind === 'stop') {
      score = false;
      for (const clip of activeClips.values()) clip.to = from;
      activeClips.clear();
      sources.clear();
    } else if (action.kind !== 'mixer' && action.kind !== 'orchestra') {
      if (!validBeat(action.beat))
        throw new Error('Transport entry requires a valid authored beat.');
      if (action.kind === 'join-score') score = true;
      anchorFrame = action.nominalFrame ?? action.frame;
      if (!validBeat(anchorFrame) || Math.round(anchorFrame / quantum) * quantum !== action.frame) {
        throw new Error('The nominal Score crossing must round to its applied block.');
      }
      anchorBeat = action.beat;
      reanchor = true;
    }
  }
  closeWindow(timeline.endFrame);
  return { windows, clips };
}

type TimelineStockNote = {
  note: Note;
  trackId: string | null;
  reader: boolean;
  clip?: TimelineClipSpan;
};

function readStockAutomation(
  orchestra: string,
  parameters: readonly Parameter[],
): TimelineStockNote[] {
  const automated = new Map(
    parameters
      .filter((parameter) => parameter.isAutomationEnabled() && parameter.getPointCount() > 1)
      .map((parameter) => [parameter.getCompilationVarName(), parameter]),
  );
  const lanes: TimelineStockNote[] = [];
  for (const [, instrument, channel] of orchestra.matchAll(
    /^\s*instr\s+(\d+)\s*;Param:[^\n]*\n(?:if \(p4 == p5\) then\n)?(\w+) init p4$/gm,
  )) {
    const parameter = automated.get(channel);
    if (!parameter) throw new Error('The stock automation target has no authored parameter.');
    automated.delete(channel);
    const target = Number(instrument);
    const authored = appendParameterScoreJava({
      parameter,
      instrumentId: target,
      renderStart: 0,
      renderEnd: -1,
    });
    const rows = authored.trim().split('\n').filter(Boolean);
    if (!rows.some((row) => Number(row.split('\t')[1]) === 0)) {
      const value = parameter.getValue(0);
      rows.unshift(
        `i${target} 0 0.0001 ${value}${parameter.getResolution() > 0 ? '' : ` ${value}`}`,
      );
    }
    for (const row of rows) {
      const note = Note.createNoteFromText(row);
      if (!note) throw new Error('The authored automation contains an invalid stock Score row.');
      lanes.push({ note, trackId: null, reader: false });
    }
  }
  if (automated.size) throw new Error('Missing stock target for authored automation.');
  return lanes;
}

function buildTimelineReference(
  data: BlueData,
  timeline: PerformedScoreTimeline,
  layoutManifest: AudioLayoutManifest | null | undefined,
  warmupFrames: number,
  priorInput: readonly (readonly number[])[],
) {
  const properties = data.getProjectProperties();
  const sampleRate = Number(properties.diskSampleRate);
  const quantum = Number(properties.diskKsmps);
  const bpm = readRuntimeScoreTempo(data)[0]!.bpm;
  const secondsPerBeat = 60 / bpm;
  const framesPerBeat = sampleRate * secondsPerBeat;
  if (
    !Number.isSafeInteger(sampleRate) ||
    sampleRate <= 0 ||
    !Number.isSafeInteger(quantum) ||
    quantum <= 0 ||
    !Number.isSafeInteger(warmupFrames) ||
    warmupFrames < 0 ||
    warmupFrames % quantum
  ) {
    throw new Error(
      'The performed timeline requires a valid sample rate and control-block profile.',
    );
  }
  const toFrame = (beat: number) =>
    Math.round((beat * secondsPerBeat * sampleRate) / quantum) * quantum;
  const { windows, clips } = planTimeline(data, timeline, quantum);
  const standaloneClips = timeline.clipTiming === 'standalone';
  if (standaloneClips && windows.some(({ score }) => score))
    throw new Error('Standalone Clips timing requires a Clips-only performance.');
  const clipFrame = (beat: number) =>
    standaloneClips ? Math.ceil((beat * framesPerBeat - 1e-7) / quantum) * quantum : toFrame(beat);
  const mixerActions = timeline.actions.filter((action) => action.kind === 'mixer');
  const orchestraActions = timeline.actions.filter((action) => action.kind === 'orchestra');
  const structuralSources = new Set<number>();
  const structuralTracks = new Set<string>();
  const reservations = new Map<number, PerformedOrchestraReservation>();
  for (const slot of timeline.orchestraReservations ?? []) {
    if (reservations.has(slot.publicId))
      throw new Error('A performed Orchestra reservation is duplicated.');
    reservations.set(slot.publicId, slot);
  }
  for (const { publicId, previousPublicId, trackId, operation } of orchestraActions) {
    if (!operation) continue;
    if (trackId) structuralTracks.add(trackId);
    else {
      structuralSources.add(publicId);
      if (previousPublicId !== undefined) structuralSources.add(previousPublicId);
    }
    if (operation !== 'withdraw' && !reservations.has(publicId))
      reservations.set(publicId, { publicId, trackId });
  }
  const mixerAutomationClock = {
    endFrame: timeline.endFrame,
    beatAtFrame(frame: number) {
      if (standaloneClips) return Math.max(0, frame) / framesPerBeat;
      const index = frame < 0 ? -1 : windows.findIndex(({ to }) => frame < to);
      const window = windows[index];
      if (!window) return data.getRenderStartTime();
      let score = window;
      for (let i = index - 1; !score.score && i >= 0; i--) score = windows[i]!;
      if (!score.score) return data.getRenderStartTime();
      const sampledFrame = window.score ? frame : score.to - quantum;
      const projectFrame =
        score.anchorBeat * secondsPerBeat * sampleRate + (sampledFrame - score.anchorFrame);
      return projectFrame / sampleRate / secondsPerBeat;
    },
  };
  const finalWindow = windows.at(-1)!;
  const declaredEnd = getRenderWindow(finalWindow.project, 'disk').endTime;
  const toOutputBeat = (window: TimelineWindow, beat: number) => {
    const projectFrames = (beat: number) => beat * secondsPerBeat * sampleRate;
    return (
      (window.anchorFrame + (projectFrames(beat) - projectFrames(window.anchorBeat))) /
      framesPerBeat
    );
  };
  const boundedEnd =
    finalWindow.score &&
    declaredEnd > 0 &&
    toFrame(toOutputBeat(finalWindow, declaredEnd)) === timeline.endFrame
      ? declaredEnd
      : undefined;
  const authoredAt = (frame: number) => windows.find(({ to }) => frame < to)!.project;
  const placements: Array<{
    span: TimelineClipSpan;
    item: SceneCell & { kind: 'clip' };
    beat: number;
  }> = [];
  for (const span of clips) {
    if (span.from === span.to) continue;
    let beat = span.from / framesPerBeat - (span.source.entryBeat ?? 0);
    let cycle = 0;
    while (clipFrame(beat) < span.to) {
      const snapshot = authoredAt(Math.max(span.from, clipFrame(beat)));
      const cell = snapshot
        .getClips()
        .getScene(span.source.sceneId)
        ?.cells.find(
          (cell): cell is SceneCell & { kind: 'clip' } =>
            cell.kind === 'clip' && cell.id === span.source.clipId && cell.trackId === span.trackId,
        );
      if (!cell) throw new Error('A Clip cycle has no authored source in the accepted revision.');
      const context = createConstantPlaybackContext(snapshot.getScore().getTimeContext(), bpm);
      const length =
        cell.item instanceof AudioClip
          ? getAudioClipPlaybackDurationBeats(cell.item, context, secondsPerBeat)
          : cell.item.getSubjectiveDuration().toBeats(context);
      if (
        !Number.isFinite(length) ||
        !(length > 0) ||
        (!cycle && !((span.source.entryBeat ?? 0) >= 0 && (span.source.entryBeat ?? 0) < length))
      ) {
        throw new Error('The applied Clip has an invalid entry or cycle.');
      }
      if (placements.length >= 8192)
        throw new Error('The performed reference exceeds the Clip placement limit.');
      placements.push({ span, item: cell, beat });
      if (cell.mode !== 'loop') break;
      cycle++;
      beat += length;
    }
  }

  const compile = (
    version: BlueData,
    override?: { readonly publicId: number; readonly body: string },
  ) => {
    if (
      version.getProjectProperties().diskSampleRate !== properties.diskSampleRate ||
      version.getProjectProperties().diskKsmps !== properties.diskKsmps ||
      readRuntimeScoreTempo(version).some((point) => point.bpm !== bpm)
    ) {
      throw new Error('Performed revisions must preserve the fixed stock synthesis profile.');
    }
    const snapshot = version.deepCopy('history');
    applyReferenceTempo(snapshot, bpm);
    if (version !== data && structuralSources.size) {
      const arrangement = snapshot.getArrangement();
      const isStructural = (id: string) => structuralSources.has(Number(id));
      const original = data.getArrangement().deepCopy('history').getArrangement();
      for (const { arrangementId } of arrangement.getArrangement()) {
        if (isStructural(arrangementId)) arrangement.removeInstrumentById(arrangementId);
      }
      for (const { arrangementId, instr, enabled } of original) {
        if (!isStructural(arrangementId) || !instr) continue;
        arrangement.addInstrumentWithId(instr, arrangementId);
        if (!enabled) arrangement.updateAssignment(arrangementId, { enabled: false });
      }
      const channels = snapshot.getMixer().getChannels();
      const originalChannels = (data.getMixer().deepCopy('history') as Mixer).getChannels();
      const known = new Set(originalChannels.map((channel) => channel.getAssociation()));
      for (let index = channels.length - 1; index >= 0; index--) {
        const id = channels[index]!.getAssociation();
        if (isStructural(id) && !known.has(id)) channels.splice(index, 1);
      }
      for (const [index, channel] of originalChannels.entries()) {
        const id = channel.getAssociation();
        if (isStructural(id) && !channels.some((source) => source.getAssociation() === id))
          channels.splice(index, 0, channel);
      }
    }
    if (mixerActions.length && version !== data)
      snapshot.setMixer(data.getMixer().deepCopy('history') as Mixer);
    snapshot.setRenderStartTime(0);
    snapshot.setRenderEndTime(-1);
    const tracks = authoredTracks(snapshot);
    if (version !== data && structuralTracks.size) {
      const original = authoredTracks(data);
      for (const trackId of structuralTracks) {
        const instrument = original.get(trackId)?.getInstrument();
        tracks.get(trackId)?.setInstrument(instrument?.deepCopy('history') ?? null);
      }
    }
    const supplied = new Map<object, TimelineClipSpan>();
    for (const { span, item, beat } of placements) {
      const track = tracks.get(span.trackId);
      if (!track)
        throw new Error('A revised orchestra removed a Track needed by the performed reference.');
      const clip = cloneTrackItem(item.item, 'history');
      clip.setStartTime(TimePosition.beats(beat));
      supplied.set(clip, span);
      track.push(clip);
    }
    let origins: ReturnType<typeof collectPerformedTrackNotes>;
    let parameters: readonly Parameter[] = [];
    const stockNotes: TimelineStockNote[] = [];
    let initialTrackTargets: ReadonlyMap<string, string | number> = new Map();
    let dormant: readonly PerformedOrchestraReservation[] = [];
    const performedMixer = mixerActions.length
      ? new PerformedMixerProgram(
          data,
          mixerActions,
          warmupFrames,
          mixerAutomationClock,
          windows.some(({ score }) => score),
        )
      : undefined;
    const { csdText } = buildPerformedDiskCSD(
      snapshot,
      (compileData) => {
        origins = collectPerformedTrackNotes(compileData);
        parameters = compileData.getOriginalParameters();
        initialTrackTargets = new Map(compileData.getTrackInstrumentIds());
        dormant = addPerformedOrchestraDefinitions(
          compileData,
          [...reservations.values()],
          override,
        );
      },
      (notes) => {
        for (const note of notes) {
          const origin = origins.get(note);
          stockNotes.push({
            note,
            trackId: origin?.trackId ?? null,
            reader: origin?.placement instanceof AudioClip,
            clip: origin?.placement ? supplied.get(origin.placement) : undefined,
          });
        }
      },
      layoutManifest,
      0,
      performedMixer,
    );
    const orchestra = csdText.match(/<CsInstruments>([\s\S]*?)<\/CsInstruments>/)?.[1];
    if (!orchestra) throw new Error('The stock CSD is missing its orchestra.');
    return {
      csdText,
      orchestra,
      stockNotes,
      automation: readStockAutomation(orchestra, parameters),
      parameters: [...parameters],
      initialTrackTargets,
      dormant,
    };
  };

  const initial = compile(data);
  const resolveOrchestraTarget = preparePerformedOrchestraTargets(
    orchestraActions,
    initial.initialTrackTargets,
    initial.dormant,
  );
  const compiled = new Map([[data, initial]]);
  for (const { project } of windows) {
    if (compiled.has(project)) continue;
    const revision = compile(project);
    if (revision.orchestra !== initial.orchestra) {
      throw new Error('The applied revision changed the original stock orchestra.');
    }
    compiled.set(project, revision);
  }

  const notes: ReferenceNote[] = [];
  const noteKey = ({ note, trackId }: TimelineStockNote) =>
    JSON.stringify([trackId, note.toScoreText()]);
  const scoreKeys = new Map(
    Array.from(compiled, ([project, revision]) => [
      project,
      new Set(
        [...revision.stockNotes.filter(({ clip }) => !clip), ...revision.automation].map(noteKey),
      ),
    ]),
  );
  const add = (
    authored: TimelineStockNote,
    startBeat: number,
    duration: number,
    release?: number,
    readerOffset?: number,
    nominalOnFrame?: number,
    bindingFrame = -1,
  ) => {
    const immediate = standaloneClips && authored.clip;
    const onFrame = nominalOnFrame ?? (immediate ? clipFrame(startBeat) : toFrame(startBeat));
    const rawTarget = Number(authored.note.getPField(1));
    const target =
      !orchestraActions.length || authored.reader
        ? rawTarget
        : resolveOrchestraTarget(
            rawTarget,
            authored.trackId,
            getOriginalTrackTarget(authored.note),
            authored.clip?.from ?? bindingFrame,
            onFrame,
          );
    if (target === null) return;
    if (!Number.isFinite(target) || target < 1 || !Number.isFinite(duration) || duration <= 0) {
      throw new Error(
        'Performed timeline events must have ordinary numeric stock targets and durations.',
      );
    }
    const note = Note.fromOther(authored.note);
    if (target !== rawTarget) note.setPField(String(target), 1);
    note.setStartTime(startBeat);
    note.setSubjectiveDuration(duration);
    if (authored.reader) {
      if (note.getPField(4)?.startsWith('"')) {
        for (const field of [6, 7])
          note.setPField(String(Number(note.getPField(field)) * secondsPerBeat), field);
      }
      if (readerOffset !== undefined) {
        for (const field of note.getPCount() === 14 ? [6, 14] : [6]) {
          note.setPField(String(Number(note.getPField(field)) + readerOffset), field);
        }
      }
    }
    const startSeconds = (onFrame + warmupFrames) / sampleRate;
    const durationSeconds = duration * secondsPerBeat;
    const standaloneTiming = immediate
      ? {
          start: startSeconds,
          duration: durationSeconds,
          endFrame: Math.round((startSeconds + durationSeconds) * (sampleRate / quantum)) * quantum,
        }
      : undefined;
    const endFrame = standaloneTiming
      ? standaloneTiming.endFrame - warmupFrames
      : toFrame(startBeat + duration);
    notes.push({
      note,
      trackId: authored.trackId,
      target,
      startBeat,
      duration,
      onFrame,
      standaloneTiming,
      releaseFrame: release !== undefined && release < endFrame ? release : undefined,
    });
  };

  for (const authored of initial.stockNotes) {
    const clip = authored.clip;
    if (!clip) continue;
    const beat = authored.note.getStartTime();
    const duration = authored.note.getSubjectiveDuration();
    const end = beat + duration;
    const start = clip.from / framesPerBeat;
    if (authored.reader && beat < start && end > start) {
      const offset = Math.round((start - beat) * framesPerBeat) / sampleRate;
      add(authored, start, end - start, clip.to, offset, clip.from);
    } else if (clipFrame(beat) >= clip.from && clipFrame(beat) < clip.to) {
      add(authored, beat, duration, clip.to);
    }
  }
  for (const [index, window] of windows.entries()) {
    if (!window.score) continue;
    const authoredBeatAtStart = window.reanchor
      ? window.anchorBeat
      : window.anchorBeat + (window.from - window.anchorFrame) / framesPerBeat;
    const previous = windows[index - 1];
    const { stockNotes, automation } = compiled.get(window.project)!;
    const automationTargetsDue = new Set(
      automation
        .filter(({ note }) => toFrame(toOutputBeat(window, note.getStartTime())) === window.from)
        .map(({ note }) => note.getPField(1)),
    );
    const automationBeforeEntry = new Map<string, TimelineStockNote>();
    if (window.reanchor) {
      for (const authored of automation) {
        const { note } = authored;
        const target = note.getPField(1)!;
        if (note.getStartTime() < authoredBeatAtStart && !automationTargetsDue.has(target)) {
          automationBeforeEntry.set(target, authored);
        }
      }
    }
    const seamless = (candidate: TimelineWindow, track: string | null) =>
      !candidate.reanchor &&
      candidate.score &&
      (!track || (candidate.sources.get(track)?.kind ?? 'score') === 'score');
    for (const authored of [...stockNotes, ...automation]) {
      if (authored.clip) continue;
      const track = authored.trackId;
      if (track && (window.sources.get(track)?.kind ?? 'score') !== 'score') continue;
      const beat = authored.note.getStartTime();
      const length = authored.note.getSubjectiveDuration();
      const outputBeat = toOutputBeat(window, beat);
      const outputFrame = toFrame(outputBeat);
      const readerEntry =
        (track ? window.readerEntries.get(track) : undefined) ?? authoredBeatAtStart;
      let release = authored.reader || boundedEnd === undefined ? timeline.endFrame : undefined;
      const key = noteKey(authored);
      for (let i = index + 1; i < windows.length; i++) {
        const next = windows[i]!;
        if (!seamless(next, track) || !scoreKeys.get(next.project)!.has(key)) {
          release = next.from;
          break;
        }
      }
      if (
        outputFrame >= window.from &&
        outputFrame < window.to &&
        (!window.reanchor || beat >= window.anchorBeat)
      ) {
        add(
          authored,
          Math.max(0, outputBeat),
          length,
          release,
          undefined,
          undefined,
          window.bindingFrame,
        );
      } else if (automationBeforeEntry.get(authored.note.getPField(1)!) === authored) {
        const note = Note.fromOther(authored.note);
        const start = Number(note.getPField(4));
        const end = note.getPCount() > 4 ? Number(note.getPField(5)) : start;
        const remaining = beat + length - authoredBeatAtStart;
        const ramp = start !== end && remaining > 0;
        const value = ramp ? start + ((end - start) / length) * (authoredBeatAtStart - beat) : end;
        note.setPField(String(value), 4);
        add(
          { ...authored, note },
          window.anchorFrame / framesPerBeat,
          ramp ? remaining : 1 / framesPerBeat,
          release,
          undefined,
          window.from,
        );
      } else if (
        authored.reader &&
        outputFrame < window.from &&
        (window.reanchor ||
          (track &&
            previous?.sources.get(track)?.kind !== undefined &&
            previous.sources.get(track)?.kind !== 'score')) &&
        beat < readerEntry &&
        readerEntry < beat + length
      ) {
        const offset = Math.round((readerEntry - beat) * framesPerBeat) / sampleRate;
        add(
          authored,
          window.from / framesPerBeat,
          beat + length - readerEntry,
          release,
          offset,
          window.from,
        );
      }
    }
  }
  if (boundedEnd !== undefined) {
    // The normal Score window excludes the selected end. Parameter anchors at
    // that beat are still due before the mixer drains its existing voices.
    for (const authored of compiled.get(finalWindow.project)!.automation) {
      if (authored.note.getStartTime() === boundedEnd) {
        add(authored, toOutputBeat(finalWindow, boundedEnd), authored.note.getSubjectiveDuration());
      }
    }
  }

  const stockScore = initial.csdText.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1];
  if (!stockScore) throw new Error('The stock CSD is missing its Score.');
  const ordinaryRows = new Map<string, number>();
  for (const { note } of initial.stockNotes) {
    const row = note.toScoreText().trim();
    ordinaryRows.set(row, (ordinaryRows.get(row) ?? 0) + 1);
  }
  const warmupBeats = warmupFrames / framesPerBeat;
  // At natural completion the final accepted Score revision owns the mixer
  // tail along with the render window. An edit can extend it mid-performance.
  const endingMixer = (boundedEnd === undefined ? data : finalWindow.project).getMixer();
  const mixerTail = endingMixer.isEnabled() ? endingMixer.getExtraRenderTime() : 0;
  // With no mixer tail, reaching a bounded Score end still consumes the final
  // scheduler dispatch window. Capture closes at the following block boundary.
  const finalDirectBlock = boundedEnd !== undefined && mixerTail === 0 ? quantum : 0;
  const endBeat =
    boundedEnd === undefined
      ? timeline.endFrame / framesPerBeat + warmupBeats + mixerTail
      : (toFrame(toOutputBeat(finalWindow, boundedEnd) + mixerTail) +
          warmupFrames +
          finalDirectBlock) /
        framesPerBeat;
  const automationTargets = new Set(initial.automation.map(({ note }) => note.getPField(1)));
  const infra = stockScore.split(/\r?\n/).flatMap((line) => {
    const row = line.trim();
    const remaining = ordinaryRows.get(row) ?? 0;
    if (remaining) {
      ordinaryRows.set(row, remaining - 1);
      return [];
    }
    if (row === 'e') return [];
    if (automationTargets.has(row.match(/^i\s*(\d+)\s/)?.[1])) return [];
    if (/^i"BlueMixer"\s+/.test(row)) return [`i"BlueMixer" 0 ${endBeat}`];
    return [line];
  });
  if (Array.from(ordinaryRows.values()).some(Boolean))
    throw new Error('The stock Score lost authored rows.');
  const ordinal = new Map<number, number>();
  const priorRows = priorInput.map((fields) => {
    const [target, start, duration, ...rest] = fields;
    if (
      !target ||
      target < 1 ||
      start === undefined ||
      start < 0 ||
      duration === undefined ||
      duration <= 0 ||
      (start + duration) * sampleRate > warmupFrames ||
      fields.some((field) => !Number.isFinite(field))
    ) {
      throw new Error('Prior input must be a finite note wholly within the warm interval.');
    }
    const number = Math.trunc(target);
    ordinal.set(number, (ordinal.get(number) ?? 0) + 1);
    return `i${target}\t${start / secondsPerBeat}\t${duration / secondsPerBeat}\t${rest.join('\t')}`;
  });
  const standaloneBlocks = new Map<number, ReferenceNote[]>();
  for (const note of notes) {
    if (!note.standaloneTiming) continue;
    const block = standaloneBlocks.get(note.onFrame);
    if (block) block.push(note);
    else standaloneBlocks.set(note.onFrame, [note]);
  }
  const standaloneStarts = new Map<ReferenceNote, number>();
  for (const [frame, block] of standaloneBlocks) {
    // Standalone dispatch preserves authored order for simultaneous starts.
    // Stock Score sorts equal-time targets by duration. Give the Score rows
    // ordered times within one block, then restore Csound's visible p2 and p3.
    block.sort((a, b) => a.startBeat - b.startBeat);
    const step = quantum / (4 * block.length);
    block.forEach((row, index) =>
      standaloneStarts.set(row, (frame + index * step) / framesPerBeat),
    );
  }
  const scoreStart = (row: ReferenceNote) => standaloneStarts.get(row) ?? row.startBeat;
  const sorted = notes
    .slice()
    .sort(
      (a, b) =>
        scoreStart(a) - scoreStart(b) ||
        Math.trunc(a.target) - Math.trunc(b.target) ||
        a.duration - b.duration,
    );
  for (const row of sorted) {
    const target = Math.trunc(row.target);
    row.ordinal = ordinal.get(target) ?? 0;
    ordinal.set(target, row.ordinal + 1);
    const start = row.startBeat + warmupBeats;
    const end = row.startBeat + row.duration + warmupBeats;
    const standaloneStart = standaloneStarts.get(row);
    const scheduledStart =
      standaloneStart === undefined
        ? alignStockBeat(start, row.onFrame + warmupFrames, framesPerBeat, quantum)
        : standaloneStart + warmupBeats;
    const scheduledEnd = row.standaloneTiming
      ? row.standaloneTiming.endFrame / framesPerBeat
      : alignStockBeat(
          end,
          toFrame(row.startBeat + row.duration) + warmupFrames,
          framesPerBeat,
          quantum,
        );
    if (row.standaloneTiming || warmupFrames || start !== scheduledStart || end !== scheduledEnd) {
      row.note.setStartTime(scheduledStart);
      row.note.setSubjectiveDuration(scheduledEnd - scheduledStart);
      row.restoreTiming = true;
    }
  }
  let endInstrument = 'BluePerformedReferenceEnd';
  while (initial.orchestra.includes(endInstrument)) endInstrument += '_';
  const rows = [
    ...infra,
    ...priorRows,
    ...notes.map(({ note }) => note.toScoreText()),
    ...(boundedEnd === undefined
      ? []
      : [`i"${endInstrument}" ${endBeat} ${quantum / framesPerBeat}`]),
    `e ${endBeat}`,
  ];
  const renderedInitializers = buildParameterInits(data, initial.parameters, 'disk', 0);
  const authoredInitializers = buildParameterInits(data, initial.parameters, 'disk');
  const initialized = renderedInitializers
    ? initial.csdText.replace(renderedInitializers, () => authoredInitializers)
    : initial.csdText;
  let stockCsd = initialized.replace(
    /<CsScore>[\s\S]*?<\/CsScore>/,
    () => `<CsScore>\n${rows.join('\n')}\n</CsScore>`,
  );
  if (boundedEnd !== undefined) {
    // Stock Score's e time can extend a section. Stop at the measured mixer
    // endpoint even when an authored note or release lasts past it.
    stockCsd = stockCsd.replace(
      '</CsInstruments>',
      `instr ${endInstrument}\nexitnow\nendin\n\n</CsInstruments>`,
    );
  }
  stockCsd = buildPerformedOrchestra(
    stockCsd,
    initial.orchestra,
    orchestraActions,
    notes,
    (publicId, body) => compile(data, { publicId, body }).orchestra,
  );
  return {
    csdText: insertStockReleases(
      isolateStockStretchReaders(preserveProcessedPassPhase(stockCsd), notes),
      notes,
      quantum,
      warmupFrames,
      secondsPerBeat,
    ),
    notes: notes.map(
      ({
        note: _note,
        restoreTiming: _restoreTiming,
        standaloneTiming: _standaloneTiming,
        ...row
      }) => row,
    ),
  };
}
