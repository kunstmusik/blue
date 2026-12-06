import ScenePlacementDialog from '../../clips/ScenePlacementDialog';
import {
  captureClipsContext,
  clipTrackColumns,
  type ClipsContext,
} from '../../clips/clip-commands';
import { clipTransferFamily, clipTransferGesture } from '../../clips/clip-transfers';
import { containsNode } from '../../../../../utils/cross-realm-dom';
import { beatsToSeconds as projectBeatsToSeconds } from '../../../../../time/time-unit-logic';
import { AudioClipFitMenuItem } from './ScoreTimeCanvasContextMenus';
import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import ShiftObjectsDialog from '../ShiftObjectsDialog';
import ClipDestinationDialog, {
  type ClipDestinationSource,
} from '../../clips/ClipDestinationDialog';
import { ClipsMenuItem } from '../../clips/ClipsMenuItem';
import { ChevronRight, GripVertical } from 'lucide-react';
import { toast } from 'sonner';
import {
  getAllSoundObjectTypeDescriptors,
  isSyncedAudioClipMode,
  snapValueToBeats,
  type SnapValueName,
} from '@blue/data';
import type {
  AudioFadeType,
  AudioClipBarRendererSnapshot,
  MeterMapSnapshot,
  ScoreLayerGroupSnapshot,
  ScoreObjectEditorTargetSnapshot,
  TempoMapSnapshot,
  TrackLayerGroupSnapshot,
  TrackItemTransfer,
  TrackRef,
} from '../../../../../../shared/project-editor';
import type { ScoreObjectClipboardEntry } from '../../../../../stores/score-selection-store';
import { useScoreSelectionStore } from '../../../../../stores/score-selection-store';
import { useLayerSelectionStore } from '../../../../../stores/layer-selection-store';
import { buildSelectionKey, getLayerSelectionId } from '../layer-selection-utils';
import { useLibraryStore } from '../../../../../stores/library-store';
import {
  getEffectiveProjectDocumentRevision,
  getProjectDocumentId,
  getProjectDocumentRevision,
  useProjectStore,
} from '../../../../../stores/project-store';
import { registerHistoryEditorSettlement } from '../../../../../lib/history-scope-router';
import { useMidiRoutingStore } from '../../../../../stores/midi-routing-store';
import { useWorkbenchStore } from '../../../../../stores/workbench-store';
import { buildSetSelectionToLayerColorPatch } from '../score-color-actions';
import { RenderBar } from '../bar-renderers/renderer-registry';
import AutomationLayerOverlay from '../automation/AutomationLayerOverlay';
import type { ScoreAutomationPatch } from '../../../../../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../../../../../shared/project-history';
import { attachHostGesture } from '../../../../../lib/host-gesture';
import type { ScoreObjectDoubleClick, ScoreRowObjectSnapshot } from '../types';
import { DEFAULT_ROW_HEIGHT, GROUP_SPACER } from '../types';
import { createFrameSnapContext, snapBeatToGrid } from '../snap-grid-utils';
import { useScoreViewportBounds } from '../score-viewport-scroll';
import {
  canHydrateClipboardEntries,
  clipboardNeedsXmlHydration,
  collectClipboardEntriesForSelection,
  hydrateClipboardEntriesXml,
  layerGroupAcceptsObjectType,
  readScoreEntryXml,
} from './score-clipboard-utils';
import {
  buildTimelineGlobalLayerData,
  collectTimelineBoundarySelection,
  collectTimelineLayerSelection,
  findTimelineGlobalLayerAtY,
  findTimelineHit,
  findTimelineItemAtX,
  findTimelineLayerAtY,
  getTimelineLayerAdjustBounds,
  selectionIntersectsTimelineItem,
  timelinePointerDeltaBeats,
} from './score-timeline-gesture-utils';
import { secondsToBeats as tempoMapSecondsToBeats } from '../tempo-map-utils';
import type { ScoreInsertionLocation } from '../../../../../../shared/unified-library';
import { isCsoundAudioSourcePath } from '../../../../../../shared/file-manager';
import {
  dataTransferCanAcceptAudioDrop,
  dataTransferMayCarryAudioDrop,
  readAudioDropSource,
} from '../../tools/file-manager/file-manager-drag-drop';
import { getAudioFileDuration, subscribeAudioFileDuration } from './audio-file-duration-cache';
import ScoreObjectColorPicker, {
  type ScoreObjectColorPickerHandle,
} from './ScoreObjectColorPicker';
import type { ColorPickerAnchorRect } from '../../../../ColorPicker';
import {
  PopoutContextMenuPortal,
  navigatePopoutMenu,
  portalEventIsolationProps,
} from '../../../../../hooks/host-portals';
import {
  isContextMenuKey,
  openKeyboardContextMenu,
} from '../../../../../utils/keyboard-context-menu';

interface Props {
  group: TrackLayerGroupSnapshot;
  visibleStartBeats?: number;
  visibleEndBeats?: number;
  allLayerGroups?: ScoreLayerGroupSnapshot[];
  projectSessionId: number;
  projectRevision: number;
  scoreRootGroupId: string;
  scoreContainerPath: ScoreInsertionLocation['containerPath'];
  mode?: 'score' | 'singleLine' | 'multiLine';
  totalBeats: number;
  pixelsPerBeat: number;
  snapEnabled: boolean;
  snapValue: SnapValueName;
  tempo: number;
  tempoMap: TempoMapSnapshot;
  smpteFrameRate: number;
  meterMap: MeterMapSnapshot;
  onDoubleClickObject?: ScoreObjectDoubleClick;
  getCopyFocusFallback?: () => HTMLElement | null;
}

type GestureMode =
  | 'marquee'
  | 'move'
  | 'resizeLeft'
  | 'resizeRight'
  | 'fadeIn'
  | 'fadeOut'
  | 'slideFileStart';

interface TrackPreview {
  startBeats: number;
  durationBeats: number;
}

interface OriginalTrackItem {
  objectId: string;
  objectType: string;
  groupId: string;
  layerIndex: number;
  globalLayerIndex: number;
  startBeats: number;
  durationBeats: number;
  startTimeBase: string;
  durationTimeBase: string;
  fadeInBeats: number;
  fadeOutBeats: number;
  audio?: AudioClipBarRendererSnapshot;
  editorTarget?: ScoreObjectEditorTargetSnapshot;
}

interface GestureState {
  mode: GestureMode;
  gestureId: string;
  documentId?: string;
  sessionId?: number;
  documentRevision?: number;
  startClientX: number;
  startClientY: number;
  startBeats: number;
  startLayerIndex: number;
  startGlobalLayer: number;
  startGroupYOffset: number;
  minLayerAdjust: number;
  maxLayerAdjust: number;
  globalLayerMap: Array<{ groupId: string; localIndex: number }>;
  activeObjectId?: string;
  startFadeBeats?: number;
  startFileStartBeats?: number;
  boundedSourceSeconds?: number;
  audioDurationBeats?: number;
  looping?: boolean;
  resizeReferenceStartBeats?: number;
  resizeReferenceDurationBeats?: number;
  additive: boolean;
  originals: OriginalTrackItem[];
}

interface AudioClipPreview {
  fadeInBeats?: number;
  fadeOutBeats?: number;
  fileStartTimeBeats?: number;
  sourceStartSeconds?: number;
  sourceEndSeconds?: number;
}

interface FadeContextMenuState {
  objectId: string;
  target?: ScoreObjectEditorTargetSnapshot;
  side: 'fadeIn' | 'fadeOut';
}

const RESIZE_EDGE_PX = 5;
const MIN_TRACK_ITEM_DURATION = 0.25;
const FADE_HANDLE_SIZE = 5;
const FADE_HANDLE_OUTLINE = '0 0 0 1px #000000';
const AUDIO_FADE_TYPE_OPTIONS: Array<{ value: AudioFadeType; label: string }> = [
  { value: 'LINEAR', label: 'Linear' },
  { value: 'CONSTANT_POWER', label: 'Constant Power' },
  { value: 'S_CURVE', label: 'S-Curve' },
  { value: 'FAST', label: 'Fast' },
  { value: 'SLOW', label: 'Slow' },
];
const TRACK_SOUND_OBJECT_TYPES = getAllSoundObjectTypeDescriptors()
  .filter(
    (descriptor) =>
      descriptor.trackPlacement === 'compatible' &&
      descriptor.typeName !== 'Sound' &&
      descriptor.typeName !== 'ObjectBuilder',
  )
  .map((descriptor) => descriptor.typeName)
  .sort((a, b) => a.localeCompare(b));

function trackRef(
  group: TrackLayerGroupSnapshot,
  trackId: string,
  sessionId: number,
  revision: number,
) {
  return {
    rootGroupId: group.groupId,
    trackId,
    projectSessionId: sessionId,
    projectRevision: revision,
  } as const;
}

function itemTransfer(item: ScoreObjectClipboardEntry | ScoreRowObjectSnapshot): TrackItemTransfer {
  return {
    objectType: item.objectType,
    name: item.name,
    startBeats: item.startBeats,
    durationBeats: item.durationBeats,
    startTimeBase: item.startTimeBase,
    durationTimeBase: item.durationTimeBase,
    backgroundColor: item.backgroundColor,
    serializedXml: item.serializedXml,
  };
}

function clampBeat(value: number, totalBeats: number): number {
  return Math.max(0, Math.min(totalBeats, Number.isFinite(value) ? value : 0));
}

