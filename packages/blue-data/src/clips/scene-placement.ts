import type { BlueData } from '../blue-data';
import {
  excerptDuration,
  isSyncedAudioClipMode,
  sourceDeltaAtEdge,
} from '../score/audio/audio-clip-timing';
import { AudioClip } from '../score/audio/audio-clip';
import type { Track, TrackItem } from '../score/track/track';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { readAudioClipScoreTempo } from '../utilities/csd-render';
import { assertClipItem, copyClipItem } from './clip-copy';

/** A scene or single clip and its requested finite placement in Score beats. */
export interface ClipPlacementSelection {
  /** Stable identity of the scene to inspect. */
  readonly sceneId: string;
  /** Selects only this clip when supplied. */
  readonly clipId?: string;
  /** Captured nonnegative project beat. */
  readonly startBeat: number;
  /** Defaults to the longest selected clip. */
  readonly durationBeats?: number;
}

/** One half-open occupied interval in Score beats. */
export interface ClipPlacementInterval {
  /** Inclusive start in project beats. */
  readonly startBeat: number;
  /** Exclusive end in project beats. */
  readonly endBeat: number;
  /** True for an AudioClip prefix shorter than its authored length. */
  readonly partial: boolean;
}

/** Serializable destination and intervals for a Track in the placement preview. */
export interface ClipPlacementTrack {
  /** Stable identity of the root Track group. */
  readonly groupId: string;
  /** Stable identity of the Track in that group. */
  readonly trackId: string;
  /** Current display name of the group. */
  readonly groupName: string;
  /** Current display name of the Track. */
  readonly trackName: string;
  /** Proposed occupied intervals in onset order. */
  readonly intervals: readonly ClipPlacementInterval[];
}

/** Read-only proposal. Any blocker prevents the entire placement. */
export interface ClipPlacementPreview {
  /** Inclusive start of the requested span in project beats. */
  readonly startBeat: number;
  /** Exclusive end of the requested span in project beats. */
  readonly endBeat: number;
  /** Requested or inferred duration in beats. */
  readonly durationBeats: number;
  /** Participating Tracks in Score order. */
  readonly tracks: readonly ClipPlacementTrack[];
  /** Reasons the entire operation cannot be applied. */
  readonly blockers: readonly string[];
}

/** A detached Score item allocated for insertion into its canonical Track. */
export interface PreparedClipPlacement {
  /** Project-owned destination Track. */
  readonly track: Track;
  /** New independent item to insert. */
  readonly item: TrackItem;
}

// A preview returns every occupied interval. Bound infeasibly large requests
// before allocating the intervals or copies on the document owner.
const MAX_PLACEMENTS = 100_000;

function originalExcerptSeconds(item: TrackItem): number | undefined {
  if (!(item instanceof AudioClip)) return undefined;
  const excerpt = item.getExcerpt();
  return excerpt?.mode === 'original' ? excerpt.endSeconds - item.getFileStartTime() : undefined;
}

function startsBeforeEnd(
  beat: number,
  intervalStart: number,
  intervalEnd: number,
  otherDuration: number,
): boolean {
  // A copied item adds its typed duration to its own start, which may round
  // differently from the scene boundary. An overlap cannot be roundoff
  // if it accounts for a material part of either item.
  const roundoff = Math.min(
    Number.EPSILON * Math.abs(intervalEnd),
    Math.min(intervalEnd - intervalStart, otherDuration) * Math.sqrt(Number.EPSILON),
  );
  return intervalEnd - beat > roundoff;
}

