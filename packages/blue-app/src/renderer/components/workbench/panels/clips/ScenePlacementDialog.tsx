import { useEffect, useId, useRef, useState, type KeyboardEvent } from 'react';
import { DraftNumberInput } from '../../../CommitNumberInput';
import type { ClipPlacementPreviewResponse, TrackRef } from '../../../../../shared/project-editor';
import {
  flushProjectDocumentPatches,
  getProjectDocumentRevision,
  useProjectStore,
} from '../../../../stores/project-store';
import { getAddMarkerTargetBeat } from '../../../../stores/workbench-store';
import { captureClipsContext, commitClipsPatch, type ClipsContext } from './clip-commands';
import { cn } from '../../../../lib/cn';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { clipButton, clipField, ClipsDialog } from './ClipsDialog';

interface Props {
  sceneId: string;
  clipId?: string;
  sourceTrack?: Pick<TrackRef, 'rootGroupId' | 'trackId'>;
  anchor?: { context: ClipsContext; beat: number };
  returnFocus?: HTMLElement | null;
  onClose: () => void;
}

export default function ScenePlacementDialog({
  sceneId,
  clipId,
  sourceTrack,
  anchor,
  returnFocus,
  onClose,
}: Props) {
  const [openingContext] = useState(() => anchor?.context ?? captureClipsContext());
  const [beat, setBeat] = useState(() => String(anchor?.beat ?? getAddMarkerTargetBeat()));
  const [requestedBeat, setRequestedBeat] = useState(() => Number(beat));
  const [duration, setDuration] = useState('');
  const [invalidDuration, setInvalidDuration] = useState(false);
  const [requestNumber, setRequestNumber] = useState(0);
  const [result, setResult] = useState<{
    response: Extract<ClipPlacementPreviewResponse, { ok: true }>;
    operationId: string;
  } | null>(null);
  const [previewStatus, setPreviewStatus] = useState<
    'loading' | 'durationChanged' | 'beatChanged' | 'settled' | 'failed'
  >('loading');
  const [committing, setCommitting] = useState(false);
  const [error, setError] = useState('');
  const active = useRef(false);
  const accepting = useRef(false);
  const host = useHostDocument();
  const beatId = useId();
  const beatInput = useRef<HTMLInputElement>(null);
  const activeRequest = useRef<symbol | null>(null);
  const durationId = useId();
  const durationErrorId = useId();
  const durationInput = useRef<HTMLInputElement>(null);
  const statusId = useId();
  const documentId = useProjectStore((state) => state.documentId);
  const sessionId = useProjectStore((state) => state.sessionId);
  const revision = useProjectStore(getProjectDocumentRevision);
  const sourceExists = useProjectStore((state) => {
    const scene = state.clips.scenes.find((entry) => entry.id === sceneId);
    if (!clipId) return !!scene;
    return !!scene?.cells.some(
      (cell) =>
        cell.kind === 'clip' &&
        cell.clipId === clipId &&
        (!sourceTrack ||
          (cell.groupId === sourceTrack.rootGroupId && cell.trackId === sourceTrack.trackId)),
    );
  });
  const wrongProject =
    !openingContext ||
    documentId !== openingContext.documentId ||
    sessionId !== openingContext.sessionId;
  const stale = result !== null && result.response.revision !== revision;
  const initialDropRevision = anchor?.context.revision;

  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  useEffect(() => {
    active.current = true;
    const close = () => {
      active.current = false;
      activeRequest.current = null;
    };
    const onPageHide = () => {
      close();
      onCloseRef.current();
    };
    host?.defaultView?.addEventListener('pagehide', onPageHide);
    return () => {
      close();
      host?.defaultView?.removeEventListener('pagehide', onPageHide);
    };
  }, [host]);
  useEffect(() => {
    if (wrongProject) onClose();
  }, [wrongProject, onClose]);

  // Refresh submits edited timing. The accepted proposal owns its beat and span.
  const [requestedDuration, setRequestedDuration] = useState<number>();
  useEffect(() => {
    if (wrongProject || !sourceExists) return;
    const token = Symbol();
    activeRequest.current = token;
    const isPending = () => active.current && activeRequest.current === token;
    const preview = async () => {
      let succeeded = false;
      try {
        await flushProjectDocumentPatches();
        const current = captureClipsContext();
        if (
          !current ||
          !isPending() ||
          current.documentId !== openingContext?.documentId ||
          current.sessionId !== openingContext.sessionId
        )
          return;
        if (
          requestNumber === 0 &&
          initialDropRevision !== undefined &&
          current.revision !== initialDropRevision
        ) {
          setError('The project changed. Refresh the preview.');
          return;
        }
        const response = await window.blueAPI.previewClipPlacement({
          ...current,
          sceneId,
          clipId,
          startBeat: requestedBeat,
          durationBeats: requestedDuration,
        });
        if (!isPending()) return;
        if (!response.ok) {
          setError(response.reason);
        } else {
          const latest = captureClipsContext();
          if (
            response.documentId !== current.documentId ||
            response.sessionId !== current.sessionId ||
            response.revision !== current.revision ||
            latest?.documentId !== current.documentId ||
            latest.sessionId !== current.sessionId ||
            latest.revision !== current.revision
          ) {
            setError('The project changed. Refresh the preview.');
          } else {
            setResult({ response, operationId: crypto.randomUUID() });
            succeeded = true;
          }
        }
      } catch (cause) {
        if (isPending()) setError(cause instanceof Error ? cause.message : String(cause));
      } finally {
        if (isPending()) setPreviewStatus(succeeded ? 'settled' : 'failed');
      }
    };
    void preview();
    return () => {
      if (activeRequest.current === token) activeRequest.current = null;
    };
  }, [
    clipId,
    host,
    initialDropRevision,
    openingContext,
    requestNumber,
    requestedBeat,
    requestedDuration,
    sceneId,
    sourceExists,
    wrongProject,
  ]);

  const proposal = result?.response.preview;
  const loading = previewStatus === 'loading';
  const durationChanged = previewStatus === 'durationChanged';
  const beatChanged = previewStatus === 'beatChanged';
  const canPlace = previewStatus === 'settled' && !stale && sourceExists;
  const refresh = () => {
    const nextBeat = Number(beat);
    if (!beat.trim() || !Number.isFinite(nextBeat) || nextBeat < 0) {
      setError('Enter a finite insertion beat at or after zero.');
      beatInput.current?.focus();
      return;
    }
    const nextDuration = duration.trim() ? Number(duration) : undefined;
    if (
      durationInput.current?.validity.badInput ||
      (nextDuration !== undefined && (!Number.isFinite(nextDuration) || nextDuration <= 0))
    ) {
      setInvalidDuration(true);
      durationInput.current?.focus();
      return;
    }
    setError('');
    if (!sourceExists) {
      setPreviewStatus('failed');
      return;
    }
    setPreviewStatus('loading');
    setRequestedBeat(nextBeat);
    setRequestedDuration(nextDuration);
    setRequestNumber((number) => number + 1);
  };
  const place = async () => {
    if (!result || !canPlace || result.response.preview.blockers.length || accepting.current)
      return;
    accepting.current = true;
    const { documentId, sessionId, revision, preview } = result.response;
    setError('');
    setCommitting(true);
    try {
      await commitClipsPatch(
        { documentId, sessionId, revision },
        {
          type: 'place',
          sceneId,
          clipId,
          startBeat: preview.startBeat,
          durationBeats: preview.durationBeats,
          previewRevision: revision,
        },
        clipId ? 'Place clip in Score' : 'Place scene in Score',
        result.operationId,
        () => active.current,
      );
      if (active.current) onClose();
    } catch (cause) {
      if (active.current) {
        setError(cause instanceof Error ? cause.message : String(cause));
        accepting.current = false;
        setCommitting(false);
      }
    }
  };

  const handleTimingKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== 'Enter' || event.nativeEvent.isComposing) return;
    event.preventDefault();
    if (event.repeat || loading || committing) return;
    if (canPlace) void place();
    else refresh();
  };

  if (wrongProject) return null;
  return (
    <ClipsDialog
      title={clipId ? 'Place Clip in Score' : 'Place Scene in Score'}
      onClose={onClose}
      returnFocus={returnFocus}
      action="Place in Score"
      onAccept={() => {
        void place();
      }}
      disabled={committing || !canPlace || !proposal || proposal.blockers.length > 0}
      error={error || (stale ? 'The project changed. Refresh the preview.' : '')}
    >
      <label htmlFor={beatId} className="block">
        Insertion beat
      </label>
      <DraftNumberInput
        ref={beatInput}
        className={clipField}
        id={beatId}
        step="any"
        min={0}
        value={beat}
        disabled={committing}
        onKeyDown={handleTimingKeyDown}
        onChange={(value) => {
          activeRequest.current = null;
          setBeat(value);
          setError('');
          setPreviewStatus('beatChanged');
        }}
      />
      <label htmlFor={durationId} className="block">
        Duration in beats
      </label>
      <div>
        <div className="flex gap-2">
          <DraftNumberInput
            ref={durationInput}
            className={clipField}
            containerClassName="min-w-0 flex-1"
            id={durationId}
            step="any"
            aria-invalid={invalidDuration || undefined}
            aria-describedby={invalidDuration ? durationErrorId : undefined}
            value={duration}
            placeholder={proposal?.durationBeats ? String(proposal.durationBeats) : undefined}
            disabled={committing}
            onKeyDown={handleTimingKeyDown}
            onChange={(value) => {
              activeRequest.current = null;
              setDuration(value);
              setInvalidDuration(false);
              setError('');
              setPreviewStatus('durationChanged');
            }}
          />
          <button
            type="button"
            className={cn(clipButton, 'shrink-0')}
            onClick={refresh}
            disabled={(loading && sourceExists) || committing}
            aria-describedby={durationChanged || beatChanged ? statusId : undefined}
          >
            Refresh Preview
          </button>
        </div>
        {invalidDuration && (
          <p id={durationErrorId} className="mt-2 text-app-danger">
            Enter a duration greater than zero, or leave it blank to use the{' '}
            {clipId ? 'clip' : 'scene'} length.
          </p>
        )}
        <div id={statusId} role="status">
          {loading && sourceExists ? <p className="mt-3">Calculating placement…</p> : null}
          {beatChanged ? (
            <p className="mt-3">
              Insertion beat changed. Refresh the preview before placing in Score.
            </p>
          ) : null}
          {durationChanged ? (
            <p className="mt-3">Duration changed. Refresh the preview before placing in Score.</p>
          ) : null}
        </div>
      </div>
      {!!proposal?.tracks.length && (
        <>
          <p>
            {!canPlace && 'Previous preview · '}
            Beats {proposal.startBeat} to {proposal.endBeat}
          </p>
          <ul className="max-h-64 space-y-2 overflow-auto">
            {proposal.tracks.map((track) => (
              <li key={JSON.stringify([track.groupId, track.trackId])}>
                <strong>
                  {track.groupName} / {track.trackName}
                </strong>
                {' · '}
                {track.intervals.length} {track.intervals.length === 1 ? 'item' : 'items'}
                <ul className="ml-3 text-app-text-muted">
                  {track.intervals.map((interval) => (
                    <li key={interval.startBeat}>
                      Beats {interval.startBeat} to {interval.endBeat}
                      {interval.partial ? ' · Partial' : ''}
                    </li>
                  ))}
                </ul>
              </li>
            ))}
          </ul>
        </>
      )}
      {(!sourceExists || (canPlace && !!proposal?.blockers.length)) && (
        <ul aria-label="Placement blockers" className="space-y-1 text-app-error">
          {(!sourceExists
            ? [`The selected ${clipId ? 'clip' : 'scene'} is no longer available.`]
            : proposal!.blockers
          ).map((blocker, index) => (
            <li key={index}>{blocker}</li>
          ))}
        </ul>
      )}
    </ClipsDialog>
  );
}