export default function TrackLayerGroupCanvas({
  group,
  visibleStartBeats: propVisibleStartBeats,
  visibleEndBeats: propVisibleEndBeats,
  allLayerGroups = [group],
  projectSessionId,
  projectRevision,
  scoreRootGroupId,
  scoreContainerPath,
  mode = 'score',
  totalBeats,
  pixelsPerBeat,
  snapEnabled,
  snapValue,
  tempo,
  tempoMap,
  smpteFrameRate,
  meterMap,
  onDoubleClickObject,
  getCopyFocusFallback,
}: Props) {
  const { visibleStartBeats, visibleEndBeats } = useScoreViewportBounds(
    pixelsPerBeat,
    propVisibleStartBeats,
    propVisibleEndBeats,
  );
  const frameSnapContext = useMemo(
    () => createFrameSnapContext(tempoMap, smpteFrameRate, tempo),
    [tempoMap, smpteFrameRate, tempo],
  );
  const audioClipClock = useMemo(
    () =>
      group.audioClipTempoMap
        ? createFrameSnapContext(group.audioClipTempoMap, smpteFrameRate)
        : frameSnapContext,
    [frameSnapContext, group.audioClipTempoMap, smpteFrameRate],
  );
  const audioOutputSeconds = useCallback(
    (from: number, to: number) =>
      projectBeatsToSeconds(to, audioClipClock) - projectBeatsToSeconds(from, audioClipClock),
    [audioClipClock],
  );
  const containerRef = useRef<HTMLDivElement>(null);
  const getLocalCopyFocusFallback = useCallback(
    () => containerRef.current ?? getCopyFocusFallback?.() ?? null,
    [getCopyFocusFallback],
  );
  const copySourceFocus = useRef<HTMLElement>(null);
  const colorPickerRef = useRef<ScoreObjectColorPickerHandle>(null);
  const colorPickerAnchorRef = useRef<ColorPickerAnchorRect | null>(null);
  const colorPickerAnchorElementRef = useRef<HTMLElement | null>(null);
  const pendingColorTargetsRef = useRef<ScoreObjectEditorTargetSnapshot[]>([]);
  const gestureRef = useRef<GestureState | null>(null);
  const [marquee, setMarquee] = useState<{
    startX: number;
    startY: number;
    endX: number;
    endY: number;
  } | null>(null);
  const marqueeRef = useRef<typeof marquee>(null);
  const [contextMenuPos, setContextMenuPos] = useState<{
    xBeats: number;
    layerIndex: number;
  } | null>(null);
  const [showShiftDialog, setShowShiftDialog] = useState(false);
  const [contextMenuObjectId, setContextMenuObjectId] = useState<string | null>(null);
  const [clipDestination, setClipDestination] = useState<ClipDestinationSource | null>(null);
  const [clipPlacement, setClipPlacement] = useState<{
    sceneId: string;
    clipId?: string;
    sourceTrack?: TrackRef;
    anchor: { context: ClipsContext; beat: number };
  } | null>(null);
  const [placementFeedback, setPlacementFeedback] = useState('');
  const scoreDragId = useRef<string | null>(null);
  const clearPlacementFeedback = useCallback(() => setPlacementFeedback(''), []);
  useEffect(
    () => () => {
      clipTransferGesture.unwatch(clearPlacementFeedback);
      if (scoreDragId.current) clipTransferGesture.end(scoreDragId.current);
    },
    [clearPlacementFeedback],
  );
  const [previewByObjectId, setPreviewByObjectId] = useState<Record<string, TrackPreview>>({});
  const [audioPreviewByObjectId, setAudioPreviewByObjectId] = useState<
    Record<string, AudioClipPreview>
  >({});
  const [fadeContextMenu, setFadeContextMenu] = useState<FadeContextMenuState | null>(null);
  const [hoveredAudioObjectId, setHoveredAudioObjectId] = useState<string | null>(null);
  const [cursorOverride, setCursorOverride] = useState<string | null>(null);
  const [audioDropGhost, setAudioDropGhost] = useState<{
    left: number;
    top: number;
    width: number;
    height: number;
  } | null>(null);
  const lastAudioDropSourceRef = useRef<{ path: string; x: number; y: number } | null>(null);
  const pendingMovePatchRef = useRef<
    Array<{
      target: ScoreObjectEditorTargetSnapshot;
      targetStartBeats: number;
      targetLayerIndex: number;
      targetGroupId: string;
    }>
  >([]);
  const pendingSharedPropertyPatchRef = useRef<
    Map<string, { startBeats?: number; durationBeats?: number }>
  >(new Map());
  const pendingFadePatchRef = useRef<Map<string, { fadeInBeats?: number; fadeOutBeats?: number }>>(
    new Map(),
  );
  const pendingFileStartPatchRef = useRef<
    Map<string, { fileStartTimeBeats: number; sourceStartSeconds?: number }>
  >(new Map());

  const selectedObjectIds = useScoreSelectionStore((state) => state.selectedObjectIds);
  const clipboard = useScoreSelectionStore((state) => state.clipboard);
  const select = useScoreSelectionStore((state) => state.select);
  const clearSelection = useScoreSelectionStore((state) => state.clearSelection);
  const setSelection = useScoreSelectionStore((state) => state.setSelection);
  const addToSelection = useScoreSelectionStore((state) => state.addToSelection);
  const copySelected = useScoreSelectionStore((state) => state.copySelected);
  const setAudioDropGuideBeat = useScoreSelectionStore((state) => state.setAudioDropGuideBeat);
  const setGestureProjection = useScoreSelectionStore((state) => state.setGestureProjection);
  const clearGestureProjection = useScoreSelectionStore((state) => state.clearGestureProjection);
  const setLiveSharedProperties = useScoreSelectionStore((state) => state.setLiveSharedProperties);
  const clearLiveSharedProperties = useScoreSelectionStore(
    (state) => state.clearLiveSharedProperties,
  );
  const selectedLayerKeys = useLayerSelectionStore((state) => state.selectedKeys);
  const clearLayerSelection = useLayerSelectionStore((state) => state.clear);
  const captureScoreSoundObject = useLibraryStore((state) => state.captureScoreSoundObject);
  const applyProjectDocumentPatch = useProjectStore((state) => state.applyProjectDocumentPatch);
  const flushPendingPatches = useProjectStore((state) => state.flushPendingPatches);
  const commitAutomationPatch = useCallback(
    async (patch: ScoreAutomationPatch, metadata?: ProjectDocumentCommitMetadata) => {
      await applyProjectDocumentPatch(
        { score: patch },
        metadata ?? { label: 'Edit Score Automation' },
      );
      await flushPendingPatches();
    },
    [applyProjectDocumentPatch, flushPendingPatches],
  );
  const moveScoreObjects = useProjectStore((state) => state.moveScoreObjects);
  const resizeScoreObjects = useProjectStore((state) => state.resizeScoreObjects);
  const setAudioClipEditorPreview = useProjectStore((state) => state.setAudioClipEditorPreview);
  const clearAudioClipEditorPreview = useProjectStore((state) => state.clearAudioClipEditorPreview);
  const openPanel = useWorkbenchStore((state) => state.openPanel);

  const contentWidth = totalBeats * pixelsPerBeat;
  const snapBeats = snapEnabled
    ? snapValueToBeats(snapValue, tempo, smpteFrameRate, 44100, pixelsPerBeat)
    : 0;
  const snapBeat = useCallback(
    (beats: number, direction: 'floor' | 'nearest') => {
      if (!snapEnabled || snapBeats <= 0) return beats;
      return snapBeatToGrid(beats, direction, snapValue, snapBeats, meterMap, frameSnapContext);
    },
    [meterMap, snapBeats, snapEnabled, snapValue, frameSnapContext],
  );
  const beatsToSeconds = useCallback(
    (beats: number) => (tempo > 0 ? (Math.max(0, beats) * 60) / tempo : Math.max(0, beats)),
    [tempo],
  );

  const toLocalXY = useCallback((clientX: number, clientY: number) => {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return { x: clientX - rect.left, y: clientY - rect.top };
  }, []);

  const getDisplayItem = useCallback(
    (item: ScoreRowObjectSnapshot): ScoreRowObjectSnapshot => {
      const timingPreview = previewByObjectId[item.objectId];
      const audioPreview = audioPreviewByObjectId[item.objectId];
      const timed = timingPreview
        ? {
            ...item,
            startBeats: timingPreview.startBeats,
            durationBeats: timingPreview.durationBeats,
          }
        : item;
      if (!audioPreview || timed.barRenderer.kind !== 'audioClip') return timed;
      return {
        ...timed,
        barRenderer: {
          ...timed.barRenderer,
          fileStartTimeBeats:
            audioPreview.fileStartTimeBeats ?? timed.barRenderer.fileStartTimeBeats,
          fadeInBeats: audioPreview.fadeInBeats ?? timed.barRenderer.fadeInBeats,
          fadeOutBeats: audioPreview.fadeOutBeats ?? timed.barRenderer.fadeOutBeats,
        },
      };
    },
    [audioPreviewByObjectId, previewByObjectId],
  );

  const collectSelectedOriginals = useCallback(
    (
      primaryItem: ScoreRowObjectSnapshot,
      groupStartIndexById: Map<string, number>,
    ): OriginalTrackItem[] => {
      const selectedIds = selectedObjectIds.has(primaryItem.objectId)
        ? new Set(selectedObjectIds)
        : new Set([primaryItem.objectId]);
      const originals: OriginalTrackItem[] = [];
      for (const layerGroup of allLayerGroups) {
        const groupStart = groupStartIndexById.get(layerGroup.groupId) ?? 0;
        for (let layerIndex = 0; layerIndex < layerGroup.layers.length; layerIndex += 1) {
          for (const candidate of layerGroup.layers[layerIndex]!.items) {
            if (!selectedIds.has(candidate.objectId)) continue;
            const display = getDisplayItem(candidate);
            originals.push({
              objectId: candidate.objectId,
              objectType: candidate.objectType,
              groupId: layerGroup.groupId,
              layerIndex,
              globalLayerIndex: groupStart + layerIndex,
              startBeats: display.startBeats,
              durationBeats: display.durationBeats,
              startTimeBase: candidate.startTimeBase,
              durationTimeBase: candidate.durationTimeBase,
              fadeInBeats:
                display.barRenderer.kind === 'audioClip' ? display.barRenderer.fadeInBeats : 0,
              fadeOutBeats:
                display.barRenderer.kind === 'audioClip' ? display.barRenderer.fadeOutBeats : 0,
              audio: display.barRenderer.kind === 'audioClip' ? display.barRenderer : undefined,
              editorTarget: candidate.editorTarget,
            });
          }
        }
      }
      return originals;
    },
    [allLayerGroups, getDisplayItem, selectedObjectIds],
  );

  const clearPreview = useCallback(() => {
    setPreviewByObjectId({});
  }, []);

  const gestureDisposerRef = useRef<(() => void) | null>(null);
  const unregisterSettlementRef = useRef<(() => void) | null>(null);

  const handleCancel = useCallback(() => {
    unregisterSettlementRef.current?.();
    unregisterSettlementRef.current = null;
    gestureDisposerRef.current?.();
    gestureDisposerRef.current = null;
    if (gestureRef.current) {
      for (const item of gestureRef.current.originals) clearAudioClipEditorPreview(item.objectId);
      clearGestureProjection(gestureRef.current.gestureId);
    } else {
      clearGestureProjection();
    }
    clearLiveSharedProperties();
    clearPreview();
    setAudioPreviewByObjectId({});
    pendingMovePatchRef.current = [];
    pendingSharedPropertyPatchRef.current.clear();
    pendingFadePatchRef.current.clear();
    pendingFileStartPatchRef.current.clear();
    gestureRef.current = null;
    setMarquee(null);
    setCursorOverride(null);
  }, [
    clearAudioClipEditorPreview,
    clearGestureProjection,
    clearLiveSharedProperties,
    clearPreview,
  ]);

  useEffect(() => {
    const gesture = gestureRef.current;
    if (!gesture || gesture.mode === 'marquee') return;
    if (gesture.originals.some((item) => !selectedObjectIds.has(item.objectId))) handleCancel();
  }, [handleCancel, selectedObjectIds]);

  const handleCancelRef = useRef(handleCancel);
  handleCancelRef.current = handleCancel;

  const beginGesture = useCallback((gesture: GestureState, targetElement?: HTMLElement | null) => {
    gesture.documentId = getProjectDocumentId() ?? '';
    gesture.sessionId = useProjectStore?.getState?.()?.sessionId;
    gesture.documentRevision = getProjectDocumentRevision();
    gestureRef.current = gesture;
    gestureDisposerRef.current?.();
    const host = targetElement?.ownerDocument ?? containerRef.current?.ownerDocument ?? document;

    unregisterSettlementRef.current = registerHistoryEditorSettlement(host, async () => {
      unregisterSettlementRef.current?.();
      unregisterSettlementRef.current = null;
      handleMouseUpRef.current();
      return useProjectStore?.getState?.()?.flushPendingPatches?.();
    });

    gestureDisposerRef.current = attachHostGesture({
      host,
      onMove: (e) => {
        handleMouseMoveRef.current(e as MouseEvent);
      },
      onRelease: () => {
        handleMouseUpRef.current();
      },
      onEscape: () => {
        handleCancelRef.current();
      },
      onBlur: () => {
        handleCancelRef.current();
      },
      onCancel: () => {
        handleCancelRef.current();
      },
    });
  }, []);

  useEffect(() => {
    if (Object.keys(audioPreviewByObjectId).length === 0) return;
    const current = new Map<
      string,
      { fileStartTimeBeats: number; fadeInBeats: number; fadeOutBeats: number }
    >();
    for (const layer of group.layers) {
      for (const item of layer.items) {
        if (item.barRenderer.kind !== 'audioClip') continue;
        current.set(item.objectId, {
          fileStartTimeBeats: item.barRenderer.fileStartTimeBeats,
          fadeInBeats: item.barRenderer.fadeInBeats,
          fadeOutBeats: item.barRenderer.fadeOutBeats,
        });
      }
    }
    const settled = Object.entries(audioPreviewByObjectId)
      .filter(([objectId, preview]) => {
        const value = current.get(objectId);
        return (
          !value ||
          ((preview.fileStartTimeBeats === undefined ||
            Math.abs(preview.fileStartTimeBeats - value.fileStartTimeBeats) < 1e-6) &&
            (preview.fadeInBeats === undefined ||
              Math.abs(preview.fadeInBeats - value.fadeInBeats) < 1e-6) &&
            (preview.fadeOutBeats === undefined ||
              Math.abs(preview.fadeOutBeats - value.fadeOutBeats) < 1e-6))
        );
      })
      .map(([objectId]) => objectId);
    if (settled.length === 0) return;
    setAudioPreviewByObjectId((previous) => {
      const next = { ...previous };
      settled.forEach((objectId) => delete next[objectId]);
      return next;
    });
    settled.forEach(clearAudioClipEditorPreview);
  }, [audioPreviewByObjectId, clearAudioClipEditorPreview, group.layers]);

  useEffect(() => {
    return subscribeAudioFileDuration(() => {
      const last = lastAudioDropSourceRef.current;
      if (!last) return;
      const durationSeconds = getAudioFileDuration(last.path);
      if (durationSeconds !== null && durationSeconds > 0) {
        const layerHit = findTimelineLayerAtY(group.layers, last.y, DEFAULT_ROW_HEIGHT);
        if (!layerHit) return;
        const startBeats = clampBeat(snapBeat(last.x / pixelsPerBeat, 'floor'), totalBeats);
        const durationBeats = tempoMapSecondsToBeats(durationSeconds, tempoMap);
        setAudioDropGhost({
          left: startBeats * pixelsPerBeat,
          top: layerHit.layerTop,
          width: Math.max(4, durationBeats * pixelsPerBeat),
          height: layerHit.layer.height || DEFAULT_ROW_HEIGHT,
        });
      }
    });
  }, [clampBeat, group.layers, pixelsPerBeat, snapBeat, tempoMap, totalBeats]);

  useEffect(() => {
    return () => {
      setAudioDropGuideBeat(null);
    };
  }, [setAudioDropGuideBeat]);

  const getSelectedEntries = useCallback(
    () => collectClipboardEntriesForSelection(allLayerGroups, selectedObjectIds),
    [allLayerGroups, selectedObjectIds],
  );

  const handleRemove = useCallback(() => {
    const targets = getSelectedEntries()
      .map((entry) => entry.editorTarget)
      .filter((target): target is ScoreObjectEditorTargetSnapshot => target !== undefined);
    if (targets.length === 0) return;
    void applyProjectDocumentPatch({ score: { type: 'removeScoreObjects', targets } });
    clearSelection();
  }, [applyProjectDocumentPatch, clearSelection, getSelectedEntries]);

  const handleCopy = useCallback(() => {
    const entries = getSelectedEntries();
    if (entries.length === 0) return;
    const copySessionId = useProjectStore?.getState?.()?.sessionId;
    const getEffectiveRevision = (): number =>
      getEffectiveProjectDocumentRevision(projectSessionId, projectRevision);
    const target = entries[0]!.editorTarget;
    const canCaptureSingle = entries.length === 1 && entries[0]!.objectType !== 'AudioClip';
    const location = canCaptureSingle
      ? (target?.location ?? target?.sourceInstanceLocation)
      : undefined;
    const selectionId = canCaptureSingle ? target?.selectionId : undefined;
    const generation = copySelected(entries);
    if (canHydrateClipboardEntries(entries)) {
      void hydrateClipboardEntriesXml(entries).then((hydrated) => {
        if (useProjectStore?.getState?.()?.sessionId !== copySessionId) return;
        if (useScoreSelectionStore.getState().clipboardGeneration === generation) {
          copySelected(hydrated, generation);
          if (location && !clipboardNeedsXmlHydration(hydrated)) {
            void captureScoreSoundObject({
              projectSessionId,
              projectRevision: getEffectiveRevision(),
              ...(selectionId ? { selectionId } : {}),
              location,
            });
          }
        }
      });
      return;
    }
    if (!location) return;
    void captureScoreSoundObject({
      projectSessionId,
      projectRevision: getEffectiveRevision(),
      ...(selectionId ? { selectionId } : {}),
      location,
    });
  }, [
    captureScoreSoundObject,
    copySelected,
    getSelectedEntries,
    projectRevision,
    projectSessionId,
  ]);

  const handleCut = useCallback(() => {
    const entries = getSelectedEntries();
    if (entries.length === 0) return;
    const cutSessionId = useProjectStore?.getState?.()?.sessionId;
    const generation = useScoreSelectionStore.getState().beginClipboardAction();
    const getEffectiveRevision = (): number =>
      getEffectiveProjectDocumentRevision(projectSessionId, projectRevision);
    const targets = entries
      .map((entry) => entry.editorTarget)
      .filter((target): target is ScoreObjectEditorTargetSnapshot => target !== undefined);
    const removeTargets = (): void => {
      if (targets.length > 0) {
        void applyProjectDocumentPatch({ score: { type: 'removeScoreObjects', targets } });
      }
      clearSelection();
    };
    const needsXml = canHydrateClipboardEntries(entries);
    const canCaptureSingle = entries.length === 1 && entries[0]!.objectType !== 'AudioClip';
    const singleTarget = canCaptureSingle ? entries[0]!.editorTarget : undefined;
    const singleLocation = singleTarget?.location ?? singleTarget?.sourceInstanceLocation;
    const selectionId = singleTarget?.selectionId;
    if (!needsXml && !singleLocation) {
      copySelected(entries, generation);
      removeTargets();
      return;
    }
    void (async () => {
      const hydrated = needsXml ? await hydrateClipboardEntriesXml(entries) : entries;
      if (useProjectStore?.getState?.()?.sessionId !== cutSessionId) return;
      if (needsXml && clipboardNeedsXmlHydration(hydrated)) {
        toast.error('Unable to read selected sound object XML for cut.');
        return;
      }
      const captured = singleLocation
        ? await captureScoreSoundObject({
            projectSessionId,
            projectRevision: getEffectiveRevision(),
            ...(selectionId ? { selectionId } : {}),
            location: singleLocation,
          })
        : true;
      if (useProjectStore?.getState?.()?.sessionId !== cutSessionId) return;
      if (!captured) return;
      copySelected(hydrated, generation);
      removeTargets();
    })();
  }, [
    applyProjectDocumentPatch,
    captureScoreSoundObject,
    clearSelection,
    copySelected,
    getSelectedEntries,
    projectRevision,
    projectSessionId,
  ]);

  const commitMoves = useCallback(
    (
      moves: Array<{ entry: ScoreObjectClipboardEntry; targetStartBeats: number }>,
      label = 'Move Track Objects',
    ) => {
      const optimisticMoves = moves.map(({ entry, targetStartBeats }) => ({
        objectId: entry.objectId,
        targetStartBeats,
        targetLayerIndex: entry.layerIndex,
        targetGroupId: entry.groupId,
      }));
      moveScoreObjects(optimisticMoves);
      const canonicalMoves = moves.flatMap(({ entry, targetStartBeats }) =>
        entry.editorTarget
          ? [
              {
                target: entry.editorTarget,
                targetStartBeats,
                targetLayerIndex: entry.layerIndex,
                targetGroupId: entry.groupId,
              },
            ]
          : [],
      );
      if (canonicalMoves.length > 0) {
        void applyProjectDocumentPatch(
          {
            score: { type: 'moveScoreObjects', moves: canonicalMoves },
          },
          { label, phase: 'single' },
        );
      }
    },
    [applyProjectDocumentPatch, moveScoreObjects],
  );

  const handleFollowTheLeader = useCallback(() => {
    const sorted = [...getSelectedEntries()].sort((a, b) => a.startBeats - b.startBeats);
    if (sorted.length < 2) return;
    let cursor = sorted[0]!.startBeats;
    commitMoves(
      sorted.map((entry) => {
        const targetStartBeats = cursor;
        cursor += entry.durationBeats;
        return { entry, targetStartBeats };
      }),
      'Follow The Leader',
    );
  }, [commitMoves, getSelectedEntries]);

  const handleReverse = useCallback(() => {
    const entries = getSelectedEntries();
    if (entries.length < 2) return;
    const start = Math.min(...entries.map((entry) => entry.startBeats));
    const end = Math.max(...entries.map((entry) => entry.startBeats + entry.durationBeats));
    commitMoves(
      entries.map((entry) => ({
        entry,
        targetStartBeats: start + end - (entry.startBeats + entry.durationBeats),
      })),
      'Reverse Track Objects',
    );
  }, [commitMoves, getSelectedEntries]);

  const handleAlign = useCallback(
    (alignment: 'left' | 'center' | 'right') => {
      const entries = getSelectedEntries();
      if (entries.length < 2) return;
      if (alignment === 'left') {
        const start = Math.min(...entries.map((entry) => entry.startBeats));
        commitMoves(
          entries.map((entry) => ({ entry, targetStartBeats: start })),
          'Align Left',
        );
      } else if (alignment === 'right') {
        const end = Math.max(...entries.map((entry) => entry.startBeats + entry.durationBeats));
        commitMoves(
          entries.map((entry) => ({
            entry,
            targetStartBeats: Math.max(0, end - entry.durationBeats),
          })),
          'Align Right',
        );
      } else {
        const start = Math.min(...entries.map((entry) => entry.startBeats));
        const end = Math.max(...entries.map((entry) => entry.startBeats + entry.durationBeats));
        const center = (start + end) / 2;
        commitMoves(
          entries.map((entry) => ({
            entry,
            targetStartBeats: Math.max(0, center - entry.durationBeats / 2),
          })),
          'Align Center',
        );
      }
    },
    [commitMoves, getSelectedEntries],
  );

  const handleShift = useCallback(() => {
    const entries = getSelectedEntries();
    if (entries.length === 0) return;
    setShowShiftDialog(true);
  }, [getSelectedEntries]);

  const handleConfirmShift = useCallback(
    (amount: number) => {
      const entries = getSelectedEntries();
      if (entries.length === 0) return;
      commitMoves(
        entries.map((entry) => ({ entry, targetStartBeats: entry.startBeats + amount })),
        'Shift Track Objects',
      );
    },
    [commitMoves, getSelectedEntries],
  );

  const minStartBeats = useMemo(() => {
    const entries = getSelectedEntries();
    return entries.length > 0 ? Math.min(...entries.map((e) => e.startBeats)) : 0;
  }, [getSelectedEntries]);

  const handleSetSubjectiveToObjective = useCallback(() => {
    const entries = getSelectedEntries();
    if (entries.length === 0 || entries.some((entry) => entry.objectType === 'AudioClip')) return;
    const targets = entries
      .map((entry) => entry.editorTarget)
      .filter((target): target is ScoreObjectEditorTargetSnapshot => target !== undefined);
    if (targets.length > 0) {
      void applyProjectDocumentPatch({
        score: { type: 'setSubjectiveDurationToObjective', targets },
      });
    }
  }, [applyProjectDocumentPatch, getSelectedEntries]);

  const handleColorSelected = useCallback(
    (backgroundColor: number) => {
      const targets = pendingColorTargetsRef.current;
      void Promise.all(
        targets.map((target) =>
          applyProjectDocumentPatch({
            score: {
              type: 'updateSharedProperties',
              target,
              patch: { backgroundColor },
            },
          }),
        ),
      );
    },
    [applyProjectDocumentPatch],
  );

  const handleSetColor = useCallback(() => {
    const entries = getSelectedEntries();
    if (entries.length === 0) return;
    const targets = entries
      .map((entry) => entry.editorTarget)
      .filter((target): target is ScoreObjectEditorTargetSnapshot => target !== undefined);
    const anchor = colorPickerAnchorRef.current;
    if (targets.length === 0 || !anchor) return;
    pendingColorTargetsRef.current = targets;
    colorPickerRef.current?.open(
      entries[0]!.backgroundColor,
      anchor,
      colorPickerAnchorElementRef.current,
    );
  }, [getSelectedEntries]);

  const handleSetToLayerColor = useCallback(async () => {
    const entries = getSelectedEntries();
    if (entries.length === 0) return;
    const pair = buildSetSelectionToLayerColorPatch({
      selection: entries,
      layerGroups: allLayerGroups,
    });
    if (pair) {
      try {
        await applyProjectDocumentPatch(pair, {
          label: 'Set to Layer Color',
          phase: 'single',
        });
      } catch {
        // Rejection reconciliation - do not record history entry
      }
    }
  }, [getSelectedEntries, allLayerGroups, applyProjectDocumentPatch]);

  const handleReplaceWithBuffer = useCallback(() => {
    const selected = getSelectedEntries();
    if (selected.length === 0 || clipboard.length !== 1) {
      toast.error('Copy one SoundObject or AudioClip before replacing selected objects.');
      return;
    }
    const replacement = clipboard[0]!;
    const invalid = selected.find((entry) => {
      const targetGroup = allLayerGroups.find((candidate) => candidate.groupId === entry.groupId);
      return (
        !targetGroup || !layerGroupAcceptsObjectType(targetGroup.groupType, replacement.objectType)
      );
    });
    if (invalid) {
      toast.error(
        `${replacement.objectType} is not compatible with the selected destination layer.`,
      );
      return;
    }
    const replaceSessionId = useProjectStore?.getState?.()?.sessionId;
    const needsXml = canHydrateClipboardEntries([replacement]);
    const removeTargets = selected
      .map((entry) => entry.editorTarget)
      .filter((target): target is ScoreObjectEditorTargetSnapshot => target !== undefined);
    void (async () => {
      const hydratedReplacement = needsXml
        ? ((await hydrateClipboardEntriesXml([replacement]))[0] ?? replacement)
        : replacement;
      if (useProjectStore?.getState?.()?.sessionId !== replaceSessionId) return;
      if (needsXml && clipboardNeedsXmlHydration([hydratedReplacement])) {
        return;
      }
      if (removeTargets.length > 0) {
        await applyProjectDocumentPatch({
          score: { type: 'removeScoreObjects', targets: removeTargets },
        });
      }
      for (const entry of selected) {
        await applyProjectDocumentPatch({
          score: {
            type: 'addScoreObjects',
            groupId: entry.groupId,
            objects: [
              {
                layerIndex: entry.layerIndex,
                objectType: hydratedReplacement.objectType,
                name: hydratedReplacement.name,
                startBeats: entry.startBeats,
                durationBeats: entry.durationBeats,
                startTimeBase: entry.startTimeBase,
                durationTimeBase: entry.durationTimeBase,
                backgroundColor: hydratedReplacement.backgroundColor,
                serializedXml: hydratedReplacement.serializedXml,
              },
            ],
          },
        });
      }
      clearSelection();
    })();
  }, [allLayerGroups, applyProjectDocumentPatch, clearSelection, clipboard, getSelectedEntries]);

  const handleExport = useCallback(async () => {
    const entries = getSelectedEntries();
    if (
      entries.length !== 1 ||
      entries[0]!.objectType === 'AudioClip' ||
      entries[0]!.objectType === 'Instance'
    ) {
      return;
    }
    const serializedXml = await readScoreEntryXml(entries[0]!);
    if (!serializedXml) return;
    try {
      const result = await window.blueAPI.exportScoreObject(serializedXml, entries[0]!.name);
      if (result.status === 'error') toast.error(result.error);
    } catch (error) {
      toast.error('Error: Could not export Sound Object.');
      console.error('Error exporting Sound Object', error);
    }
  }, [getSelectedEntries]);

  const handleImport = useCallback(async () => {
    if (!window.blueAPI?.importScoreObject || !contextMenuPos) return;
    try {
      const result = await window.blueAPI.importScoreObject();
      if (!result) return;
      if (!result.ok) {
        toast.error(result.error);
        return;
      }

      const imported = result.object;
      const layer =
        group.layers[Math.max(0, Math.min(contextMenuPos.layerIndex, group.layers.length - 1))];
      if (!layer) return;
      if (!layerGroupAcceptsObjectType('track', imported.objectType)) {
        toast.error(`${imported.objectType} cannot be imported into a Track.`);
        return;
      }

      const startBeats = clampBeat(snapBeat(contextMenuPos.xBeats, 'floor'), totalBeats);

      void applyProjectDocumentPatch({
        score: {
          type: 'addTrackItem',
          track: trackRef(group, layer.layerId, projectSessionId, projectRevision),
          item: {
            name: imported.name,
            durationBeats: imported.durationBeats,
            startTimeBase: imported.destinationTimeBase,
            durationTimeBase: imported.destinationTimeBase,
            backgroundColor: imported.backgroundColor,
            objectType: imported.objectType,
            serializedXml: imported.serializedXml,
          },
          startBeats,
        },
      });
    } catch (error) {
      toast.error('Error: Could not read Sound Object from file');
      console.error('Error importing Sound Object', error);
    }
  }, [
    applyProjectDocumentPatch,
    clampBeat,
    contextMenuPos,
    group,
    projectRevision,
    projectSessionId,
    snapBeat,
    totalBeats,
  ]);

  const addTrackItem = useCallback(
    (objectType: 'AudioClip' | string, startBeats: number, layerIndex: number) => {
      const layer = group.layers[Math.max(0, Math.min(layerIndex, group.layers.length - 1))];
      if (!layer || !layerGroupAcceptsObjectType('track', objectType)) return;
      void (async () => {
        try {
          await flushPendingPatches();
          await applyProjectDocumentPatch(
            {
              score: {
                type: 'addTrackItem',
                track: trackRef(
                  group,
                  layer.layerId,
                  projectSessionId,
                  getProjectDocumentRevision(),
                ),
                item: {
                  objectType,
                  ...(objectType === 'AudioClip' ? { name: 'AudioClip' } : {}),
                  durationBeats: 4,
                  startTimeBase: 'BEATS',
                  durationTimeBase: 'BEATS',
                },
                startBeats: clampBeat(snapBeat(startBeats, 'floor'), totalBeats),
              },
            },
            {
              label:
                objectType === 'AudioClip'
                  ? 'Add Audio Clip'
                  : objectType === 'Machine'
                    ? 'Add Machine'
                    : 'Add Score Object',
            },
          );
        } catch (error) {
          toast.error(
            `Could not add ${objectType}: ${error instanceof Error ? error.message : String(error)}`,
          );
        }
      })();
    },
    [applyProjectDocumentPatch, flushPendingPatches, group, projectSessionId, snapBeat, totalBeats],
  );

  const pasteAtTrackPosition = useCallback(
    (layerIndex: number, xBeats: number) => {
      if (clipboard.length === 0) return;
      const layer = group.layers[layerIndex];
      if (!layer) return;
      const pasteSessionId = useProjectStore?.getState?.()?.sessionId;
      const applyEntries = (entriesToPaste: typeof clipboard, didHydrate = false) => {
        if (useProjectStore?.getState?.()?.sessionId !== pasteSessionId) return;
        if (didHydrate && clipboardNeedsXmlHydration(entriesToPaste)) {
          return;
        }
        const revisionForPatch = didHydrate ? getProjectDocumentRevision() : projectRevision;
        const offset = xBeats - Math.min(...entriesToPaste.map((entry) => entry.startBeats));
        const patches = entriesToPaste.map((entry) => ({
          type: 'addTrackItem' as const,
          track: trackRef(group, layer.layerId, projectSessionId, revisionForPatch),
          item: itemTransfer(entry),
          startBeats: clampBeat(snapBeat(entry.startBeats + offset, 'floor'), totalBeats),
        }));
        for (const patch of patches) {
          if (layerGroupAcceptsObjectType('track', patch.item.objectType ?? '')) {
            void applyProjectDocumentPatch({ score: patch });
          }
        }
      };
      if (!canHydrateClipboardEntries(clipboard)) {
        applyEntries(clipboard);
        return;
      }
      void hydrateClipboardEntriesXml(clipboard).then((hydrated) => applyEntries(hydrated, true));
    },
    [
      applyProjectDocumentPatch,
      clipboard,
      group,
      projectRevision,
      projectSessionId,
      snapBeat,
      totalBeats,
    ],
  );

  const handlePaste = useCallback(() => {
    if (!contextMenuPos) return;
    pasteAtTrackPosition(contextMenuPos.layerIndex, contextMenuPos.xBeats);
  }, [contextMenuPos, pasteAtTrackPosition]);

  const handleMouseDown = useCallback(
    (event: React.MouseEvent<HTMLDivElement>) => {
      if (event.button !== 0 || (event.target as Element).closest?.('[data-score-transfer-handle]'))
        return;
      const { x, y } = toLocalXY(event.clientX, event.clientY);
      const xBeats = x / pixelsPerBeat;
      const hit = findTimelineHit(group.layers, xBeats, y, pixelsPerBeat, DEFAULT_ROW_HEIGHT);
      const layerHit = findTimelineLayerAtY(group.layers, y, DEFAULT_ROW_HEIGHT);

      if ((event.metaKey || event.ctrlKey) && !hit && layerHit && clipboard.length > 0) {
        event.preventDefault();
        pasteAtTrackPosition(layerHit.layerIndex, xBeats);
        gestureRef.current = null;
        return;
      }

      // Spec 067: an explicit pointer selection of a Track timeline surface
      // (empty location or contained ScoreObject/clip) focuses that Track. The
      // focus layer is the one under the pointer; identity is stable.
      const focusLayer = hit
        ? group.layers[hit.layerIndex]
        : layerHit
          ? group.layers[layerHit.layerIndex]
          : undefined;
      if (focusLayer) {
        useMidiRoutingStore.getState().focusTrack({
          projectSessionId,
          rootGroupId: group.groupId,
          trackId: focusLayer.layerId,
          displayName: focusLayer.name,
        });
      }

      if (!hit) {
        if (!event.shiftKey) {
          clearSelection();
          clearLayerSelection();
        }
        beginGesture(
          {
            mode: 'marquee',
            gestureId: `track-marquee-${crypto.randomUUID()}`,
            startClientX: event.clientX,
            startClientY: event.clientY,
            startBeats: xBeats,
            startLayerIndex:
              findTimelineLayerAtY(group.layers, y, DEFAULT_ROW_HEIGHT)?.layerIndex ?? 0,
            startGlobalLayer: 0,
            startGroupYOffset: 0,
            minLayerAdjust: 0,
            maxLayerAdjust: 0,
            globalLayerMap: [],
            additive: event.shiftKey,
            originals: [],
          },
          event.currentTarget,
        );
        marqueeRef.current = null;
        setMarquee(null);
        return;
      }

      if (event.shiftKey || event.metaKey || event.ctrlKey) {
        select(hit.item.objectId, true, hit.item.editorTarget);
        gestureRef.current = null;
        return;
      }
      if (!selectedObjectIds.has(hit.item.objectId)) {
        select(hit.item.objectId, false, hit.item.editorTarget);
      }

      const displayItem = getDisplayItem(hit.item);
      if (event.altKey && displayItem.barRenderer.kind === 'audioClip') {
        beginGesture(
          {
            mode: 'slideFileStart',
            gestureId: `track-slide-${crypto.randomUUID()}`,
            startClientX: event.clientX,
            startClientY: event.clientY,
            startBeats: displayItem.startBeats,
            startLayerIndex: hit.layerIndex,
            startGlobalLayer: hit.layerIndex,
            startGroupYOffset: 0,
            minLayerAdjust: 0,
            maxLayerAdjust: 0,
            globalLayerMap: [],
            activeObjectId: hit.item.objectId,
            startFileStartBeats: displayItem.barRenderer.fileStartTimeBeats,
            audioDurationBeats: displayItem.barRenderer.audioDurationBeats,
            looping: displayItem.barRenderer.looping,
            additive: false,
            originals: [
              {
                objectId: hit.item.objectId,
                objectType: hit.item.objectType,
                groupId: group.groupId,
                layerIndex: hit.layerIndex,
                globalLayerIndex: hit.layerIndex,
                startBeats: displayItem.startBeats,
                durationBeats: displayItem.durationBeats,
                startTimeBase: hit.item.startTimeBase,
                durationTimeBase: hit.item.durationTimeBase,
                fadeInBeats: displayItem.barRenderer.fadeInBeats,
                fadeOutBeats: displayItem.barRenderer.fadeOutBeats,
                audio: displayItem.barRenderer,
                editorTarget: hit.item.editorTarget,
              },
            ],
          },
          event.currentTarget,
        );
        return;
      }

      const globalData = buildTimelineGlobalLayerData(
        allLayerGroups,
        DEFAULT_ROW_HEIGHT,
        GROUP_SPACER,
      );
      const currentGroupStart = globalData.groupStartIndexById.get(group.groupId) ?? 0;
      const currentGroupYOffset = globalData.groupYOffsetById.get(group.groupId) ?? 0;
      const originals = collectSelectedOriginals(hit.item, globalData.groupStartIndexById);
      if (originals.length === 0) return;

      const localX = x - displayItem.startBeats * pixelsPerBeat;
      const width = Math.max(displayItem.durationBeats * pixelsPerBeat, 4);
      const onLeftEdge =
        selectedObjectIds.has(hit.item.objectId) && localX >= 0 && localX < RESIZE_EDGE_PX;
      const onRightEdge =
        selectedObjectIds.has(hit.item.objectId) &&
        localX > width - RESIZE_EDGE_PX &&
        localX <= width;
      let minLayerAdjust = 0;
      let maxLayerAdjust = 0;
      if (!onLeftEdge && !onRightEdge) {
        minLayerAdjust = Number.NEGATIVE_INFINITY;
        maxLayerAdjust = Number.POSITIVE_INFINITY;
        for (const original of originals) {
          const bounds = getTimelineLayerAdjustBounds(
            globalData.layerMap,
            original.objectType,
            original.globalLayerIndex,
            layerGroupAcceptsObjectType,
          );
          minLayerAdjust = Math.max(minLayerAdjust, bounds.min);
          maxLayerAdjust = Math.min(maxLayerAdjust, bounds.max);
        }
        if (!Number.isFinite(minLayerAdjust)) minLayerAdjust = 0;
        if (!Number.isFinite(maxLayerAdjust)) maxLayerAdjust = 0;
      }

      beginGesture(
        {
          mode: onLeftEdge ? 'resizeLeft' : onRightEdge ? 'resizeRight' : 'move',
          gestureId: `track-gesture-${crypto.randomUUID()}`,
          startClientX: event.clientX,
          startClientY: event.clientY,
          startBeats: xBeats,
          startLayerIndex: hit.layerIndex,
          startGlobalLayer: currentGroupStart + hit.layerIndex,
          startGroupYOffset: currentGroupYOffset,
          minLayerAdjust,
          maxLayerAdjust,
          globalLayerMap: globalData.layerMap.map(({ groupId, localIndex }) => ({
            groupId,
            localIndex,
          })),
          resizeReferenceStartBeats: displayItem.startBeats,
          resizeReferenceDurationBeats: displayItem.durationBeats,
          additive: false,
          originals,
        },
        event.currentTarget,
      );
    },
    [
      allLayerGroups,
      clearLayerSelection,
      clearSelection,
      clipboard.length,
      collectSelectedOriginals,
      getDisplayItem,
      group.groupId,
      group.layers,
      pasteAtTrackPosition,
      pixelsPerBeat,
      select,
      selectedObjectIds,
      toLocalXY,
    ],
  );

  const startFadeHandleDrag = useCallback(
    (
      event: React.MouseEvent<HTMLDivElement>,
      item: ScoreRowObjectSnapshot,
      layerIndex: number,
      mode: 'fadeIn' | 'fadeOut',
    ) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      if (!selectedObjectIds.has(item.objectId) || selectedObjectIds.size !== 1) {
        select(item.objectId, false, item.editorTarget);
      }
      const displayItem = getDisplayItem(item);
      if (displayItem.barRenderer.kind !== 'audioClip') return;
      beginGesture(
        {
          mode,
          gestureId: `track-fade-${crypto.randomUUID()}`,
          startClientX: event.clientX,
          startClientY: event.clientY,
          startBeats: displayItem.startBeats,
          startLayerIndex: layerIndex,
          startGlobalLayer: layerIndex,
          startGroupYOffset: 0,
          minLayerAdjust: 0,
          maxLayerAdjust: 0,
          globalLayerMap: [],
          activeObjectId: item.objectId,
          startFadeBeats:
            mode === 'fadeIn'
              ? displayItem.barRenderer.fadeInBeats
              : displayItem.barRenderer.fadeOutBeats,
          additive: false,
          originals: [
            {
              objectId: item.objectId,
              objectType: item.objectType,
              groupId: group.groupId,
              layerIndex,
              globalLayerIndex: layerIndex,
              startBeats: displayItem.startBeats,
              durationBeats: displayItem.durationBeats,
              startTimeBase: item.startTimeBase,
              durationTimeBase: item.durationTimeBase,
              fadeInBeats: displayItem.barRenderer.fadeInBeats,
              fadeOutBeats: displayItem.barRenderer.fadeOutBeats,
              audio: displayItem.barRenderer,
              editorTarget: item.editorTarget,
            },
          ],
        },
        event.currentTarget,
      );
    },
    [getDisplayItem, group.groupId, select, selectedObjectIds],
  );

  const handleMouseMove = useCallback(
    (event: React.MouseEvent<HTMLDivElement> | MouseEvent) => {
      const gesture = gestureRef.current;
      if (!gesture) {
        const { x, y } = toLocalXY(event.clientX, event.clientY);
        const hit = findTimelineHit(
          group.layers,
          x / pixelsPerBeat,
          y,
          pixelsPerBeat,
          DEFAULT_ROW_HEIGHT,
        );
        if (!hit) {
          setHoveredAudioObjectId(null);
          setCursorOverride(null);
          return;
        }
        const display = getDisplayItem(hit.item);
        setHoveredAudioObjectId(
          display.barRenderer.kind === 'audioClip' ? hit.item.objectId : null,
        );
        if (!selectedObjectIds.has(hit.item.objectId)) {
          setCursorOverride(null);
          return;
        }
        const localX = x - display.startBeats * pixelsPerBeat;
        const width = Math.max(display.durationBeats * pixelsPerBeat, 4);
        setCursorOverride(
          localX >= 0 && localX < RESIZE_EDGE_PX
            ? 'w-resize'
            : localX > width - RESIZE_EDGE_PX && localX <= width
              ? 'e-resize'
              : 'move',
        );
        return;
      }

      const { x, y } = toLocalXY(event.clientX, event.clientY);
      const currentDocId = getProjectDocumentId() ?? '';
      const currentSessionId = useProjectStore?.getState?.()?.sessionId;
      if (
        (gesture.documentId && currentDocId && currentDocId !== gesture.documentId) ||
        (gesture.sessionId !== undefined &&
          currentSessionId !== undefined &&
          currentSessionId !== gesture.sessionId)
      ) {
        handleCancel();
        return;
      }
      if (gesture.mode === 'marquee') {
        const start = toLocalXY(gesture.startClientX, gesture.startClientY);
        const next = { startX: start.x, startY: start.y, endX: x, endY: y };
        marqueeRef.current = next;
        setMarquee(next);
        return;
      }

      if (gesture.mode === 'move') {
        const rawDelta = timelinePointerDeltaBeats(x, gesture.startBeats, pixelsPerBeat);
        const minOriginalStart = Math.min(
          ...gesture.originals.map((original) => original.startBeats),
        );
        const boundedDelta = Math.max(-minOriginalStart, rawDelta);
        const delta = snapBeat(minOriginalStart + boundedDelta, 'nearest') - minOriginalStart;
        const currentGlobalLayer = findTimelineGlobalLayerAtY(
          allLayerGroups,
          y + gesture.startGroupYOffset,
          DEFAULT_ROW_HEIGHT,
          GROUP_SPACER,
        );
        const rawLayerAdjust = currentGlobalLayer - gesture.startGlobalLayer;
        const layerAdjust = Math.max(
          gesture.minLayerAdjust,
          Math.min(gesture.maxLayerAdjust, rawLayerAdjust),
        );
        const moves = gesture.originals.flatMap((original) => {
          const target = gesture.globalLayerMap[original.globalLayerIndex + layerAdjust];
          return target
            ? [
                {
                  objectId: original.objectId,
                  targetStartBeats: original.startBeats + delta,
                  targetLayerIndex: target.localIndex,
                  targetGroupId: target.groupId,
                },
              ]
            : [];
        });
        if (moves.length === 0) return;
        setPreviewByObjectId(
          Object.fromEntries(
            moves.map((move) => {
              const original = gesture.originals.find((entry) => entry.objectId === move.objectId)!;
              return [
                move.objectId,
                { startBeats: move.targetStartBeats, durationBeats: original.durationBeats },
              ];
            }),
          ),
        );
        setGestureProjection({
          gestureId: gesture.gestureId,
          objects: Object.fromEntries(
            moves.map((move) => {
              const original = gesture.originals.find((entry) => entry.objectId === move.objectId)!;
              return [
                move.objectId,
                {
                  objectId: move.objectId,
                  startBeats: move.targetStartBeats,
                  durationBeats: original.durationBeats,
                  targetGroupId: move.targetGroupId,
                  targetLayerIndex: move.targetLayerIndex,
                },
              ];
            }),
          ),
        });
        pendingMovePatchRef.current = moves.flatMap((move) => {
          const target = gesture.originals.find(
            (entry) => entry.objectId === move.objectId,
          )?.editorTarget;
          return target
            ? [
                {
                  target,
                  targetStartBeats: move.targetStartBeats,
                  targetLayerIndex: move.targetLayerIndex,
                  targetGroupId: move.targetGroupId,
                },
              ]
            : [];
        });
        return;
      }

      if (gesture.mode === 'resizeLeft' || gesture.mode === 'resizeRight') {
        const rawDelta = timelinePointerDeltaBeats(x, gesture.startBeats, pixelsPerBeat);
        let resizes: Array<{
          objectId: string;
          targetStartBeats: number;
          targetDurationBeats: number;
        }>;
        if (gesture.mode === 'resizeRight') {
          const referenceStart =
            gesture.resizeReferenceStartBeats ?? gesture.originals[0]!.startBeats;
          const referenceDuration =
            gesture.resizeReferenceDurationBeats ?? gesture.originals[0]!.durationBeats;
          const referenceEnd = referenceStart + referenceDuration;
          const snappedDelta = snapBeat(referenceEnd + rawDelta, 'nearest') - referenceEnd;
          const maxDelta = Math.min(
            ...gesture.originals.map((item) => item.audio?.edgeOffsets?.right ?? Infinity),
          );
          resizes = gesture.originals.map((original) => ({
            objectId: original.objectId,
            targetStartBeats: original.startBeats,
            targetDurationBeats: Math.max(
              MIN_TRACK_ITEM_DURATION,
              original.durationBeats + Math.min(maxDelta, snappedDelta),
            ),
          }));
        } else {
          const referenceStart =
            gesture.resizeReferenceStartBeats ?? gesture.originals[0]!.startBeats;
          const snappedDelta = snapBeat(referenceStart + rawDelta, 'nearest') - referenceStart;
          const minDelta = Math.max(
            ...gesture.originals.map(
              (original) => original.audio?.edgeOffsets?.left ?? -original.startBeats,
            ),
          );
          const maxDelta = Math.max(
            0,
            Math.min(
              ...gesture.originals.map(
                (original) => original.durationBeats - MIN_TRACK_ITEM_DURATION,
              ),
            ),
          );
          const delta = Math.max(minDelta, Math.min(maxDelta, snappedDelta));
          resizes = gesture.originals.map((original) => ({
            objectId: original.objectId,
            targetStartBeats: original.startBeats + delta,
            targetDurationBeats: original.durationBeats - delta,
          }));
        }
        setPreviewByObjectId(
          Object.fromEntries(
            resizes.map((resize) => [
              resize.objectId,
              {
                startBeats: resize.targetStartBeats,
                durationBeats: resize.targetDurationBeats,
              },
            ]),
          ),
        );
        setGestureProjection({
          gestureId: gesture.gestureId,
          objects: Object.fromEntries(
            resizes.map((resize) => [
              resize.objectId,
              {
                objectId: resize.objectId,
                startBeats: resize.targetStartBeats,
                durationBeats: resize.targetDurationBeats,
              },
            ]),
          ),
        });
        setAudioPreviewByObjectId(
          Object.fromEntries(
            resizes.flatMap((resize, index) => {
              const original = gesture.originals[index]!;
              const audio = original.audio;
              if (!audio?.excerpt || audio.sourceStartSeconds === undefined) return [];
              const left = gesture.mode === 'resizeLeft';
              const from = original.startBeats + (left ? 0 : original.durationBeats);
              const to = resize.targetStartBeats + (left ? 0 : resize.targetDurationBeats);
              const seconds =
                isSyncedAudioClipMode(audio.excerpt.mode) && audio.excerpt.sourceBpm
                  ? ((to - from) * 60) / audio.excerpt.sourceBpm
                  : audioOutputSeconds(from, to);
              const sourceDelta = audio.reverse ? -seconds : seconds;
              const source =
                left !== !!audio.reverse
                  ? { sourceStartSeconds: Math.max(0, audio.sourceStartSeconds + sourceDelta) }
                  : { sourceEndSeconds: audio.excerpt.endSeconds + sourceDelta };
              return [[resize.objectId, source]];
            }),
          ),
        );
        resizes.forEach((resize) =>
          pendingSharedPropertyPatchRef.current.set(resize.objectId, {
            startBeats: resize.targetStartBeats,
            durationBeats: resize.targetDurationBeats,
          }),
        );
        return;
      }

      const active = gesture.originals[0];
      if (!active || !gesture.activeObjectId) return;
      const delta = (event.clientX - gesture.startClientX) / Math.max(pixelsPerBeat, 1);
      if (gesture.mode === 'slideFileStart') {
        const audio = active.audio;
        if (audio?.excerpt && audio.sourceStartSeconds !== undefined) {
          const { sourceStartSeconds, excerpt } = audio;
          const sourceLength = excerpt.endSeconds - sourceStartSeconds;
          const offset =
            isSyncedAudioClipMode(excerpt.mode) && excerpt.sourceBpm
              ? (delta * 60) / excerpt.sourceBpm
              : audioOutputSeconds(active.startBeats, Math.max(0, active.startBeats + delta));
          const lastStart = audio.sourceDurationSeconds
            ? audio.sourceDurationSeconds - sourceLength
            : Infinity;
          const next = Math.max(
            0,
            Math.min(lastStart, sourceStartSeconds + (audio.reverse ? offset : -offset)),
          );
          setAudioPreviewByObjectId({
            [active.objectId]: { sourceStartSeconds: next, sourceEndSeconds: next + sourceLength },
          });
          pendingFileStartPatchRef.current.set(active.objectId, {
            fileStartTimeBeats: 0,
            sourceStartSeconds: next,
          });
          return;
        }
        let next = (gesture.startFileStartBeats ?? 0) - delta;
        const audioDuration = gesture.audioDurationBeats ?? 0;
        if (gesture.looping && audioDuration > 0) {
          while (next < 0) next += audioDuration;
          next %= audioDuration;
        } else {
          next = Math.max(0, Math.min(Math.max(audioDuration - active.durationBeats, 0), next));
        }
        setAudioPreviewByObjectId((previous) => ({
          ...previous,
          [active.objectId]: { ...previous[active.objectId], fileStartTimeBeats: next },
        }));
        setAudioClipEditorPreview(active.objectId, { fileStartTime: beatsToSeconds(next) });
        pendingFileStartPatchRef.current.set(active.objectId, { fileStartTimeBeats: next });
        return;
      }
      if (gesture.mode === 'fadeIn') {
        const next = Math.max(
          0,
          Math.min(
            active.durationBeats - active.fadeOutBeats,
            (gesture.startFadeBeats ?? active.fadeInBeats) + delta,
          ),
        );
        setAudioPreviewByObjectId((previous) => ({
          ...previous,
          [active.objectId]: { ...previous[active.objectId], fadeInBeats: next },
        }));
        pendingFadePatchRef.current.set(active.objectId, {
          ...pendingFadePatchRef.current.get(active.objectId),
          fadeInBeats: next,
        });
      } else if (gesture.mode === 'fadeOut') {
        const next = Math.max(
          0,
          Math.min(
            active.durationBeats - active.fadeInBeats,
            (gesture.startFadeBeats ?? active.fadeOutBeats) - delta,
          ),
        );
        setAudioPreviewByObjectId((previous) => ({
          ...previous,
          [active.objectId]: { ...previous[active.objectId], fadeOutBeats: next },
        }));
        pendingFadePatchRef.current.set(active.objectId, {
          ...pendingFadePatchRef.current.get(active.objectId),
          fadeOutBeats: next,
        });
      }
    },
    [
      allLayerGroups,
      audioOutputSeconds,
      beatsToSeconds,
      getDisplayItem,
      group.layers,
      moveScoreObjects,
      pixelsPerBeat,
      resizeScoreObjects,
      selectedObjectIds,
      setAudioClipEditorPreview,
      frameSnapContext,
      snapBeat,
      toLocalXY,
    ],
  );

  const handleMouseUp = useCallback(() => {
    unregisterSettlementRef.current?.();
    unregisterSettlementRef.current = null;
    gestureDisposerRef.current?.();
    gestureDisposerRef.current = null;
    const gesture = gestureRef.current;
    if (!gesture) return;
    const mode = gesture.mode;
    if (mode === 'resizeLeft' || mode === 'resizeRight' || mode === 'slideFileStart')
      setAudioPreviewByObjectId({});
    for (const item of gesture.originals) clearAudioClipEditorPreview(item.objectId);
    clearGestureProjection(gesture.gestureId);
    clearPreview();
    clearLiveSharedProperties();

    const currentDocId = getProjectDocumentId() ?? '';
    const currentSessionId = useProjectStore?.getState?.()?.sessionId;
    if (
      (gesture.documentId && currentDocId && currentDocId !== gesture.documentId) ||
      ((mode === 'resizeLeft' || mode === 'resizeRight' || mode === 'slideFileStart') &&
        getProjectDocumentRevision() !== gesture.documentRevision) ||
      (gesture.sessionId !== undefined &&
        currentSessionId !== undefined &&
        currentSessionId !== gesture.sessionId)
    ) {
      handleCancel();
      return;
    }
    if (gesture.mode === 'marquee') {
      const activeMarquee = marqueeRef.current ?? marquee;
      if (activeMarquee) {
        const left = Math.min(activeMarquee.startX, activeMarquee.endX) / pixelsPerBeat;
        const right = Math.max(activeMarquee.startX, activeMarquee.endX) / pixelsPerBeat;
        const top = Math.min(activeMarquee.startY, activeMarquee.endY);
        const bottom = Math.max(activeMarquee.startY, activeMarquee.endY);
        const currentGroupIndex = Math.max(
          0,
          allLayerGroups.findIndex((candidate) => candidate.groupId === group.groupId),
        );
        const entries: Array<{ objectId: string; editorTarget?: ScoreObjectEditorTargetSnapshot }> =
          [];
        for (let groupIndex = 0; groupIndex < allLayerGroups.length; groupIndex += 1) {
          const candidateGroup = allLayerGroups[groupIndex]!;
          let yShift = 0;
          const low = Math.min(groupIndex, currentGroupIndex);
          const high = Math.max(groupIndex, currentGroupIndex);
          for (let index = low; index < high; index += 1) {
            const height =
              allLayerGroups[index]!.layers.reduce(
                (sum, layer) => sum + (layer.height || DEFAULT_ROW_HEIGHT),
                0,
              ) + GROUP_SPACER;
            yShift += groupIndex > currentGroupIndex ? height : -height;
          }
          let layerTop = 0;
          for (const layer of candidateGroup.layers) {
            const layerHeight = layer.height || DEFAULT_ROW_HEIGHT;
            for (const item of layer.items) {
              if (
                selectionIntersectsTimelineItem(item, layerTop, layerHeight, {
                  left,
                  right,
                  top: top - yShift,
                  bottom: bottom - yShift,
                })
              )
                entries.push({ objectId: item.objectId, editorTarget: item.editorTarget });
            }
            layerTop += layerHeight;
          }
        }
        if (gesture.additive) addToSelection(entries);
        else setSelection(entries);
      }
    } else if (gesture.mode === 'move' && pendingMovePatchRef.current.length > 0) {
      const label =
        pendingMovePatchRef.current.length > 1
          ? `Move ${pendingMovePatchRef.current.length} Audio Clips`
          : 'Move Audio Clip';
      void applyProjectDocumentPatch(
        {
          score: { type: 'moveScoreObjects', moves: pendingMovePatchRef.current },
        },
        { label, gestureId: gesture.gestureId, phase: 'single' },
      );
    } else if (
      (gesture.mode === 'resizeLeft' || gesture.mode === 'resizeRight') &&
      pendingSharedPropertyPatchRef.current.size > 0
    ) {
      const pending = Array.from(pendingSharedPropertyPatchRef.current.entries());
      const total = pending.length;
      const label = total > 1 ? `Trim ${total} Score Items` : 'Trim Audio Clip';
      void (async () => {
        for (let i = 0; i < total; i++) {
          const [objectId, values] = pending[i]!;
          const original = gesture.originals.find((entry) => entry.objectId === objectId);
          if (!original?.editorTarget) continue;
          const phase =
            total === 1 ? 'single' : i === 0 ? 'begin' : i === total - 1 ? 'end' : 'update';
          await applyProjectDocumentPatch(
            {
              score:
                original.objectType === 'AudioClip'
                  ? {
                      type: 'editAudioClipTiming',
                      target: original.editorTarget,
                      edit:
                        mode === 'resizeLeft'
                          ? { kind: 'leftEdge', beat: values.startBeats ?? original.startBeats }
                          : {
                              kind: 'rightEdge',
                              beat:
                                original.startBeats +
                                (values.durationBeats ?? original.durationBeats),
                            },
                    }
                  : {
                      type: 'updateSharedProperties',
                      target: original.editorTarget,
                      patch: {
                        startTime: {
                          value: values.startBeats ?? original.startBeats,
                          timeBase: original.startTimeBase,
                        },
                        subjectiveDuration: {
                          value: values.durationBeats ?? original.durationBeats,
                          timeBase: original.durationTimeBase,
                        },
                      },
                    },
            },
            { label, gestureId: gesture.gestureId, phase },
          );
        }
      })();
    } else if (
      (gesture.mode === 'fadeIn' || gesture.mode === 'fadeOut') &&
      pendingFadePatchRef.current.size > 0
    ) {
      const pending = Array.from(pendingFadePatchRef.current.entries());
      const total = pending.length;
      const label = 'Edit Audio Fade';
      void (async () => {
        for (let i = 0; i < total; i++) {
          const [objectId, values] = pending[i]!;
          const item = gesture.originals.find((entry) => entry.objectId === objectId);
          if (!item?.editorTarget) continue;
          const end = item.startBeats + item.durationBeats;
          const phase =
            total === 1 ? 'single' : i === 0 ? 'begin' : i === total - 1 ? 'end' : 'update';
          await applyProjectDocumentPatch(
            {
              score: {
                type: 'updateTypeSpecificEditor',
                target: item.editorTarget,
                patch: {
                  ...(values.fadeInBeats !== undefined
                    ? {
                        fadeIn: item.audio?.excerpt
                          ? audioOutputSeconds(
                              item.startBeats,
                              item.startBeats + values.fadeInBeats,
                            )
                          : beatsToSeconds(values.fadeInBeats),
                      }
                    : {}),
                  ...(values.fadeOutBeats !== undefined
                    ? {
                        fadeOut: item.audio?.excerpt
                          ? audioOutputSeconds(end - values.fadeOutBeats, end)
                          : beatsToSeconds(values.fadeOutBeats),
                      }
                    : {}),
                },
              },
            },
            { label, gestureId: gesture.gestureId, phase },
          );
        }
      })();
    } else if (gesture.mode === 'slideFileStart' && pendingFileStartPatchRef.current.size > 0) {
      const pending = Array.from(pendingFileStartPatchRef.current.entries());
      const total = pending.length;
      const label = 'Slip Audio Clip';
      void (async () => {
        for (let i = 0; i < total; i++) {
          const [objectId, values] = pending[i]!;
          const target = gesture.originals.find(
            (entry) => entry.objectId === objectId,
          )?.editorTarget;
          if (!target) continue;
          const phase =
            total === 1 ? 'single' : i === 0 ? 'begin' : i === total - 1 ? 'end' : 'update';
          await applyProjectDocumentPatch(
            {
              score: {
                type: 'editAudioClipTiming',
                target,
                edit: {
                  kind: 'slip',
                  startSeconds:
                    values.sourceStartSeconds ?? beatsToSeconds(values.fileStartTimeBeats),
                },
              },
            },
            { label, gestureId: gesture.gestureId, phase },
          );
        }
      })();
    }

    pendingMovePatchRef.current = [];
    pendingSharedPropertyPatchRef.current.clear();
    pendingFadePatchRef.current.clear();
    pendingFileStartPatchRef.current.clear();
    clearPreview();
    marqueeRef.current = null;
    setMarquee(null);
    setCursorOverride(null);
    gestureRef.current = null;
  }, [
    addToSelection,
    allLayerGroups,
    applyProjectDocumentPatch,
    beatsToSeconds,
    audioOutputSeconds,
    clearAudioClipEditorPreview,
    clearGestureProjection,
    clearLiveSharedProperties,
    clearPreview,
    group.groupId,
    marquee,
    pixelsPerBeat,
    setSelection,
  ]);

  const handleDoubleClick = useCallback(
    (event: React.MouseEvent<HTMLDivElement>) => {
      const { x, y } = toLocalXY(event.clientX, event.clientY);
      const hit = findTimelineHit(
        group.layers,
        x / pixelsPerBeat,
        y,
        pixelsPerBeat,
        DEFAULT_ROW_HEIGHT,
      );
      if (!hit) return;
      if (hit.item.isContainer && onDoubleClickObject) {
        onDoubleClickObject(hit.item, hit.layer.layerId, group);
      } else {
        openPanel('ScoreObjectEditorTopComponent');
      }
    },
    [group, onDoubleClickObject, openPanel, pixelsPerBeat, toLocalXY],
  );

  const handleKeyDown = useCallback(
    (event: React.KeyboardEvent<HTMLDivElement>) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'c') {
        event.preventDefault();
        handleCopy();
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'x') {
        event.preventDefault();
        handleCut();
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'v') {
        event.preventDefault();
        handlePaste();
      } else if (
        (event.metaKey || event.ctrlKey) &&
        !event.shiftKey &&
        !event.altKey &&
        event.key.toLowerCase() === 'a'
      ) {
        event.preventDefault();
        setSelection(group.layers.flatMap(collectTimelineLayerSelection));
      } else if (
        !event.metaKey &&
        !event.ctrlKey &&
        (event.key === 'Delete' || event.key === 'Backspace')
      ) {
        event.preventDefault();
        handleRemove();
      }
    },
    [group.layers, handleCopy, handleCut, handlePaste, handleRemove, setSelection],
  );

  const handleSelectLayer = useCallback(() => {
    if (!contextMenuPos) return;
    const layer = group.layers[contextMenuPos.layerIndex];
    if (layer) setSelection(collectTimelineLayerSelection(layer));
  }, [contextMenuPos, group.layers, setSelection]);

  const handleSelectAllBefore = useCallback(() => {
    if (contextMenuPos)
      setSelection(
        collectTimelineBoundarySelection(allLayerGroups, contextMenuPos.xBeats, 'before'),
      );
  }, [allLayerGroups, contextMenuPos, setSelection]);

  const handleSelectAllAfter = useCallback(() => {
    if (contextMenuPos)
      setSelection(
        collectTimelineBoundarySelection(allLayerGroups, contextMenuPos.xBeats, 'after'),
      );
  }, [allLayerGroups, contextMenuPos, setSelection]);

  const handleFadeTypeSelect = useCallback(
    (fadeType: AudioFadeType) => {
      if (!fadeContextMenu?.target) return;
      void applyProjectDocumentPatch({
        score: {
          type: 'updateTypeSpecificEditor',
          target: fadeContextMenu.target,
          patch:
            fadeContextMenu.side === 'fadeIn'
              ? { fadeInType: fadeType }
              : { fadeOutType: fadeType },
        },
      });
    },
    [applyProjectDocumentPatch, fadeContextMenu],
  );

  const handleMouseMoveRef = useRef(handleMouseMove);
  handleMouseMoveRef.current = handleMouseMove;
  const handleMouseUpRef = useRef(handleMouseUp);
  handleMouseUpRef.current = handleMouseUp;

  useEffect(() => {
    return () => {
      handleCancelRef.current?.();
    };
  }, []);

  // SPEC 076: accept a File Manager regular-file drag or one external OS
  // audio file, mapped to the layer under the pointer and the snapped start
  // beat. The typed main commit revalidates everything before mutating.
  const commitAudioFileDrop = useCallback(
    async (event: React.DragEvent<HTMLDivElement>) => {
      const blueAPI = window.blueAPI;
      if (!blueAPI?.commitAudioFileDrop || !blueAPI.getPathForFile) return;
      const source = readAudioDropSource(event.dataTransfer, (file) =>
        blueAPI.getPathForFile(file),
      );
      if (!source) return;
      if (!isCsoundAudioSourcePath(source.path)) {
        toast.error(`Unsupported audio source: ${source.path}`);
        return;
      }
      const { x, y } = toLocalXY(event.clientX, event.clientY);
      const layerHit = findTimelineLayerAtY(group.layers, y, DEFAULT_ROW_HEIGHT);
      const layer = layerHit ? group.layers[layerHit.layerIndex] : undefined;
      if (!layer) return;
      const startBeats = clampBeat(snapBeat(x / pixelsPerBeat, 'floor'), totalBeats);
      const result = await blueAPI.commitAudioFileDrop({
        sourcePath: source.path,
        sourceKind: source.kind,
        track: trackRef(group, layer.layerId, projectSessionId, projectRevision),
        startBeats,
      });
      if (result.status === 'rejected') {
        toast.error(result.message);
      }
    },
    [clampBeat, group, pixelsPerBeat, projectRevision, projectSessionId, snapBeat, totalBeats],
  );

  function handleClipPlacementDrag(event: DragEvent<HTMLDivElement>, dropping: boolean) {
    const family = clipTransferFamily(event.dataTransfer);
    if (family !== 'authoring' && family !== 'mixed') return false;
    const context = captureClipsContext();
    if (!context || (dropping && clipTransferGesture.wasClaimed(event.dataTransfer))) return true;
    const source = clipTransferGesture.inspect(event.dataTransfer, context, !dropping)?.source;
    const { x, y } = toLocalXY(event.clientX, event.clientY);
    const hit = findTimelineLayerAtY(group.layers, y, DEFAULT_ROW_HEIGHT);
    const beat = clampBeat(snapBeat(x / pixelsPerBeat, 'floor'), totalBeats);
    let reason = '';
    if (family === 'mixed') reason = 'Choose one transfer source.';
    else if (source?.kind !== 'bin' && source?.kind !== 'scene')
      reason = 'Drag a clip or scene to Score.';
    else if (scoreContainerPath.length !== 0 || !hit) reason = 'Choose a root Score Track.';
    else if (
      source.kind === 'bin' &&
      (source.track.rootGroupId !== group.groupId || source.track.trackId !== hit.layer.layerId)
    ) {
      const owner = clipTrackColumns(allLayerGroups).find(
        (column) =>
          column.groupId === source.track.rootGroupId && column.trackId === source.track.trackId,
      );
      reason = `Place this clip on its owning Track${owner ? `, ${owner.groupName} / ${owner.trackName}` : ''}.`;
    }
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = reason ? 'none' : 'copy';
    if (!dropping) {
      const host = event.currentTarget.ownerDocument.defaultView;
      if (host) clipTransferGesture.watch(host, clearPlacementFeedback);
      setPlacementFeedback(
        reason ||
          `Place ${source?.kind === 'bin' ? 'clip' : 'scene'} at beat ${beat} on ${group.name} / ${hit?.layer.name}.`,
      );
      return true;
    }
    clearPlacementFeedback();
    if (reason || (source?.kind !== 'bin' && source?.kind !== 'scene')) {
      if (reason) toast.error(reason);
      return true;
    }
    if (!clipTransferGesture.claim(event.dataTransfer, context)) return true;
    event.currentTarget.focus();
    setClipPlacement({
      sceneId: source.sceneId,
      ...(source.kind === 'bin' ? { clipId: source.clipId, sourceTrack: source.track } : {}),
      anchor: { context, beat },
    });
    return true;
  }

  const rows = useMemo(
    () =>
      group.layers.map((layer) => ({
        layer,
        height: layer.height || DEFAULT_ROW_HEIGHT,
      })),
    [group.layers],
  );
  const selectedEntries = getSelectedEntries();
  const canArrangeSelection = selectedEntries.length > 1;
  const canSetObjectiveDuration =
    selectedEntries.length > 0 &&
    selectedEntries.every(
      (entry) => entry.objectType !== 'AudioClip' && Boolean(entry.editorTarget),
    );
  const canExport =
    selectedEntries.length === 1 &&
    selectedEntries[0]!.objectType !== 'AudioClip' &&
    selectedEntries[0]!.objectType !== 'Instance' &&
    Boolean(selectedEntries[0]!.serializedXml || selectedEntries[0]!.editorTarget);
  return (
    <ContextMenu.Root
      onOpenChange={(open) => {
        if (!open) setContextMenuObjectId(null);
      }}
    >
      <ContextMenu.Trigger asChild>
        <div
          ref={containerRef}
          tabIndex={0}
          role="group"
          aria-label={group.name || 'Score Tracks'}
          data-group-id={group.groupId}
          data-track-layer-group="true"
          className="relative select-none focus:outline-none focus-visible:ring-2 focus-visible:ring-app-focus focus-visible:ring-inset"
          style={{
            minHeight: rows.reduce((height, row) => height + row.height, 0),
            minWidth: contentWidth,
            width: '100%',
            ...(cursorOverride ? { cursor: cursorOverride } : {}),
          }}
          onMouseDown={handleMouseDown}
          onMouseMove={handleMouseMove}
          onMouseUp={handleMouseUp}
          onMouseLeave={() => {
            if (!gestureRef.current) setCursorOverride(null);
            setHoveredAudioObjectId(null);
          }}
          onDoubleClick={handleDoubleClick}
          onKeyDown={handleKeyDown}
          onDragEnter={(event) => {
            if (clipTransferFamily(event.dataTransfer) === 'authoring') return;
            if (!dataTransferMayCarryAudioDrop(event.dataTransfer)) return;
            event.preventDefault();
          }}
          onDragOver={(event) => {
            if (handleClipPlacementDrag(event, false)) return;
            if (!dataTransferMayCarryAudioDrop(event.dataTransfer)) {
              setAudioDropGhost(null);
              setAudioDropGuideBeat(null);
              lastAudioDropSourceRef.current = null;
              return;
            }
            const getPathForFile = window.blueAPI?.getPathForFile;
            if (
              getPathForFile &&
              !dataTransferCanAcceptAudioDrop(event.dataTransfer, getPathForFile)
            ) {
              setAudioDropGhost(null);
              setAudioDropGuideBeat(null);
              lastAudioDropSourceRef.current = null;
              return;
            }
            const { x, y } = toLocalXY(event.clientX, event.clientY);
            const layerHit = findTimelineLayerAtY(group.layers, y, DEFAULT_ROW_HEIGHT);
            if (!layerHit) {
              setAudioDropGhost(null);
              setAudioDropGuideBeat(null);
              lastAudioDropSourceRef.current = null;
              return;
            }
            event.preventDefault();
            event.dataTransfer.dropEffect = 'copy';

            const startBeats = clampBeat(snapBeat(x / pixelsPerBeat, 'floor'), totalBeats);
            const source = getPathForFile
              ? readAudioDropSource(event.dataTransfer, getPathForFile)
              : null;
            lastAudioDropSourceRef.current = source ? { path: source.path, x, y } : null;
            const durationSeconds = source ? getAudioFileDuration(source.path) : null;
            const durationBeats =
              durationSeconds !== null && durationSeconds > 0
                ? tempoMapSecondsToBeats(durationSeconds, tempoMap)
                : 4;

            const left = startBeats * pixelsPerBeat;
            const width = Math.max(4, durationBeats * pixelsPerBeat);
            const layerHeight = layerHit.layer.height || DEFAULT_ROW_HEIGHT;

            setAudioDropGhost({
              left,
              top: layerHit.layerTop,
              width,
              height: layerHeight,
            });
            setAudioDropGuideBeat(startBeats);
          }}
          onDragLeave={(event) => {
            if (!containsNode(event.currentTarget, event.relatedTarget)) {
              clipTransferGesture.unwatch(clearPlacementFeedback);
              clearPlacementFeedback();
              setAudioDropGhost(null);
              setAudioDropGuideBeat(null);
              lastAudioDropSourceRef.current = null;
            }
          }}
          onDrop={(event) => {
            setAudioDropGhost(null);
            setAudioDropGuideBeat(null);
            lastAudioDropSourceRef.current = null;
            if (handleClipPlacementDrag(event, true)) return;
            if (!dataTransferMayCarryAudioDrop(event.dataTransfer)) return;
            event.preventDefault();
            event.dataTransfer.dropEffect = 'copy';
            void commitAudioFileDrop(event);
          }}
          onContextMenu={(event) => {
            const { x, y } = toLocalXY(event.clientX, event.clientY);
            const focused = event.currentTarget.ownerDocument.activeElement;
            const keyboardItem =
              event.button === 0 && focused === event.target
                ? focused?.getAttribute('data-track-item-actions')
                : null;
            const layerHit = findTimelineLayerAtY(group.layers, y, DEFAULT_ROW_HEIGHT);
            const item = layerHit
              ? keyboardItem
                ? layerHit.layer.items.find((candidate) => candidate.objectId === keyboardItem)
                : findTimelineItemAtX(layerHit.layer, x / pixelsPerBeat, pixelsPerBeat)?.item
              : undefined;
            copySourceFocus.current = keyboardItem ? (focused as HTMLElement) : event.currentTarget;
            setContextMenuPos({
              xBeats: clampBeat(
                keyboardItem && item ? item.startBeats : x / pixelsPerBeat,
                totalBeats,
              ),
              layerIndex: layerHit?.layerIndex ?? 0,
            });
            setContextMenuObjectId(item?.objectId ?? null);
            setFadeContextMenu(null);
            if (item && layerHit) {
              const bounds = event.currentTarget.getBoundingClientRect();
              const rowHeight = layerHit.layer.height || DEFAULT_ROW_HEIGHT;
              colorPickerAnchorRef.current = {
                left: event.clientX,
                right: event.clientX,
                top: bounds.top + layerHit.layerTop,
                bottom: bounds.top + layerHit.layerTop + rowHeight,
              };
              colorPickerAnchorElementRef.current = event.currentTarget;
              const display = getDisplayItem(item);
              if (!keyboardItem && display.barRenderer.kind === 'audioClip') {
                const relativeX = x - display.startBeats * pixelsPerBeat;
                const width = Math.max(display.durationBeats * pixelsPerBeat, 4);
                const fadeInWidth = display.barRenderer.fadeInBeats * pixelsPerBeat;
                const fadeOutWidth = display.barRenderer.fadeOutBeats * pixelsPerBeat;
                if (fadeInWidth > 0 && relativeX >= 0 && relativeX <= fadeInWidth) {
                  setFadeContextMenu({
                    objectId: item.objectId,
                    target: item.editorTarget,
                    side: 'fadeIn',
                  });
                } else if (
                  fadeOutWidth > 0 &&
                  relativeX >= width - fadeOutWidth &&
                  relativeX <= width
                ) {
                  setFadeContextMenu({
                    objectId: item.objectId,
                    target: item.editorTarget,
                    side: 'fadeOut',
                  });
                }
              }
            } else {
              colorPickerAnchorRef.current = null;
              colorPickerAnchorElementRef.current = null;
            }
            if (item && !selectedObjectIds.has(item.objectId)) {
              select(item.objectId, false, item.editorTarget);
            }
          }}
        >
          <div
            role="status"
            className="pointer-events-none absolute left-1 top-1 z-20 rounded bg-app-overlay px-2 text-app-text empty:hidden"
          >
            {placementFeedback}
          </div>
          <ScoreObjectColorPicker ref={colorPickerRef} onSelect={handleColorSelected} />
          {rows.map(({ layer, height }, layerIndex) => {
            const layerSelectionId = getLayerSelectionId(layer);
            const isLayerSelected = selectedLayerKeys.has(
              buildSelectionKey(group.groupId, layerSelectionId),
            );
            return (
              <div
                key={layer.layerId}
                data-timeline-layer-row
                aria-selected={isLayerSelected ? 'true' : 'false'}
                data-selected-layer={isLayerSelected ? 'true' : undefined}
                className="relative border-b border-app-timeline-divider"
                style={{ height, backgroundColor: 'var(--color-app-canvas)' }}
              >
                {layer.items.map((item) => {
                  const timing = previewByObjectId[item.objectId] ?? item;
                  const width = Math.max(4, timing.durationBeats * pixelsPerBeat);
                  const left = timing.startBeats * pixelsPerBeat;
                  const pinned =
                    (gestureRef.current &&
                      (gestureRef.current.activeObjectId === item.objectId ||
                        selectedObjectIds.has(item.objectId))) ||
                    contextMenuObjectId === item.objectId ||
                    fadeContextMenu?.objectId === item.objectId;
                  if (
                    !pinned &&
                    visibleStartBeats !== undefined &&
                    visibleEndBeats !== undefined &&
                    (left + width < visibleStartBeats * pixelsPerBeat ||
                      left > visibleEndBeats * pixelsPerBeat)
                  )
                    return null;
                  const audioBar = item.barRenderer.kind === 'audioClip' ? item.barRenderer : null;
                  const audioPreview = audioPreviewByObjectId[item.objectId];
                  const showFadeHandles = Boolean(
                    audioBar &&
                    (hoveredAudioObjectId === item.objectId ||
                      gestureRef.current?.activeObjectId === item.objectId),
                  );
                  const fadeInLeft = audioBar
                    ? Math.max(
                        left,
                        Math.min(
                          left + width - FADE_HANDLE_SIZE,
                          left +
                            Math.round(
                              (audioPreview?.fadeInBeats ?? audioBar.fadeInBeats) * pixelsPerBeat,
                            ),
                        ),
                      )
                    : 0;
                  const fadeOutLeft = audioBar
                    ? Math.max(
                        left,
                        Math.min(
                          left + width - FADE_HANDLE_SIZE,
                          left +
                            width -
                            Math.round(
                              (audioPreview?.fadeOutBeats ?? audioBar.fadeOutBeats) * pixelsPerBeat,
                            ) -
                            FADE_HANDLE_SIZE,
                        ),
                      )
                    : 0;
                  return (
                    <Fragment key={item.objectId}>
                      <div
                        role="button"
                        tabIndex={0}
                        aria-haspopup="menu"
                        aria-label={`${item.name || item.objectType}, Track item actions`}
                        data-track-item-actions={item.objectId}
                        className="absolute top-0 focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-app-focus focus-visible:-outline-offset-2"
                        style={{ left, width, height: height - 1 }}
                        onKeyDown={(event) => {
                          if (
                            isContextMenuKey(event) ||
                            event.key === 'Enter' ||
                            event.key === ' '
                          ) {
                            openKeyboardContextMenu(event);
                          }
                        }}
                      >
                        <RenderBar
                          item={item}
                          startBeats={0}
                          audioClipPreview={audioPreview}
                          audioClipClock={audioClipClock}
                          audioClipProjectStart={timing.startBeats}
                          selected={selectedObjectIds.has(item.objectId)}
                          pixelsPerBeat={pixelsPerBeat}
                          pixelsPerSecond={tempo > 0 ? (pixelsPerBeat * tempo) / 60 : pixelsPerBeat}
                          rowHeight={height}
                          durationBeats={timing.durationBeats}
                        />
                      </div>
                      {scoreContainerPath.length === 0 &&
                        selectedObjectIds.size === 1 &&
                        selectedObjectIds.has(item.objectId) && (
                          <span
                            role="button"
                            data-score-transfer-handle
                            draggable
                            tabIndex={0}
                            aria-label="Transfer selected item to Clips"
                            title="Drag selected item to Clips"
                            className="absolute z-10 grid cursor-grab place-items-center rounded bg-app-surface text-app-text focus-visible:outline-2 focus-visible:outline-app-focus active:cursor-grabbing [-webkit-user-drag:element]"
                            style={{
                              left: left + Math.max(0, width / 2 - 13),
                              bottom: 2,
                              width: 26,
                              height: 18,
                            }}
                            onKeyDown={(event) => {
                              if (event.key !== 'Enter' && event.key !== ' ') return;
                              event.preventDefault();
                              event.stopPropagation();
                              copySourceFocus.current = event.currentTarget;
                              setClipDestination({
                                kind: 'score',
                                item: {
                                  track: trackRef(
                                    group,
                                    layer.layerId,
                                    projectSessionId,
                                    getEffectiveProjectDocumentRevision(
                                      projectSessionId,
                                      projectRevision,
                                    ),
                                  ),
                                  objectId: item.objectId,
                                },
                              });
                            }}
                            onMouseUp={(event) => event.stopPropagation()}
                            onDoubleClick={(event) => event.stopPropagation()}
                            onDragStart={(event) => {
                              event.stopPropagation();
                              const context = captureClipsContext();
                              const host = event.currentTarget.ownerDocument.defaultView;
                              if (!context || !host || gestureRef.current) {
                                event.preventDefault();
                                return;
                              }
                              scoreDragId.current = clipTransferGesture.start(
                                event.dataTransfer,
                                {
                                  kind: 'score',
                                  item: {
                                    track: trackRef(
                                      group,
                                      layer.layerId,
                                      context.sessionId,
                                      context.revision,
                                    ),
                                    objectId: item.objectId,
                                  },
                                },
                                context,
                                host,
                              );
                            }}
                            onDragEnd={() => {
                              if (scoreDragId.current) clipTransferGesture.end(scoreDragId.current);
                              scoreDragId.current = null;
                            }}
                          >
                            <GripVertical
                              size={12}
                              aria-hidden="true"
                              className="pointer-events-none"
                            />
                          </span>
                        )}
                      {showFadeHandles && audioBar && (
                        <>
                          <div
                            data-fade-handle="in"
                            data-object-id={item.objectId}
                            style={{
                              position: 'absolute',
                              left: fadeInLeft,
                              top: 1,
                              width: FADE_HANDLE_SIZE,
                              height: FADE_HANDLE_SIZE,
                              backgroundColor: 'var(--color-app-text-strong)',
                              boxShadow: FADE_HANDLE_OUTLINE,
                              cursor: 'e-resize',
                              zIndex: 3,
                            }}
                            onMouseDown={(event) =>
                              startFadeHandleDrag(event, item, layerIndex, 'fadeIn')
                            }
                          />
                          <div
                            data-fade-handle="out"
                            data-object-id={item.objectId}
                            style={{
                              position: 'absolute',
                              left: fadeOutLeft,
                              top: 1,
                              width: FADE_HANDLE_SIZE,
                              height: FADE_HANDLE_SIZE,
                              backgroundColor: 'var(--color-app-text-strong)',
                              boxShadow: FADE_HANDLE_OUTLINE,
                              cursor: 'w-resize',
                              zIndex: 3,
                            }}
                            onMouseDown={(event) =>
                              startFadeHandleDrag(event, item, layerIndex, 'fadeOut')
                            }
                          />
                        </>
                      )}
                    </Fragment>
                  );
                })}
                {layer.automation && layer.automation.parameters.length > 0 && (
                  <AutomationLayerOverlay
                    automation={layer.automation}
                    pixelsPerBeat={pixelsPerBeat}
                    visibleStartBeats={visibleStartBeats}
                    visibleEndBeats={visibleEndBeats}
                    totalBeats={totalBeats}
                    snapEnabled={snapEnabled}
                    snapValue={snapValue}
                    tempo={tempo}
                    tempoMap={tempoMap}
                    smpteFrameRate={smpteFrameRate}
                    mode={mode}
                    onPatch={commitAutomationPatch}
                  />
                )}
              </div>
            );
          })}
          {marquee && (
            <div
              className="pointer-events-none absolute z-20"
              style={{
                left: Math.min(marquee.startX, marquee.endX),
                top: Math.min(marquee.startY, marquee.endY),
                width: Math.abs(marquee.endX - marquee.startX),
                height: Math.abs(marquee.startY - marquee.endY),
                backgroundColor:
                  'color-mix(in srgb, var(--color-app-text-strong) 6%, var(--color-app-clear))',
                border:
                  '1px solid color-mix(in srgb, var(--color-app-text-strong) 50%, var(--color-app-clear))',
              }}
            />
          )}
          {audioDropGhost && (
            <>
              <div
                data-audio-drop-guide-line="true"
                className="pointer-events-none absolute top-0 bottom-0 z-20 w-0.5 bg-app-accent shadow-xs"
                style={{ left: audioDropGhost.left }}
              />
              <div
                data-audio-drop-ghost-rect="true"
                className="pointer-events-none absolute z-20 rounded-xs border border-white/40 bg-neutral-500/30"
                style={{
                  left: audioDropGhost.left,
                  top: audioDropGhost.top,
                  width: audioDropGhost.width,
                  height: audioDropGhost.height,
                }}
              />
            </>
          )}
        </div>
      </ContextMenu.Trigger>
      <PopoutContextMenuPortal>
        <ContextMenu.Content
          className="editor-context-menu"
          {...portalEventIsolationProps}
          onKeyDownCapture={navigatePopoutMenu}
        >
          {fadeContextMenu ? (
            AUDIO_FADE_TYPE_OPTIONS.map((option) => (
              <ContextMenu.Item
                key={option.value}
                className="editor-context-menu__item"
                onSelect={() => handleFadeTypeSelect(option.value)}
              >
                {option.label}
              </ContextMenu.Item>
            ))
          ) : contextMenuObjectId && selectedObjectIds.size > 0 ? (
            <>
              {group.layers.some((layer) =>
                layer.items.some(
                  (item) =>
                    item.objectId === contextMenuObjectId && item.objectType === 'AudioClip',
                ),
              ) && (
                <AudioClipFitMenuItem
                  onSelect={() => {
                    const item = group.layers
                      .flatMap((layer) => layer.items)
                      .find((item) => item.objectId === contextMenuObjectId);
                    if (!item) return;
                    select(item.objectId, false, item.editorTarget);
                    openPanel('ScoreObjectEditorTopComponent');
                  }}
                />
              )}
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={clipboard.length !== 1}
                onSelect={handleReplaceWithBuffer}
              >
                Replace with SoundObject in Buffer
              </ContextMenu.Item>
              <ContextMenu.Separator className="editor-context-menu__separator" />
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!canArrangeSelection}
                onSelect={handleFollowTheLeader}
              >
                Follow the Leader
              </ContextMenu.Item>
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!canArrangeSelection}
                onSelect={handleReverse}
              >
                Reverse
              </ContextMenu.Item>
              <ContextMenu.Sub>
                <ContextMenu.SubTrigger
                  className="editor-context-menu__item editor-context-menu__subtrigger"
                  disabled={!canArrangeSelection}
                >
                  <span>Align</span>
                  <ChevronRight className="w-3.5 h-3.5 opacity-60" />
                </ContextMenu.SubTrigger>
                <PopoutContextMenuPortal>
                  <ContextMenu.SubContent
                    className="editor-context-menu"
                    {...portalEventIsolationProps}
                  >
                    <ContextMenu.Item
                      className="editor-context-menu__item"
                      onSelect={() => handleAlign('left')}
                    >
                      Align Left
                    </ContextMenu.Item>
                    <ContextMenu.Item
                      className="editor-context-menu__item"
                      onSelect={() => handleAlign('center')}
                    >
                      Align Center
                    </ContextMenu.Item>
                    <ContextMenu.Item
                      className="editor-context-menu__item"
                      onSelect={() => handleAlign('right')}
                    >
                      Align Right
                    </ContextMenu.Item>
                  </ContextMenu.SubContent>
                </PopoutContextMenuPortal>
              </ContextMenu.Sub>
              <ContextMenu.Item className="editor-context-menu__item" onSelect={handleShift}>
                Shift…
              </ContextMenu.Item>
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!canSetObjectiveDuration}
                onSelect={handleSetSubjectiveToObjective}
              >
                Set Subjective Time to Objective Time
              </ContextMenu.Item>
              <ContextMenu.Separator className="editor-context-menu__separator" />
              <ContextMenu.Item className="editor-context-menu__item" onSelect={handleCut}>
                Cut<span className="float-right text-blue-muted text-role-callout ml-4">⌘X</span>
              </ContextMenu.Item>
              <ContextMenu.Item className="editor-context-menu__item" onSelect={handleCopy}>
                Copy<span className="float-right text-blue-muted text-role-callout ml-4">⌘C</span>
              </ContextMenu.Item>
              <ClipsMenuItem
                as={ContextMenu.Item}
                label="Copy to Clips…"
                disabledReason={
                  selectedObjectIds.size !== 1
                    ? 'Select one Score item to copy.'
                    : scoreContainerPath.length !== 0
                      ? 'Choose an item on a root Score Track.'
                      : undefined
                }
                onSelect={() => {
                  if (!contextMenuObjectId) return;
                  const layer = group.layers.find((track) =>
                    track.items.some((item) => item.objectId === contextMenuObjectId),
                  );
                  if (!layer) return;
                  setClipDestination({
                    kind: 'score',
                    item: {
                      track: trackRef(
                        group,
                        layer.layerId,
                        projectSessionId,
                        getEffectiveProjectDocumentRevision(projectSessionId, projectRevision),
                      ),
                      objectId: contextMenuObjectId,
                    },
                  });
                }}
              />
              <ContextMenu.Separator className="editor-context-menu__separator" />
              <ContextMenu.Item className="editor-context-menu__item" onSelect={handleRemove}>
                Remove
                <span className="float-right text-blue-muted text-role-callout ml-4">Del</span>
              </ContextMenu.Item>
              <ContextMenu.Separator className="editor-context-menu__separator" />
              <ContextMenu.Item className="editor-context-menu__item" onSelect={handleSetColor}>
                Set Color…
              </ContextMenu.Item>
              <ContextMenu.Item
                className="editor-context-menu__item"
                onSelect={handleSetToLayerColor}
              >
                Set to Layer Color
              </ContextMenu.Item>
              <ContextMenu.Separator className="editor-context-menu__separator" />
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!canExport}
                onSelect={handleExport}
              >
                Export…
              </ContextMenu.Item>
            </>
          ) : (
            <>
              <ContextMenu.Sub>
                <ContextMenu.SubTrigger className="editor-context-menu__item editor-context-menu__subtrigger">
                  <span>Add SoundObject</span>
                  <ChevronRight className="w-3.5 h-3.5 opacity-60" />
                </ContextMenu.SubTrigger>
                <PopoutContextMenuPortal>
                  <ContextMenu.SubContent
                    className="editor-context-menu"
                    {...portalEventIsolationProps}
                  >
                    {TRACK_SOUND_OBJECT_TYPES.map((objectType) => (
                      <ContextMenu.Item
                        key={objectType}
                        className="editor-context-menu__item"
                        onSelect={() =>
                          addTrackItem(
                            objectType,
                            contextMenuPos?.xBeats ?? 0,
                            contextMenuPos?.layerIndex ?? 0,
                          )
                        }
                      >
                        {objectType}
                      </ContextMenu.Item>
                    ))}
                  </ContextMenu.SubContent>
                </PopoutContextMenuPortal>
              </ContextMenu.Sub>
              <ContextMenu.Item
                className="editor-context-menu__item"
                onSelect={() =>
                  addTrackItem(
                    'AudioClip',
                    contextMenuPos?.xBeats ?? 0,
                    contextMenuPos?.layerIndex ?? 0,
                  )
                }
              >
                Add AudioClip
              </ContextMenu.Item>
              {clipboard.length > 0 && (
                <ContextMenu.Item className="editor-context-menu__item" onSelect={handlePaste}>
                  Paste
                </ContextMenu.Item>
              )}
              <ContextMenu.Separator className="editor-context-menu__separator" />
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!contextMenuPos}
                onSelect={handleSelectLayer}
              >
                Select Layer
              </ContextMenu.Item>
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!contextMenuPos}
                onSelect={handleSelectAllBefore}
              >
                Select All Before
              </ContextMenu.Item>
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!contextMenuPos}
                onSelect={handleSelectAllAfter}
              >
                Select All After
              </ContextMenu.Item>
              <ContextMenu.Separator className="editor-context-menu__separator" />
              <ContextMenu.Item
                className="editor-context-menu__item"
                disabled={!contextMenuPos}
                onSelect={handleImport}
              >
                Import…
              </ContextMenu.Item>
            </>
          )}
        </ContextMenu.Content>
      </PopoutContextMenuPortal>
      {showShiftDialog && (
        <ShiftObjectsDialog
          onConfirm={handleConfirmShift}
          onClose={() => setShowShiftDialog(false)}
          minStartBeats={minStartBeats}
        />
      )}
      {clipPlacement && (
        <ScenePlacementDialog
          {...clipPlacement}
          returnFocus={containerRef.current}
          onClose={() => setClipPlacement(null)}
        />
      )}
      {clipDestination && (
        <ClipDestinationDialog
          source={clipDestination}
          onClose={() => setClipDestination(null)}
          returnFocus={copySourceFocus.current}
          getFallbackFocus={getLocalCopyFocusFallback}
        />
      )}
    </ContextMenu.Root>
  );
}
