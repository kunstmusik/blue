import React, {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import {
  AUDIO_CLIP_DETUNE_MAX_CENTS,
  AUDIO_CLIP_DETUNE_MIN_CENTS,
  AUDIO_CLIP_GAIN_MAX_DB,
  AUDIO_CLIP_GAIN_MIN_DB,
  AUDIO_CLIP_TRANSPOSE_MAX,
  AUDIO_CLIP_TRANSPOSE_MIN,
  isSyncedAudioClipMode,
  type AudioClipChannelMode,
  type AudioClipSpeedMode,
  type AudioClipTimingEdit,
} from '@blue/data';
import type {
  ClipInstanceFeedbackStatus,
  ClipPlaybackTimingMode,
  ClipPlaybackTimingStatus,
} from '../../../../../../shared/clip-playback';
import type { ScoreObjectEditorComponentProps } from '../editor-registry';
import TimeUnitEditor from '../TimeUnitEditor';
import {
  beatsToSeconds,
  buildValidatedBoundedAudioClipDurationBeatsEdit,
  buildValidatedBoundedAudioClipDurationSecondsEdit,
  formatTime,
  getAllowedAudioClipDurationTimeBases,
  parseWallClockSeconds,
  secondsToBeats,
  totalSecondsToTime,
} from '../../../../../time/time-unit-logic';
import { BLUE_INSPECTOR_INPUT_CLASS } from '../../shared/compactFieldStyles';
import { AppSelect } from '../../../../AppSelect';
import CommitNumberInput, { DraftNumberInput } from '../../../../CommitNumberInput';
import { cn } from '../../../../../lib/cn';
import {
  flushProjectDocumentPatches,
  getProjectDocumentId,
  useProjectStore,
} from '../../../../../stores/project-store';
import { usePlaybackStore } from '../../../../../stores/playback-store';
import { useProjectInputSettlement } from '../../../../../hooks/use-project-input-settlement';
import { useHostDocument } from '../../../../../hooks/use-host-document';
import { useProjectHistory } from '../../../../../hooks/use-project-history';
import { StandaloneClipLaunchError } from '../../../../../hooks/use-shared-playback';
import { captureClipsContext, commitClipsPatch } from '../../clips/clip-commands';
import {
  handleClipLaunchFailure,
  observedClipPerformanceId,
  useClipPlayback,
} from '../../clips/use-clip-playback';
import AudioClipWaveformEditor from './AudioClipWaveformEditor';

const FADE_TYPE_OPTIONS = [
  { value: 'LINEAR', label: 'Linear' },
  { value: 'CONSTANT_POWER', label: 'Constant Power' },
  { value: 'S_CURVE', label: 'S-Curve' },
  { value: 'FAST', label: 'Fast' },
  { value: 'SLOW', label: 'Slow' },
] as const;

const CHANNEL_MODE_OPTIONS: Array<{ value: AudioClipChannelMode; label: string }> = [
  { value: 'stereo', label: 'Stereo' },
  { value: 'mono', label: 'Mono' },
  { value: 'left', label: 'Left' },
  { value: 'right', label: 'Right' },
  { value: 'swap', label: 'Swap' },
];

const COMPACT_ROW_LABEL_CLASS =
  'w-[60px] shrink-0 whitespace-nowrap text-right text-role-body text-app-text select-none';
const COMPACT_BTN_CLASS =
  'rounded border border-blue-border bg-blue-bg px-1.5 py-0.5 text-role-callout text-app-text hover:bg-blue-border/30 disabled:opacity-40 disabled:cursor-not-allowed';

function formatSecondsAsTime(seconds: number): string {
  const value = Number.isFinite(seconds) ? Math.max(0, seconds) : 0;
  const parts = totalSecondsToTime(value);
  return formatTime(parts.hours, parts.minutes, parts.seconds, parts.ms);
}

function formatCompactNumber(value: number, maxDecimals = 3): string {
  if (!Number.isFinite(value)) return '';
  return Number(value.toFixed(maxDecimals)).toString();
}

function pathBasename(filePath: string): string {
  if (!filePath) return '(No Audio File)';
  const normalized = filePath.replace(/\\/g, '/');
  const parts = normalized.split('/');
  return parts[parts.length - 1] || filePath;
}

type AudioClipEditorSnapshot = Extract<
  ScoreObjectEditorComponentProps['document']['editor'],
  { kind: 'audioClip' }
>;

export interface AudioClipPlaybackProps {
  activeInstance: ClipInstanceFeedbackStatus | null;
  timing: ClipPlaybackTimingStatus | undefined;
  timingMode: ClipPlaybackTimingMode | undefined;
}

export default function AudioClipScoreObjectEditor(
  props: ScoreObjectEditorComponentProps & { clipPlayback?: AudioClipPlaybackProps },
): React.ReactElement {
  if (props.document.editor.kind !== 'audioClip') return <></>;
  return <AudioClipScoreObjectEditorContent {...props} editor={props.document.editor} />;
}

function AudioClipScoreObjectEditorContent({
  document,
  editor,
  onPatch,
  clipPlayback,
}: ScoreObjectEditorComponentProps & {
  editor: AudioClipEditorSnapshot;
  clipPlayback?: AudioClipPlaybackProps;
}): React.ReactElement {
  const fieldId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  const [containerWidth, setContainerWidth] = useState(0);
  const isWide = containerWidth === 0 || containerWidth >= 640;

  const bin = document.target.ownerKind === 'clips';
  const mode: AudioClipSpeedMode = editor.excerpt?.mode ?? 'original';
  const synced = isSyncedAudioClipMode(mode);
  const canonicalStart = editor.fileStartTime;
  const canonicalEnd = editor.excerpt?.endSeconds ?? editor.audioDuration;
  const authoredBpm = editor.excerpt?.sourceBpm;
  const sourceLength = editor.audioDuration || canonicalEnd;
  const projectStart = document.shared.startTime.value;
  const projectDuration = document.shared.subjectiveDuration.value;

  const playbackTempoPoints = editor.playbackTempoPoints;
  const playbackClock = useMemo(
    () =>
      playbackTempoPoints
        ? { ...document.timeContext, tempoEnabled: true, tempoPoints: playbackTempoPoints }
        : document.timeContext,
    [document.timeContext, playbackTempoPoints],
  );
  const playbackDurationBeats =
    editor.playbackDurationBeats ?? document.shared.subjectiveDuration.value;
  const fadeDurationSeconds =
    editor.excerpt?.mode === 'original'
      ? editor.excerpt.endSeconds - editor.fileStartTime
      : beatsToSeconds(projectStart + playbackDurationBeats, playbackClock) -
        beatsToSeconds(projectStart, playbackClock);

  const canonicalBeatsValue = useMemo(() => {
    if (authoredBpm && canonicalEnd > canonicalStart) {
      return ((canonicalEnd - canonicalStart) * authoredBpm) / 60;
    }
    return projectDuration > 0 ? projectDuration : 4;
  }, [authoredBpm, canonicalEnd, canonicalStart, projectDuration]);

  const [startDraft, setStartDraft] = useState(() => formatCompactNumber(canonicalStart, 4));
  const [endDraft, setEndDraft] = useState(() => formatCompactNumber(canonicalEnd, 4));
  const [beatsDraft, setBeatsDraft] = useState(() => formatCompactNumber(canonicalBeatsValue, 4));
  const [bpmDraft, setBpmDraft] = useState(() =>
    authoredBpm === undefined ? '' : formatCompactNumber(authoredBpm, 3),
  );
  const [fitUnit, setFitUnit] = useState<'beats' | 'bpm'>(
    authoredBpm !== undefined ? 'bpm' : 'beats',
  );
  const fadeInText = formatSecondsAsTime(editor.fadeIn);
  const fadeOutText = formatSecondsAsTime(editor.fadeOut);
  const [fadeInDraft, setFadeInDraft] = useState(fadeInText);
  const [fadeOutDraft, setFadeOutDraft] = useState(fadeOutText);
  const fadeInRef = useRef<HTMLInputElement>(null);
  const fadeOutRef = useRef<HTMLInputElement>(null);
  const fadeDraftDirty = useRef({ fadeIn: false, fadeOut: false });
  const [error, setError] = useState('');
  const [zoom, setZoom] = useState(1);
  const [rulerMode, setRulerMode] = useState<'seconds' | 'beats'>(() =>
    synced ? 'beats' : 'seconds',
  );
  const [sourceCursor, setSourceCursor] = useState(canonicalStart);

  const lastClipIdentityRef = useRef('');
  const clipIdentity = `${document.target.selectionId}::${editor.audioFile}`;

  useEffect(() => {
    if (lastClipIdentityRef.current !== clipIdentity) {
      lastClipIdentityRef.current = clipIdentity;
      setZoom(1);
      setSourceCursor(canonicalStart);
      setRulerMode(synced ? 'beats' : 'seconds');
      setError('');
    }
  }, [canonicalStart, clipIdentity, synced]);

  useEffect(() => {
    setStartDraft(formatCompactNumber(canonicalStart, 4));
    setEndDraft(formatCompactNumber(canonicalEnd, 4));
    setBeatsDraft(formatCompactNumber(canonicalBeatsValue, 4));
    setBpmDraft(authoredBpm === undefined ? '' : formatCompactNumber(authoredBpm, 3));
    setFitUnit(authoredBpm !== undefined ? 'bpm' : 'beats');
    setError('');
  }, [authoredBpm, canonicalBeatsValue, canonicalEnd, canonicalStart, editor.excerpt?.mode]);

  useEffect(() => {
    fadeDraftDirty.current.fadeIn = false;
    setFadeInDraft(fadeInText);
  }, [clipIdentity, editor.fadeIn, fadeInText]);

  useEffect(() => {
    fadeDraftDirty.current.fadeOut = false;
    setFadeOutDraft(fadeOutText);
  }, [clipIdentity, editor.fadeOut, fadeOutText]);

  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    const Resize = el.ownerDocument.defaultView?.ResizeObserver;
    if (!Resize) return;
    const observer = new Resize(([entry]) => {
      if (entry) setContainerWidth(Math.floor(entry.contentRect.width));
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const formattedCanonicalStart = formatCompactNumber(canonicalStart, 4);
  const formattedCanonicalEnd = formatCompactNumber(canonicalEnd, 4);
  const draftStart = startDraft.trim() ? Number(startDraft) : NaN;
  const draftEnd = endDraft.trim() ? Number(endDraft) : NaN;
  const resolvedStart =
    startDraft === formattedCanonicalStart
      ? canonicalStart
      : Number.isFinite(draftStart)
        ? draftStart
        : canonicalStart;
  const resolvedEnd =
    endDraft === formattedCanonicalEnd
      ? canonicalEnd
      : Number.isFinite(draftEnd)
        ? draftEnd
        : canonicalEnd;
  const activeCalibrationBpm = useMemo(() => {
    if (fitUnit === 'bpm') {
      const val = Number(bpmDraft);
      return Number.isFinite(val) && val > 0 ? val : undefined;
    }
    const beatsVal = Number(beatsDraft);
    const span = resolvedEnd - resolvedStart;
    if (Number.isFinite(beatsVal) && beatsVal > 0 && Number.isFinite(span) && span > 0) {
      return (beatsVal * 60) / span;
    }
    return authoredBpm;
  }, [authoredBpm, beatsDraft, bpmDraft, fitUnit, resolvedEnd, resolvedStart]);

  const displayedBeats =
    fitUnit === 'beats'
      ? beatsDraft
      : activeCalibrationBpm !== undefined && resolvedEnd > resolvedStart
        ? formatCompactNumber(((resolvedEnd - resolvedStart) * activeCalibrationBpm) / 60, 4)
        : '';
  const displayedBpm =
    fitUnit === 'bpm'
      ? bpmDraft
      : activeCalibrationBpm !== undefined && activeCalibrationBpm > 0
        ? formatCompactNumber(activeCalibrationBpm, 3)
        : '';

  const isAuditioning = usePlaybackStore((s) => {
    const target = s.sharedPlaybackStatus?.audition?.sounding?.target;
    if (!target) return s.isAuditioning;
    return 'timelineIds' in target && target.timelineIds.includes(document.target.selectionId);
  });
  const auditionScoreObjects = usePlaybackStore((s) => s.auditionScoreObjects);
  const stopAuditioning = usePlaybackStore((s) => s.stopAuditioning);
  const { playingClipIds, instances, timing, timingMode, shared, launchClip, stopClip } =
    useClipPlayback();
  const resolvedClipPlayback = useMemo<AudioClipPlaybackProps | undefined>(() => {
    if (clipPlayback) return clipPlayback;
    if (!bin || !document.target.clips) return undefined;
    const { sceneId, groupId, trackId, clipId } = document.target.clips;
    const activeInstance =
      instances.find(
        (inst) =>
          inst.state === 'active' &&
          inst.sceneId === sceneId &&
          inst.groupId === groupId &&
          inst.trackId === trackId &&
          inst.clipId === clipId,
      ) ?? null;
    return { activeInstance, timing, timingMode };
  }, [bin, clipPlayback, document.target.clips, instances, timing, timingMode]);

  const host = useHostDocument();
  const sessionId = useProjectStore((state) => state.sessionId);
  const filePath = useProjectStore((state) => state.filePath);
  const { revision: historyRevision } = useProjectHistory();
  const [displayedMediaIdentity, setDisplayedMediaIdentity] = useState<string | null>(null);

  useEffect(() => {
    if (!bin || !editor.audioFile) {
      setDisplayedMediaIdentity(null);
      return;
    }
    const getMetadata =
      rootRef.current?.ownerDocument.defaultView?.blueAPI?.getAudioFileMetadata ??
      window.blueAPI?.getAudioFileMetadata;
    if (typeof getMetadata !== 'function') {
      setDisplayedMediaIdentity(null);
      return;
    }
    let cancelled = false;
    setDisplayedMediaIdentity(null);
    void getMetadata(editor.audioFile, 'clip')
      .then((metadata) => {
        if (!cancelled) setDisplayedMediaIdentity(metadata?.mediaIdentity ?? null);
      })
      .catch(() => {
        if (!cancelled) setDisplayedMediaIdentity(null);
      });
    return () => {
      cancelled = true;
    };
  }, [bin, editor.audioFile, filePath, historyRevision, host, sessionId]);

  const isPreviewing =
    bin && document.target.clips ? playingClipIds.has(document.target.clips.clipId) : isAuditioning;

  const previewAttempt = useRef(0);
  const previewTarget = document.target.clips;
  useLayoutEffect(
    () => () => {
      previewAttempt.current++;
    },
    [
      host,
      sessionId,
      historyRevision,
      previewTarget?.sceneId,
      previewTarget?.groupId,
      previewTarget?.trackId,
      previewTarget?.clipId,
    ],
  );

  const handleTogglePreview = useCallback(() => {
    setError('');
    if (bin && document.target.clips) {
      const attempt = ++previewAttempt.current;
      const context = captureClipsContext();
      const performanceId = context ? observedClipPerformanceId(context) : undefined;
      const initiatingWindow = rootRef.current?.ownerDocument.defaultView;
      const { sceneId, clipId, trackId } = document.target.clips;
      const op = playingClipIds.has(clipId)
        ? stopClip(sceneId, clipId, trackId, shared)
        : launchClip(sceneId, clipId, trackId, shared);
      void op.catch((error: unknown) => {
        if (
          attempt !== previewAttempt.current ||
          !initiatingWindow ||
          initiatingWindow.closed ||
          rootRef.current?.ownerDocument.defaultView !== initiatingWindow
        )
          return;
        const latest = captureClipsContext();
        if (
          context &&
          (!latest ||
            latest.documentId !== context.documentId ||
            latest.sessionId !== context.sessionId ||
            latest.revision !== context.revision ||
            (!(error instanceof StandaloneClipLaunchError) &&
              observedClipPerformanceId(latest) !== performanceId))
        )
          return;
        if (!handleClipLaunchFailure(error)) {
          setError(error instanceof Error ? error.message : String(error));
        }
      });
      return;
    }
    if (isAuditioning) {
      const playback = usePlaybackStore.getState();
      if (playback.sharedPlaybackStatus?.audition?.sounding) void playback.stop();
      else void stopAuditioning();
    } else {
      void auditionScoreObjects([document.target.selectionId]);
    }
  }, [
    auditionScoreObjects,
    bin,
    document.target.clips,
    document.target.selectionId,
    isAuditioning,
    launchClip,
    playingClipIds,
    shared,
    stopAuditioning,
    stopClip,
  ]);

  const sessionIdForMedia = sessionId;
  const mediaTargetKey = JSON.stringify([
    sessionIdForMedia,
    document.target.selectionId,
    document.target.clips,
  ]);
  const pendingMedia = useRef<{ id: string; cancel: () => void } | null>(null);
  const modeAttempt = useRef(0);
  useLayoutEffect(() => {
    setError('');
    return () => {
      modeAttempt.current++;
      pendingMedia.current?.cancel();
      pendingMedia.current = null;
    };
  }, [host, mediaTargetKey]);

  const editMedia = useCallback(
    async (kind: 'relink' | 'normalize') => {
      const api = rootRef.current?.ownerDocument.defaultView?.blueAPI;
      const documentId = getProjectDocumentId();
      if (!api?.editAudioClipMedia || !documentId) return;

      setError('');
      pendingMedia.current?.cancel();
      const id = globalThis.crypto.randomUUID();
      const request = {
        id,
        cancel: () => {
          void api.editAudioClipMedia({ kind: 'cancel', requestId: id }).catch(() => {});
        },
      };
      pendingMedia.current = request;
      try {
        const revision = await flushProjectDocumentPatches();
        if (pendingMedia.current !== request || getProjectDocumentId() !== documentId) return;
        const result = await api.editAudioClipMedia({
          kind,
          requestId: request.id,
          documentId,
          sessionId,
          revision,
          selectionId: document.target.selectionId,
          clips: document.target.clips,
        });
        if (
          pendingMedia.current === request &&
          (result.status === 'error' || result.status === 'stale')
        ) {
          setError(result.message);
        }
      } catch (cause) {
        if (pendingMedia.current === request) {
          setError(cause instanceof Error ? cause.message : String(cause));
        }
      } finally {
        if (pendingMedia.current === request) pendingMedia.current = null;
      }
    },
    [document.target.clips, document.target.selectionId, sessionId],
  );

  const commitTiming = useCallback(
    (edit: AudioClipTimingEdit, label: string) => {
      setError('');
      onPatch({ type: 'editAudioClipTiming', target: document.target, edit }, { label });
    },
    [document.target, onPatch],
  );

  const validateFadesForRange = useCallback(
    (sourceStart: number, sourceEnd: number, candidateBpm?: number): boolean => {
      const timelineStartSec = beatsToSeconds(projectStart, playbackClock);
      const seconds =
        candidateBpm === undefined
          ? sourceEnd - sourceStart
          : beatsToSeconds(
              projectStart + ((sourceEnd - sourceStart) * candidateBpm) / 60,
              playbackClock,
            ) - timelineStartSec;
      if (editor.fadeIn + editor.fadeOut > seconds + 1e-9) {
        setError('Shorten the fades to fit the selected passage.');
        return false;
      }
      return true;
    },
    [editor.fadeIn, editor.fadeOut, playbackClock, projectStart],
  );

  const commitExcerptRange = useCallback(
    (nextStart: number, nextEnd: number) => {
      const snappedEnd =
        sourceLength > 0 && nextEnd > sourceLength && nextEnd - sourceLength <= 1e-6
          ? sourceLength
          : nextEnd;
      if (
        !Number.isFinite(nextStart) ||
        !Number.isFinite(snappedEnd) ||
        nextStart < 0 ||
        snappedEnd <= nextStart ||
        (sourceLength > 0 && snappedEnd > sourceLength)
      ) {
        setError('Choose an end after the start and within the recording.');
        return;
      }
      const candidateBpm = synced ? authoredBpm : undefined;
      if (!validateFadesForRange(nextStart, snappedEnd, candidateBpm)) return;
      commitTiming(
        { kind: 'excerpt', startSeconds: nextStart, endSeconds: snappedEnd },
        'Trim Audio Clip',
      );
    },
    [authoredBpm, commitTiming, sourceLength, synced, validateFadesForRange],
  );

  const commitFit = useCallback(
    (
      kind: 'beats' | 'bpm',
      value: number,
      targetMode: 'sync' | 'repitch' = mode === 'repitch' ? 'repitch' : 'sync',
      sourceStart = resolvedStart,
      sourceEnd = resolvedEnd,
    ) => {
      const snappedEnd =
        sourceLength > 0 && sourceEnd > sourceLength && sourceEnd - sourceLength <= 1e-6
          ? sourceLength
          : sourceEnd;
      if (
        !Number.isFinite(sourceStart) ||
        !Number.isFinite(snappedEnd) ||
        sourceStart < 0 ||
        snappedEnd <= sourceStart ||
        (sourceLength > 0 && snappedEnd > sourceLength)
      ) {
        setError('Choose an end after the start and within the recording.');
        return;
      }
      if (!Number.isFinite(value) || value <= 0) {
        setError('Enter a positive beat count or source BPM.');
        return;
      }
      const candidateBpm = kind === 'bpm' ? value : (value * 60) / (snappedEnd - sourceStart);
      if (!validateFadesForRange(sourceStart, snappedEnd, candidateBpm)) return;
      if (kind === 'bpm') {
        commitTiming(
          {
            kind: 'fitBpm',
            bpm: value,
            startSeconds: sourceStart,
            endSeconds: snappedEnd,
            mode: targetMode,
          },
          'Fit Audio Clip to Beats',
        );
      } else {
        commitTiming(
          {
            kind: 'fitBeats',
            beats: value,
            startSeconds: sourceStart,
            endSeconds: snappedEnd,
            mode: targetMode,
          },
          'Fit Audio Clip to Beats',
        );
      }
    },
    [commitTiming, mode, resolvedEnd, resolvedStart, sourceLength, validateFadesForRange],
  );

  const handleSpeedModeSelect = useCallback(
    (nextMode: AudioClipSpeedMode) => {
      if (nextMode === mode && (editor.excerpt || nextMode === 'original')) return;
      if (nextMode === 'original') {
        if (editor.excerpt) {
          if (!validateFadesForRange(canonicalStart, canonicalEnd, undefined)) return;
          commitTiming({ kind: 'mode', mode: 'original' }, 'Change Audio Clip Speed Mode');
        }
        return;
      }
      if (authoredBpm !== undefined && editor.excerpt) {
        commitTiming({ kind: 'mode', mode: nextMode }, 'Change Audio Clip Speed Mode');
        return;
      }
      const beatsVal = Number(displayedBeats);
      const fallbackBeats =
        Number.isFinite(beatsVal) && beatsVal > 0
          ? beatsVal
          : projectDuration > 0
            ? projectDuration
            : 4;
      commitFit('beats', fallbackBeats, nextMode, canonicalStart, canonicalEnd);
    },
    [
      authoredBpm,
      canonicalEnd,
      canonicalStart,
      commitFit,
      commitTiming,
      displayedBeats,
      editor.excerpt,
      mode,
      projectDuration,
      validateFadesForRange,
    ],
  );

  const handleStartTimeCommit = useCallback(
    (value: number, timeBase: string) => {
      onPatch(
        {
          type: 'updateSharedProperties',
          target: document.target,
          patch: { startTime: { value, timeBase } },
        },
        { label: 'Edit Audio Clip Start Time' },
      );
    },
    [document.target, onPatch],
  );

  const handleDurationCommit = useCallback(
    (value: number, timeBase: string): string | void => {
      if (editor.excerpt) {
        const result = buildValidatedBoundedAudioClipDurationBeatsEdit({
          beats: value,
          startBeat: document.shared.startTime.value,
          fileStartTime: canonicalStart,
          sourceEndSeconds: editor.excerpt.endSeconds,
          audioDuration: sourceLength,
          reverse: editor.reverse,
          sourceBpm: editor.excerpt.sourceBpm,
          fadeIn: editor.fadeIn,
          fadeOut: editor.fadeOut,
          playbackClock,
        });
        if (result.error) return result.error;
        if (result.edit) commitTiming(result.edit, 'Trim Audio Clip');
        return;
      }
      const availableDurationBeats = secondsToBeats(
        Math.max(0, editor.audioDuration - editor.fileStartTime),
        document.timeContext,
      );
      const clampedValue =
        editor.looping || editor.audioDuration <= 0
          ? Math.max(0.0001, value)
          : Math.max(0.0001, Math.min(value, availableDurationBeats));
      setError('');
      onPatch(
        {
          type: 'updateSharedProperties',
          target: document.target,
          patch: { subjectiveDuration: { value: clampedValue, timeBase } },
        },
        { label: 'Edit Audio Clip Duration' },
      );
    },
    [
      canonicalStart,
      commitTiming,
      document.shared.startTime.value,
      document.target,
      document.timeContext,
      editor.audioDuration,
      editor.excerpt,
      editor.fadeIn,
      editor.fadeOut,
      editor.fileStartTime,
      editor.looping,
      editor.reverse,
      onPatch,
      playbackClock,
      sourceLength,
    ],
  );

  const handleDurationSecondsCommit = useCallback(
    (seconds: number): string | void => {
      if (!editor.excerpt) return;
      const result = buildValidatedBoundedAudioClipDurationSecondsEdit({
        seconds,
        fileStartTime: canonicalStart,
        sourceEndSeconds: editor.excerpt.endSeconds,
        audioDuration: sourceLength,
        reverse: editor.reverse,
        fadeIn: editor.fadeIn,
        fadeOut: editor.fadeOut,
      });
      if (result.error) return result.error;
      if (result.edit) commitTiming(result.edit, 'Trim Audio Clip');
    },
    [
      canonicalStart,
      commitTiming,
      editor.excerpt,
      editor.fadeIn,
      editor.fadeOut,
      editor.reverse,
      sourceLength,
    ],
  );

  const commitSourceStart = useCallback(
    (nextStart: number) => {
      if (!editor.excerpt && editor.looping && !bin) {
        if (sourceLength > 0 && nextStart >= sourceLength) {
          setError('Choose a source start before the end of the recording.');
          return;
        }
        setError('');
        onPatch(
          {
            type: 'updateTypeSpecificEditor',
            target: document.target,
            patch: { fileStartTime: nextStart },
          },
          { label: 'Trim Audio Clip' },
        );
        return;
      }
      commitExcerptRange(nextStart, canonicalEnd);
    },
    [
      bin,
      canonicalEnd,
      commitExcerptRange,
      document.target,
      editor.excerpt,
      editor.looping,
      onPatch,
      sourceLength,
    ],
  );

  const commitStartInput = useCallback(
    (text: string) => {
      if (text === formattedCanonicalStart) return;
      const parsed = text.trim() ? Number(text) : NaN;
      if (!Number.isFinite(parsed) || parsed < 0) {
        setError('Enter a nonnegative source start in seconds.');
        return;
      }
      if (parsed !== canonicalStart) commitSourceStart(parsed);
    },
    [canonicalStart, commitSourceStart, formattedCanonicalStart],
  );

  const commitEndInput = useCallback(
    (text = endDraft) => {
      if (!text.trim() || text === formattedCanonicalEnd) {
        setEndDraft(formattedCanonicalEnd);
        return;
      }
      const parsed = Number(text);
      if (!Number.isFinite(parsed) || parsed <= 0) {
        setError('Choose an end after the start and within the recording.');
        return;
      }
      if (editor.excerpt && Math.abs(parsed - canonicalEnd) < 1e-6) return;
      commitExcerptRange(resolvedStart, parsed);
    },
    [
      canonicalEnd,
      commitExcerptRange,
      editor.excerpt,
      endDraft,
      formattedCanonicalEnd,
      resolvedStart,
    ],
  );

  const commitBeatsInput = useCallback(
    (text = beatsDraft) => {
      const parsed = Number(text);
      if (!Number.isFinite(parsed) || parsed <= 0) {
        setError('Enter a positive beat count or source BPM.');
        return;
      }
      if (synced && Math.abs(parsed - canonicalBeatsValue) < 1e-6) return;
      commitFit('beats', parsed);
    },
    [beatsDraft, canonicalBeatsValue, commitFit, synced],
  );

  const commitBpmInput = useCallback(
    (text = bpmDraft) => {
      const parsed = Number(text);
      if (!Number.isFinite(parsed) || parsed <= 0) {
        setError('Enter a positive beat count or source BPM.');
        return;
      }
      if (synced && authoredBpm !== undefined && Math.abs(parsed - authoredBpm) < 1e-6) return;
      commitFit('bpm', parsed);
    },
    [authoredBpm, bpmDraft, commitFit, synced],
  );

  const handleScaleBeats = useCallback(
    (factor: number) => {
      const current = Number(displayedBeats);
      const base = Number.isFinite(current) && current > 0 ? current : canonicalBeatsValue;
      const nextBeats = Number((base * factor).toFixed(6));
      commitFit('beats', nextBeats);
    },
    [canonicalBeatsValue, commitFit, displayedBeats],
  );

  const handleSetDownbeatAtCursor = useCallback(
    (cursorSeconds: number) => {
      const endVal = resolvedEnd > cursorSeconds ? resolvedEnd : canonicalEnd;
      commitExcerptRange(cursorSeconds, endVal);
    },
    [canonicalEnd, commitExcerptRange, resolvedEnd],
  );

  const commitFadeDraft = useCallback(
    (side: 'fadeIn' | 'fadeOut') => {
      if (!fadeDraftDirty.current[side]) return;
      fadeDraftDirty.current[side] = false;
      const isFadeIn = side === 'fadeIn';
      const draft = isFadeIn ? fadeInDraft : fadeOutDraft;
      const canonicalText = isFadeIn ? fadeInText : fadeOutText;
      const setDraft = isFadeIn ? setFadeInDraft : setFadeOutDraft;
      if (draft === canonicalText) return;
      const value = parseWallClockSeconds(
        draft,
        draft.includes(':') ? 'TIME' : 'SECONDS',
        document.timeContext,
      );
      if (value === null) {
        setError('Enter a nonnegative fade in seconds or as a timecode.');
        setDraft(canonicalText);
        return;
      }
      const other = isFadeIn ? editor.fadeOut : editor.fadeIn;
      if (value + other > fadeDurationSeconds + 1e-9) {
        setError('Shorten the fade so that both fades fit within the clip.');
        setDraft(canonicalText);
        return;
      }
      setError('');
      if (value !== editor[side]) {
        onPatch(
          {
            type: 'updateTypeSpecificEditor',
            target: document.target,
            patch: { [side]: value },
          },
          { label: 'Edit Audio Clip Fades' },
        );
      }
      setDraft(formatSecondsAsTime(value));
    },
    [
      document.target,
      document.timeContext,
      editor,
      fadeDurationSeconds,
      fadeInDraft,
      fadeInText,
      fadeOutDraft,
      fadeOutText,
      onPatch,
    ],
  );

  useProjectInputSettlement(fadeInRef, () => commitFadeDraft('fadeIn'));
  useProjectInputSettlement(fadeOutRef, () => commitFadeDraft('fadeOut'));

  const handleClipModeChange = useCallback(
    async (nextClipMode: 'oneShot' | 'loop') => {
      const clip = document.target.clips;
      if (!clip || editor.clipMode === nextClipMode) return;
      const initial = captureClipsContext();
      if (!initial) return;
      const attempt = ++modeAttempt.current;
      const isCurrent = () => {
        const current = captureClipsContext();
        return (
          attempt === modeAttempt.current &&
          current?.documentId === initial.documentId &&
          current.sessionId === initial.sessionId
        );
      };
      setError('');
      try {
        await flushProjectDocumentPatches();
        const context = captureClipsContext();
        if (!context || !isCurrent()) return;
        await commitClipsPatch(
          context,
          {
            type: 'updateClip',
            sceneId: clip.sceneId,
            track: {
              rootGroupId: clip.groupId,
              trackId: clip.trackId,
              projectSessionId: context.sessionId,
              projectRevision: context.revision,
            },
            clipId: clip.clipId,
            mode: nextClipMode,
          },
          'Change Clip Playback Mode',
          crypto.randomUUID(),
          isCurrent,
        );
      } catch (error) {
        if (isCurrent()) setError(error instanceof Error ? error.message : String(error));
      }
    },
    [document.target.clips, editor.clipMode],
  );

  const channelBadge =
    editor.numChannels === 1
      ? 'Mono'
      : editor.numChannels === 2
        ? 'Stereo'
        : editor.numChannels > 2
          ? `${editor.numChannels} ch`
          : null;
  const formattedAudioDuration = formatSecondsAsTime(editor.audioDuration);
  const allowedDurationUnits = getAllowedAudioClipDurationTimeBases(editor.excerpt?.mode);
  const exactOriginalSeconds =
    editor.excerpt?.mode === 'original'
      ? Math.max(0, editor.excerpt.endSeconds - editor.fileStartTime)
      : undefined;

  return (
    <div ref={rootRef} className="flex h-full min-h-0 flex-col bg-blue-bg text-app-text">
      {/* Compact Header Bar */}
      <div className="flex h-8 shrink-0 items-center justify-between gap-2 border-b border-blue-border/60 bg-app-surface-subtle px-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="truncate text-role-body font-medium text-app-text-strong"
            title={editor.audioFile}
            aria-label="Audio File"
          >
            {pathBasename(editor.audioFile)}
          </span>
          {channelBadge && (
            <span className="shrink-0 rounded border border-blue-border/60 px-1.5 py-0.5 text-role-callout text-blue-muted">
              {channelBadge}
            </span>
          )}
          <span
            className="shrink-0 text-role-callout text-blue-muted"
            title="Total audio file duration"
          >
            {formattedAudioDuration}
          </span>
          <button
            type="button"
            aria-label="Replace Audio File"
            title="Relink or replace audio file"
            className={COMPACT_BTN_CLASS}
            onClick={() => void editMedia('relink')}
          >
            Relink…
          </button>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            aria-label="Preview Audio Clip"
            aria-pressed={isPreviewing}
            disabled={!editor.audioFile}
            className={cn(
              COMPACT_BTN_CLASS,
              isPreviewing && 'border-blue-accent bg-blue-accent/20 text-app-text-strong',
            )}
            onClick={handleTogglePreview}
          >
            {isPreviewing ? '■ Stop' : '▶ Preview'}
          </button>

          <div className="flex items-center rounded border border-blue-border/60 overflow-hidden">
            <button
              type="button"
              aria-label="Zoom out waveform"
              className="px-1.5 py-0.5 text-role-callout hover:bg-blue-border/30"
              onClick={() => setZoom((z) => Math.max(1, Number((z / 1.5).toFixed(2))))}
            >
              −
            </button>
            <button
              type="button"
              aria-label="Reset waveform zoom"
              className="border-x border-blue-border/60 px-1.5 py-0.5 text-role-callout hover:bg-blue-border/30"
              onClick={() => setZoom(1)}
            >
              {Math.round(zoom * 100)}%
            </button>
            <button
              type="button"
              aria-label="Zoom in waveform"
              className="px-1.5 py-0.5 text-role-callout hover:bg-blue-border/30"
              onClick={() => setZoom((z) => Math.min(32, Number((z * 1.5).toFixed(2))))}
            >
              +
            </button>
          </div>

          <div
            role="group"
            aria-label="Waveform ruler units"
            className="flex items-center rounded border border-blue-border/60 overflow-hidden"
          >
            <button
              type="button"
              aria-pressed={rulerMode === 'seconds'}
              className={cn(
                'px-1.5 py-0.5 text-role-callout',
                rulerMode === 'seconds'
                  ? 'bg-blue-accent/25 text-app-text-strong font-medium'
                  : 'text-blue-muted hover:text-app-text',
              )}
              onClick={() => setRulerMode('seconds')}
            >
              Sec
            </button>
            <button
              type="button"
              aria-pressed={rulerMode === 'beats'}
              disabled={activeCalibrationBpm === undefined}
              className={cn(
                'border-l border-blue-border/60 px-1.5 py-0.5 text-role-callout disabled:opacity-40',
                rulerMode === 'beats'
                  ? 'bg-blue-accent/25 text-app-text-strong font-medium'
                  : 'text-blue-muted hover:text-app-text',
              )}
              onClick={() => setRulerMode('beats')}
            >
              Beats
            </button>
          </div>
        </div>
      </div>

      {/* Main Two-Pane Body */}
      <div
        className={cn(
          'flex min-h-0 flex-1 overflow-hidden',
          isWide ? 'flex-row' : 'flex-col-reverse',
        )}
      >
        {/* Left Compact Parameter Column */}
        <div
          className={cn(
            'shrink-0 overflow-y-auto p-2 space-y-2',
            isWide
              ? 'w-[336px] border-r border-blue-border/60'
              : 'max-h-[55%] w-full border-t border-blue-border/60',
          )}
        >
          {/* Placement & Duration */}
          <div className="space-y-1">
            {!bin && (
              <div className="flex items-center gap-1.5">
                <label htmlFor={fieldId + '-start-time'} className={COMPACT_ROW_LABEL_CLASS}>
                  Start Time
                </label>
                <div className="min-w-0 flex-1">
                  <TimeUnitEditor
                    settleProjectEdit
                    layout="inline"
                    inputId={fieldId + '-start-time'}
                    ariaLabel="Start Time"
                    valueBeats={document.shared.startTime.value}
                    timeBase={document.shared.startTime.timeBase}
                    timeContext={document.timeContext}
                    durationMode={false}
                    onCommit={handleStartTimeCommit}
                  />
                </div>
              </div>
            )}

            <div className="flex items-center gap-1.5">
              <label htmlFor={fieldId + '-duration'} className={COMPACT_ROW_LABEL_CLASS}>
                Duration
              </label>
              <div className="min-w-0 flex-1">
                <TimeUnitEditor
                  settleProjectEdit
                  layout="inline"
                  inputId={fieldId + '-duration'}
                  ariaLabel="Duration"
                  valueBeats={document.shared.subjectiveDuration.value}
                  timeBase={document.shared.subjectiveDuration.timeBase}
                  timeContext={document.timeContext}
                  durationMode={true}
                  allowedTimeBases={allowedDurationUnits}
                  localBaseOnly={Boolean(editor.excerpt)}
                  referenceStartBeats={document.shared.startTime.value}
                  exactDurationSeconds={exactOriginalSeconds}
                  onCommitSeconds={
                    editor.excerpt?.mode === 'original' ? handleDurationSecondsCommit : undefined
                  }
                  onCommit={handleDurationCommit}
                />
              </div>
            </div>
          </div>

          {/* Speed Mode, Fit & Excerpt */}
          <div className="space-y-1.5 border-t border-blue-border/50 pt-1.5">
            <div className="flex items-center gap-1.5">
              <span className={COMPACT_ROW_LABEL_CLASS}>Speed</span>
              <div
                role="group"
                aria-label="Speed Mode"
                className="flex flex-1 overflow-hidden rounded border border-blue-border"
              >
                {(
                  [
                    { value: 'original', label: 'Original' },
                    { value: 'sync', label: 'Sync' },
                    { value: 'repitch', label: 'Re-Pitch' },
                  ] as const
                ).map((item, idx) => (
                  <button
                    key={item.value}
                    type="button"
                    aria-pressed={mode === item.value}
                    className={cn(
                      'flex-1 py-0.5 text-role-callout transition-colors',
                      idx > 0 && 'border-l border-blue-border',
                      mode === item.value
                        ? 'bg-blue-accent/25 font-medium text-app-text-strong'
                        : 'bg-blue-bg text-blue-muted hover:text-app-text',
                    )}
                    onClick={() => handleSpeedModeSelect(item.value)}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
            </div>

            {/* Beats + ÷2 / ×2 + Source BPM */}
            <div className="flex items-center gap-1">
              <label htmlFor={fieldId + '-beats'} className={COMPACT_ROW_LABEL_CLASS}>
                Beats
              </label>
              <DraftNumberInput
                settleProjectEdit
                id={fieldId + '-beats'}
                name="beats"
                containerClassName="min-w-0 flex-1"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-full pr-4')}
                min={0}
                step="any"
                value={displayedBeats}
                onChange={(val) => {
                  setBeatsDraft(val);
                  setFitUnit('beats');
                  setError('');
                }}
                onFinish={(val) => commitBeatsInput(val)}
                onCancel={() => {
                  setBeatsDraft(formatCompactNumber(canonicalBeatsValue, 4));
                  setFitUnit('beats');
                  setError('');
                }}
              />
              <button
                type="button"
                aria-label="Halve beats"
                title="Halve Beats (Double Tempo)"
                className={COMPACT_BTN_CLASS}
                onClick={() => handleScaleBeats(0.5)}
              >
                ÷2
              </button>
              <button
                type="button"
                aria-label="Double beats"
                title="Double Beats (Halve Tempo)"
                className={COMPACT_BTN_CLASS}
                onClick={() => handleScaleBeats(2)}
              >
                ×2
              </button>
              <label
                htmlFor={fieldId + '-bpm'}
                className="ml-1 shrink-0 text-role-callout text-blue-muted"
              >
                BPM
              </label>
              <DraftNumberInput
                settleProjectEdit
                id={fieldId + '-bpm'}
                name="sourceBpm"
                aria-label="Source BPM"
                containerClassName="w-[78px] shrink-0"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-full pr-4')}
                min={0}
                step="any"
                value={displayedBpm}
                onChange={(val) => {
                  setBpmDraft(val);
                  setFitUnit('bpm');
                  setError('');
                }}
                onFinish={(val) => commitBpmInput(val)}
                onCancel={() => {
                  setBpmDraft(authoredBpm === undefined ? '' : formatCompactNumber(authoredBpm, 3));
                  setFitUnit(authoredBpm !== undefined ? 'bpm' : 'beats');
                  setError('');
                }}
              />
            </div>

            {/* Source In / Out (s) */}
            <div className="flex items-center gap-1">
              <label htmlFor={fieldId + '-src-start'} className={COMPACT_ROW_LABEL_CLASS}>
                Source (s)
              </label>
              <DraftNumberInput
                settleProjectEdit
                id={fieldId + '-src-start'}
                name="sourceStart"
                aria-label="Source Start (s)"
                containerClassName="min-w-0 flex-1"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-full pr-4')}
                min={0}
                step="any"
                value={startDraft}
                onChange={(val) => {
                  setStartDraft(val);
                  setError('');
                }}
                onFinish={(val) => commitStartInput(val)}
                onCancel={() => {
                  setStartDraft(formatCompactNumber(canonicalStart, 4));
                  setError('');
                }}
              />
              <span className="text-role-callout text-blue-muted">–</span>
              <DraftNumberInput
                settleProjectEdit
                id={fieldId + '-src-end'}
                name="sourceEnd"
                aria-label="Source End (s)"
                containerClassName="min-w-0 flex-1"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-full pr-4')}
                min={0}
                step="any"
                value={endDraft}
                onChange={(val) => {
                  setEndDraft(val);
                  setError('');
                }}
                onFinish={(val) => commitEndInput(val)}
                onCancel={() => {
                  setEndDraft(formatCompactNumber(canonicalEnd, 4));
                  setError('');
                }}
              />
            </div>

            {/* Downbeat Shortcut & Playback Loop */}
            <div className="flex items-center justify-between gap-1.5 pl-[66px]">
              <button
                type="button"
                title="Set source start / downbeat to waveform cursor (D)"
                className={cn(COMPACT_BTN_CLASS, 'whitespace-nowrap')}
                disabled={sourceLength <= 0}
                onClick={() => handleSetDownbeatAtCursor(sourceCursor)}
              >
                Set Downbeat
              </button>

              {bin && editor.clipMode !== undefined && (
                <div
                  role="group"
                  aria-label="Clip Playback Mode"
                  className="flex shrink-0 overflow-hidden rounded border border-blue-border"
                >
                  <button
                    type="button"
                    aria-pressed={editor.clipMode === 'oneShot'}
                    className={cn(
                      'whitespace-nowrap px-1.5 py-0.5 text-role-callout',
                      editor.clipMode === 'oneShot'
                        ? 'bg-blue-accent/25 font-medium text-app-text-strong'
                        : 'text-blue-muted hover:text-app-text',
                    )}
                    onClick={() => handleClipModeChange('oneShot')}
                  >
                    One-shot
                  </button>
                  <button
                    type="button"
                    aria-pressed={editor.clipMode === 'loop'}
                    className={cn(
                      'whitespace-nowrap border-l border-blue-border px-1.5 py-0.5 text-role-callout',
                      editor.clipMode === 'loop'
                        ? 'bg-blue-accent/25 font-medium text-app-text-strong'
                        : 'text-blue-muted hover:text-app-text',
                    )}
                    onClick={() => handleClipModeChange('loop')}
                  >
                    Loop
                  </button>
                </div>
              )}

              {!bin && !editor.excerpt && (
                <label className="flex items-center gap-1 text-role-callout text-app-text">
                  <input
                    type="checkbox"
                    checked={editor.looping}
                    onChange={(e) =>
                      onPatch(
                        {
                          type: 'updateTypeSpecificEditor',
                          target: document.target,
                          patch: { looping: e.target.checked },
                        },
                        { label: 'Change Audio Clip File Loop' },
                      )
                    }
                    className="rounded border border-blue-border"
                  />
                  Loop
                </label>
              )}
            </div>
          </div>

          {/* Fades (2 paired rows) */}
          <div className="space-y-1 border-t border-blue-border/50 pt-1.5">
            <div className="flex items-center gap-1">
              <label htmlFor={fieldId + '-fade-in'} className={COMPACT_ROW_LABEL_CLASS}>
                Fade In
              </label>
              <input
                ref={fadeInRef}
                id={fieldId + '-fade-in'}
                type="text"
                aria-label="Fade In (s)"
                title="Fade in time in seconds"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'min-w-0 flex-1')}
                value={fadeInDraft}
                onChange={(e) => {
                  fadeDraftDirty.current.fadeIn = true;
                  setError('');
                  setFadeInDraft(e.target.value);
                }}
                onBlur={() => commitFadeDraft('fadeIn')}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                    e.preventDefault();
                    commitFadeDraft('fadeIn');
                  } else if (e.key === 'Escape') {
                    e.preventDefault();
                    fadeDraftDirty.current.fadeIn = false;
                    setError('');
                    setFadeInDraft(fadeInText);
                  }
                }}
              />
              <AppSelect
                aria-label="Fade In Type"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-[106px] shrink-0')}
                value={editor.fadeInType}
                onValueChange={(fadeInType) =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { fadeInType },
                    },
                    { label: 'Edit Audio Clip Fades' },
                  )
                }
                options={FADE_TYPE_OPTIONS}
              />
            </div>

            <div className="flex items-center gap-1">
              <label htmlFor={fieldId + '-fade-out'} className={COMPACT_ROW_LABEL_CLASS}>
                Fade Out
              </label>
              <input
                ref={fadeOutRef}
                id={fieldId + '-fade-out'}
                type="text"
                aria-label="Fade Out (s)"
                title="Fade out time in seconds"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'min-w-0 flex-1')}
                value={fadeOutDraft}
                onChange={(e) => {
                  fadeDraftDirty.current.fadeOut = true;
                  setError('');
                  setFadeOutDraft(e.target.value);
                }}
                onBlur={() => commitFadeDraft('fadeOut')}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                    e.preventDefault();
                    commitFadeDraft('fadeOut');
                  } else if (e.key === 'Escape') {
                    e.preventDefault();
                    fadeDraftDirty.current.fadeOut = false;
                    setError('');
                    setFadeOutDraft(fadeOutText);
                  }
                }}
              />
              <AppSelect
                aria-label="Fade Out Type"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-[106px] shrink-0')}
                value={editor.fadeOutType}
                onValueChange={(fadeOutType) =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { fadeOutType },
                    },
                    { label: 'Edit Audio Clip Fades' },
                  )
                }
                options={FADE_TYPE_OPTIONS}
              />
            </div>
          </div>

          {/* Audio Processing (Gain, Norm, Polarity, Reverse, Pitch, Detune, Channel Mode) */}
          <div className="space-y-1 border-t border-blue-border/50 pt-1.5">
            <div className="flex items-center gap-1">
              <label htmlFor={fieldId + '-gain'} className={COMPACT_ROW_LABEL_CLASS}>
                Gain (dB)
              </label>
              <CommitNumberInput
                settleProjectEdit
                id={fieldId + '-gain'}
                aria-label="Gain (dB)"
                containerClassName="min-w-0 flex-1"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-full pr-4')}
                min={AUDIO_CLIP_GAIN_MIN_DB}
                max={AUDIO_CLIP_GAIN_MAX_DB}
                step={0.5}
                value={editor.gainDb}
                onChange={(gainDb) =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { gainDb },
                    },
                    { label: 'Edit Audio Clip Gain' },
                  )
                }
              />
              <button
                type="button"
                aria-label="Normalize Gain"
                title="Normalize clip peak to 0 dBFS"
                className={COMPACT_BTN_CLASS}
                disabled={!editor.audioFile}
                onClick={() => void editMedia('normalize')}
              >
                Norm
              </button>
              <button
                type="button"
                aria-label="Invert Polarity"
                title="Invert Polarity (180° phase flip)"
                aria-pressed={editor.invertPolarity}
                className={cn(
                  COMPACT_BTN_CLASS,
                  editor.invertPolarity &&
                    'border-blue-accent bg-blue-accent/25 text-app-text-strong',
                )}
                onClick={() =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { invertPolarity: !editor.invertPolarity },
                    },
                    { label: 'Toggle Audio Clip Polarity' },
                  )
                }
              >
                Ø
              </button>
              <button
                type="button"
                aria-label="Reverse"
                title="Reverse playback"
                aria-pressed={editor.reverse}
                className={cn(
                  COMPACT_BTN_CLASS,
                  editor.reverse && 'border-blue-accent bg-blue-accent/25 text-app-text-strong',
                )}
                onClick={() =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { reverse: !editor.reverse },
                    },
                    { label: 'Toggle Audio Clip Reverse' },
                  )
                }
              >
                Rev
              </button>
            </div>

            <div className="flex items-center gap-1">
              <label htmlFor={fieldId + '-pitch'} className={COMPACT_ROW_LABEL_CLASS}>
                Pitch
              </label>
              <CommitNumberInput
                settleProjectEdit
                id={fieldId + '-pitch'}
                aria-label="Pitch (semitones)"
                title={
                  mode === 'repitch'
                    ? 'Pitch follows tempo in Re-Pitch mode'
                    : 'Transpose in semitones'
                }
                disabled={mode === 'repitch'}
                containerClassName="w-12 shrink-0"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-full pr-4')}
                min={AUDIO_CLIP_TRANSPOSE_MIN}
                max={AUDIO_CLIP_TRANSPOSE_MAX}
                step={1}
                value={editor.transposeSemitones}
                resolveValue={(text) => {
                  const n = Number(text.trim());
                  if (!Number.isFinite(n)) return null;
                  return Math.max(
                    AUDIO_CLIP_TRANSPOSE_MIN,
                    Math.min(AUDIO_CLIP_TRANSPOSE_MAX, Math.round(n)),
                  );
                }}
                onChange={(transposeSemitones) =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { transposeSemitones },
                    },
                    { label: 'Edit Audio Clip Pitch' },
                  )
                }
              />
              <span className="shrink-0 text-role-callout text-blue-muted select-none">st</span>
              <CommitNumberInput
                settleProjectEdit
                id={fieldId + '-detune'}
                aria-label="Detune (cents)"
                title={
                  mode === 'repitch' ? 'Pitch follows tempo in Re-Pitch mode' : 'Fine tune in cents'
                }
                disabled={mode === 'repitch'}
                containerClassName="w-20 shrink-0"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'w-full pr-5')}
                min={AUDIO_CLIP_DETUNE_MIN_CENTS}
                max={AUDIO_CLIP_DETUNE_MAX_CENTS}
                step="any"
                value={editor.detuneCents}
                onChange={(detuneCents) =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { detuneCents },
                    },
                    { label: 'Edit Audio Clip Pitch' },
                  )
                }
              />
              <span className="shrink-0 text-role-callout text-blue-muted select-none">ct</span>
              <AppSelect
                aria-label="Channel Mode"
                className={cn(BLUE_INSPECTOR_INPUT_CLASS, 'min-w-0 flex-1')}
                value={editor.channelMode}
                onValueChange={(channelMode) =>
                  onPatch(
                    {
                      type: 'updateTypeSpecificEditor',
                      target: document.target,
                      patch: { channelMode },
                    },
                    { label: 'Change Audio Clip Channel Mode' },
                  )
                }
                options={CHANNEL_MODE_OPTIONS}
              />
            </div>
          </div>

          {error && (
            <p role="alert" className="text-role-callout text-app-danger">
              {error}
            </p>
          )}
        </div>

        {/* Right Interactive Waveform Pane */}
        <AudioClipWaveformEditor
          document={document}
          onPatch={onPatch}
          onCommitExcerptRange={commitExcerptRange}
          onCommitSourceStart={commitSourceStart}
          playbackClock={playbackClock}
          fadeDurationSeconds={fadeDurationSeconds}
          zoom={zoom}
          onZoomChange={setZoom}
          rulerMode={rulerMode}
          sourceCursor={sourceCursor}
          onSourceCursorChange={setSourceCursor}
          onSetDownbeatAtCursor={handleSetDownbeatAtCursor}
          onError={setError}
          calibrationBpm={activeCalibrationBpm}
          activeInstance={resolvedClipPlayback?.activeInstance ?? null}
          playbackTiming={resolvedClipPlayback?.timing}
          playbackTimingMode={resolvedClipPlayback?.timingMode}
          displayedMediaIdentity={displayedMediaIdentity}
        />
      </div>
    </div>
  );
}
