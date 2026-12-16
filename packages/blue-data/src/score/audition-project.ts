import { BlueData } from '../blue-data';
import type { ScoreObject } from './score-object';
import { Track } from './track/track';
import { TrackLayerGroup } from './track/track-layer-group';
import { PolyObject } from '../sound-objects/poly-object';
import { SoundLayer } from '../sound-objects/sound-layer';
import { TimeBehavior } from '../sound-objects/time-behavior';
import type { TimeContext } from '../time/time-context';
import type { Score } from './score';
import type { LayerGroup } from './layers/layer-group';
import type { Layer } from './layers/layer';

/**
 * Creates the disposable project used by Java Blue's Audition ScoreObjects
 * action. The source graph is never mutated: BlueData.deepCopy() owns all
 * project state in the returned render document, then this helper removes
 * every score item that was not selected.
 * @throws If the selection is invalid or has no playable render range.
 */
export function createAuditionProjectCopy(
  source: BlueData,
  selectedObjects: readonly ScoreObject[],
): BlueData {
  if (selectedObjects.length === 0) {
    throw new Error('Audition requires at least one selected score object');
  }
  if (new Set(selectedObjects).size !== selectedObjects.length) {
    throw new Error('Audition selection contains duplicate score objects');
  }

  const selected = new Set(selectedObjects);
  const context = source.getScore().getTimeContext();
  const { ranges, found, overhangs } = timelineRanges(source.getScore(), context, selected);
  if (found.size !== selected.size) {
    throw new Error('Selected score object is not part of the current project');
  }

  const copy = source.deepCopy() as BlueData;
  const retainedGroups: LayerGroup<Layer>[] = [];
  const sourceScore = source.getScore();
  const copiedScore = copy.getScore();

  for (let index = 0; index < sourceScore.length; index += 1) {
    const sourceGroup = sourceScore[index];
    const copiedGroup = copiedScore[index];
    if (!sourceGroup || !copiedGroup) continue;

    if (sourceGroup instanceof PolyObject && copiedGroup instanceof PolyObject) {
      if (filterPolyObject(sourceGroup, copiedGroup, selected, context, overhangs))
        retainedGroups.push(copiedGroup);
      continue;
    }

    if (sourceGroup instanceof TrackLayerGroup && copiedGroup instanceof TrackLayerGroup) {
      if (filterTrackLayerGroup(sourceGroup, copiedGroup, selected))
        retainedGroups.push(copiedGroup);
    }
  }

  copiedScore.splice(0, copiedScore.length, ...retainedGroups);
  setRenderWindow(copy, ranges);
  return copy;
}

interface Range {
  start: number;
  end: number;
}

// Use the original time context and extents before removing siblings. Running
// unselected scripts or generators to discover their note lengths is unsafe.
function childSpan(parent: PolyObject, context: TimeContext): number {
  let span = 0;
  for (const layer of parent)
    for (const object of layer) {
      span = Math.max(
        span,
        object.getStartTime().toBeats(context) + object.getSubjectiveDuration().toBeats(context),
      );
    }
  return span;
}

