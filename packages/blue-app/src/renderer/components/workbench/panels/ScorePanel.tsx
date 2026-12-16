import { useRef, useCallback, useState, useEffect, useLayoutEffect, useMemo } from 'react';
import { toast } from 'sonner';
import { PopoutContextMenuPortal, portalEventIsolationProps } from '../../../hooks/host-portals';
import { useHostDocument } from '../../../hooks/use-host-document';
import { isEventInsidePortalPopup } from '../../../utils/cross-realm-dom';
import { cn } from '../../../lib/cn';
import * as ContextMenu from '@radix-ui/react-context-menu';
import { Check, ChevronRight, ChevronDown, ChevronLeft, Plus } from 'lucide-react';
import { getProjectDocumentRevision, useProjectStore } from '../../../stores/project-store';
import type {
  ScoreDocumentSnapshot,
  ScoreLayerGroupSnapshot,
  ScoreRowObjectSnapshot,
  PolyObjectLayerGroupSnapshot,
} from './score/types';
import { DEFAULT_ROW_HEIGHT } from './score/types';
import { computePatternExtentBeats } from './score/layer-groups/patterns-timeline-utils';
import type {
  TempoMapPatch,
  MeterMapPatch,
  NoteProcessorChainSnapshot,
  ScoreAutomationPatch,
} from '../../../../shared/project-editor';
import { effectiveTrackLayerMuteSoloMode } from '../../../../shared/project-editor';
import {
  type SnapValueName,
  DEFAULT_LAYER_COLOR,
  formatLayerColorToHex,
  normalizeLayerColor,
} from '@blue/data';
import type { RulerConfigChanges } from './score/RulerConfigDialog';
import SplitPane from './orchestra/SplitPane';
import ScoreToolbar from './score/ScoreToolbar';
import RulerConfigDialog from './score/RulerConfigDialog';
import ScoreSettingsDialog from './score/ScoreSettingsDialog';
import ScoreManagerDialog from './score/ScoreManagerDialog';
import AutomationTargetMenu from './score/automation/AutomationTargetMenu';
import TempoMapEditorDialog from './score/TempoMapEditorDialog';
import MeterMapEditorDialog from './score/MeterMapEditorDialog';
import ColumnHeader from './score/ColumnHeader';
import LayerPanel from './score/LayerPanel';
import { useScorePathState } from './score/useScorePathState';
import { useScoreWheelZoom, computePixelsPerBeat } from './score/useScoreWheelZoom';
import type { ProjectDocumentCommitMetadata } from '../../../../shared/project-history';
import {
  useScoreSelectionStore,
  projectScoreLayerGroupsWithGesture,
} from '../../../stores/score-selection-store';
import { attachHostGesture } from '../../../lib/host-gesture';
import { useMidiRoutingStore } from '../../../stores/midi-routing-store';
import { useLayerSelectionStore } from '../../../stores/layer-selection-store';
import { useScoreRulerSelection } from './score/useScoreRulerSelection';
import { ScorePlaybackAutoFollow } from './score/use-live-time-pointer-beats';
import {
  selectPreparingAudition,
  usePlaybackDisplayTicker,
  usePlaybackStore,
} from '../../../stores/playback-store';
import ScoreOverlayLines from './score/ScoreOverlayLines';
import {
  createScoreViewportScrollStore,
  ScoreViewportScrollProvider,
} from './score/score-viewport-scroll';
import NoteProcessorChainDialog from './score-object/note-processors/NoteProcessorChainDialog';
import TrackInstrumentControl from './score/TrackInstrumentControl';
import ColorPickerButton from '../../ColorPicker';
import PatternLayerHeader from './score/PatternLayerHeader';
import LayerRemovalConfirmationDialog from './score/LayerRemovalConfirmationDialog';
import { buildApplyLayerColorToAllClipsPatch } from './score/score-color-actions';
import {
  buildLayerRemovalPlan,
  buildSelectionKey,
  createMoveLayerRangePatch,
  createRemoveLayerRangesPatch,
  deriveSelectedLayerRanges,
  flattenVisibleLayers,
  getLayerOperationAvailability,
  getLayerSelectionId,
  getPushDisabledReasonLabel,
  type LayerRemovalPlan,
  type VisibleLayerRef,
  getLayerHeightStatus,
} from './score/layer-selection-utils';
import { LayerHeightResizeHandle } from './score/LayerHeightResizeHandle';
import {
  useLayerHeightResize,
  LayerHeightResizeContext,
  useLayerHeightResizeContext,
} from './score/useLayerHeightResize';
import { LayerHeightCustomDialog } from './score/LayerHeightCustomDialog';
import { LayerHeightContextMenuSub } from './score/LayerHeightContextMenu';

type ChainDialogTarget =
  | { scope: 'soundLayer'; groupId: string; layerIndex: number }
  | { scope: 'track'; groupId: string; trackId: string; layerIndex: number }
  | { scope: 'layerGroup'; groupId: string }
  | { scope: 'rootScore' };

function ChainDialogWrapper({
  target,
  onClose,
}: {
  target: ChainDialogTarget;
  onClose: () => void;
}) {
  const applyProjectDocumentPatch = useProjectStore((s) => s.applyProjectDocumentPatch);
  const score = useProjectStore((s) => s.score);
  const projectSessionId = useProjectStore((s) => s.sessionId);
  const projectRevision = getProjectDocumentRevision();

  const title =
    target.scope === 'rootScore'
      ? 'Root Score - Note Processors'
      : target.scope === 'layerGroup'
        ? 'Layer Group - Note Processors'
        : `Layer ${target.layerIndex + 1} - Note Processors`;

  const emptyChain: NoteProcessorChainSnapshot = {
    processors: [],
    hasUnsupportedProcessors: false,
    hasDeferredProcessors: false,
  };

  let existingChain: NoteProcessorChainSnapshot | undefined;
  if (target.scope === 'rootScore') {
    existingChain = score.rootNoteProcessorChain;
  } else if (target.scope === 'layerGroup') {
    const group = score.layerGroups.find((g) => g.groupId === target.groupId);
    existingChain = group?.noteProcessorChain;
  } else if (target.scope === 'track') {
    const group = score.layerGroups.find(
      (g) => g.groupId === target.groupId && g.groupType === 'track',
    );
    existingChain = group?.layers.find(
      (layer) => layer.layerId === target.trackId,
    )?.noteProcessorChain;
  } else {
    const group = score.layerGroups.find((g) => g.groupId === target.groupId);
    const layer = group?.layers[target.layerIndex];
    existingChain = layer?.noteProcessorChain;
  }

  const chain = existingChain ?? emptyChain;

  const handleCommit = useCallback(
    (updated: NoteProcessorChainSnapshot) => {
      if (target.scope === 'soundLayer') {
        void applyProjectDocumentPatch({
          score: {
            type: 'replaceScopedNoteProcessorChain',
            scope: 'soundLayer',
            groupId: target.groupId,
            layerIndex: target.layerIndex,
            chain: updated,
          },
        });
      } else if (target.scope === 'track') {
        void applyProjectDocumentPatch({
          score: {
            type: 'replaceTrackNoteProcessorChain',
            track: {
              rootGroupId: target.groupId,
              trackId: target.trackId,
              projectSessionId,
              projectRevision,
            },
            chain: updated,
          },
        });
      } else if (target.scope === 'layerGroup') {
        void applyProjectDocumentPatch({
          score: {
            type: 'replaceScopedNoteProcessorChain',
            scope: 'layerGroup',
            groupId: target.groupId,
            chain: updated,
          },
        });
      } else {
        void applyProjectDocumentPatch({
          score: { type: 'replaceScopedNoteProcessorChain', scope: 'rootScore', chain: updated },
        });
      }
    },
    [target, applyProjectDocumentPatch, projectRevision, projectSessionId],
  );

  return (
    <NoteProcessorChainDialog
      title={title}
      chain={chain}
      onClose={onClose}
      onCommit={handleCommit}
    />
  );
}

type ScoreMode = 'score' | 'singleLine' | 'multiLine';

const GROUP_SPACER = 36;

