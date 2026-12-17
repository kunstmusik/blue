import { useCallback, useRef, useState, type DragEvent, type MouseEvent } from 'react';
import { toast } from 'sonner';
import {
  getLibraryTransferSourceType,
  type LibraryExactTransferTarget,
  type ScoreInsertionLocation,
} from '../../../../../../shared/unified-library';
import { useLibraryStore } from '../../../../../stores/library-store';
import { useSoundObjectClipboardIntent } from '../../../../../stores/sound-object-clipboard-intent';
import { containsNode } from '../../../../../utils/cross-realm-dom';
import {
  BLUE_LIBRARY_DRAG_MIME,
  readLibraryDragDescriptor,
} from '../../../../libraries/library-drag-drop';
import { DEFAULT_ROW_HEIGHT, type ScoreLayerSnapshot } from '../types';
import { findTimelineLayerAtY } from './score-timeline-gesture-utils';

type Position = { layerIndex: number; xBeats: number };
type Target = Extract<LibraryExactTransferTarget, { kind: 'score' }>;
type Marker = { x: number; y: number; height: number };

interface Options {
  layers: ScoreLayerSnapshot[];
  projectSessionId: number;
  projectRevision: number;
  scoreRootGroupId: string;
  scoreContainerPath: ScoreInsertionLocation['containerPath'];
  enabled: boolean;
  pixelsPerBeat: number;
  totalBeats: number;
  snap: (beats: number, direction: 'floor') => number;
}

// Both timeline canvases use the same preview/apply path. Keep pointer tracking
// local to the receiving canvas, including when the Score is in a popout.
export function useScoreLibraryTransfer({
  layers,
  projectSessionId,
  projectRevision,
  scoreRootGroupId,
  scoreContainerPath,
  enabled,
  pixelsPerBeat,
  totalBeats,
  snap,
}: Options) {
  const transfer = useLibraryStore((s) => s.transferToProject);
  const published = useLibraryStore((s) => s.clipboard);
  const intent = useSoundObjectClipboardIntent((s) => s.latest);
  // A Score copy can publish a second, single-object Library buffer. Keep the
  // original Score paste path for that selection, including multi-layer copies.
  const clipboard =
    intent?.kind === 'library' ? intent.clipboard : intent?.kind === 'score' ? null : published;
  const source =
    enabled && clipboard && getLibraryTransferSourceType(clipboard.source) === 'soundObject'
      ? clipboard.source
      : null;
  const lastTarget = useRef<Target | null>(null);
  const [marker, setMarker] = useState<Marker | null>(null);

  const buildTarget = useCallback(
    (layerIndex: number, xBeats: number): Target | null => {
      const layer = layers[layerIndex];
      if (!enabled || !layer) return null;
      return {
        kind: 'score',
        projectSessionId,
        projectRevision,
        location: {
          rootGroupId: scoreRootGroupId,
          containerPath: scoreContainerPath,
          layerId: layer.layerId,
          startTime: snap(Math.max(0, Math.min(totalBeats, xBeats)), 'floor'),
        },
        timeContextRevision: String(projectRevision),
      };
    },
    [
      enabled,
      layers,
      projectRevision,
      projectSessionId,
      scoreContainerPath,
      scoreRootGroupId,
      snap,
      totalBeats,
    ],
  );

  function locate(event: MouseEvent<HTMLDivElement>) {
    const rect = event.currentTarget.getBoundingClientRect();
    const hit = findTimelineLayerAtY(layers, event.clientY - rect.top, DEFAULT_ROW_HEIGHT);
    if (!hit) return null;
    const target = buildTarget(hit.layerIndex, (event.clientX - rect.left) / pixelsPerBeat);
    return (
      target && {
        target,
        x: target.location.startTime * pixelsPerBeat,
        y: hit.layerTop,
        height: hit.layer.height || DEFAULT_ROW_HEIGHT,
      }
    );
  }

  function rememberPointer(event: MouseEvent<HTMLDivElement>) {
    lastTarget.current = locate(event)?.target ?? null;
  }

  const paste = useCallback(
    (position?: Position | null) => {
      if (!source) return;
      const previous = lastTarget.current;
      // Resolve against the latest revision, preserving the pointed layer identity
      // across inserts and rejecting a different container or a removed layer.
      const location = previous?.location;
      const sameContainer =
        location &&
        previous.projectSessionId === projectSessionId &&
        location.rootGroupId === scoreRootGroupId &&
        location.containerPath.length === scoreContainerPath.length &&
        location.containerPath.every(
          (entry, i) =>
            entry.layerId === scoreContainerPath[i]?.layerId &&
            entry.objectIdentity === scoreContainerPath[i]?.objectIdentity,
        );
      const target = position
        ? buildTarget(position.layerIndex, position.xBeats)
        : sameContainer
          ? buildTarget(
              layers.findIndex((layer) => layer.layerId === location.layerId),
              location.startTime,
            )
          : null;
      if (
        !target ||
        target.projectSessionId !== projectSessionId ||
        target.location.rootGroupId !== scoreRootGroupId
      ) {
        toast.error('Point to an exact Score layer and time before pasting a Library item.');
        return;
      }
      void transfer({ kind: 'clipboard', source }, target);
    },
    [buildTarget, projectSessionId, scoreRootGroupId, scoreContainerPath, layers, source, transfer],
  );

  function handleDrag(event: DragEvent<HTMLDivElement>, dropping: boolean) {
    const data = event.dataTransfer;
    if (!data.types.includes(BLUE_LIBRARY_DRAG_MIME)) return false;
    const descriptor = readLibraryDragDescriptor(data);
    // Chromium protects the payload during hover. Require a valid SoundObject
    // descriptor at drop and locate again using the final pointer coordinates.
    const located = locate(event);
    const protectedHover = !dropping && !descriptor && data.getData(BLUE_LIBRARY_DRAG_MIME) === '';
    if (!located || (!protectedHover && descriptor?.libraryType !== 'soundObject')) {
      data.dropEffect = 'none';
      setMarker(null);
      return true;
    }
    event.preventDefault();
    event.stopPropagation();
    data.dropEffect = 'copy';
    lastTarget.current = located.target;
    if (dropping && descriptor) {
      setMarker(null);
      void transfer({ kind: 'drag', dragSessionId: descriptor.dragSessionId }, located.target);
    } else {
      setMarker(located);
      const scroller = event.currentTarget.closest('[data-library-autoscroll]');
      if (scroller) {
        const rect = scroller.getBoundingClientRect();
        if (event.clientY < rect.top + 24) scroller.scrollTop -= 16;
        else if (event.clientY > rect.bottom - 24) scroller.scrollTop += 16;
      }
    }
    return true;
  }

  function leave(event: DragEvent<HTMLDivElement>) {
    if (!containsNode(event.currentTarget, event.relatedTarget)) setMarker(null);
  }

  return { buildTarget, canPaste: !!source, paste, rememberPointer, handleDrag, leave, marker };
}

export function LibraryDropMarker({ marker }: { marker: Marker | null }) {
  if (!marker) return null;
  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute z-30 border-y border-app-accent bg-app-accent/10"
      style={{ left: 0, right: 0, top: marker.y, height: marker.height }}
    >
      <div
        className="absolute inset-y-0 w-0.5 bg-app-accent shadow-[0_0_0_1px_var(--color-app-bg)]"
        style={{ left: marker.x }}
      />
    </div>
  );
}