function timelineRanges(
  score: Score,
  context: TimeContext,
  selected: Set<ScoreObject>,
): { ranges: Range[]; found: Set<ScoreObject>; overhangs: Map<PolyObject, number> } {
  const found = new Set<ScoreObject>();
  const overhangs = new Map<PolyObject, number>();
  function visit(object: ScoreObject, keepOccurrences: boolean, before: number): Range[] {
    const isSelected = selected.has(object);
    if (!isSelected && !(object instanceof PolyObject)) return [];
    const start = object.getStartTime().toBeats(context);
    const duration = object.getSubjectiveDuration().toBeats(context);
    const ranges: Range[] = [];
    if (isSelected) {
      found.add(object);
      if (before === Infinity || start < before) ranges.push({ start, end: start + duration });
    }
    if (!(object instanceof PolyObject)) return ranges;

    const span = childSpan(object, context);
    const behavior = object.getTimeBehavior();
    const point = object.getRepeatPoint()?.toBeats(context) ?? 0;
    const period = span > 0 && point > 0 ? point : span;
    const clip = behavior === TimeBehavior.REPEAT;
    const repeats = period > 0 && (clip || behavior === TimeBehavior.REPEAT_CLASSIC);
    const scale = behavior === TimeBehavior.SCALE && span > 0 ? duration / span : 1;
    const localLimit = scale > 0 ? (before - start) / scale : Infinity;
    let childLimit = localLimit;
    if (repeats) {
      if (clip) childLimit = Math.min(childLimit, period, duration);
      else if (duration <= period) childLimit = Math.min(childLimit, duration);
    }
    let children: Range[] = [];
    for (const layer of object)
      for (const child of layer)
        for (const range of visit(child, keepOccurrences || repeats, childLimit)) {
          children.push(range);
        }

    if (repeats && children.length > 0) {
      children = repeatRanges(children, period, duration, clip, keepOccurrences, localLimit);
    }
    let latest = start + duration;
    for (const range of children) {
      const end = start + scale * range.end;
      ranges.push({ start: start + scale * range.start, end });
      latest = Math.max(latest, end);
    }
    if (latest > start + duration) overhangs.set(object, latest);
    return ranges;
  }
  const ranges: Range[] = [];
  for (const group of score) {
    if (group instanceof PolyObject || group instanceof TrackLayerGroup) {
      for (const layer of group)
        for (const object of layer)
          for (const range of visit(object, false, Infinity)) ranges.push(range);
    }
  }
  return { ranges, found, overhangs };
}

// Match repeated floating-point addition without visiting every cycle. Between
// consecutive powers of two the spacing of representable values is constant.
// Once two increments agree (including ties to even), the same rounded step
// repeats until the next power of two. Leave the boundary steps to the loop.
function advanceFullCycles(offset: number, period: number, duration: number): number {
  const next = offset + period;
  const step = next - offset;
  if (offset === 0 || step === 0 || next + period - next !== step) return next;
  const power = 2 ** Math.floor(Math.log2(offset));
  if (power > offset) return next; // log2 can round up near a power of two.
  const boundary = Math.min(duration, 2 * power);
  const steps = Math.floor((boundary - offset) / step) - 2;
  return steps > 1 ? offset + steps * step : next;
}

// Apply the renderer's clipped and classic repeat rules to the selected object spans.
function repeatRanges(
  source: Range[],
  period: number,
  duration: number,
  clip: boolean,
  keepOccurrences: boolean,
  before: number,
): Range[] {
  if (!Number.isFinite(period) || !Number.isFinite(duration)) {
    throw new Error('Selected score objects do not have a finite render range');
  }
  const finalCycle = Math.max(0, Math.ceil(duration / period) - 1);
  if (!Number.isSafeInteger(finalCycle)) {
    throw new Error('Selected score objects have a repeat period too small for their duration');
  }
  source.sort((a, b) => a.start - b.start);
  const firstStart = source[0]!.start;
  if (clip && firstStart >= Math.min(period, duration)) return [];

  const ranges: Range[] = [];
  function appendCycle(offset: number, cycleEnd: number, full: boolean) {
    for (const range of source) {
      const start = offset + range.start;
      const end = offset + range.end;
      if (start >= before || (clip && start >= cycleEnd)) break;
      // Classic repeats preserve overhangs in full cycles and stop at the
      // first range that cannot fit in the final cycle.
      if (!clip && !full && range.end > cycleEnd - offset) break;
      ranges.push({ start, end: clip ? Math.min(end, cycleEnd) : end });
    }
  }

  let offset = 0;
  let lastFull = 0;
  while (offset + period < duration && offset + firstStart < before) {
    if (keepOccurrences || offset === 0) appendCycle(offset, offset + period, true);
    lastFull = offset;
    const next = keepOccurrences ? offset + period : advanceFullCycles(offset, period, duration);
    if (next <= offset) {
      throw new Error('Selected score objects have a repeat period too small for their duration');
    }
    offset = next;
  }
  // Without an enclosing repeat, the first and last full cycles determine
  // the bounds of all full cycles. Keep the final cycle for either behavior.
  if (!keepOccurrences && lastFull > 0) appendCycle(lastFull, lastFull + period, true);
  if (offset + firstStart < before && (!clip || offset < duration)) {
    appendCycle(offset, duration, false);
  }
  return ranges;
}