function buildPlacement(data: BlueData, request: ClipPlacementSelection) {
  const { startBeat } = request;
  const blockers: string[] = [];
  const tracks: ClipPlacementTrack[] = [];
  const recipes: {
    track: Track;
    item: TrackItem;
    interval: ClipPlacementInterval;
    sourcePrefix?: { startSeconds: number; endSeconds: number };
  }[] = [];
  let durationBeats = request.durationBeats ?? 0;
  const result = () => ({
    preview: { startBeat, endBeat: startBeat + durationBeats, durationBeats, tracks, blockers },
    recipes,
  });
  if (!Number.isFinite(startBeat) || startBeat < 0) {
    blockers.push('Choose a finite, nonnegative insertion beat.');
    return result();
  }
  const scene = data.getClips().getScene(request.sceneId);
  if (!scene) {
    blockers.push('The selected scene is no longer available.');
    return result();
  }
  const cells = scene.cells.filter(
    (cell) => cell.kind === 'clip' && (request.clipId === undefined || cell.id === request.clipId),
  );
  if (!cells.length) {
    if (request.clipId !== undefined) {
      blockers.push('The selected clip is no longer available.');
    } else {
      blockers.push(
        scene.cells.length
          ? 'This scene contains only Stop and Keep Playing slots.'
          : 'This scene is empty.',
      );
    }
    return result();
  }

  const score = data.getScore();
  const context = score.getTimeContext();
  const projectClock = context.getTempoMap();
  const clock = projectClock.isEnabled()
    ? projectClock
    : (readAudioClipScoreTempo(data.getGlobalOrcSco().getGlobalSco())?.clock ?? projectClock);
  const startSeconds = clock.beatsToSeconds(startBeat);
  const sources = new Map<
    Track,
    {
      group: TrackLayerGroup;
      item: TrackItem;
      loop: boolean;
      period: number;
      inSeconds: boolean;
    }
  >();
  const columns = new Map<string, { group: TrackLayerGroup; track: Track } | null>();
  const groupIds = new Set<string>();
  const ambiguousGroupIds = new Set<string>();
  // Score order is the display order even if XML or earlier edits ordered the cells differently.
  for (const group of score) {
    if (!(group instanceof TrackLayerGroup)) continue;
    const groupId = group.getUniqueId();
    if (groupIds.has(groupId)) ambiguousGroupIds.add(groupId);
    groupIds.add(groupId);
    for (const track of group) {
      const key = JSON.stringify([groupId, track.getUniqueId()]);
      columns.set(key, columns.has(key) ? null : { group, track });
    }
  }
  for (const cell of cells) {
    if (cell.kind !== 'clip') continue;
    const target = columns.get(JSON.stringify([cell.groupId, cell.trackId]));
    if (target === null || ambiguousGroupIds.has(cell.groupId)) {
      blockers.push(`The clip's Track address is ambiguous (${cell.groupId} / ${cell.trackId}).`);
      continue;
    }
    if (target === undefined) {
      blockers.push(`The clip's Track could not be found (${cell.groupId} / ${cell.trackId}).`);
      continue;
    }
    try {
      assertClipItem(data, cell.item);
      const originalSeconds = originalExcerptSeconds(cell.item);
      const period = originalSeconds ?? cell.item.getSubjectiveDuration().toBeats(context);
      sources.set(target.track, {
        group: target.group,
        item: cell.item,
        loop: cell.mode === 'loop',
        period,
        inSeconds: originalSeconds !== undefined,
      });
      if (request.durationBeats === undefined) {
        const duration =
          originalSeconds === undefined
            ? period
            : clock.secondsToBeats(startSeconds + originalSeconds) - startBeat;
        durationBeats = Math.max(durationBeats, duration);
      }
    } catch (error) {
      blockers.push(
        `${target.track.getName()}. ${error instanceof Error ? error.message : String(error)}`,
      );
    }
  }
  const endBeat = startBeat + durationBeats;
  if (!Number.isFinite(endBeat) || !Number.isFinite(durationBeats) || endBeat <= startBeat) {
    blockers.push('Choose a positive duration with a representable end beat.');
    return result();
  }

  for (const column of columns.values()) {
    if (!column) continue;
    const { track } = column;
    const source = sources.get(track);
    if (!source) continue;
    const { group, item, loop, period, inSeconds } = source;
    const label = `${group.getName()} / ${track.getName()}`;
    // Keep calibrated and legacy cycles in beats. Bounded Original cycles have a
    // constant period in seconds even when consecutive copies occupy different beats.
    const endSeconds = inSeconds ? clock.beatsToSeconds(endBeat) : 0;
    const span = inSeconds ? endSeconds - startSeconds : durationBeats;
    if (!(span > 0) || !Number.isFinite(span)) {
      blockers.push(`${label}. Choose a span with a representable duration.`);
      continue;
    }
    const beatAt = (offset: number) =>
      inSeconds && offset !== 0 ? clock.secondsToBeats(startSeconds + offset) : startBeat + offset;
    const elapsed = (from: number, to: number) =>
      inSeconds ? clock.beatsToSeconds(to) - clock.beatsToSeconds(from) : to - from;
    const ratio = span / period;
    const nearest = Math.round(ratio);
    const onCycle =
      nearest >= 1 &&
      (inSeconds
        ? Math.abs(startSeconds + nearest * period - endSeconds) <=
          Math.min(4 * Number.EPSILON * Math.abs(endSeconds), period * Math.sqrt(Number.EPSILON))
        : Math.abs(ratio - nearest) <= Number.EPSILON * nearest);
    const count = loop ? (onCycle ? nearest : Math.max(1, Math.ceil(ratio))) : 1;
    if (!Number.isSafeInteger(count) || count < 1 || count > MAX_PLACEMENTS - recipes.length) {
      blockers.push(`${label}. Shorten the placement to at most ${MAX_PLACEMENTS} items total.`);
      continue;
    }
    const canTrim =
      item instanceof AudioClip &&
      item.getFadeIn() === 0 &&
      item.getFadeOut() === 0 &&
      Number.isFinite(item.getFileStartTime()) &&
      item.getFileStartTime() >= 0 &&
      Number.isFinite(item.getAudioDuration()) &&
      item.getAudioDuration() >= 0;
    const intervals: ClipPlacementInterval[] = [];
    const sourcePrefixes = new Map<
      ClipPlacementInterval,
      { startSeconds: number; endSeconds: number }
    >();
    for (let i = 0; i < count; i++) {
      const offset = i * period;
      const start = beatAt(offset);
      const wholeEnd = inSeconds
        ? clock.secondsToBeats(clock.beatsToSeconds(start) + period)
        : start + period;
      const partial = i + 1 === count && !onCycle && (i + 1) * period > span;
      const intendedLength = partial ? span - offset : period;
      const actualEnd = partial ? endBeat : wholeEnd;
      // Use the same calculation for both sides of a shared cycle boundary.
      // Keep a full copy only when its typed duration still reaches that boundary.
      const end =
        partial || (i + 1 === count && onCycle && nearest === count)
          ? endBeat
          : beatAt((i + 1) * period);
      // Large absolute beats can swallow a material fraction of one clip.
      // A placement needs at least half of binary64's precision at its own scale.
      const roundoff = intendedLength * Math.sqrt(Number.EPSILON);
      if (
        !Number.isFinite(end) ||
        !Number.isFinite(actualEnd) ||
        !(end > start) ||
        !(start < endBeat) ||
        Math.abs(elapsed(end, actualEnd)) > roundoff ||
        Math.abs(elapsed(start, actualEnd) - intendedLength) > roundoff ||
        (i > 0 && start <= intervals[i - 1]!.startBeat)
      ) {
        blockers.push(`${label}. The repeat at beat ${start} is not representable.`);
        break;
      }
      const interval = { startBeat: start, endBeat: end, partial };
      intervals.push(interval);
      if (partial && item instanceof AudioClip && canTrim) {
        const excerpt = item.getExcerpt();
        if (excerpt) {
          const originalStart = item.getFileStartTime();
          const span = inSeconds
            ? elapsed(start, end)
            : sourceDeltaAtEdge(context, start, end, excerpt);
          const startSeconds = item.isReverse() ? excerpt.endSeconds - span : originalStart;
          const endSeconds = item.isReverse() ? excerpt.endSeconds : originalStart + span;
          try {
            const shortened = excerptDuration(startSeconds, { ...excerpt, endSeconds });
            if (
              startSeconds < originalStart ||
              endSeconds > excerpt.endSeconds ||
              (isSyncedAudioClipMode(excerpt.mode) &&
                Math.abs(shortened.getCsoundBeats() - intendedLength) > roundoff)
            )
              throw new RangeError(
                'The requested source prefix is outside the excerpt or too short.',
              );
            sourcePrefixes.set(interval, { startSeconds, endSeconds });
          } catch (error) {
            blockers.push(`${label}. ${(error as Error).message}`);
          }
        }
      }
      if (partial && !canTrim) {
        const clipName = item.getName() || item.constructor.name;
        blockers.push(
          `${label}. The partial clip “${clipName}” ending at beat ${endBeat} cannot be copied without changing its content. Use a span of ${inSeconds ? wholeEnd - startBeat : (i + 1) * period} beats for a whole clip.`,
        );
      }
    }

    for (const existing of track) {
      const existingStart = existing.getStartTime().toBeats(context);
      const originalSeconds = originalExcerptSeconds(existing);
      const existingDuration = originalSeconds ?? existing.getSubjectiveDuration().toBeats(context);
      const existingEnd =
        originalSeconds === undefined
          ? existingStart + existingDuration
          : clock.secondsToBeats(clock.beatsToSeconds(existingStart) + originalSeconds);
      if (
        !Number.isFinite(existingStart) ||
        !Number.isFinite(existingEnd) ||
        existingDuration < 0 ||
        (existingDuration > 0 && existingEnd <= existingStart)
      ) {
        blockers.push(
          `${label}. Correct the timing of “${existing.getName()}” before placing clips.`,
        );
        continue;
      }
      if (existingStart === existingEnd) continue;
      const occupiedDuration = existingEnd - existingStart;
      // Interval ends are monotone. Find the first proposal that could overlap this block.
      let low = 0;
      let high = intervals.length;
      while (low < high) {
        const index = Math.floor((low + high) / 2);
        const interval = intervals[index]!;
        if (startsBeforeEnd(existingStart, interval.startBeat, interval.endBeat, occupiedDuration))
          high = index;
        else low = index + 1;
      }
      const next = intervals[low];
      if (
        next &&
        startsBeforeEnd(next.startBeat, existingStart, existingEnd, next.endBeat - next.startBeat)
      ) {
        blockers.push(
          `${label}. Placement overlaps “${existing.getName()}” at beats ${existingStart}–${existingEnd}.`,
        );
      }
    }

    tracks.push({
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      groupName: group.getName(),
      trackName: track.getName(),
      intervals,
    });
    for (const interval of intervals)
      recipes.push({ track, item, interval, sourcePrefix: sourcePrefixes.get(interval) });
  }
  return result();
}

