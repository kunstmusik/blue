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
  const available = timelineRanges(source.getScore(), context, selected);
  for (const object of selectedObjects) {
    if (!available.has(object)) {
      throw new Error('Selected score object is not part of the current project');
    }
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
      if (filterPolyObject(sourceGroup, copiedGroup, selected, context))
        retainedGroups.push(copiedGroup);
      continue;
    }

    if (sourceGroup instanceof TrackLayerGroup && copiedGroup instanceof TrackLayerGroup) {
      if (filterTrackLayerGroup(sourceGroup, copiedGroup, selected))
        retainedGroups.push(copiedGroup);
    }
  }

  copiedScore.splice(0, copiedScore.length, ...retainedGroups);
  setRenderWindow(
    copy,
    selectedObjects.map((object) => available.get(object)!),
  );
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
): Map<ScoreObject, Range> {
  const ranges = new Map<ScoreObject, Range>();
  function visit(object: ScoreObject, place: (range: Range) => Range) {
    if (!selected.has(object) && !(object instanceof PolyObject)) return;
    const start = object.getStartTime().toBeats(context);
    const duration = object.getSubjectiveDuration().toBeats(context);
    ranges.set(object, place({ start, end: start + duration }));
    if (!(object instanceof PolyObject)) return;
    const span = childSpan(object, context);
    const behavior = object.getTimeBehavior();
    const point = object.getRepeatPoint()?.toBeats(context) ?? 0;
    const period = point > 0 ? point : span;
    const project = (range: Range) => {
      let { start: from, end: to } = range;
      if (behavior === TimeBehavior.SCALE && span > 0) {
        from *= duration / span;
        to *= duration / span;
      } else if (
        (behavior === TimeBehavior.REPEAT || behavior === TimeBehavior.REPEAT_CLASSIC) &&
        period > 0
      ) {
        const last = Math.max(0, Math.ceil((duration - from) / period) - 1);
        to = Math.min(
          duration,
          last * period + (behavior === TimeBehavior.REPEAT ? Math.min(period, to) : to),
        );
      }
      return place({ start: start + from, end: start + to });
    };
    for (const layer of object) for (const child of layer) visit(child, project);
  }
  for (const group of score) {
    if (group instanceof PolyObject || group instanceof TrackLayerGroup) {
      for (const layer of group) for (const object of layer) visit(object, (range) => range);
    }
  }
  return ranges;
}

function filterPolyObject(
  source: PolyObject,
  copy: PolyObject,
  selected: Set<ScoreObject>,
  context: TimeContext,
): boolean {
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
      !filterSoundLayer(sourceLayer, copyLayer, selected, context)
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
): boolean {
  for (let objectIndex = source.length - 1; objectIndex >= 0; objectIndex -= 1) {
    const sourceObject = source[objectIndex];
    const copyObject = copy[objectIndex];
    if (!sourceObject || !copyObject) {
      copy.splice(objectIndex, 1);
      continue;
    }

    if (selected.has(sourceObject)) {
      if (copyObject instanceof PolyObject) clearPolyObjectMuteSolo(copyObject);
      continue;
    }

    if (sourceObject instanceof PolyObject && copyObject instanceof PolyObject) {
      if (filterPolyObject(sourceObject, copyObject, selected, context)) continue;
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
  copy.setLoopRendering(false);
  copy.setRenderStartTime(start);
  copy.setRenderEndTime(end);
}
