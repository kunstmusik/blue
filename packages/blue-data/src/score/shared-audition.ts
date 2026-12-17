import type { BlueData } from '../blue-data';
import { PianoRoll } from '../sound-objects/piano-roll';
import { copyMixerRuntimeIdentities } from '../blue-data/csd-parameter-score';
import { LiveData } from '../live-data';
import { NoteProcessorChain } from '../note-processors/note-processor-chain';
import { scanScoreLineComments } from '../utilities/csd-render';
import { projectAuditionSelection } from './audition-project';
import { AudioClip } from './audio/audio-clip';
import {
  createSharedAuditionContext,
  getPortableSourceId,
  prepareSharedScoreWithClock,
  type SharedScoreEvent,
  type SharedScoreOptions,
  type SharedScorePreparation,
} from './runtime-score';
import type { ScoreObject } from './score-object';
import { TrackLayerGroup } from './track/track-layer-group';

/** One audition event with absolute project beats and elapsed preview seconds. */
export interface SharedAuditionEvent extends SharedScoreEvent {
  /** Elapsed seconds from the musical window start to this attack. */
  readonly startSeconds: number;
  /** Elapsed seconds from the musical window start to this release. */
  readonly endSeconds: number;
}

/** A detached selected program with a playback clock independent of the project. */
export type SharedAuditionPreparation =
  | (Extract<
      SharedScorePreparation,
      {
        /** The selected program is ready to stage. */
        eligible: true;
      }
    > & {
      /** Musical duration in seconds. The mixer tail is provided separately in `tailSeconds`. */
      readonly durationSeconds: number;
      /** Selected events and automation in attack order, with integrated audition clock positions. */
      readonly timedEvents: readonly SharedAuditionEvent[];
    })
  | Extract<
      SharedScorePreparation,
      {
        /** The selection could not be safely staged. */
        eligible: false;
      }
    >;

/**
 * Makes a stopped, silent Score for reserving a shared host before an audition.
 * Preserves the Arrangement, mixer and full Track routing catalog. Its clock
 * uses the first effective BPM. The sounding audition uses the complete tempo map.
 * @throws If the project clock cannot be qualified for audition.
 */
export function createSharedAuditionBase(data: BlueData): BlueData {
  const initialBpm = createSharedAuditionContext(data).getTempoMap().getTempo();
  const base = data.deepCopy('history');
  base.setLiveData(new LiveData());
  const score = base.getScore();
  score.setNoteProcessorChain(new NoteProcessorChain());
  for (let index = score.length - 1; index >= 0; index--) {
    const group = score[index];
    if (group instanceof TrackLayerGroup) {
      for (const track of group) {
        track.length = 0;
        track.setNoteProcessorChain(new NoteProcessorChain());
      }
    } else {
      score.splice(index, 1);
    }
  }
  const tempo = score.getTimeContext().getTempoMap();
  tempo.reset();
  tempo.setTempo(initialBpm);
  tempo.setEnabled(true);
  let inBlockComment = false;
  const globals = base.getGlobalOrcSco();
  globals.setGlobalSco(
    globals
      .getGlobalSco()
      .split(/\r?\n/)
      .flatMap((line) => {
        const scanned = scanScoreLineComments(line, inBlockComment);
        const stripComments = inBlockComment || scanned.hadBlockComment;
        inBlockComment = scanned.inBlockComment;
        if (/^t(?:\s|[+\-0-9.]|$)/.test(scanned.text.trim())) return [];
        return [stripComments ? scanned.text : line];
      })
      .join('\n'),
  );
  base.setRenderStartTime(0);
  base.setRenderEndTime(0);
  base.setLoopRendering(false);
  return base;
}

/**
 * Returns the canonical Track audio clips retained by a selected audition.
 * Resolves placement paths without generating notes or running scripts.
 * @throws If the selection or its effective tempo cannot be projected.
 */
export function collectSharedAuditionAudioReaders(
  data: BlueData,
  selectedObjects: readonly ScoreObject[],
): AudioClip[] {
  const context = createSharedAuditionContext(data);
  const { project, originals } = projectAuditionSelection(data, selectedObjects, context);
  const clips: AudioClip[] = [];
  for (const group of project.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group)
      for (const item of track) {
        if (item instanceof AudioClip) clips.push(originals.get(item) as AudioClip);
      }
  }
  return clips;
}

/**
 * Prepares a one-shot audition from unique current timeline objects. Selection
 * geometry is in absolute beats. Preview seconds are measured from the start
 * of that geometry and include any intentional leading silence.
 * @param data - Project from which to take a detached selection.
 * @param selectedObjects - Canonical timeline objects, including nested placements.
 * @param options - Host observations, stable identities, and resolved audio paths.
 * @param isCurrent - Host authority check after asynchronous preparation.
 * @returns The selected program or an eligibility diagnostic. Leaves the project unchanged.
 */
export async function prepareSharedAudition(
  data: BlueData,
  selectedObjects: readonly ScoreObject[],
  options: SharedScoreOptions = {},
  isCurrent: () => boolean = () => true,
): Promise<SharedAuditionPreparation> {
  try {
    const context = createSharedAuditionContext(data);
    const { project, originals } = projectAuditionSelection(data, selectedObjects, context);
    const liveMixer = options.liveMixer && {
      ...options.liveMixer,
      effectIdentity: undefined,
      widgetIdentity: undefined,
    };
    if (options.liveMixer)
      copyMixerRuntimeIdentities(data.getMixer(), project.getMixer(), options.liveMixer);
    const originalNodes = new Map<object, object>(originals);
    for (const [detached, original] of originals) {
      if (detached instanceof PianoRoll && original instanceof PianoRoll) {
        const sourceNotes = original.getNotes();
        detached.getNotes().forEach((note, index) => originalNodes.set(note, sourceNotes[index]!));
      }
    }
    const identity = options.getSourceIdentity ?? getPortableSourceId;
    const result = await prepareSharedScoreWithClock(
      project,
      {
        ...options,
        liveMixer,
        getSourceIdentity: (node) => identity(originalNodes.get(node) ?? node),
      },
      isCurrent,
      true,
    );
    if (!result.eligible) return result;
    if (!isCurrent()) return { eligible: false, reason: 'Audition preparation was cancelled.' };
    const origin = context.beatsToSeconds(result.startBeat);
    return {
      ...result,
      durationSeconds: context.beatsToSeconds(result.endBeat) - origin,
      timedEvents: result.events.map((event) => ({
        ...event,
        startSeconds: context.beatsToSeconds(event.startBeat) - origin,
        endSeconds: context.beatsToSeconds(event.endBeat) - origin,
      })),
    };
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
}