export default function ScorePanel() {
  const hostDocument = useHostDocument();
  const loaded = useProjectStore((s) => s.loaded);
  const score = useProjectStore((s) => s.score);
  const sessionId = useProjectStore((s) => s.sessionId);
  const transport = useProjectStore((s) => s.transport);
  const scoreMode = useProjectStore((s) => s.score);
  const mixerEnabled = useProjectStore((s) => s.mixer?.enabled ?? true);
  const legacyNotice = useProjectStore((s) => s.mixer?.legacyActiveChannelStateNotice ?? false);
  const setTrackHeaderMode = useProjectStore((s) => s.setTrackHeaderMode);
  const lastScorePatch = useProjectStore((s) => s.lastScorePatch);
  const flushPendingPatches = useProjectStore((s) => s.flushPendingPatches);

  const [mode, setMode] = useState<ScoreMode>('score');
  const [snapEnabled, setSnapEnabled] = useState(score.timeState.snapEnabled);
  const [snapValue, setSnapValue] = useState<SnapValueName>(
    score.timeState.snapValue as SnapValueName,
  );
  const [rulerDialogOpen, setRulerDialogOpen] = useState(false);
  const [scoreSettingsOpen, setScoreSettingsOpen] = useState(false);
  const [manageDialogOpen, setManageDialogOpen] = useState(false);
  const [tempoMapEditorOpen, setTempoMapEditorOpen] = useState(false);
  const [meterMapEditorOpen, setMeterMapEditorOpen] = useState(false);
  const [chainDialogTarget, setChainDialogTarget] = useState<ChainDialogTarget | null>(null);

  const [timeState, setTimeState] = useState(score.timeState);

  const {
    session,
    scrollContainerRef,
    navigateToGroup,
    navigateToRoot,
    navigateToSegment,
    resetSession,
  } = useScorePathState();

  useEffect(() => {
    useScoreSelectionStore.getState().clearSelection();
  }, [session.activeGroupId]);

  useEffect(() => {
    setTimeState(score.timeState);
    setSnapEnabled(score.timeState.snapEnabled);
    setSnapValue(score.timeState.snapValue as SnapValueName);
  }, [score.timeState]);

  // Snap toggle/value are part of the project's TimeState (Java parity). Persist
  // them through an updateTimeState patch so they survive the canonical project
  // refresh that follows automation/score edits (otherwise the local toggle is
  // clobbered back to the document's previous value).
  const handleSnapToggle = useCallback((enabled: boolean) => {
    setSnapEnabled(enabled);
    void useProjectStore.getState().applyProjectDocumentPatch({
      score: { type: 'updateTimeState', patch: { snapEnabled: enabled } },
    });
  }, []);

  const handleSnapValueChange = useCallback((value: SnapValueName) => {
    setSnapValue(value);
    void useProjectStore.getState().applyProjectDocumentPatch({
      score: { type: 'updateTimeState', patch: { snapValue: value } },
    });
  }, []);

  useEffect(() => {
    resetSession();
  }, [sessionId, resetSession]);

  useEffect(() => {
    const handler = () => setTempoMapEditorOpen(true);
    window.addEventListener('blue-edit-tempo-map', handler);
    return () => window.removeEventListener('blue-edit-tempo-map', handler);
  }, []);

  useEffect(() => {
    const handler = () => setMeterMapEditorOpen(true);
    window.addEventListener('blue-edit-meter-map', handler);
    return () => window.removeEventListener('blue-edit-meter-map', handler);
  }, []);

  const leftHeaderRef = useRef<HTMLDivElement>(null);
  const getCopyFocusFallback = useCallback(
    () =>
      scrollContainerRef.current?.querySelector<HTMLElement>('[data-track-item-actions]') ??
      leftHeaderRef.current,
    [scrollContainerRef],
  );
  const timelineHeaderRef = useRef<HTMLDivElement>(null);
  const [nestedSnapshot, setNestedSnapshot] = useState<PolyObjectLayerGroupSnapshot | null>(null);
  const [viewportScrollStore] = useState(() => createScoreViewportScrollStore());
  const [containerWidth, setContainerWidth] = useState(0);

  // Follow-navigation provenance (FR-007): programmatic horizontal writes
  // record their expected target per scroll surface so the scroll events they
  // induce are consumed instead of being classified as user navigation.
  const expectedHorizontalScrollsRef = useRef<{ body: number | null; header: number | null }>({
    body: null,
    header: null,
  });
  const lastScrollPositionsRef = useRef<{
    body: { left: number; top: number } | null;
    header: { left: number; top: number } | null;
  }>({ body: null, header: null });

  /**
   * Classifies a native scroll event on one of the two horizontal scroll
   * surfaces. Matching an expected automatic target consumes it; an otherwise
   * unexplained horizontal delta is user navigation and suspends active
   * follow. Vertical-only movement never suspends (FR-008).
   */
  const classifyHorizontalScroll = useCallback((source: 'body' | 'header', el: HTMLElement) => {
    // Before any scroll event, both surfaces sit at the origin.
    const last = lastScrollPositionsRef.current[source] ?? { left: 0, top: 0 };
    const next = { left: el.scrollLeft, top: el.scrollTop };
    lastScrollPositionsRef.current[source] = next;

    const expected = expectedHorizontalScrollsRef.current[source];
    if (expected !== null && Math.abs(next.left - expected) < 1) {
      expectedHorizontalScrollsRef.current[source] = null;
      return;
    }

    if (next.left === last.left) {
      return;
    }

    const playback = usePlaybackStore.getState();
    if (playback.isPlaying && playback.followPlayback) {
      playback.suspendFollowForSession();
    }
  }, []);

  /** Marks an unmatched horizontal delta as explicit user navigation. */
  const suspendForUserNavigation = useCallback(() => {
    const playback = usePlaybackStore.getState();
    if (playback.isPlaying && playback.followPlayback) {
      playback.suspendFollowForSession();
    }
  }, []);

  /**
   * Records a programmatic horizontal scroll target so the scroll events it
   * induces on both surfaces are consumed rather than suspending follow.
   */
  const markExpectedHorizontalScroll = useCallback((nextScrollLeft: number) => {
    expectedHorizontalScrollsRef.current = { body: nextScrollLeft, header: nextScrollLeft };
  }, []);

  const synchronizeHorizontalScroll = useCallback(
    (nextScrollLeft: number) => {
      const timeline = scrollContainerRef.current;
      const header = timelineHeaderRef.current;

      if (timeline && timeline.scrollLeft !== nextScrollLeft) {
        timeline.scrollLeft = nextScrollLeft;
      }

      const resolvedScrollLeft = timeline?.scrollLeft ?? nextScrollLeft;
      if (header && header.scrollLeft !== resolvedScrollLeft) {
        header.scrollLeft = resolvedScrollLeft;
      }
      viewportScrollStore.setScrollLeft(resolvedScrollLeft);
    },
    [scrollContainerRef, viewportScrollStore],
  );

  const applyProgrammaticHorizontalScroll = useCallback(
    (nextScrollLeft: number) => {
      markExpectedHorizontalScroll(nextScrollLeft);
      synchronizeHorizontalScroll(nextScrollLeft);
    },
    [markExpectedHorizontalScroll, synchronizeHorizontalScroll],
  );

  /**
   * Scroll-origin callback for wheel/gesture handling: cursor-anchored and
   * pinch zoom reposition the viewport without suspending follow (FR-008),
   * while Shift+wheel horizontal movement is user navigation (FR-005).
   */
  const handleWheelScrollOrigin = useCallback(
    (origin: 'user-navigation' | 'view-scale', expectedScrollLeft?: number) => {
      if (origin === 'view-scale' && typeof expectedScrollLeft === 'number') {
        markExpectedHorizontalScroll(expectedScrollLeft);
        return;
      }
      suspendForUserNavigation();
    },
    [markExpectedHorizontalScroll, suspendForUserNavigation],
  );

  const activeSegment = session.segments[session.segments.length - 1];

  useEffect(() => {
    const activeGroupId = activeSegment?.groupId;
    const activeLocation = activeSegment?.location;

    if (!activeGroupId || !activeLocation) {
      setNestedSnapshot(null);
      return;
    }

    let cancelled = false;
    void (async () => {
      try {
        await flushPendingPatches();
        const snap = await window.blueAPI.getNestedPolyObjectSnapshot(activeLocation);
        if (!cancelled) {
          setNestedSnapshot(snap);
        }
      } catch {
        if (!cancelled) {
          setNestedSnapshot(null);
        }
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [activeSegment?.groupId, activeSegment?.location, lastScorePatch, flushPendingPatches]);

  const effectiveLayerGroups: ScoreLayerGroupSnapshot[] =
    session.activeGroupId && nestedSnapshot ? [nestedSnapshot] : score.layerGroups;

  const scopeKey = `${sessionId}:${session.activeGroupId ?? 'root'}`;
  const initialVisibleLayers = useMemo(
    () => flattenVisibleLayers(effectiveLayerGroups, scopeKey),
    [effectiveLayerGroups, scopeKey],
  );

  const selectedKeys = useLayerSelectionStore((state) => state.selectedKeys);
  const layerHeightResize = useLayerHeightResize({
    layerGroups: effectiveLayerGroups,
    scopeGroupId: session.activeGroupId ?? null,
    projectSessionId: sessionId,
    projectRevision: getProjectDocumentRevision(),
    visibleLayers: initialVisibleLayers,
    selectedKeys,
    scrollContainerRef,
    hostDocument,
  });

  const gestureProjection = useScoreSelectionStore((state) => state.gestureProjection);

  const displayLayerGroups = useMemo(() => {
    return projectScoreLayerGroupsWithGesture(
      layerHeightResize.projectedLayerGroups,
      gestureProjection,
    );
  }, [layerHeightResize.projectedLayerGroups, gestureProjection]);

  const visibleLayers = initialVisibleLayers;

  useEffect(() => {
    useLayerSelectionStore.getState().reconcile(scopeKey, visibleLayers);
  }, [scopeKey, visibleLayers]);

  const pixelsPerBeat = computePixelsPerBeat(timeState.zoomIterations);

  useScoreWheelZoom(
    scrollContainerRef,
    timelineHeaderRef,
    timeState.zoomIterations,
    pixelsPerBeat,
    loaded,
    setTimeState,
    displayLayerGroups,
    handleWheelScrollOrigin,
    layerHeightResize.phase !== 'idle',
    layerHeightResize.commitAbsoluteHeight,
  );

  // Track the scroll container width so totalBeats can fill the visible area when zoomed out.
  useLayoutEffect(() => {
    if (!loaded) {
      viewportScrollStore.setContainerWidth(0);
      viewportScrollStore.setScrollLeft(0);
      return;
    }
    const update = () => {
      const width =
        scrollContainerRef.current?.clientWidth || timelineHeaderRef.current?.clientWidth || 0;
      if (width > 0) {
        viewportScrollStore.setContainerWidth(width);
        setContainerWidth((prev) => (prev === width ? prev : width));
      }
    };
    update();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(update);
    if (scrollContainerRef.current) observer.observe(scrollContainerRef.current);
    if (timelineHeaderRef.current) observer.observe(timelineHeaderRef.current);
    return () => observer.disconnect();
  }, [loaded, sessionId, scrollContainerRef, viewportScrollStore]);

  const visibleBeats = containerWidth > 0 ? containerWidth / pixelsPerBeat : 0;
  const totalBeats = Math.max(computeTotalBeats(effectiveLayerGroups), visibleBeats);
  const initialTempo = transport.tempoMap.points[0]?.tempo ?? 60;

  const isRootTimeline = !session.activeGroupId;

  const activeHeightTarget =
    layerHeightResize.activeTarget ?? layerHeightResize.activeTargets[0] ?? null;
  const activeHeightValue = activeHeightTarget
    ? (layerHeightResize.projectedHeights.get(
        `${activeHeightTarget.groupId}:${activeHeightTarget.layerIndex}`,
      ) ?? activeHeightTarget.initialHeight)
    : null;

  const { handleMouseDown: rulerMouseDown } = useScoreRulerSelection({
    pixelsPerBeat,
    totalBeats,
    snapEnabled,
    snapValue,
    meterMap: transport.meterMap,
    rootTimelineOnly: isRootTimeline,
    scrollContainerRef,
    tempo: initialTempo,
    tempoMap: transport.tempoMap,
    smpteFrameRate: timeState.smpteFrameRate || 24,
    sampleRate: transport.sampleRate,
    onUserNavigation: suspendForUserNavigation,
  });

  const isPlaying = usePlaybackStore((s) => s.isPlaying);
  const stopAuditioning = usePlaybackStore((s) => s.stopAuditioning);
  const scrollToBeatTarget = useProjectStore((s) => s.scrollToBeatTarget);
  const clearScrollTarget = useProjectStore((s) => s.setScrollToBeatTarget);

  usePlaybackDisplayTicker(isPlaying);

  useEffect(() => {
    if (scrollToBeatTarget == null || !scrollContainerRef.current) return;
    const pointerPixel = scrollToBeatTarget * pixelsPerBeat;
    const w = scrollContainerRef.current.clientWidth;
    const newX = Math.max(0, pointerPixel - w / 8);
    // Marker/rewind navigation is explicit user navigation even though the
    // resulting scroll is applied programmatically (FR-005).
    suspendForUserNavigation();
    applyProgrammaticHorizontalScroll(newX);
    clearScrollTarget(null);
  }, [
    scrollToBeatTarget,
    pixelsPerBeat,
    scrollContainerRef,
    clearScrollTarget,
    applyProgrammaticHorizontalScroll,
    suspendForUserNavigation,
  ]);

  useLayoutEffect(() => {
    const timeline = scrollContainerRef.current;
    if (!loaded || !timeline) {
      viewportScrollStore.setScrollLeft(0);
      lastScrollPositionsRef.current = { body: null, header: null };
      expectedHorizontalScrollsRef.current = { body: null, header: null };
      return;
    }
    // Body/header alignment after layout changes is layout-sync, never user
    // navigation; consume the events it induces on both surfaces.
    markExpectedHorizontalScroll(timeline.scrollLeft);
    synchronizeHorizontalScroll(timeline.scrollLeft);
  }, [
    loaded,
    sessionId,
    session.activeGroupId,
    pixelsPerBeat,
    totalBeats,
    scrollContainerRef,
    synchronizeHorizontalScroll,
    markExpectedHorizontalScroll,
    viewportScrollStore,
  ]);

  const handleTimelineScroll = useCallback(() => {
    const timeline = scrollContainerRef.current;
    const left = leftHeaderRef.current;
    if (timeline) {
      if (left) left.scrollTop = timeline.scrollTop;
      classifyHorizontalScroll('body', timeline);
      // Aligning the header below writes horizontally; mark it expected so
      // the induced header scroll event is not classified as navigation.
      expectedHorizontalScrollsRef.current.header = timeline.scrollLeft;
      synchronizeHorizontalScroll(timeline.scrollLeft);
    }
  }, [scrollContainerRef, synchronizeHorizontalScroll, classifyHorizontalScroll]);

  // Clicking the empty score background (the scroll container showing through
  // below the last layer row, when there are fewer layers than the viewport)
  // deselects and starts a marquee selection, mirroring the per-group canvas
  // marquee but anchored at the scroll-content origin so it can select objects
  // in any group. Only fires when the click lands directly on the background
  // (target === currentTarget); clicks on rows/objects hit the child canvases.
  const [bgMarquee, setBgMarquee] = useState<{
    startClientX: number;
    startClientY: number;
    endClientX: number;
    endClientY: number;
    additive: boolean;
  } | null>(null);
  const bgMarqueeRef = useRef(bgMarquee);
  bgMarqueeRef.current = bgMarquee;
  const baselineSelectionRef = useRef<Array<{
    objectId: string;
    editorTarget?: ScoreRowObjectSnapshot['editorTarget'];
  }> | null>(null);
  const bgMarqueeDisposerRef = useRef<(() => void) | null>(null);

  const contentXY = useCallback(
    (clientX: number, clientY: number) => {
      const el = scrollContainerRef.current;
      if (!el) return { x: 0, y: 0 };
      const rect = el.getBoundingClientRect();
      return { x: clientX - rect.left + el.scrollLeft, y: clientY - rect.top + el.scrollTop };
    },
    [scrollContainerRef],
  );

  const handleBgMarqueeMove = useCallback((clientX: number, clientY: number) => {
    setBgMarquee((prev) => (prev ? { ...prev, endClientX: clientX, endClientY: clientY } : prev));
  }, []);

  const handleBgMarqueeCancel = useCallback(() => {
    setBgMarquee(null);
    if (baselineSelectionRef.current) {
      useScoreSelectionStore.getState().setSelection(baselineSelectionRef.current);
      baselineSelectionRef.current = null;
    }
  }, []);

  const handleBgMarqueeUp = useCallback(() => {
    const m = bgMarqueeRef.current;
    setBgMarquee(null);
    baselineSelectionRef.current = null;
    if (!m) return;
    const start = contentXY(m.startClientX, m.startClientY);
    const end = contentXY(m.endClientX, m.endClientY);
    const left = Math.min(start.x, end.x);
    const right = Math.max(start.x, end.x);
    const top = Math.min(start.y, end.y);
    const bottom = Math.max(start.y, end.y);
    // A click without movement (zero-area rect) is just a deselect, already done.
    if (right - left < 1 && bottom - top < 1) return;

    const startBeats = left / pixelsPerBeat;
    const endBeats = right / pixelsPerBeat;
    const hitItems: Array<{
      objectId: string;
      editorTarget: ScoreRowObjectSnapshot['editorTarget'];
    }> = [];
    let groupYOff = 0;
    for (const lg of displayLayerGroups) {
      for (const layer of lg.layers) {
        const h = layer.height || DEFAULT_ROW_HEIGHT;
        const layerTop = groupYOff;
        const layerBottom = groupYOff + h;
        if (layerBottom > top && layerTop < bottom) {
          for (const item of layer.items) {
            const itemEnd = item.startBeats + item.durationBeats;
            if (item.startBeats < endBeats && itemEnd > startBeats) {
              hitItems.push({ objectId: item.objectId, editorTarget: item.editorTarget });
            }
          }
        }
        groupYOff += h;
      }
      groupYOff += GROUP_SPACER;
    }

    if (hitItems.length === 0) return;
    const store = useScoreSelectionStore.getState();
    if (m.additive) {
      // Shift = additive: union with the existing selection.
      const merged = { ...store.selectedObjectTargets };
      for (const it of hitItems) merged[it.objectId] = it.editorTarget;
      store.setSelection(
        Object.entries(merged).map(([objectId, editorTarget]) => ({ objectId, editorTarget })),
      );
    } else {
      store.setSelection(hitItems);
    }
  }, [contentXY, displayLayerGroups, pixelsPerBeat]);

  const handleTimelineBackgroundMouseDown = useCallback(
    (e: React.MouseEvent) => {
      if (e.target !== e.currentTarget) return;
      if (e.metaKey || e.ctrlKey) return;
      useLayerSelectionStore.getState().clear();
      const store = useScoreSelectionStore.getState();
      const baseline = Array.from(store.selectedObjectIds).map((objectId) => ({
        objectId,
        editorTarget: store.selectedObjectTargets[objectId],
      }));
      baselineSelectionRef.current = baseline;
      if (!e.shiftKey) {
        store.clearSelection();
      }
      setBgMarquee({
        startClientX: e.clientX,
        startClientY: e.clientY,
        endClientX: e.clientX,
        endClientY: e.clientY,
        additive: e.shiftKey,
      });

      const host = hostDocument ?? (e.currentTarget as HTMLElement).ownerDocument ?? document;
      bgMarqueeDisposerRef.current?.();
      bgMarqueeDisposerRef.current = attachHostGesture({
        host,
        capture: true,
        onMove: (moveEvent) => {
          handleBgMarqueeMove(moveEvent.clientX, moveEvent.clientY);
        },
        onRelease: () => {
          handleBgMarqueeUp();
        },
        onEscape: () => {
          handleBgMarqueeCancel();
        },
        onBlur: () => {
          handleBgMarqueeCancel();
        },
        onCancel: () => {
          handleBgMarqueeCancel();
        },
      });
    },
    [handleBgMarqueeMove, handleBgMarqueeUp, handleBgMarqueeCancel, hostDocument],
  );

  useEffect(() => {
    return () => {
      bgMarqueeDisposerRef.current?.();
    };
  }, []);

  const handleTimelineHeaderScroll = useCallback(() => {
    const header = timelineHeaderRef.current;
    if (header) {
      classifyHorizontalScroll('header', header);
      // Synchronizing the body below writes horizontally; mark it expected so
      // the induced body scroll event is not classified as navigation.
      expectedHorizontalScrollsRef.current.body = header.scrollLeft;
      synchronizeHorizontalScroll(header.scrollLeft);
    }
  }, [synchronizeHorizontalScroll, classifyHorizontalScroll]);

  const handleLeftHeaderScroll = useCallback(() => {
    const timeline = scrollContainerRef.current;
    const left = leftHeaderRef.current;
    if (timeline && left) {
      timeline.scrollTop = left.scrollTop;
    }
  }, [scrollContainerRef]);

  const handleRulerConfigApply = useCallback((changes: RulerConfigChanges) => {
    useProjectStore.getState().applyProjectDocumentPatch(
      {
        score: {
          type: 'updateTimeState',
          patch: {
            primaryTimeDisplay: changes.primaryTimeDisplay,
            secondaryRulerEnabled: changes.secondaryRulerEnabled,
            secondaryTimeDisplay: changes.secondaryTimeDisplay,
            smpteFrameRate: changes.smpteFrameRate,
            smpteDropFrame: changes.smpteDropFrame,
            scoreObjectUpdateMode: changes.scoreObjectUpdateMode,
            markerUpdateMode: changes.markerUpdateMode,
          },
        },
      },
      { label: 'Change SMPTE Format' },
    );
  }, []);

  const handleRowVisibilityChange = useCallback((key: RowVisibilityKey, value: boolean) => {
    setTimeState((prev) => ({ ...prev, [key]: value }));
  }, []);

  const handleTempoEnabledChange = useCallback((enabled: boolean) => {
    useProjectStore.getState().applyProjectDocumentPatch({ transport: { tempoMap: { enabled } } });
  }, []);

  const handleTempoVisibleChange = useCallback((visible: boolean) => {
    useProjectStore.getState().applyProjectDocumentPatch({ transport: { tempoMap: { visible } } });
  }, []);

  const handleTempoPatch = useCallback(
    (patch: TempoMapPatch, metadata?: ProjectDocumentCommitMetadata) => {
      useProjectStore
        .getState()
        .applyProjectDocumentPatch({ transport: { tempoMapPatch: patch } }, metadata);
    },
    [],
  );

  const handleMeterPatch = useCallback((patch: MeterMapPatch) => {
    useProjectStore.getState().applyProjectDocumentPatch({ transport: { meterMapPatch: patch } });
  }, []);

  if (!loaded) {
    return (
      <div className="h-full flex items-center justify-center text-app-text-muted text-role-body">
        No project loaded
      </div>
    );
  }

  return (
    <LayerHeightResizeContext.Provider value={layerHeightResize}>
      <div className="relative h-full min-h-0 flex flex-col bg-app-bg text-app-text">
        {layerHeightResize.phase !== 'idle' && activeHeightTarget && activeHeightValue !== null && (
          <div
            data-layer-height-active-readout
            aria-live="polite"
            className="pointer-events-none absolute right-2 top-2 z-40 rounded border border-app-border bg-app-overlay px-2 py-1 text-role-callout font-mono font-medium text-app-text shadow-md"
          >
            {layerHeightResize.activeTargets.length > 1
              ? `Selected layers (${layerHeightResize.activeTargets.length})`
              : 'This layer'}{' '}
            · {activeHeightValue}
            px
          </div>
        )}
        <ScoreToolbar
          mode={mode}
          onModeChange={setMode}
          pathSegments={session.segments}
          onNavigateToSegment={navigateToSegment}
          onNavigateToRoot={navigateToRoot}
          snapEnabled={snapEnabled}
          snapValue={snapValue}
          onSnapToggle={handleSnapToggle}
          onSnapValueChange={handleSnapValueChange}
          onRulerConfig={() => setRulerDialogOpen(true)}
          onScoreSettings={() => setScoreSettingsOpen(true)}
          onOpenNoteProcessorChain={(scope, groupId) => {
            if (scope === 'rootScore') {
              setChainDialogTarget({ scope: 'rootScore' });
            } else if (groupId) {
              setChainDialogTarget({ scope: 'layerGroup', groupId });
            }
          }}
          getSegmentNoteProcessorChain={(index: number) => {
            if (index === 0) return score.rootNoteProcessorChain;
            const group = effectiveLayerGroups.find(
              (g) => g.groupId === session.segments[index]?.groupId,
            );
            return group?.noteProcessorChain;
          }}
        />
        <ScoreViewportScrollProvider store={viewportScrollStore}>
          <SplitPane
            ariaLabel="Resize score layer headers and timeline"
            className="flex-1 min-h-0 bg-app-canvas"
            firstClassName="min-h-0"
            secondClassName="min-w-0"
            splitId="score.main"
            controlledPane="first"
            defaultSizePx={200}
            minFirstSize={80}
            minSecondSize={200}
            orientation="horizontal"
            first={
              <LeftPanel
                timeState={timeState}
                tempoMapEnabled={transport.tempoMap.enabled}
                tempoMapVisible={transport.tempoMap.visible}
                onTempoEnabledChange={handleTempoEnabledChange}
                onTempoVisibleChange={handleTempoVisibleChange}
                onRowVisibilityChange={handleRowVisibilityChange}
                layerGroups={displayLayerGroups}
                visibleLayers={visibleLayers}
                scopeKey={scopeKey}
                scopeGroupId={session.activeGroupId ?? null}
                projectSessionId={sessionId}
                projectRevision={getProjectDocumentRevision()}
                leftHeaderRef={leftHeaderRef}
                onLeftScroll={handleLeftHeaderScroll}
                onManage={() => setManageDialogOpen(true)}
                onLayerGroupNoteProcessorChain={(groupId) =>
                  setChainDialogTarget({ scope: 'layerGroup', groupId })
                }
                onSoundLayerNoteProcessorChain={(groupId, layerIndex, trackId) =>
                  setChainDialogTarget(
                    trackId
                      ? { scope: 'track', groupId, trackId, layerIndex }
                      : { scope: 'soundLayer', groupId, layerIndex },
                  )
                }
              />
            }
            second={
              <div className="h-full w-full flex flex-col">
                <ScorePlaybackAutoFollow
                  isRootTimeline={isRootTimeline}
                  pixelsPerBeat={pixelsPerBeat}
                  scrollContainerRef={scrollContainerRef}
                  applyProgrammaticHorizontalScroll={applyProgrammaticHorizontalScroll}
                />
                <div
                  ref={timelineHeaderRef}
                  data-score-timeline-header
                  className="shrink-0 overflow-x-auto overflow-y-hidden [scrollbar-width:none] [-ms-overflow-style:none] [&::-webkit-scrollbar]:hidden"
                  onScroll={handleTimelineHeaderScroll}
                >
                  <ColumnHeader
                    timeState={timeState}
                    markers={score.markers}
                    meters={transport.meterMap.entries}
                    meterMap={transport.meterMap}
                    tempoMap={transport.tempoMap}
                    totalBeats={totalBeats}
                    pixelsPerBeat={pixelsPerBeat}
                    sampleRate={transport.sampleRate}
                    renderStartTime={transport.renderStartTime}
                    renderEndTime={transport.renderEndTime}
                    snapEnabled={snapEnabled}
                    snapValue={snapValue}
                    scrollContainerRef={scrollContainerRef}
                    rootTimelineOnly={isRootTimeline}
                    tempo={initialTempo}
                    rulerMouseDown={rulerMouseDown}
                    onTempoPatch={handleTempoPatch}
                    onMeterPatch={handleMeterPatch}
                  />
                </div>
                <div className="relative flex-1 min-h-0">
                  <div
                    ref={scrollContainerRef}
                    data-library-autoscroll
                    className="score-timeline-scroll absolute inset-0 overflow-auto"
                    onScroll={handleTimelineScroll}
                    onMouseDownCapture={(e) => {
                      // Capture phase runs before portal-internal stopPropagation
                      // guards, so presses inside the canvases' portaled context
                      // menus must be exempted here explicitly.
                      if (
                        isEventInsidePortalPopup(e.target) ||
                        (e.target as HTMLElement)?.closest?.('[data-layer-resize-handle]')
                      )
                        return;
                      const playback = usePlaybackStore.getState();
                      if (
                        !selectPreparingAudition(playback) &&
                        !playback.sharedPlaybackStatus?.audition?.sounding
                      ) {
                        void stopAuditioning();
                      }
                    }}
                    onMouseDown={(e) => {
                      if ((e.target as HTMLElement)?.closest?.('[data-layer-resize-handle]'))
                        return;
                      handleTimelineBackgroundMouseDown(e);
                    }}
                  >
                    <LayerPanel
                      layerGroups={displayLayerGroups}
                      getCopyFocusFallback={getCopyFocusFallback}
                      onOpenNested={navigateToGroup}
                      projectSessionId={sessionId}
                      projectRevision={getProjectDocumentRevision()}
                      scoreRootGroupId={activeSegment?.scorePath?.rootGroupId}
                      scoreContainerPath={activeSegment?.scorePath?.containerPath}
                      mode={mode}
                      pixelsPerBeat={pixelsPerBeat}
                      totalBeats={totalBeats}
                      snapEnabled={snapEnabled}
                      snapValue={snapValue}
                      meterMap={transport.meterMap}
                      tempoMap={transport.tempoMap}
                      tempo={
                        transport.tempoMap.points.length > 0
                          ? transport.tempoMap.points[0].tempo
                          : 60
                      }
                      smpteFrameRate={timeState.smpteFrameRate || 24}
                    />
                  </div>
                  <ScoreOverlayLines
                    renderStartTime={transport.renderStartTime}
                    renderEndTime={transport.renderEndTime}
                    pixelsPerBeat={pixelsPerBeat}
                    totalBeats={totalBeats}
                  />
                  {(() => {
                    if (!bgMarquee) return null;
                    const rect = scrollContainerRef.current?.getBoundingClientRect();
                    if (!rect) return null;
                    return (
                      <div
                        className="absolute pointer-events-none"
                        style={{
                          left: Math.min(bgMarquee.startClientX, bgMarquee.endClientX) - rect.left,
                          top: Math.min(bgMarquee.startClientY, bgMarquee.endClientY) - rect.top,
                          width: Math.abs(bgMarquee.endClientX - bgMarquee.startClientX),
                          height: Math.abs(bgMarquee.endClientY - bgMarquee.startClientY),
                          zIndex: 20,
                          backgroundColor:
                            'color-mix(in srgb, var(--color-app-text-strong) 6%, var(--color-app-clear))',
                          border:
                            '1px solid color-mix(in srgb, var(--color-app-text-strong) 50%, var(--color-app-clear))',
                        }}
                      />
                    );
                  })()}
                </div>
              </div>
            }
          />
        </ScoreViewportScrollProvider>

        {rulerDialogOpen && (
          <RulerConfigDialog
            timeState={timeState}
            onApply={handleRulerConfigApply}
            onClose={() => setRulerDialogOpen(false)}
          />
        )}

        {scoreSettingsOpen && (
          <ScoreSettingsDialog
            score={scoreMode}
            mixerEnabled={mixerEnabled}
            legacyNotice={legacyNotice}
            onModeChange={setTrackHeaderMode}
            onClose={() => setScoreSettingsOpen(false)}
          />
        )}

        {manageDialogOpen && (
          <ScoreManagerDialog score={score} onClose={() => setManageDialogOpen(false)} />
        )}

        {tempoMapEditorOpen && (
          <TempoMapEditorDialog
            tempoMap={transport.tempoMap}
            timeContext={{
              meterEntries: transport.meterMap.entries.map((entry) => ({
                measure: entry.measure,
                numBeats: entry.numBeats,
                beatLength: entry.beatLength,
              })),
              tempoEnabled: transport.tempoMap.enabled,
              initialTempo: transport.tempoMap.points[0]?.tempo ?? 60,
              tempoPoints: transport.tempoMap.points,
              sampleRate: transport.sampleRate,
              smpteFrameRate: timeState.smpteFrameRate,
              smpteDropFrame: timeState.smpteDropFrame,
            }}
            onCommit={handleTempoPatch}
            onClose={() => setTempoMapEditorOpen(false)}
          />
        )}

        {meterMapEditorOpen && (
          <MeterMapEditorDialog
            meterMap={transport.meterMap}
            onCommit={handleMeterPatch}
            onClose={() => setMeterMapEditorOpen(false)}
          />
        )}
        {chainDialogTarget && (
          <ChainDialogWrapper
            target={chainDialogTarget}
            onClose={() => setChainDialogTarget(null)}
          />
        )}
      </div>
    </LayerHeightResizeContext.Provider>
  );
}

interface LeftPanelProps {
  timeState: ScoreDocumentSnapshot['timeState'];
  tempoMapEnabled: boolean;
  tempoMapVisible: boolean;
  onTempoEnabledChange: (enabled: boolean) => void;
  onTempoVisibleChange: (visible: boolean) => void;
  onRowVisibilityChange: (
    key: 'tempoRowVisible' | 'meterRowVisible' | 'markersRowVisible',
    value: boolean,
  ) => void;
  layerGroups: ScoreLayerGroupSnapshot[];
  visibleLayers?: VisibleLayerRef[];
  scopeKey?: string;
  scopeGroupId?: string | null;
  projectSessionId: number;
  projectRevision: number;
  leftHeaderRef: React.RefObject<HTMLDivElement | null>;
  onLeftScroll: () => void;
  onManage: () => void;
  onLayerGroupNoteProcessorChain: (groupId: string) => void;
  onSoundLayerNoteProcessorChain: (groupId: string, layerIndex: number, trackId?: string) => void;
}

function LeftPanel({
  timeState,
  tempoMapEnabled,
  tempoMapVisible,
  onTempoEnabledChange,
  onTempoVisibleChange,
  onRowVisibilityChange,
  layerGroups,
  visibleLayers,
  scopeKey,
  scopeGroupId = null,
  projectSessionId,
  projectRevision,
  leftHeaderRef,
  onLeftScroll,
  onManage,
  onLayerGroupNoteProcessorChain,
  onSoundLayerNoteProcessorChain,
}: LeftPanelProps) {
  const visibleGroups = layerGroups;
  const applyProjectDocumentPatch = useProjectStore((s) => s.applyProjectDocumentPatch);
  const [pendingRemovalPlan, setPendingRemovalPlan] = useState<LayerRemovalPlan | null>(null);

  const handleRemovalConfirm = useCallback(
    (deleteEmptyLayerGroups: boolean) => {
      if (!pendingRemovalPlan) return;
      void applyProjectDocumentPatch({
        score: createRemoveLayerRangesPatch(pendingRemovalPlan, deleteEmptyLayerGroups),
      });
      setPendingRemovalPlan(null);
    },
    [applyProjectDocumentPatch, pendingRemovalPlan],
  );

  return (
    <div className="h-full flex flex-col bg-blue-surface border-r border-blue-border/40">
      <div className="shrink-0 flex flex-col">
        {timeState.tempoRowVisible && (
          <>
            <RowHeader onContextMenu={onRowVisibilityChange} rowVisibility={timeState}>
              <label className="flex items-center gap-1.5 text-role-callout text-blue-muted cursor-pointer select-none">
                <input
                  type="checkbox"
                  className="w-2.5 h-2.5"
                  checked={tempoMapEnabled}
                  onChange={(e) => onTempoEnabledChange(e.target.checked)}
                />
                Use Tempo
              </label>
              <button
                className="group w-fit h-3.5 flex items-center justify-center cursor-pointer text-blue-muted hover:text-white"
                title="Toggle tempo editor"
                onClick={() => onTempoVisibleChange(!tempoMapVisible)}
              >
                {tempoMapVisible ? (
                  <ChevronDown size={10} className="text-blue-text group-hover:text-white" />
                ) : (
                  <ChevronRight size={10} className="group-hover:text-white" />
                )}
              </button>
            </RowHeader>
            {tempoMapVisible && (
              <div
                className="border-b border-app-timeline-divider bg-blue-surface/30"
                style={{ height: 80 }}
              />
            )}
          </>
        )}
        {timeState.meterRowVisible && (
          <RowHeader onContextMenu={onRowVisibilityChange} borderLeft rowVisibility={timeState}>
            <span className="text-role-callout text-blue-muted">Time Signature</span>
          </RowHeader>
        )}
        {timeState.markersRowVisible && (
          <RowHeader onContextMenu={onRowVisibilityChange} borderLeft rowVisibility={timeState}>
            <span className="text-role-callout text-blue-muted">Markers</span>
          </RowHeader>
        )}
        <RowHeader onContextMenu={onRowVisibilityChange} center rowVisibility={timeState}>
          <button
            className="text-role-callout text-blue-muted hover:text-blue-text px-2 py-0 border border-blue-border/30 rounded-sm bg-blue-surface/50 hover:bg-blue-surface"
            onClick={onManage}
          >
            Manage
          </button>
        </RowHeader>
        {timeState.secondaryRulerEnabled && (
          <div className="h-5 border-b border-app-timeline-divider bg-blue-surface/30" />
        )}
      </div>

      <div
        ref={leftHeaderRef}
        data-layer-headers-list
        tabIndex={0}
        className="flex-1 min-h-0 overflow-y-scroll overflow-x-hidden focus:outline-none focus-visible:ring-2 focus-visible:ring-app-focus focus-visible:ring-inset [scrollbar-width:none] [-ms-overflow-style:none] [&::-webkit-scrollbar]:hidden"
        onScroll={onLeftScroll}
        onFocus={() => useLayerSelectionStore.getState().setKeyboardFocus(true)}
        onBlur={() => useLayerSelectionStore.getState().setKeyboardFocus(false)}
        onKeyDown={(event) => {
          const eventTarget = event.target as HTMLElement | null;
          if (eventTarget?.closest('input, textarea, [contenteditable="true"]')) {
            return;
          }

          const currentVisibleLayers = visibleLayers ?? [];
          if (event.altKey && event.key === 'ArrowUp') {
            event.preventDefault();
            const ranges = useLayerSelectionStore
              .getState()
              .getSelectedRanges(currentVisibleLayers);
            const availability = getLayerOperationAvailability(visibleGroups, ranges);
            if (availability.canPushUp && ranges.length === 1) {
              const r = ranges[0]!;
              void applyProjectDocumentPatch({
                score: createMoveLayerRangePatch(r, r.startIndex - 1),
              });
            }
          } else if (event.altKey && event.key === 'ArrowDown') {
            event.preventDefault();
            const ranges = useLayerSelectionStore
              .getState()
              .getSelectedRanges(currentVisibleLayers);
            const availability = getLayerOperationAvailability(visibleGroups, ranges);
            if (availability.canPushDown && ranges.length === 1) {
              const r = ranges[0]!;
              void applyProjectDocumentPatch({
                score: createMoveLayerRangePatch(r, r.startIndex + 1),
              });
            }
          } else if (event.key === 'Delete' || event.key === 'Backspace') {
            event.preventDefault();
            const ranges = useLayerSelectionStore
              .getState()
              .getSelectedRanges(currentVisibleLayers);
            if (ranges.length > 0) {
              const plan = buildLayerRemovalPlan(visibleGroups, ranges);
              if (plan.totalLayerCount > 0) {
                setPendingRemovalPlan(plan);
              }
            }
          } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            useLayerSelectionStore
              .getState()
              .moveFocus('up', currentVisibleLayers, event.shiftKey, scopeKey);
          } else if (event.key === 'ArrowDown') {
            event.preventDefault();
            useLayerSelectionStore
              .getState()
              .moveFocus('down', currentVisibleLayers, event.shiftKey, scopeKey);
          }
        }}
      >
        {visibleGroups.map((group, gi) => {
          const spacer = (
            <SpacerPanel
              key={`spacer-${group.groupId}`}
              groupId={group.groupId}
              groupIndex={gi}
              totalGroups={visibleGroups.length}
              layerCount={group.layers.length}
              onNoteProcessorChain={
                group.groupType === 'polyObject'
                  ? () => onLayerGroupNoteProcessorChain(group.groupId)
                  : undefined
              }
              noteProcessorChain={group.noteProcessorChain}
            />
          );

          return (
            <div key={group.groupId}>
              {group.groupType === 'patterns'
                ? group.layers.map((layer, li) => (
                    <PatternLayerHeader
                      key={layer.layerId}
                      layer={layer}
                      groupId={group.groupId}
                      layerIndex={li}
                      layerCount={group.layers.length}
                      layerGroups={visibleGroups}
                      visibleLayers={visibleLayers}
                      scopeKey={scopeKey}
                    />
                  ))
                : group.layers.map((layer, li) => (
                    <SoundLayerHeader
                      key={layer.layerId}
                      layer={layer}
                      groupType={group.groupType}
                      groupId={group.groupId}
                      layerIndex={li}
                      layerCount={group.layers.length}
                      layerGroups={visibleGroups}
                      rootGroupIndex={gi}
                      projectSessionId={projectSessionId}
                      projectRevision={projectRevision}
                      visibleLayers={visibleLayers}
                      scopeKey={scopeKey}
                      scopeGroupId={scopeGroupId ?? null}
                      onNoteProcessorChain={(groupId, layerIndex) =>
                        onSoundLayerNoteProcessorChain(
                          groupId,
                          layerIndex,
                          group.groupType === 'track' ? layer.layerId : undefined,
                        )
                      }
                      noteProcessorChain={layer.noteProcessorChain}
                    />
                  ))}
              {spacer}
            </div>
          );
        })}
      </div>
      {pendingRemovalPlan && (
        <LayerRemovalConfirmationDialog
          plan={pendingRemovalPlan}
          onCancel={() => setPendingRemovalPlan(null)}
          onConfirm={handleRemovalConfirm}
        />
      )}
    </div>
  );
}

type RowVisibilityKey = 'tempoRowVisible' | 'meterRowVisible' | 'markersRowVisible';

function RowHeader({
  onContextMenu,
  borderLeft,
  center,
  children,
  rowVisibility,
}: {
  onContextMenu: (key: RowVisibilityKey, value: boolean) => void;
  borderLeft?: boolean;
  center?: boolean;
  children: React.ReactNode;
  rowVisibility: { tempoRowVisible: boolean; meterRowVisible: boolean; markersRowVisible: boolean };
}) {
  const ctxItemClass = 'editor-context-menu__item';

  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>
        <div
          className={cn(
            'h-5 border-b border-app-timeline-divider flex items-center bg-blue-surface/30',
            center ? 'justify-center' : 'justify-end pr-2',
            borderLeft ? 'border-l-2 border-l-blue-border/30' : !center && 'gap-1',
          )}
        >
          {children}
        </div>
      </ContextMenu.Trigger>
      <PopoutContextMenuPortal>
        <ContextMenu.Content className="editor-context-menu" {...portalEventIsolationProps}>
          <ContextMenu.CheckboxItem
            className={ctxItemClass}
            checked={rowVisibility.tempoRowVisible}
            onCheckedChange={(checked) => onContextMenu('tempoRowVisible', checked === true)}
            onPointerDown={(e) => e.preventDefault()}
          >
            <ContextMenu.ItemIndicator className="flex items-center justify-center w-4">
              <Check size={12} strokeWidth={2.5} />
            </ContextMenu.ItemIndicator>
            Show Tempo Row
          </ContextMenu.CheckboxItem>
          <ContextMenu.CheckboxItem
            className={ctxItemClass}
            checked={rowVisibility.meterRowVisible}
            onCheckedChange={(checked) => onContextMenu('meterRowVisible', checked === true)}
            onPointerDown={(e) => e.preventDefault()}
          >
            <ContextMenu.ItemIndicator className="flex items-center justify-center w-4">
              <Check size={12} strokeWidth={2.5} />
            </ContextMenu.ItemIndicator>
            Show Meter Row
          </ContextMenu.CheckboxItem>
          <ContextMenu.CheckboxItem
            className={ctxItemClass}
            checked={rowVisibility.markersRowVisible}
            onCheckedChange={(checked) => onContextMenu('markersRowVisible', checked === true)}
            onPointerDown={(e) => e.preventDefault()}
          >
            <ContextMenu.ItemIndicator className="flex items-center justify-center w-4">
              <Check size={12} strokeWidth={2.5} />
            </ContextMenu.ItemIndicator>
            Show Markers Row
          </ContextMenu.CheckboxItem>
        </ContextMenu.Content>
      </PopoutContextMenuPortal>
    </ContextMenu.Root>
  );
}

function SpacerPanel({
  groupId,
  groupIndex,
  totalGroups,
  layerCount,
  onNoteProcessorChain,
  noteProcessorChain,
}: {
  groupId: string;
  groupIndex: number;
  totalGroups: number;
  layerCount: number;
  onNoteProcessorChain?: () => void;
  noteProcessorChain?: NoteProcessorChainSnapshot;
}) {
  const addLayer = useProjectStore((s) => s.addLayer);
  const applyProjectDocumentPatch = useProjectStore((s) => s.applyProjectDocumentPatch);
  const ctxItemClass = 'editor-context-menu__item';

  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>
        <div
          className="group relative flex items-center justify-center border-b border-app-timeline-divider bg-blue-surface/10 hover:bg-blue-surface/30 cursor-pointer"
          style={{ height: GROUP_SPACER }}
          onDoubleClick={() => addLayer(groupId, layerCount - 1)}
        >
          <Plus className="h-3.5 w-3.5 text-blue-muted opacity-0 group-hover:opacity-60 select-none" />
          {onNoteProcessorChain && (
            <button
              className="relative w-4 h-4 text-role-callout font-bold text-blue-muted hover:text-blue-text opacity-0 group-hover:opacity-100"
              title="Layer Group Note Processors"
              onClick={(e) => {
                e.stopPropagation();
                onNoteProcessorChain();
              }}
            >
              N
              {noteProcessorChain && noteProcessorChain.processors.length > 0 && (
                <span className="absolute -top-0.5 -right-0.5 w-1 h-1 rounded-full bg-red-500" />
              )}
            </button>
          )}
        </div>
      </ContextMenu.Trigger>
      <PopoutContextMenuPortal>
        <ContextMenu.Content className="editor-context-menu" {...portalEventIsolationProps}>
          <ContextMenu.Item
            className={ctxItemClass}
            onSelect={() => addLayer(groupId, layerCount - 1)}
          >
            Add Layer
          </ContextMenu.Item>
          {groupIndex > 0 && (
            <ContextMenu.Item
              className={ctxItemClass}
              onSelect={() => {
                void applyProjectDocumentPatch({
                  score: { type: 'moveLayerGroup', groupId, targetIndex: groupIndex - 1 },
                });
              }}
            >
              Move Layer Group Up
            </ContextMenu.Item>
          )}
          {groupIndex < totalGroups - 1 && (
            <ContextMenu.Item
              className={ctxItemClass}
              onSelect={() => {
                void applyProjectDocumentPatch({
                  score: { type: 'moveLayerGroup', groupId, targetIndex: groupIndex + 1 },
                });
              }}
            >
              Move Layer Group Down
            </ContextMenu.Item>
          )}
        </ContextMenu.Content>
      </PopoutContextMenuPortal>
    </ContextMenu.Root>
  );
}

function SoundLayerHeader({
  layer,
  groupType,
  groupId,
  layerIndex,
  layerCount,
  layerGroups,
  rootGroupIndex,
  projectSessionId,
  projectRevision,
  visibleLayers,
  scopeKey,
  scopeGroupId = null,
  onNoteProcessorChain,
  noteProcessorChain,
}: {
  layer: ScoreLayerGroupSnapshot['layers'][number];
  groupType: ScoreLayerGroupSnapshot['groupType'];
  groupId: string;
  layerIndex: number;
  layerCount: number;
  layerGroups?: ScoreLayerGroupSnapshot[];
  rootGroupIndex: number;
  projectSessionId: number;
  projectRevision: number;
  visibleLayers?: VisibleLayerRef[];
  scopeKey?: string;
  scopeGroupId?: string | null;
  onNoteProcessorChain?: (groupId: string, layerIndex: number) => void;
  noteProcessorChain?: NoteProcessorChainSnapshot;
}) {
  const headerHostDocument = useHostDocument();
  const setLayerMute = useProjectStore((s) => s.setLayerMute);
  const setLayerSolo = useProjectStore((s) => s.setLayerSolo);
  const setTrackHeaderAudioMuteSolo = useProjectStore((s) => s.setTrackHeaderAudioMuteSolo);
  const headerMixerEnabled = useProjectStore((s) => s.mixer?.enabled ?? true);
  const headerModePreference = useProjectStore((s) => s.score.trackLayerMuteSoloMode);
  const headerAssociatedChannel = useProjectStore((s) => {
    if (groupType !== 'track') return undefined;
    const mixer = s.mixer;
    if (!mixer) return undefined;
    for (const group of mixer.channelListGroups) {
      for (const candidate of group.channels) {
        if (candidate.association === layer.layerId) return candidate;
      }
    }
    for (const candidate of mixer.channels) {
      if (candidate.association === layer.layerId) return candidate;
    }
    for (const candidate of mixer.subChannels) {
      if (candidate.association === layer.layerId) return candidate;
    }
    return undefined;
  });
  const setLayerBackgroundColor = useProjectStore((s) => s.setLayerBackgroundColor);
  const renameLayer = useProjectStore((s) => s.renameLayer);
  const addLayer = useProjectStore((s) => s.addLayer);
  const applyProjectDocumentPatch = useProjectStore((s) => s.applyProjectDocumentPatch);
  const flushPendingPatches = useProjectStore((s) => s.flushPendingPatches);

  const layerSelectionId = getLayerSelectionId(layer);
  const selectionKey = buildSelectionKey(groupId, layerSelectionId);
  const selectedKeys = useLayerSelectionStore((state) => state.selectedKeys);
  const [heightMenuSelectedKeys, setHeightMenuSelectedKeys] = useState<Set<string>>(
    () => new Set(selectedKeys),
  );
  const [heightMenuRevision, setHeightMenuRevision] = useState<number | null>(null);
  const [heightMenuHostDocument, setHeightMenuHostDocument] = useState<Document | null>(null);
  const isLayerSelected = selectedKeys.has(selectionKey);
  const selectSingle = useLayerSelectionStore((state) => state.selectSingle);
  const extendTo = useLayerSelectionStore((state) => state.extendTo);

  const fallbackVisibleLayers = useMemo(
    (): VisibleLayerRef[] => [
      {
        scopeKey: scopeKey ?? 'test',
        groupId,
        groupType,
        layerSelectionId,
        layerId: layer.layerId,
        localIndex: layerIndex,
        globalIndex: layerIndex,
        layer,
      },
    ],
    [groupId, groupType, layer, layerIndex, layerSelectionId, scopeKey],
  );
  const effectiveVisibleLayers = visibleLayers ?? fallbackVisibleLayers;
  const selectedVisibleLayerCount = effectiveVisibleLayers.filter((vl) =>
    selectedKeys.has(buildSelectionKey(vl.groupId, vl.layerSelectionId)),
  ).length;

  const midiFocused = useMidiRoutingStore(
    (state) =>
      groupType === 'track' &&
      state.focusedTarget?.kind === 'track' &&
      state.focusedTarget.projectSessionId === projectSessionId &&
      state.focusedTarget.rootGroupId === groupId &&
      state.focusedTarget.trackId === layer.layerId,
  );

  const resizeContext = useLayerHeightResizeContext();
  // Spec 111: track headers edit the associated mixer channel's audio state
  // when the effective header mode is Audio and an association exists; they
  // keep legacy event-layer semantics otherwise (including mixer bypass).
  const headerAuthority = useMemo(() => {
    if (groupType !== 'track') {
      return { authority: 'event' as const };
    }
    if (effectiveTrackLayerMuteSoloMode(headerModePreference, headerMixerEnabled) !== 'audio') {
      return { authority: 'event' as const };
    }
    if (!headerAssociatedChannel) {
      // Spec 111: under Audio authority a missing association must be
      // reported, never silently converted into a legacy event-layer edit.
      return { authority: 'audio-unlinked' as const };
    }
    return {
      authority: 'audio' as const,
      channelId: headerAssociatedChannel.id,
      muted: headerAssociatedChannel.muted,
      solo: headerAssociatedChannel.solo,
    };
  }, [groupType, headerModePreference, headerMixerEnabled, headerAssociatedChannel]);
  const headerMuteActive =
    headerAuthority.authority === 'audio'
      ? headerAuthority.muted
      : headerAuthority.authority === 'event'
        ? (layer.muted ?? false)
        : false;
  const headerSoloActive =
    headerAuthority.authority === 'audio'
      ? headerAuthority.solo
      : headerAuthority.authority === 'event'
        ? (layer.solo ?? false)
        : false;
  const [customDialogOpen, setCustomDialogOpen] = useState(false);
  const [customDialogScope, setCustomDialogScope] = useState<'single' | 'selected' | 'group'>(
    'single',
  );

  const [editing, setEditing] = useState(false);
  const [editValue, setEditValue] = useState(layer.name);
  const inputRef = useRef<HTMLInputElement>(null);
  const height = layer.height || 44;
  const showNoteProcessorButton = groupType === 'polyObject' || groupType === 'track';
  const showLayerHeightMenu = groupType === 'polyObject' || groupType === 'track';
  const showAutomationButton =
    (groupType === 'polyObject' || groupType === 'track') && !!layer.automation;
  const selectedAutomationParameter = layer.automation?.parameters.find(
    (parameter) => parameter.parameterId === layer.automation?.selectedParameterId,
  );
  const showAutomationFooter =
    showAutomationButton &&
    height >= 44 &&
    !!selectedAutomationParameter &&
    (layer.automation?.parameterIds.length ?? 0) > 0;
  const trackInstrument = groupType === 'track' && 'instrument' in layer ? layer.instrument : null;

  const commitEdit = useCallback(() => {
    setEditing(false);
    if (editValue.trim() && editValue !== layer.name) {
      renameLayer(layer.layerId, editValue.trim());
    }
  }, [layer.layerId, layer.name, editValue, renameLayer]);

  const cancelEdit = useCallback(() => {
    setEditing(false);
    setEditValue(layer.name);
  }, [layer.name]);

  const startEdit = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      setEditValue(layer.name);
      setEditing(true);
      requestAnimationFrame(() => inputRef.current?.focus());
    },
    [layer.name],
  );

  const btnClass = (active: boolean, activeBg = '', activeFg = '') =>
    cn(
      'w-5 h-4 text-role-callout font-bold rounded-sm border flex items-center justify-center transition-colors focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus',
      active
        ? cn(activeBg, activeFg, 'border-transparent shadow-xs')
        : 'bg-transparent border-app-border/30 text-app-text-muted hover:text-app-text hover:border-app-border/60',
    );

  const ctxItemClass = 'editor-context-menu__item';

  const layerRef = {
    rootGroupIndex,
    groupId,
    layerId: layer.layerId,
    layerIndex,
    layerKind: groupType === 'track' ? ('track' as const) : ('soundObject' as const),
  };

  const dispatchAutomationPatch = (patch: ScoreAutomationPatch) => {
    void (async () => {
      try {
        await applyProjectDocumentPatch({ score: patch });
        await flushPendingPatches();
      } catch (error: unknown) {
        console.error('[score] Failed to apply automation patch:', error);
        toast.error(
          `Failed to update automation: ${error instanceof Error ? error.message : String(error)}`,
        );
      }
    })();
  };

  const handleAutomationPrevNext = (direction: -1 | 1) => {
    if (!layer.automation || layer.automation.parameterIds.length === 0) {
      return;
    }
    const ids = layer.automation.parameterIds;
    const currentIndex = Math.max(0, ids.indexOf(layer.automation.selectedParameterId ?? ''));
    const nextIndex = (currentIndex + direction + ids.length) % ids.length;
    dispatchAutomationPatch({
      type: 'selectLayerAutomation',
      layer: layerRef,
      parameterId: ids[nextIndex],
    });
  };

  const handleAutomationColorChange = (hex: string) => {
    if (!selectedAutomationParameter) {
      return;
    }
    const r = parseInt(hex.slice(1, 3), 16);
    const g = parseInt(hex.slice(3, 5), 16);
    const b = parseInt(hex.slice(5, 7), 16);
    const lineColor = (0xff << 24) | (r << 16) | (g << 8) | b;
    dispatchAutomationPatch({
      type: 'setAutomationLineColor',
      parameterId: selectedAutomationParameter.parameterId,
      lineColor,
    });
  };

  const selectedAutomationColor = selectedAutomationParameter
    ? `#${((selectedAutomationParameter.lineColor >>> 0) & 0x00ffffff).toString(16).padStart(6, '0')}`
    : '#808080';

  const isFocusKey = useLayerSelectionStore((state) => state.focusKey === selectionKey);
  const keyboardFocus = useLayerSelectionStore((state) => state.keyboardFocus);
  const isActiveSelection = isLayerSelected && isFocusKey;

  const singleLayerRange = {
    groupId,
    groupType,
    startIndex: layerIndex,
    endIndex: layerIndex,
    layerSelectionIds: [layerSelectionId],
    count: 1,
  };

  const currentRanges = isLayerSelected
    ? deriveSelectedLayerRanges(effectiveVisibleLayers, selectedKeys)
    : [singleLayerRange];
  const effectiveLayerGroups = layerGroups ?? useProjectStore.getState().score.layerGroups;
  const availability = getLayerOperationAvailability(effectiveLayerGroups, currentRanges);
  const removalPlan = buildLayerRemovalPlan(effectiveLayerGroups, currentRanges);
  const [pendingRemovalPlan, setPendingRemovalPlan] = useState<LayerRemovalPlan | null>(null);

  const getContextRanges = () => {
    const currentSelectedKeys = useLayerSelectionStore.getState().selectedKeys;
    return currentSelectedKeys.has(selectionKey)
      ? deriveSelectedLayerRanges(effectiveVisibleLayers, currentSelectedKeys)
      : [singleLayerRange];
  };

  const handleRemovalConfirm = useCallback(
    (deleteEmptyLayerGroups: boolean) => {
      if (!pendingRemovalPlan) return;
      void applyProjectDocumentPatch({
        score: createRemoveLayerRangesPatch(pendingRemovalPlan, deleteEmptyLayerGroups),
      });
      setPendingRemovalPlan(null);
    },
    [applyProjectDocumentPatch, pendingRemovalPlan],
  );

  const handleApplyCustomHeight = useCallback(
    async (newHeight: number) => {
      let updates: {
        groupId: string;
        layerIndex: number;
        layerSelectionId: string;
        layerId?: string;
        height: number;
      }[] = [];
      let label = 'Set Layer Height';

      if (customDialogScope === 'single') {
        updates = [
          { groupId, layerIndex, layerSelectionId, layerId: layer.layerId, height: newHeight },
        ];
        label = 'Set Layer Height';
      } else if (customDialogScope === 'selected') {
        const selectedLayers = effectiveVisibleLayers.filter((vl) =>
          heightMenuSelectedKeys.has(buildSelectionKey(vl.groupId, vl.layerSelectionId)),
        );
        updates = selectedLayers.map((vl) => ({
          groupId: vl.groupId,
          layerIndex: vl.localIndex,
          layerSelectionId: vl.layerSelectionId,
          layerId: vl.layerId,
          height: newHeight,
        }));
        label = 'Resize Selected Layers';
      } else if (customDialogScope === 'group') {
        const tg = effectiveLayerGroups.find((g) => g.groupId === groupId);
        if (tg) {
          updates = tg.layers.map((l, idx) => ({
            groupId,
            layerIndex: idx,
            layerSelectionId: getLayerSelectionId(l),
            layerId: l.layerId,
            height: newHeight,
          }));
        }
        label = 'Set Layer Group Heights';
      }

      if (updates.length > 0) {
        await resizeContext?.commitAbsoluteHeight({
          targets: updates.map(({ height: _height, ...target }) => target),
          height: newHeight,
          label,
          revision: heightMenuRevision ?? undefined,
          hostDocument: heightMenuHostDocument,
        });
      }
      setCustomDialogOpen(false);
      setHeightMenuRevision(null);
      setHeightMenuHostDocument(null);
    },
    [
      customDialogScope,
      groupId,
      layerIndex,
      layerSelectionId,
      effectiveVisibleLayers,
      heightMenuSelectedKeys,
      effectiveLayerGroups,
      heightMenuRevision,
      heightMenuHostDocument,
      resizeContext,
    ],
  );

  return (
    <>
      <ContextMenu.Root
        onOpenChange={(open) => {
          if (open) {
            // Context-menu invocation is not a selection gesture. Capture the
            // existing selection and revision for commands that may be
            // confirmed after the menu has closed.
            setHeightMenuSelectedKeys(new Set(useLayerSelectionStore.getState().selectedKeys));
            setHeightMenuRevision(getProjectDocumentRevision());
            setHeightMenuHostDocument(headerHostDocument);
          }
        }}
      >
        <ContextMenu.Trigger asChild>
          <div
            tabIndex={-1}
            data-score-layer-header
            data-layer-id={layer.layerId}
            data-layer-selection-id={layerSelectionId}
            data-midi-focused={midiFocused ? 'true' : undefined}
            data-keyboard-focused={isFocusKey && keyboardFocus ? 'true' : undefined}
            aria-selected={isLayerSelected ? 'true' : 'false'}
            data-selected-layer={isLayerSelected ? 'true' : undefined}
            className={cn(
              'relative flex items-start overflow-hidden border-b border-l-2 border-app-timeline-divider select-none focus:outline-none',
              isLayerSelected ? 'border-l-app-accent bg-app-selection' : 'border-l-transparent',
              midiFocused &&
                !isLayerSelected &&
                'border-l-app-accent ring-1 ring-inset ring-app-accent/70',
              isActiveSelection &&
                'shadow-[inset_0_1px_0_0_var(--color-app-accent),inset_-1px_0_0_0_var(--color-app-accent),inset_0_-1px_0_0_var(--color-app-accent)]',
            )}
            style={{ height }}
            onDoubleClick={startEdit}
            onMouseDown={(event) => {
              if (event.button !== 0) return;
              const target = event.target as HTMLElement;
              if (
                target.closest(
                  'button, input, [data-track-instrument-control], [data-layer-resize-handle]',
                )
              )
                return;
              if (event.shiftKey) {
                extendTo(selectionKey, effectiveVisibleLayers, scopeKey);
              } else {
                selectSingle(selectionKey, effectiveVisibleLayers, scopeKey);
              }
              event.currentTarget.focus();
            }}
            onPointerDown={(event) => {
              if (groupType !== 'track' || event.button !== 0) return;
              const target = event.target as HTMLElement;
              if (
                target.closest(
                  'button, [data-track-instrument-control], [data-layer-resize-handle]',
                )
              )
                return;
              useMidiRoutingStore.getState().focusTrack({
                projectSessionId,
                rootGroupId: groupId,
                trackId: layer.layerId,
                displayName: layer.name || `Track ${layerIndex + 1}`,
              });
            }}
          >
            {groupType === 'track' && (
              <TrackInstrumentControl
                groupId={groupId}
                trackId={layer.layerId}
                instrument={trackInstrument}
                projectSessionId={projectSessionId}
                projectRevision={projectRevision}
                displayName={layer.name}
              />
            )}
            {editing ? (
              <input
                ref={inputRef}
                className="flex-1 min-w-0 px-1 text-role-body bg-blue-surface/60 text-blue-text outline-none border border-blue-accent/40 rounded-sm mx-1 mt-0.5"
                value={editValue}
                onChange={(e) => setEditValue(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.nativeEvent.isComposing) commitEdit();
                  if (e.key === 'Escape') cancelEdit();
                }}
                onBlur={commitEdit}
              />
            ) : (
              <span
                className={cn(
                  'flex-1 min-w-0 px-1.5 text-role-body text-blue-text truncate pointer-events-none mt-0.5',
                  isLayerSelected && 'text-app-text-strong',
                )}
              >
                {layer.name}
              </span>
            )}
            <div className="shrink-0 flex items-start gap-px mr-1 pt-0.5">
              <ColorPickerButton
                value={formatLayerColorToHex(layer.backgroundColor ?? DEFAULT_LAYER_COLOR)}
                onChange={(hex) => {
                  const color = normalizeLayerColor(parseInt(hex.replace('#', ''), 16));
                  setLayerBackgroundColor(groupId, layerIndex, color);
                }}
                ariaLabel={`Layer color for ${layer.name}`}
                title={`Layer color: ${layer.name}`}
                className="w-4 h-4 rounded-sm border border-app-border/40 shrink-0 cursor-pointer mr-0.5"
              />
              <button
                type="button"
                data-audio-unlinked={headerAuthority.authority === 'audio-unlinked' || undefined}
                className={btnClass(
                  headerMuteActive,
                  'bg-app-warning',
                  'text-app-warning-foreground',
                )}
                title={
                  headerAuthority.authority === 'audio'
                    ? `Mute (audio: controls mixer channel for ${layer.name})`
                    : headerAuthority.authority === 'audio-unlinked'
                      ? `No mixer channel is associated with ${layer.name}; connect one in the mixer to use audio mute`
                      : 'Mute'
                }
                aria-label={
                  headerAuthority.authority === 'audio'
                    ? headerAuthority.muted
                      ? `Unmute mixer channel for ${layer.name}`
                      : `Mute mixer channel for ${layer.name}`
                    : headerAuthority.authority === 'audio-unlinked'
                      ? `Mute (unlinked: no mixer channel for ${layer.name})`
                      : layer.muted
                        ? `Unmute layer ${layer.name}`
                        : `Mute layer ${layer.name}`
                }
                aria-pressed={headerMuteActive}
                onClick={(e) => {
                  e.stopPropagation();
                  if (headerAuthority.authority === 'audio') {
                    setTrackHeaderAudioMuteSolo(
                      groupId,
                      layer.layerId,
                      'muted',
                      !headerAuthority.muted,
                    );
                  } else if (headerAuthority.authority === 'audio-unlinked') {
                    // Reports the missing association; no project edit.
                    setTrackHeaderAudioMuteSolo(groupId, layer.layerId, 'muted', true);
                  } else {
                    setLayerMute(groupId, layerIndex, !(layer.muted ?? false));
                  }
                }}
              >
                M
              </button>
              <button
                type="button"
                data-audio-unlinked={headerAuthority.authority === 'audio-unlinked' || undefined}
                className={btnClass(
                  headerSoloActive,
                  'bg-app-success',
                  'text-app-success-foreground',
                )}
                title={
                  headerAuthority.authority === 'audio'
                    ? `Solo (audio: controls mixer channel for ${layer.name})`
                    : headerAuthority.authority === 'audio-unlinked'
                      ? `No mixer channel is associated with ${layer.name}; connect one in the mixer to use audio solo`
                      : 'Solo'
                }
                aria-label={
                  headerAuthority.authority === 'audio'
                    ? headerAuthority.solo
                      ? `Unsolo mixer channel for ${layer.name}`
                      : `Solo mixer channel for ${layer.name}`
                    : headerAuthority.authority === 'audio-unlinked'
                      ? `Solo (unlinked: no mixer channel for ${layer.name})`
                      : layer.solo
                        ? `Unsolo layer ${layer.name}`
                        : `Solo layer ${layer.name}`
                }
                aria-pressed={headerSoloActive}
                onClick={(e) => {
                  e.stopPropagation();
                  if (headerAuthority.authority === 'audio') {
                    setTrackHeaderAudioMuteSolo(
                      groupId,
                      layer.layerId,
                      'solo',
                      !headerAuthority.solo,
                    );
                  } else if (headerAuthority.authority === 'audio-unlinked') {
                    // Reports the missing association; no project edit.
                    setTrackHeaderAudioMuteSolo(groupId, layer.layerId, 'solo', true);
                  } else {
                    setLayerSolo(groupId, layerIndex, !(layer.solo ?? false));
                  }
                }}
              >
                S
              </button>
              {showNoteProcessorButton && (
                <button
                  type="button"
                  className={cn(
                    'relative w-5 h-4 text-role-callout font-bold rounded-sm border flex items-center justify-center focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus',
                    noteProcessorChain && noteProcessorChain.processors.length > 0
                      ? 'bg-red-600 border-red-500 text-white'
                      : 'bg-transparent border-app-border/30 text-app-text-muted hover:text-app-text',
                  )}
                  title="Note Processors"
                  aria-label="Note Processors"
                  onClick={(e) => {
                    e.stopPropagation();
                    if (onNoteProcessorChain) {
                      onNoteProcessorChain(groupId, layerIndex);
                    }
                  }}
                >
                  N
                </button>
              )}
              {showAutomationButton && (
                <AutomationTargetMenu
                  trigger={
                    <button
                      type="button"
                      className={btnClass(false, '')}
                      title="Automation"
                      aria-label="Automation"
                      onClick={(e) => {
                        e.stopPropagation();
                      }}
                    >
                      A
                    </button>
                  }
                  automation={layer.automation}
                  layerRef={layerRef}
                  onPatch={(patch) => {
                    dispatchAutomationPatch(patch);
                  }}
                />
              )}
            </div>
            {showAutomationFooter && (
              <div className="absolute left-1 right-1 top-5 flex h-4 items-center gap-1 text-role-callout text-app-text-muted">
                <ColorPickerButton
                  value={selectedAutomationColor}
                  className="h-3.5 w-3.5 shrink-0 cursor-pointer border-0 bg-transparent p-0 focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus"
                  title="Automation line color"
                  ariaLabel="Automation line color"
                  onChange={handleAutomationColorChange}
                />
                <span
                  data-automation-parameter-name
                  className="flex-1 min-w-0 truncate"
                  title={
                    selectedAutomationParameter.targetPath &&
                    selectedAutomationParameter.targetPath.length > 0
                      ? selectedAutomationParameter.targetPath.join(' > ')
                      : selectedAutomationParameter.displayName || selectedAutomationParameter.name
                  }
                >
                  {selectedAutomationParameter.displayName || selectedAutomationParameter.name}
                </span>
                <button
                  type="button"
                  className="w-3.5 h-3.5 shrink-0 bg-blue-surface/40 hover:bg-blue-surface/80 rounded border border-blue-border/30 flex items-center justify-center text-role-callout focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus"
                  title="Previous Parameter"
                  aria-label="Previous Parameter"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleAutomationPrevNext(-1);
                  }}
                >
                  <ChevronLeft className="h-2.5 w-2.5" />
                </button>
                <button
                  type="button"
                  className="w-3.5 h-3.5 shrink-0 bg-blue-surface/40 hover:bg-blue-surface/80 rounded border border-blue-border/30 flex items-center justify-center text-role-callout focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus"
                  title="Next Parameter"
                  aria-label="Next Parameter"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleAutomationPrevNext(1);
                  }}
                >
                  <ChevronRight className="h-2.5 w-2.5" />
                </button>
              </div>
            )}
            {showLayerHeightMenu && (
              <LayerHeightResizeHandle
                groupId={groupId}
                layerIndex={layerIndex}
                layerSelectionId={layerSelectionId}
                layerName={layer.name}
                currentHeight={height}
                isActive={
                  resizeContext !== null &&
                  resizeContext.phase !== 'idle' &&
                  resizeContext.activeTargets.some(
                    (t) => t.groupId === groupId && t.layerIndex === layerIndex,
                  )
                }
                activeHeight={
                  resizeContext && resizeContext.phase !== 'idle'
                    ? resizeContext.projectedHeights.get(`${groupId}:${layerIndex}`)
                    : undefined
                }
                isSelected={isLayerSelected}
                selectedCount={selectedVisibleLayerCount}
                onStartResize={resizeContext?.startResize ?? (() => {})}
                onUpdateResize={resizeContext?.updateResize}
                onCommitResize={resizeContext?.commitResize}
                onCancelResize={resizeContext?.cancelResize}
                onKeyboardResize={(newHeight, ownerDocument) => {
                  if (resizeContext) {
                    void resizeContext.commitAbsoluteHeight({
                      targets: [
                        {
                          groupId,
                          layerIndex,
                          layerSelectionId,
                          layerId: layer.layerId,
                        },
                      ],
                      height: newHeight,
                      label: 'Resize Layer',
                      hostDocument: ownerDocument,
                    });
                  }
                }}
              />
            )}
          </div>
        </ContextMenu.Trigger>
        <PopoutContextMenuPortal>
          <ContextMenu.Content className="editor-context-menu" {...portalEventIsolationProps}>
            {availability.canAdd && (
              <>
                <ContextMenu.Item
                  className={ctxItemClass}
                  data-layer-add-above
                  onSelect={() => addLayer(groupId, layerIndex - 1)}
                >
                  Add Layer Above
                </ContextMenu.Item>
                <ContextMenu.Item
                  className={ctxItemClass}
                  data-layer-add-below
                  onSelect={() => addLayer(groupId, layerIndex)}
                >
                  Add Layer Below
                </ContextMenu.Item>
              </>
            )}
            <ContextMenu.Separator className="editor-context-menu__separator" />
            <ContextMenu.Item
              className={ctxItemClass}
              disabled={removalPlan.totalLayerCount === 0}
              onSelect={() => {
                const ranges = getContextRanges();
                const plan = buildLayerRemovalPlan(effectiveLayerGroups, ranges);
                if (plan.totalLayerCount === 0) return;
                setPendingRemovalPlan(plan);
              }}
            >
              {removalPlan.totalLayerCount > 1
                ? `Remove ${removalPlan.totalLayerCount} Layers`
                : 'Remove Layer'}
            </ContextMenu.Item>
            <ContextMenu.Item
              className={ctxItemClass}
              disabled={!availability.canPushUp}
              data-push-disabled-reason={getPushDisabledReasonLabel(
                availability.pushUpDisabledReason,
              )}
              title={getPushDisabledReasonLabel(availability.pushUpDisabledReason)}
              onSelect={() => {
                const ranges = getContextRanges();
                const avail = getLayerOperationAvailability(effectiveLayerGroups, ranges);
                if (!avail.canPushUp || ranges.length !== 1) return;
                const r = ranges[0]!;
                void applyProjectDocumentPatch({
                  score: createMoveLayerRangePatch(r, r.startIndex - 1),
                });
              }}
            >
              Push Up
            </ContextMenu.Item>
            <ContextMenu.Item
              className={ctxItemClass}
              disabled={!availability.canPushDown}
              data-push-disabled-reason={getPushDisabledReasonLabel(
                availability.pushDownDisabledReason,
              )}
              title={getPushDisabledReasonLabel(availability.pushDownDisabledReason)}
              onSelect={() => {
                const ranges = getContextRanges();
                const avail = getLayerOperationAvailability(effectiveLayerGroups, ranges);
                if (!avail.canPushDown || ranges.length !== 1) return;
                const r = ranges[0]!;
                void applyProjectDocumentPatch({
                  score: createMoveLayerRangePatch(r, r.startIndex + 1),
                });
              }}
            >
              Push Down
            </ContextMenu.Item>
            {showLayerHeightMenu && (
              <>
                <ContextMenu.Separator className="editor-context-menu__separator" />
                <LayerHeightContextMenuSub
                  layer={layer}
                  groupId={groupId}
                  groupType={groupType}
                  layerIndex={layerIndex}
                  height={height}
                  effectiveVisibleLayers={effectiveVisibleLayers}
                  selectedKeys={heightMenuSelectedKeys}
                  effectiveLayerGroups={effectiveLayerGroups}
                  onOpenCustomDialog={(scope) => {
                    setCustomDialogScope(scope);
                    setCustomDialogOpen(true);
                  }}
                  commandRevision={heightMenuRevision}
                  commandHostDocument={heightMenuHostDocument}
                  commitAbsoluteHeight={resizeContext?.commitAbsoluteHeight}
                  commitHeightCommand={resizeContext?.commitHeightCommand}
                />
              </>
            )}
            <ContextMenu.Separator className="editor-context-menu__separator" />
            <ContextMenu.Item
              className={ctxItemClass}
              onSelect={() => {
                const groups = layerGroups ?? [];
                const pair = buildApplyLayerColorToAllClipsPatch({
                  groupId,
                  layerIndex,
                  layerGroups: groups,
                });
                if (pair) {
                  void applyProjectDocumentPatch(pair, {
                    label: `Apply Layer Color to All Clips (${layer.name})`,
                    phase: 'single',
                  });
                }
              }}
            >
              Apply Layer Color to All Clips
            </ContextMenu.Item>
          </ContextMenu.Content>
        </PopoutContextMenuPortal>
      </ContextMenu.Root>
      {pendingRemovalPlan && (
        <LayerRemovalConfirmationDialog
          plan={pendingRemovalPlan}
          onCancel={() => setPendingRemovalPlan(null)}
          onConfirm={handleRemovalConfirm}
        />
      )}
      {customDialogOpen && (
        <LayerHeightCustomDialog
          initialHeight={
            customDialogScope === 'single'
              ? height
              : customDialogScope === 'selected'
                ? (() => {
                    const sel = effectiveVisibleLayers.filter((vl) =>
                      heightMenuSelectedKeys.has(
                        buildSelectionKey(vl.groupId, vl.layerSelectionId),
                      ),
                    );
                    const status = getLayerHeightStatus(
                      sel.map((vl) => vl.layer.height || 44),
                      sel.every((vl) => vl.groupType === 'track') ? 'track' : 'polyObject',
                    );
                    return status.status !== 'mixed' ? status.value : undefined;
                  })()
                : (() => {
                    const tg = effectiveLayerGroups.find((g) => g.groupId === groupId);
                    const status = getLayerHeightStatus(
                      tg?.layers.map((l) => l.height || 44) ?? [],
                      groupType,
                    );
                    return status.status !== 'mixed' ? status.value : undefined;
                  })()
          }
          title={
            customDialogScope === 'single'
              ? `Set Height for ${layer.name}`
              : customDialogScope === 'selected'
                ? 'Set Height for Selected Layers'
                : 'Set Height for Layer Group'
          }
          onConfirm={handleApplyCustomHeight}
          onClose={() => {
            setCustomDialogOpen(false);
            setHeightMenuRevision(null);
            setHeightMenuHostDocument(null);
          }}
        />
      )}
    </>
  );
}

function computeTotalBeats(layerGroups: ScoreLayerGroupSnapshot[]): number {
  let maxBeat = 64;
  for (const lg of layerGroups) {
    if (lg.groupType === 'patterns') {
      // Active pattern cells live outside the generic items envelope; keep
      // their derived extent horizontally reachable on the shared timeline.
      maxBeat = Math.max(maxBeat, computePatternExtentBeats(lg));
      continue;
    }
    for (const layer of lg.layers) {
      for (const item of layer.items) {
        maxBeat = Math.max(maxBeat, item.startBeats + item.durationBeats);
      }
    }
  }
  return maxBeat + 16;
}