function filterPolyObject(
  source: PolyObject,
  copy: PolyObject,
  selected: Set<ScoreObject>,
  context: TimeContext,
  overhangs: ReadonlyMap<PolyObject, number>,
): boolean {
  const end = overhangs.get(source);
  if (end !== undefined) copy.setAuditionRenderEnd(end);
  if (selected.has(source)) {
    clearPolyObjectMuteSolo(copy);
    return true;
  }

  if (source.getTimeBehavior() !== TimeBehavior.NONE)
    copy.setAuditionSourceDuration(childSpan(source, context));
  for (let layerIndex = source.length - 1; layerIndex >= 0; layerIndex -= 1) {
    const sourceLayer = source[layerIndex];
    const copyLayer = copy[layerIndex];
    if (
      !sourceLayer ||
      !copyLayer ||
      !filterSoundLayer(sourceLayer, copyLayer, selected, context, overhangs)
    ) {
      copy.removeLayers(layerIndex, layerIndex);
      continue;
    }
    copyLayer.setMuted(false);
    copyLayer.setSolo(false);
  }

  return copy.length > 0;
}

function filterSoundLayer(
  source: SoundLayer,
  copy: SoundLayer,
  selected: Set<ScoreObject>,
  context: TimeContext,
  overhangs: ReadonlyMap<PolyObject, number>,
): boolean {
  for (let objectIndex = source.length - 1; objectIndex >= 0; objectIndex -= 1) {
    const sourceObject = source[objectIndex];
    const copyObject = copy[objectIndex];
    if (!sourceObject || !copyObject) {
      copy.splice(objectIndex, 1);
      continue;
    }

    if (sourceObject instanceof PolyObject && copyObject instanceof PolyObject) {
      if (filterPolyObject(sourceObject, copyObject, selected, context, overhangs)) continue;
    } else if (selected.has(sourceObject)) {
      continue;
    }

    copy.splice(objectIndex, 1);
  }
  return copy.length > 0;
}

function filterTrackLayerGroup(
  source: TrackLayerGroup,
  copy: TrackLayerGroup,
  selected: Set<ScoreObject>,
): boolean {
  for (let trackIndex = source.length - 1; trackIndex >= 0; trackIndex -= 1) {
    const sourceTrack = source[trackIndex];
    const copyTrack = copy[trackIndex];
    if (!sourceTrack || !copyTrack || !filterTrack(sourceTrack, copyTrack, selected)) {
      copy.removeLayers(trackIndex, trackIndex);
      continue;
    }
    copyTrack.setMuted(false);
    copyTrack.setSolo(false);
  }
  return copy.length > 0;
}

function filterTrack(source: Track, copy: Track, selected: Set<ScoreObject>): boolean {
  for (let objectIndex = source.length - 1; objectIndex >= 0; objectIndex -= 1) {
    const sourceObject = source[objectIndex];
    const copyObject = copy[objectIndex];
    if (!sourceObject || !copyObject || !selected.has(sourceObject)) {
      copy.splice(objectIndex, 1);
      continue;
    }
    if (copyObject instanceof PolyObject) clearPolyObjectMuteSolo(copyObject);
  }
  return copy.length > 0;
}

function clearPolyObjectMuteSolo(polyObject: PolyObject): void {
  for (const layer of polyObject) {
    layer.setMuted(false);
    layer.setSolo(false);
    for (const object of layer) {
      if (object instanceof PolyObject) clearPolyObjectMuteSolo(object);
    }
  }
}

function setRenderWindow(copy: BlueData, ranges: readonly Range[]): void {
  if (ranges.length === 0) {
    throw new Error('Selected score objects have no playable render range');
  }

  let start = Infinity;
  let end = -Infinity;
  for (const range of ranges) {
    start = Math.min(start, range.start);
    end = Math.max(end, range.end);
  }

  if (!Number.isFinite(start) || !Number.isFinite(end)) {
    throw new Error('Selected score objects do not have a finite render range');
  }

  if (copy.getMixer().isEnabled()) end += copy.getMixer().getExtraRenderTime();
  if (end <= start) throw new Error('Selected score objects have no playable render range');
  copy.setLoopRendering(false);
  copy.setRenderStartTime(start);
  copy.setRenderEndTime(end);
}