/** Computes a finite placement and its blockers without copying items, editing the project, or running Score generation. */
export function previewClipPlacement(
  data: BlueData,
  request: ClipPlacementSelection,
): ClipPlacementPreview {
  return buildPlacement(data, request).preview;
}

/** Recomputes the preview and prepares every editable Score copy before a caller can insert any of them. */
export function prepareClipPlacement(
  data: BlueData,
  request: ClipPlacementSelection,
): {
  /** Recomputed intervals and any blockers. */
  preview: ClipPlacementPreview;
  /** Complete batch of detached items, or an empty batch on failure. */
  placements: readonly PreparedClipPlacement[];
} {
  const { preview, recipes } = buildPlacement(data, request);
  if (preview.blockers.length) return { preview, placements: [] };
  const placements: PreparedClipPlacement[] = [];
  for (const { track, item, interval, sourcePrefix } of recipes) {
    try {
      const copy = copyClipItem(data, item);
      copy.setStartTime(TimePosition.beats(interval.startBeat));
      if (interval.partial) {
        if (copy instanceof AudioClip && sourcePrefix)
          copy.editTiming(data.getScore().getTimeContext(), {
            kind: 'excerpt',
            ...sourcePrefix,
          });
        else copy.setSubjectiveDuration(TimeDuration.beats(interval.endBeat - interval.startBeat));
      }
      placements.push({ track, item: copy });
    } catch (error) {
      preview.blockers.push(
        `${track.getName()}. ${error instanceof Error ? error.message : String(error)}`,
      );
      return { preview, placements: [] };
    }
  }
  return { preview, placements };
}
