import React, {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import { isSyncedAudioClipMode, type AudioClipTimingEdit } from '@blue/data';
import type {
  ClipInstanceFeedbackStatus,
  ClipPlaybackTimingMode,
  ClipPlaybackTimingStatus,
} from '../../../../../../shared/clip-playback';
import { mapClipOutputPhaseToSourceSeconds } from '../../../../../../shared/project-editor/audio-clip-playback-clock';
import type { ProjectDocumentCommitMetadata } from '../../../../../../shared/project-history';
import {
  beatsToSeconds,
  secondsToBeats,
  type TimeConversionContext,
} from '../../../../../time/time-unit-logic';
import { useHostDocument } from '../../../../../hooks/use-host-document';
import { useProjectHistory } from '../../../../../hooks/use-project-history';
import { registerHistoryEditorSettlement } from '../../../../../lib/history-scope-router';
import { getProjectDocumentRevision, useProjectStore } from '../../../../../stores/project-store';
import { cn } from '../../../../../lib/cn';
import {
  navigatePopoutMenu,
  PopoutContextMenuPortal,
  portalEventIsolationProps,
} from '../../../../../hooks/host-portals';
import { useClipInstancePhase } from '../../clips/use-clip-playback';
import WaveformBody from '../../score/bar-renderers/WaveformBody';
import { buildVisibleFadePolygon } from '../../score/bar-renderers/audio-fade-renderer';
import type { ScoreObjectEditorComponentProps } from '../editor-registry';

type SourceRange = { from: number; to: number; offset: number };
const FADE_OVERLAY_HEIGHT = 16;

const FADE_TYPE_OPTIONS = [
  { value: 'LINEAR', label: 'Linear' },
  { value: 'CONSTANT_POWER', label: 'Constant Power' },
  { value: 'S_CURVE', label: 'S-Curve' },
  { value: 'FAST', label: 'Fast' },
  { value: 'SLOW', label: 'Slow' },
] as const;

const CHANNEL_BADGE_LABELS: Record<string, string> = {
  mono: 'Mono Sum',
  left: 'Left Only',
  right: 'Right Only',
  swap: 'Swap L/R',
};

function rangesOnRecording(
  from: number,
  to: number,
  fileLength: number,
  wraps: boolean,
): SourceRange[] {
  if (to <= from) return [];
  if (!wraps) return from < fileLength ? [{ from, to: Math.min(to, fileLength), offset: 0 }] : [];
  const start = from % fileLength;
  const end = start + Math.min(to - from, fileLength);
  const offset = from - start;
  return end <= fileLength
    ? [{ from: start, to: end, offset }]
    : [
        { from: start, to: fileLength, offset },
        { from: 0, to: end - fileLength, offset: offset + fileLength },
      ];
}

type DragGesture =
  | {
      kind: 'excerpt-start' | 'excerpt-end' | 'slip';
      startClientX: number;
      moved: boolean;
      initialStart: number;
      initialEnd: number;
      currentStart: number;
      currentEnd: number;
    }
  | {
      kind: 'fade-in' | 'fade-out';
      startClientX: number;
      moved: boolean;
      initialFade: number;
      currentFade: number;
    };

export interface AudioClipWaveformEditorProps {
  document: ScoreObjectEditorComponentProps['document'];
  onPatch: (
    patch: Parameters<ScoreObjectEditorComponentProps['onPatch']>[0],
    metadata?: ProjectDocumentCommitMetadata,
  ) => void;
  onCommitExcerptRange: (start: number, end: number) => void;
  onCommitSourceStart: (start: number) => void;
  playbackClock: TimeConversionContext;
  fadeDurationSeconds: number;
  zoom: number;
  onZoomChange: (nextZoom: number) => void;
  rulerMode: 'seconds' | 'beats';
  sourceCursor: number;
  onSourceCursorChange: (seconds: number) => void;
  onSetDownbeatAtCursor: (seconds: number) => void;
  onError: (message: string) => void;
  calibrationBpm?: number;
  activeInstance?: ClipInstanceFeedbackStatus | null;
  playbackTiming?: ClipPlaybackTimingStatus;
  playbackTimingMode?: ClipPlaybackTimingMode;
  displayedMediaIdentity?: string | null;
}

type AudioClipEditorSnapshot = Extract<
  ScoreObjectEditorComponentProps['document']['editor'],
  { kind: 'audioClip' }
>;

export default function AudioClipWaveformEditor(
  props: AudioClipWaveformEditorProps,
): React.ReactElement | null {
  if (props.document.editor.kind !== 'audioClip') return null;
  return <AudioClipWaveformEditorContent {...props} editor={props.document.editor} />;
}

function AudioClipWaveformEditorContent({
  document,
  editor,
  onPatch,
  onCommitExcerptRange,
  onCommitSourceStart,
  playbackClock,
  fadeDurationSeconds,
  zoom,
  onZoomChange,
  rulerMode,
  sourceCursor,
  onSourceCursorChange,
  onSetDownbeatAtCursor,
  onError,
  calibrationBpm,
  activeInstance,
  playbackTiming,
  playbackTimingMode,
  displayedMediaIdentity,
}: AudioClipWaveformEditorProps & {
  editor: AudioClipEditorSnapshot;
}): React.ReactElement {
  const id = useId();
  const viewportRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [viewStartSeconds, setViewStartSeconds] = useState(0);
  const [gesture, setGesture] = useState<DragGesture | null>(null);
  const gestureRef = useRef<DragGesture | null>(null);
  const cleanupGestureRef = useRef<(() => void) | null>(null);
  const contextPointRef = useRef<number>(sourceCursor);
  const [contextFadeSide, setContextFadeSide] = useState<'in' | 'out' | null>(null);
  const lastClipIdentityRef = useRef<string>('');

  const { revision: historyRevision } = useProjectHistory();
  const cancelGesture = useCallback(() => {
    cleanupGestureRef.current?.();
    gestureRef.current = null;
    setGesture(null);
  }, []);

  useLayoutEffect(() => cancelGesture, [cancelGesture, document, historyRevision]);

  const canonicalStart = editor.fileStartTime;
  const canonicalEnd = editor.excerpt?.endSeconds ?? editor.audioDuration;
  const sourceLength = editor.audioDuration || canonicalEnd;
  const mode = editor.excerpt?.mode ?? 'original';
  const authoredBpm = editor.excerpt?.sourceBpm;
  const effectiveBpm = calibrationBpm ?? authoredBpm;
  const projectStart = document.shared.startTime.value;
  const projectDuration = document.shared.subjectiveDuration.value;
  const timelineStart = beatsToSeconds(projectStart, playbackClock);
  const timelineEnd = beatsToSeconds(
    projectStart + (editor.playbackDurationBeats ?? projectDuration),
    playbackClock,
  );

  // Reset zoom and pan only when switching clips or files.
  const clipIdentity = `${document.target.selectionId}::${editor.audioFile}`;
  useEffect(() => {
    if (lastClipIdentityRef.current !== clipIdentity) {
      lastClipIdentityRef.current = clipIdentity;
      setViewStartSeconds(0);
    }
  }, [clipIdentity]);

  useEffect(() => {
    const element = viewportRef.current;
    if (!element) return;
    const Resize = element.ownerDocument.defaultView?.ResizeObserver;
    if (!Resize) return;
    const observer = new Resize(([entry]) => {
      if (!entry) return;
      setSize({
        width: Math.floor(entry.contentRect.width),
        height: Math.floor(entry.contentRect.height),
      });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const clampedZoom = Math.max(1, Math.min(32, zoom));
  const visibleSpan = sourceLength > 0 ? sourceLength / clampedZoom : 0;
  const clampedViewStart =
    sourceLength > 0
      ? Math.max(0, Math.min(viewStartSeconds, Math.max(0, sourceLength - visibleSpan)))
      : 0;
  const viewEndSeconds = clampedViewStart + visibleSpan;

  useEffect(() => {
    if (Math.abs(clampedViewStart - viewStartSeconds) > 1e-9) {
      setViewStartSeconds(clampedViewStart);
    }
  }, [clampedViewStart, viewStartSeconds]);

  const activeStart =
    gesture &&
    (gesture.kind === 'excerpt-start' || gesture.kind === 'excerpt-end' || gesture.kind === 'slip')
      ? gesture.currentStart
      : canonicalStart;
  const activeEnd =
    gesture &&
    (gesture.kind === 'excerpt-start' || gesture.kind === 'excerpt-end' || gesture.kind === 'slip')
      ? gesture.currentEnd
      : canonicalEnd;
  const activeFadeIn = gesture?.kind === 'fade-in' ? gesture.currentFade : editor.fadeIn;
  const activeFadeOut = gesture?.kind === 'fade-out' ? gesture.currentFade : editor.fadeOut;

  const commitTiming = useCallback(
    (edit: AudioClipTimingEdit, label: string) => {
      onError('');
      onPatch({ type: 'editAudioClipTiming', target: document.target, edit }, { label });
    },
    [document.target, onError, onPatch],
  );

  const commitFade = useCallback(
    (side: 'fade-in' | 'fade-out', duration: number) => {
      onError('');
      onPatch(
        {
          type: 'updateTypeSpecificEditor',
          target: document.target,
          patch: side === 'fade-in' ? { fadeIn: duration } : { fadeOut: duration },
        },
        { label: 'Edit Audio Clip Fades' },
      );
    },
    [document.target, onError, onPatch],
  );

  const outputSecondsPerSourceSecond = useMemo(() => {
    const srcSpan = Math.max(1e-6, canonicalEnd - canonicalStart);
    if (isSyncedAudioClipMode(mode) && authoredBpm && fadeDurationSeconds > 0) {
      return fadeDurationSeconds / srcSpan;
    }
    return 1;
  }, [authoredBpm, canonicalEnd, canonicalStart, fadeDurationSeconds, mode]);

  const secondsToPx = useCallback(
    (seconds: number) => {
      if (size.width <= 0 || visibleSpan <= 0) return 0;
      return ((seconds - clampedViewStart) / visibleSpan) * size.width;
    },
    [clampedViewStart, size.width, visibleSpan],
  );

  const pxToSeconds = useCallback(
    (clientX: number) => {
      const el = viewportRef.current;
      if (!el || size.width <= 0 || visibleSpan <= 0) return 0;
      const rect = el.getBoundingClientRect();
      const relX = Math.max(0, Math.min(size.width, clientX - rect.left - el.clientLeft));
      return clampedViewStart + (relX / size.width) * visibleSpan;
    },
    [clampedViewStart, size.width, visibleSpan],
  );

  const beginGesture = useCallback(
    (initial: DragGesture, event: React.PointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      event.currentTarget.focus();
      cleanupGestureRef.current?.();
      gestureRef.current = initial;
      setGesture(initial);

      const doc = event.currentTarget.ownerDocument;
      const pointerId = event.pointerId;
      const projectSession = useProjectStore.getState().sessionId;
      const revision = getProjectDocumentRevision();
      const isCurrent = () =>
        projectSession === useProjectStore.getState().sessionId &&
        revision === getProjectDocumentRevision();
      const unregisterSettlement = registerHistoryEditorSettlement(doc, cancelGesture);
      const handleMove = (moveEvent: PointerEvent) => {
        if (moveEvent.pointerId !== pointerId) return;
        if (!isCurrent()) {
          cancelGesture();
          return;
        }
        const current = gestureRef.current;
        if (!current || size.width <= 0 || visibleSpan <= 0) return;
        const dx = moveEvent.clientX - current.startClientX;
        const moved = current.moved || Math.abs(dx) >= 3;
        const dt = (dx / size.width) * visibleSpan;
        const fadeDelta = dt * outputSecondsPerSourceSecond * (editor.reverse ? -1 : 1);
        let next: DragGesture;
        if (current.kind === 'excerpt-start') {
          const minSpan = Math.min(
            0.01,
            Math.max(0.001, (current.initialEnd - current.initialStart) * 0.1),
          );
          const maxStart = Math.max(0, Math.min(current.initialEnd - minSpan, sourceLength));
          const nextStart = Math.max(0, Math.min(maxStart, current.initialStart + dt));
          next = { ...current, moved, currentStart: Number(nextStart.toFixed(4)) };
        } else if (current.kind === 'excerpt-end') {
          const minSpan = Math.min(
            0.01,
            Math.max(0.001, (current.initialEnd - current.initialStart) * 0.1),
          );
          const minEnd = current.initialStart + minSpan;
          const maxEnd = sourceLength > 0 ? sourceLength : Infinity;
          const nextEnd = Math.max(minEnd, Math.min(maxEnd, current.initialEnd + dt));
          next = { ...current, moved, currentEnd: Number(nextEnd.toFixed(4)) };
        } else if (current.kind === 'slip') {
          const span = current.initialEnd - current.initialStart;
          const maxStart = sourceLength > 0 ? Math.max(0, sourceLength - span) : Infinity;
          const nextStart = Math.max(0, Math.min(maxStart, current.initialStart + dt));
          next = {
            ...current,
            moved,
            currentStart: Number(nextStart.toFixed(4)),
            currentEnd: Number((nextStart + span).toFixed(4)),
          };
        } else if (current.kind === 'fade-in') {
          const maxFadeIn = Math.max(0, fadeDurationSeconds - editor.fadeOut);
          const nextFade = Math.max(0, Math.min(maxFadeIn, current.initialFade + fadeDelta));
          next = { ...current, moved, currentFade: nextFade };
        } else if (current.kind === 'fade-out') {
          const maxFadeOut = Math.max(0, fadeDurationSeconds - editor.fadeIn);
          const nextFade = Math.max(0, Math.min(maxFadeOut, current.initialFade - fadeDelta));
          next = { ...current, moved, currentFade: nextFade };
        } else {
          return;
        }
        gestureRef.current = next;
        setGesture(next);
      };

      const cleanup = () => {
        doc.removeEventListener('pointermove', handleMove);
        doc.removeEventListener('pointerup', handleUp);
        doc.removeEventListener('pointercancel', handleCancel);
        doc.removeEventListener('keydown', handleEscape, true);
        doc.defaultView?.removeEventListener('blur', cancelGesture);
        unregisterSettlement();
        if (cleanupGestureRef.current === cleanup) {
          cleanupGestureRef.current = null;
        }
      };

      const handleCancel = (cancelEvent: PointerEvent) => {
        if (cancelEvent.pointerId === pointerId) cancelGesture();
      };

      const handleEscape = (keyEvent: KeyboardEvent) => {
        if (keyEvent.key !== 'Escape') return;
        keyEvent.preventDefault();
        keyEvent.stopPropagation();
        cancelGesture();
      };

      const handleUp = (upEvent: PointerEvent) => {
        if (upEvent.pointerId !== pointerId) return;
        cleanup();
        const finished = gestureRef.current;
        gestureRef.current = null;
        setGesture(null);
        if (!finished || !finished.moved || !isCurrent()) return;

        if (finished.kind === 'excerpt-start' || finished.kind === 'excerpt-end') {
          if (
            Math.abs(finished.currentStart - finished.initialStart) < 1e-6 &&
            Math.abs(finished.currentEnd - finished.initialEnd) < 1e-6
          )
            return;
          if (finished.kind === 'excerpt-start') {
            onCommitSourceStart(finished.currentStart);
          } else {
            onCommitExcerptRange(finished.currentStart, finished.currentEnd);
          }
        } else if (finished.kind === 'slip') {
          if (Math.abs(finished.currentStart - finished.initialStart) < 1e-6) return;
          if (!editor.excerpt) {
            onError('');
            onPatch(
              {
                type: 'updateTypeSpecificEditor',
                target: document.target,
                patch: { fileStartTime: finished.currentStart },
              },
              { label: 'Slip Audio Clip' },
            );
            return;
          }
          commitTiming({ kind: 'slip', startSeconds: finished.currentStart }, 'Slip Audio Clip');
        } else if (finished.kind === 'fade-in' || finished.kind === 'fade-out') {
          if (Math.abs(finished.currentFade - finished.initialFade) < 1e-6) return;
          commitFade(finished.kind, finished.currentFade);
        }
      };

      cleanupGestureRef.current = cleanup;
      doc.addEventListener('pointermove', handleMove);
      doc.addEventListener('pointerup', handleUp);
      doc.addEventListener('pointercancel', handleCancel);
      doc.addEventListener('keydown', handleEscape, true);
      doc.defaultView?.addEventListener('blur', cancelGesture);
    },
    [
      cancelGesture,
      commitFade,
      commitTiming,
      document.target,
      editor.excerpt,
      editor.fadeIn,
      editor.fadeOut,
      editor.reverse,
      fadeDurationSeconds,
      onCommitExcerptRange,
      onCommitSourceStart,
      onError,
      onPatch,
      outputSecondsPerSourceSecond,
      size.width,
      sourceLength,
      visibleSpan,
    ],
  );

  const nudgeHandle = useCallback(
    (which: 'start' | 'end', deltaSeconds: number) => {
      cancelGesture();
      if (which === 'start') {
        const maxStart = Math.max(0, canonicalEnd - 0.001);
        const nextStart = Number(
          Math.max(0, Math.min(maxStart, canonicalStart + deltaSeconds)).toFixed(4),
        );
        if (nextStart !== canonicalStart) onCommitSourceStart(nextStart);
      } else {
        const minEnd = canonicalStart + 0.001;
        const maxEnd = sourceLength > 0 ? sourceLength : Infinity;
        const nextEnd = Number(
          Math.max(minEnd, Math.min(maxEnd, canonicalEnd + deltaSeconds)).toFixed(4),
        );
        if (nextEnd !== canonicalEnd) onCommitExcerptRange(canonicalStart, nextEnd);
      }
    },
    [
      cancelGesture,
      canonicalEnd,
      canonicalStart,
      onCommitExcerptRange,
      onCommitSourceStart,
      sourceLength,
    ],
  );

  const handleWheel = useCallback(
    (event: WheelEvent) => {
      if (sourceLength <= 0 || visibleSpan <= 0) return;
      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
        const factor = event.deltaY < 0 ? 1.25 : 0.8;
        const nextZoom = Math.max(1, Math.min(32, Number((clampedZoom * factor).toFixed(3))));
        const anchor = pxToSeconds(event.clientX);
        const anchorRatio = visibleSpan > 0 ? (anchor - clampedViewStart) / visibleSpan : 0;
        const nextSpan = sourceLength / nextZoom;
        const nextStart = Math.max(
          0,
          Math.min(sourceLength - nextSpan, anchor - anchorRatio * nextSpan),
        );
        onZoomChange(nextZoom);
        setViewStartSeconds(nextStart);
        return;
      }
      if (clampedZoom > 1 && (Math.abs(event.deltaX) > 0 || event.shiftKey)) {
        event.preventDefault();
        const delta = Math.abs(event.deltaX) > 0 ? event.deltaX : event.deltaY;
        const shiftSec = (delta / Math.max(1, size.width)) * visibleSpan;
        setViewStartSeconds(
          Math.max(0, Math.min(sourceLength - visibleSpan, clampedViewStart + shiftSec)),
        );
      }
    },
    [
      clampedViewStart,
      clampedZoom,
      onZoomChange,
      pxToSeconds,
      size.width,
      sourceLength,
      visibleSpan,
    ],
  );

  // This viewport owns zoom and horizontal pan, which must suppress browser defaults.
  useLayoutEffect(() => {
    const viewport = viewportRef.current;
    if (!viewport) return;
    viewport.addEventListener('wheel', handleWheel, { passive: false });
    return () => viewport.removeEventListener('wheel', handleWheel);
  }, [handleWheel]);

  const fades: Array<{
    direction: 'in' | 'out';
    from: number;
    to: number;
    phaseStart: number;
    phaseEnd: number;
  }> = [];
  if (editor.audioFile && canonicalStart >= 0 && sourceLength > 0 && canonicalEnd <= sourceLength) {
    const soundingEnd = editor.excerpt ? activeEnd : activeStart + timelineEnd - timelineStart;
    const envelopeEnd =
      !editor.excerpt && document.target.ownerKind === 'timeline'
        ? activeStart + projectDuration
        : soundingEnd;
    let fadeInEnd = activeStart + activeFadeIn;
    let fadeOutStart = envelopeEnd - activeFadeOut;
    if (isSyncedAudioClipMode(mode) && authoredBpm !== undefined) {
      const toSource = (seconds: number) =>
        activeStart + (secondsToBeats(seconds, playbackClock) - projectStart) * (60 / authoredBpm);
      if (activeFadeIn > 0) fadeInEnd = toSource(timelineStart + activeFadeIn);
      if (activeFadeOut > 0) fadeOutStart = toSource(timelineEnd - activeFadeOut);
    }
    const wraps = editor.looping && !editor.excerpt;
    for (const [direction, phaseStart, phaseEnd] of [
      ['in', activeStart, fadeInEnd],
      ['out', fadeOutStart, envelopeEnd],
    ] as const) {
      const from = Math.max(activeStart, phaseStart);
      const to = Math.min(soundingEnd, phaseEnd);
      for (const range of rangesOnRecording(from, to, sourceLength, wraps)) {
        const mirror = editor.excerpt ? activeStart + activeEnd : sourceLength;
        const start = phaseStart - range.offset;
        const end = phaseEnd - range.offset;
        fades.push(
          editor.reverse
            ? {
                direction,
                from: mirror - range.to,
                to: mirror - range.from,
                phaseStart: mirror - start,
                phaseEnd: mirror - end,
              }
            : { direction, from: range.from, to: range.to, phaseStart: start, phaseEnd: end },
        );
      }
    }
  }

  const canDraw = size.width > 0 && sourceLength > 0 && Boolean(editor.audioFile);
  const startPx = secondsToPx(activeStart);
  const endPx = secondsToPx(activeEnd);
  const cursorPx = secondsToPx(sourceCursor);

  const hostDocument = useHostDocument();
  const effectiveHostDoc = viewportRef.current?.ownerDocument ?? hostDocument;
  const mediaMatches =
    Boolean(displayedMediaIdentity) &&
    Boolean(activeInstance?.audioSource?.mediaIdentity) &&
    displayedMediaIdentity === activeInstance?.audioSource?.mediaIdentity;
  const projectedPhaseFrames = useClipInstancePhase(
    mediaMatches ? activeInstance : null,
    playbackTiming,
    playbackTimingMode,
    effectiveHostDoc,
  );
  const playheadSourceSeconds = useMemo(() => {
    if (
      !mediaMatches ||
      projectedPhaseFrames === null ||
      !activeInstance?.audioSource ||
      !playbackTiming ||
      playbackTiming.mode !== 'precise' ||
      playbackTimingMode !== 'precise'
    ) {
      return null;
    }
    const src = activeInstance.audioSource;
    return mapClipOutputPhaseToSourceSeconds({
      phaseFrames: projectedPhaseFrames,
      cycleFrames: activeInstance.cycleFrames,
      preparedOutputFrames: src.preparedOutputFrames,
      outputSampleRate: playbackTiming.sampleRate,
      sourceSampleRate: src.sourceSampleRate,
      sourceFrames: src.sourceFrames,
      fileStartTime: src.excerptStartSeconds ?? src.fileStartTime,
      excerpt:
        src.excerptStartSeconds !== undefined && src.excerptEndSeconds !== undefined
          ? {
              mode: src.readerMode === 'prepared-excerpt' ? 'sync' : 'original',
              endSeconds: src.excerptEndSeconds,
            }
          : undefined,
      looping: src.looping,
      reverse: src.reverse,
      prepared: src.readerMode === 'prepared-excerpt' || src.readerMode === 'prepared-legacy',
    });
  }, [activeInstance, mediaMatches, playbackTiming, playbackTimingMode, projectedPhaseFrames]);
  const playheadPx =
    playheadSourceSeconds !== null && Number.isFinite(playheadSourceSeconds)
      ? secondsToPx(playheadSourceSeconds)
      : null;
  const dpr = viewportRef.current?.ownerDocument.defaultView?.devicePixelRatio || 1;
  const desiredPixelSecond =
    visibleSpan > 0 && size.width > 0 ? (size.width * dpr) / visibleSpan : 256;
  const maxOwnerPixelSecond =
    sourceLength > 0 ? Math.max(256, Math.floor(65536 / sourceLength)) : 16384;
  const pow2Tier = Math.pow(
    2,
    Math.max(8, Math.ceil(Math.log2(Math.max(256, desiredPixelSecond)))),
  );
  const pixelSecond = Math.min(maxOwnerPixelSecond, pow2Tier);
  const beatStepSeconds = effectiveBpm && effectiveBpm > 0 ? 60 / effectiveBpm : 0;
  const gridStepPx =
    beatStepSeconds > 0 && visibleSpan > 0 ? (beatStepSeconds / visibleSpan) * size.width : 0;

  const rulerTicks = useMemo(() => {
    if (size.width <= 0 || visibleSpan <= 0) return [];
    if (rulerMode === 'beats' && beatStepSeconds > 0 && activeEnd > activeStart) {
      const ticks: Array<{ leftPx: number; label: string }> = [];
      const startBeat = Math.max(0, (clampedViewStart - activeStart) / beatStepSeconds);
      const endBeat = (Math.min(activeEnd, viewEndSeconds) - activeStart) / beatStepSeconds;
      // A power-of-two stride keeps whole-beat labels aligned as the user pans and zooms.
      const beatsPerLabel = (48 * visibleSpan) / (size.width * beatStepSeconds);
      const stepBeats = 2 ** Math.max(0, Math.ceil(Math.log2(beatsPerLabel)));
      if (!Number.isSafeInteger(stepBeats) || endBeat > Number.MAX_SAFE_INTEGER) return ticks;
      const firstBeat = Math.ceil((startBeat - 1e-8) / stepBeats) * stepBeats;
      for (let beat = firstBeat; beat <= endBeat + 1e-8; beat += stepBeats) {
        const seconds = activeStart + beat * beatStepSeconds;
        ticks.push({ leftPx: secondsToPx(seconds), label: String(beat + 1) });
      }
      return ticks;
    }
    const targetTickCount = Math.max(2, Math.floor(size.width / 72));
    const rawStep = visibleSpan / targetTickCount;
    const mag = 10 ** Math.floor(Math.log10(Math.max(rawStep, 1e-6)));
    const norm = rawStep / mag;
    const niceStep = (norm < 1.5 ? 1 : norm < 3.5 ? 2 : norm < 7.5 ? 5 : 10) * mag;
    const first = Math.ceil(clampedViewStart / niceStep) * niceStep;
    const ticks: Array<{ leftPx: number; label: string }> = [];
    for (let t = first; t <= viewEndSeconds + 1e-9; t += niceStep) {
      ticks.push({
        leftPx: ((t - clampedViewStart) / visibleSpan) * size.width,
        label: niceStep >= 1 ? `${t.toFixed(1)}s` : `${t.toFixed(2)}s`,
      });
    }
    return ticks;
  }, [
    activeEnd,
    activeStart,
    beatStepSeconds,
    clampedViewStart,
    rulerMode,
    secondsToPx,
    size.width,
    viewEndSeconds,
    visibleSpan,
  ]);

  const fadeInRange = fades.find((fade) => fade.direction === 'in');
  const fadeOutRange = fades.find((fade) => fade.direction === 'out');
  const reverseStart = editor.excerpt ? activeEnd : sourceLength - activeStart;
  const reverseEnd = editor.excerpt
    ? activeStart
    : Math.max(0, reverseStart - (timelineEnd - timelineStart));
  const fadeInHandlePx = secondsToPx(
    editor.reverse ? (fadeInRange?.from ?? reverseStart) : (fadeInRange?.to ?? activeStart),
  );
  const fadeOutHandlePx = secondsToPx(
    editor.reverse ? (fadeOutRange?.to ?? reverseEnd) : (fadeOutRange?.from ?? activeEnd),
  );
  const maxFadeIn = Math.max(0, fadeDurationSeconds - editor.fadeOut);
  const maxFadeOut = Math.max(0, fadeDurationSeconds - editor.fadeIn);
  const handleFadeKey = (event: React.KeyboardEvent, side: 'fade-in' | 'fade-out') => {
    const value = side === 'fade-in' ? editor.fadeIn : editor.fadeOut;
    const max = side === 'fade-in' ? maxFadeIn : maxFadeOut;
    const step = event.shiftKey ? 0.001 : 0.01;
    let next: number;
    switch (event.key) {
      case 'ArrowLeft':
      case 'ArrowDown':
        next = Math.max(0, value - step);
        break;
      case 'ArrowRight':
      case 'ArrowUp':
        next = Math.min(max, value + step);
        break;
      case 'Home':
        next = 0;
        break;
      case 'End':
        next = max;
        break;
      default:
        return;
    }
    event.preventDefault();
    if (event.repeat) return;
    cancelGesture();
    if (Math.abs(next - value) > 1e-6) commitFade(side, next);
  };

  const statusBadges: string[] = [];
  if (editor.gainDb !== 0) {
    statusBadges.push(`${editor.gainDb > 0 ? '+' : ''}${editor.gainDb.toFixed(1)} dB`);
  }
  if (editor.transposeSemitones !== 0 || editor.detuneCents !== 0) {
    const st = editor.transposeSemitones;
    const ct = editor.detuneCents;
    const parts = [
      st !== 0 ? `${st > 0 ? '+' : ''}${st} st` : '',
      ct !== 0 ? `${ct > 0 ? '+' : ''}${ct} ct` : '',
    ].filter(Boolean);
    statusBadges.push(parts.join(' '));
  }
  if (editor.reverse) statusBadges.push('REV');
  if (editor.invertPolarity) statusBadges.push('Ø');
  if (editor.channelMode !== 'stereo') {
    statusBadges.push(CHANNEL_BADGE_LABELS[editor.channelMode] ?? editor.channelMode);
  }

  return (
    <div className="flex min-w-0 flex-1 flex-col bg-app-canvas">
      {/* Ruler */}
      <div
        className="relative h-5 shrink-0 border-b border-blue-border/60 bg-app-surface-subtle text-role-callout text-blue-muted select-none"
        data-source-ruler
        aria-hidden="true"
      >
        {rulerTicks.map((tick) => (
          <div
            key={`${tick.label}-${tick.leftPx.toFixed(1)}`}
            className="absolute inset-y-0 flex items-center border-l border-blue-border/50 pl-1"
            style={{ left: tick.leftPx }}
          >
            {tick.label}
          </div>
        ))}
      </div>

      {/* Interactive waveform viewport */}
      <ContextMenu.Root modal={false}>
        <ContextMenu.Trigger asChild>
          <div
            ref={viewportRef}
            role="group"
            tabIndex={0}
            aria-label="Recording waveform and source beat grid"
            aria-describedby={fades.length ? id + '-fades' : undefined}
            className="relative min-h-[120px] flex-1 overflow-hidden bg-app-canvas text-app-text outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-app-focus select-none"
            onContextMenu={(event) => {
              contextPointRef.current = pxToSeconds(event.clientX);
              const handleTarget = (event.target as HTMLElement | null)?.closest('[data-handle]');
              const h = handleTarget?.getAttribute('data-handle');
              setContextFadeSide(h === 'fade-in' ? 'in' : h === 'fade-out' ? 'out' : null);
            }}
            onPointerDown={(event) => {
              if (event.button !== 0 || sourceLength <= 0) return;
              const sec = pxToSeconds(event.clientX);
              if (event.altKey && sec >= activeStart && sec <= activeEnd) {
                beginGesture(
                  {
                    kind: 'slip',
                    startClientX: event.clientX,
                    moved: false,
                    initialStart: canonicalStart,
                    initialEnd: canonicalEnd,
                    currentStart: canonicalStart,
                    currentEnd: canonicalEnd,
                  },
                  event,
                );
                return;
              }
              onSourceCursorChange(Number(Math.max(0, Math.min(sourceLength, sec)).toFixed(4)));
            }}
            onDoubleClick={(event) => {
              if (sourceLength <= 0) return;
              const sec = Number(
                Math.max(0, Math.min(sourceLength, pxToSeconds(event.clientX))).toFixed(4),
              );
              onSourceCursorChange(sec);
              onSetDownbeatAtCursor(sec);
            }}
            onKeyDown={(event) => {
              if ((event.key === 'd' || event.key === 'D') && !event.metaKey && !event.ctrlKey) {
                event.preventDefault();
                onSetDownbeatAtCursor(sourceCursor);
              }
            }}
          >
            {canDraw && (
              <WaveformBody
                owner={document.target.ownerKind === 'clips' ? 'clip' : 'score'}
                waveformKey={`aclp:${editor.audioFile}`}
                filePath={editor.audioFile}
                pixelSecond={pixelSecond}
                pixelsPerBeat={1}
                width={size.width}
                height={Math.max(48, size.height - 4)}
                color="currentColor"
                sourceStartSeconds={clampedViewStart}
                sourceSecondsPerPixel={visibleSpan / size.width}
                renderStyle="envelope"
              />
            )}

            {/* Dimmed outside-excerpt regions */}
            {canDraw && startPx > 0 && (
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-y-0 left-0 bg-black/45"
                style={{ width: Math.min(size.width, Math.max(0, startPx)) }}
              />
            )}
            {canDraw && endPx < size.width && (
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-y-0 right-0 bg-black/45"
                style={{ left: Math.max(0, endPx) }}
              />
            )}

            {/* Active excerpt overlay & beat grid */}
            {canDraw && endPx > startPx && (
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-y-0 border-x border-app-accent bg-app-accent/10"
                style={{
                  left: Math.max(0, startPx),
                  width: Math.max(0, Math.min(size.width, endPx) - Math.max(0, startPx)),
                  backgroundImage:
                    gridStepPx >= 4
                      ? 'linear-gradient(to right, var(--color-app-accent) 1px, transparent 1px)'
                      : undefined,
                  backgroundSize: gridStepPx >= 4 ? `${gridStepPx}px 100%` : undefined,
                  backgroundPositionX: startPx < 0 && gridStepPx >= 4 ? `${startPx}px` : undefined,
                }}
              />
            )}

            {/* Audible fade polygons */}
            {canDraw &&
              fades.map(({ direction, from, to, phaseStart, phaseEnd }) => {
                const fadeIn = direction === 'in';
                const points = buildVisibleFadePolygon(
                  fadeIn ? editor.fadeInType : editor.fadeOutType,
                  fadeIn,
                  FADE_OVERLAY_HEIGHT,
                  secondsToPx(phaseStart),
                  secondsToPx(phaseEnd),
                  Math.max(0, secondsToPx(from)),
                  Math.min(size.width, secondsToPx(to)),
                );
                if (!points) return null;
                return (
                  <svg
                    key={`${direction}-${from}`}
                    aria-hidden="true"
                    data-fade={direction}
                    className="pointer-events-none absolute top-1 left-0 fill-app-text/80"
                    width={size.width}
                    height={FADE_OVERLAY_HEIGHT}
                  >
                    <polygon points={points} />
                  </svg>
                );
              })}

            {/* Source cursor */}
            {canDraw && cursorPx >= 0 && cursorPx <= size.width && (
              <div
                aria-hidden="true"
                data-waveform-cursor="true"
                className="pointer-events-none absolute inset-y-0 border-l border-amber-400/90"
                style={{ left: cursorPx }}
              />
            )}

            {/* Transient playback head */}
            {canDraw &&
              playheadPx !== null &&
              Number.isFinite(playheadPx) &&
              playheadPx >= 0 &&
              playheadPx <= size.width && (
                <div
                  aria-hidden="true"
                  data-playback-head="true"
                  className="pointer-events-none absolute inset-y-0 z-10 border-l-2 border-emerald-400"
                  style={{ left: playheadPx }}
                />
              )}

            {/* Draggable excerpt start handle */}
            {canDraw && startPx >= -8 && startPx <= size.width + 8 && (
              <div
                role="slider"
                tabIndex={0}
                data-handle="excerpt-start"
                aria-label="Source start / downbeat handle"
                aria-valuemin={0}
                aria-valuemax={activeEnd}
                aria-valuenow={activeStart}
                aria-valuetext={`${activeStart.toFixed(3)} seconds`}
                title="Drag to set source start / downbeat (Arrow keys to nudge)"
                className="absolute inset-y-0 z-10 w-2 -translate-x-1 cursor-ew-resize group focus-visible:outline-none"
                style={{ left: startPx }}
                onPointerDown={(event) => {
                  if (event.button !== 0) return;
                  beginGesture(
                    {
                      kind: 'excerpt-start',
                      startClientX: event.clientX,
                      moved: false,
                      initialStart: canonicalStart,
                      initialEnd: canonicalEnd,
                      currentStart: canonicalStart,
                      currentEnd: canonicalEnd,
                    },
                    event,
                  );
                }}
                onKeyDown={(event) => {
                  const step = event.shiftKey ? 0.001 : 0.01;
                  if (event.key === 'ArrowLeft') {
                    event.preventDefault();
                    if (!event.repeat) nudgeHandle('start', -step);
                  } else if (event.key === 'ArrowRight') {
                    event.preventDefault();
                    if (!event.repeat) nudgeHandle('start', step);
                  }
                }}
              >
                <div className="mx-auto h-full w-0.5 bg-app-accent group-hover:w-1 group-focus-visible:w-1" />
                <div className="absolute top-0 left-1/2 h-2.5 w-2.5 -translate-x-1/2 rounded-b-sm bg-app-accent" />
              </div>
            )}

            {/* Draggable excerpt end handle */}
            {canDraw && editor.excerpt && endPx >= -8 && endPx <= size.width + 8 && (
              <div
                role="slider"
                tabIndex={0}
                data-handle="excerpt-end"
                aria-label="Source end handle"
                aria-valuemin={activeStart}
                aria-valuemax={sourceLength}
                aria-valuenow={activeEnd}
                aria-valuetext={`${activeEnd.toFixed(3)} seconds`}
                title="Drag to set source end (Arrow keys to nudge)"
                className="absolute inset-y-0 z-10 w-2 -translate-x-1 cursor-ew-resize group focus-visible:outline-none"
                style={{ left: endPx }}
                onPointerDown={(event) => {
                  if (event.button !== 0) return;
                  beginGesture(
                    {
                      kind: 'excerpt-end',
                      startClientX: event.clientX,
                      moved: false,
                      initialStart: canonicalStart,
                      initialEnd: canonicalEnd,
                      currentStart: canonicalStart,
                      currentEnd: canonicalEnd,
                    },
                    event,
                  );
                }}
                onKeyDown={(event) => {
                  const step = event.shiftKey ? 0.001 : 0.01;
                  if (event.key === 'ArrowLeft') {
                    event.preventDefault();
                    if (!event.repeat) nudgeHandle('end', -step);
                  } else if (event.key === 'ArrowRight') {
                    event.preventDefault();
                    if (!event.repeat) nudgeHandle('end', step);
                  }
                }}
              >
                <div className="mx-auto h-full w-0.5 bg-app-accent group-hover:w-1 group-focus-visible:w-1" />
                <div className="absolute bottom-0 left-1/2 h-2.5 w-2.5 -translate-x-1/2 rounded-t-sm bg-app-accent" />
              </div>
            )}

            {/* Top-corner Fade In handle */}
            {canDraw &&
              fadeDurationSeconds > 0 &&
              fadeInHandlePx >= 0 &&
              fadeInHandlePx <= size.width && (
                <div
                  role="slider"
                  tabIndex={0}
                  data-handle="fade-in"
                  aria-label="Fade in handle"
                  aria-valuemin={0}
                  aria-valuemax={maxFadeIn}
                  aria-valuenow={activeFadeIn}
                  aria-valuetext={`${activeFadeIn.toFixed(3)} seconds`}
                  title="Adjust Fade In (Arrow keys to nudge, right-click for curve)"
                  className="absolute top-0.5 z-20 h-3.5 w-3.5 -translate-x-1/2 cursor-ew-resize rounded-sm border border-blue-border bg-app-surface-strong/90 hover:bg-app-accent focus-visible:outline-2 focus-visible:outline-app-focus"
                  style={{ left: fadeInHandlePx }}
                  onKeyDown={(event) => handleFadeKey(event, 'fade-in')}
                  onPointerDown={(event) => {
                    if (event.button !== 0) return;
                    beginGesture(
                      {
                        kind: 'fade-in',
                        startClientX: event.clientX,
                        moved: false,
                        initialFade: editor.fadeIn,
                        currentFade: editor.fadeIn,
                      },
                      event,
                    );
                  }}
                />
              )}

            {/* Top-corner Fade Out handle */}
            {canDraw &&
              fadeDurationSeconds > 0 &&
              fadeOutHandlePx >= 0 &&
              fadeOutHandlePx <= size.width && (
                <div
                  role="slider"
                  tabIndex={0}
                  data-handle="fade-out"
                  aria-label="Fade out handle"
                  aria-valuemin={0}
                  aria-valuemax={maxFadeOut}
                  aria-valuenow={activeFadeOut}
                  aria-valuetext={`${activeFadeOut.toFixed(3)} seconds`}
                  title="Adjust Fade Out (Arrow keys to nudge, right-click for curve)"
                  className="absolute top-0.5 z-20 h-3.5 w-3.5 -translate-x-1/2 cursor-ew-resize rounded-sm border border-blue-border bg-app-surface-strong/90 hover:bg-app-accent focus-visible:outline-2 focus-visible:outline-app-focus"
                  style={{ left: fadeOutHandlePx }}
                  onKeyDown={(event) => handleFadeKey(event, 'fade-out')}
                  onPointerDown={(event) => {
                    if (event.button !== 0) return;
                    beginGesture(
                      {
                        kind: 'fade-out',
                        startClientX: event.clientX,
                        moved: false,
                        initialFade: editor.fadeOut,
                        currentFade: editor.fadeOut,
                      },
                      event,
                    );
                  }}
                />
              )}

            {/* Status badges */}
            {statusBadges.length > 0 && (
              <div className="pointer-events-none absolute right-2 bottom-1.5 flex flex-wrap gap-1">
                {statusBadges.map((badge) => (
                  <span
                    key={badge}
                    className="rounded border border-blue-border/70 bg-app-surface-strong/85 px-1.5 py-0.5 text-role-callout text-app-text"
                  >
                    {badge}
                  </span>
                ))}
              </div>
            )}

            {/* Empty / missing file message */}
            {!editor.audioFile && (
              <div className="flex h-full items-center justify-center text-role-body text-blue-muted">
                No audio file selected
              </div>
            )}
          </div>
        </ContextMenu.Trigger>

        <PopoutContextMenuPortal>
          <ContextMenu.Content
            className="editor-context-menu"
            onKeyDownCapture={navigatePopoutMenu}
            {...portalEventIsolationProps}
          >
            <ContextMenu.Item
              className="editor-context-menu__item"
              disabled={sourceLength <= 0}
              onSelect={() => {
                const targetCursor = Number(
                  Math.max(0, Math.min(sourceLength, contextPointRef.current)).toFixed(4),
                );
                onSourceCursorChange(targetCursor);
                onSetDownbeatAtCursor(targetCursor);
              }}
            >
              Set Start to Downbeat Here (D)
            </ContextMenu.Item>
            <ContextMenu.Separator className="editor-context-menu__separator" />
            {(contextFadeSide === null || contextFadeSide === 'in') && (
              <ContextMenu.Sub>
                <ContextMenu.SubTrigger
                  className={cn('editor-context-menu__item', 'editor-context-menu__subtrigger')}
                >
                  <span>Fade In Curve</span>
                </ContextMenu.SubTrigger>
                <PopoutContextMenuPortal>
                  <ContextMenu.SubContent
                    className="editor-context-menu"
                    onKeyDownCapture={navigatePopoutMenu}
                    {...portalEventIsolationProps}
                  >
                    {FADE_TYPE_OPTIONS.map((opt) => (
                      <ContextMenu.Item
                        key={opt.value}
                        className="editor-context-menu__item"
                        onSelect={() =>
                          onPatch(
                            {
                              type: 'updateTypeSpecificEditor',
                              target: document.target,
                              patch: { fadeInType: opt.value },
                            },
                            { label: 'Edit Audio Clip Fades' },
                          )
                        }
                      >
                        {opt.label}
                        {editor.fadeInType === opt.value ? ' ✓' : ''}
                      </ContextMenu.Item>
                    ))}
                  </ContextMenu.SubContent>
                </PopoutContextMenuPortal>
              </ContextMenu.Sub>
            )}
            {(contextFadeSide === null || contextFadeSide === 'out') && (
              <ContextMenu.Sub>
                <ContextMenu.SubTrigger
                  className={cn('editor-context-menu__item', 'editor-context-menu__subtrigger')}
                >
                  <span>Fade Out Curve</span>
                </ContextMenu.SubTrigger>
                <PopoutContextMenuPortal>
                  <ContextMenu.SubContent
                    className="editor-context-menu"
                    onKeyDownCapture={navigatePopoutMenu}
                    {...portalEventIsolationProps}
                  >
                    {FADE_TYPE_OPTIONS.map((opt) => (
                      <ContextMenu.Item
                        key={opt.value}
                        className="editor-context-menu__item"
                        onSelect={() =>
                          onPatch(
                            {
                              type: 'updateTypeSpecificEditor',
                              target: document.target,
                              patch: { fadeOutType: opt.value },
                            },
                            { label: 'Edit Audio Clip Fades' },
                          )
                        }
                      >
                        {opt.label}
                        {editor.fadeOutType === opt.value ? ' ✓' : ''}
                      </ContextMenu.Item>
                    ))}
                  </ContextMenu.SubContent>
                </PopoutContextMenuPortal>
              </ContextMenu.Sub>
            )}
          </ContextMenu.Content>
        </PopoutContextMenuPortal>
      </ContextMenu.Root>

      {fades.length > 0 && (
        <span id={id + '-fades'} className="sr-only">
          {fades
            .map(
              ({ direction, from, to }) =>
                `Fade ${direction} from ${from.toFixed(3)} to ${to.toFixed(3)} source seconds.`,
            )
            .join(' ')}
        </span>
      )}

      {/* Zoom pan bar when zoomed in */}
      {clampedZoom > 1 && sourceLength > 0 && (
        <div className="flex h-4 shrink-0 items-center gap-2 border-t border-blue-border/50 bg-app-surface-subtle px-2">
          <input
            aria-label="Waveform pan"
            type="range"
            min={0}
            max={Math.max(0, sourceLength - visibleSpan)}
            step={0.001}
            value={clampedViewStart}
            onChange={(e) => setViewStartSeconds(e.currentTarget.valueAsNumber)}
            className="h-2 min-w-0 flex-1"
          />
          <span className="text-role-callout text-blue-muted">
            {clampedViewStart.toFixed(2)}–{viewEndSeconds.toFixed(2)} s
          </span>
        </div>
      )}
    </div>
  );
}
