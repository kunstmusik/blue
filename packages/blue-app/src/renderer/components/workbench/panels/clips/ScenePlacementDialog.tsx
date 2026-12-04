import { useEffect, useId, useRef, useState } from 'react';
import { DraftNumberInput } from '../../../CommitNumberInput';
import type { ClipPlacementPreviewResponse } from '../../../../../shared/project-editor';
import {
  flushProjectDocumentPatches,
  getProjectDocumentRevision,
  useProjectStore,
} from '../../../../stores/project-store';
import { getAddMarkerTargetBeat } from '../../../../stores/workbench-store';
import { captureClipsContext, commitClipsPatch } from './clip-commands';
import { clipButton, clipField, ClipsDialog } from './ClipsDialog';

interface Props {
  sceneId: string;
  clipId?: string;
  onClose: () => void;
}

export default function ScenePlacementDialog({ sceneId, clipId, onClose }: Props) {
  const [openingContext] = useState(captureClipsContext);
  const [startBeat] = useState(getAddMarkerTargetBeat);
  const [duration, setDuration] = useState('');
  const [requestNumber, setRequestNumber] = useState(0);
  const [result, setResult] = useState<{
    response: Extract<ClipPlacementPreviewResponse, { ok: true }>;
    operationId: string;
  } | null>(null);
  const [previewStatus, setPreviewStatus] = useState<'loading' | 'durationChanged' | 'settled'>(
    'loading',
  );
  const [committing, setCommitting] = useState(false);
  const [error, setError] = useState('');
  const active = useRef(false);
  const activeRequest = useRef<symbol | null>(null);
  const durationId = useId();
  const statusId = useId();
  const documentId = useProjectStore((state) => state.documentId);
  const sessionId = useProjectStore((state) => state.sessionId);
  const revision = useProjectStore(getProjectDocumentRevision);
  const wrongProject =
    !openingContext ||
    documentId !== openingContext.documentId ||
    sessionId !== openingContext.sessionId;
  const stale = result !== null && result.response.revision !== revision;

  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
      activeRequest.current = null;
    };
  }, []);
  useEffect(() => {
    if (wrongProject) onClose();
  }, [wrongProject, onClose]);

  // Editing duration invalidates the proposal. Explicit refresh uses the original captured anchor.
  const [requestedDuration, setRequestedDuration] = useState('');
  useEffect(() => {
    if (wrongProject) return;
    const token = Symbol();
    activeRequest.current = token;
    const durationBeats = requestedDuration.trim() ? Number(requestedDuration) : undefined;
    const isPending = () => active.current && activeRequest.current === token;
    const preview = async () => {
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
        const response = await window.blueAPI.previewClipPlacement({
          ...current,
          sceneId,
          clipId,
          startBeat,
          durationBeats,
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
          }
        }
      } catch (cause) {
        if (isPending()) setError(cause instanceof Error ? cause.message : String(cause));
      } finally {
        if (isPending()) setPreviewStatus('settled');
      }
    };
    void preview();
    return () => {
      if (activeRequest.current === token) activeRequest.current = null;
    };
  }, [clipId, openingContext, requestNumber, requestedDuration, sceneId, startBeat, wrongProject]);

  const proposal = result?.response.preview;
  const loading = previewStatus === 'loading';
  const durationChanged = previewStatus === 'durationChanged';
  const refresh = () => {
    setResult(null);
    setError('');
    setPreviewStatus('loading');
    setRequestedDuration(duration);
    setRequestNumber(requestNumber + 1);
  };
  const place = async () => {
    if (!result || stale || result.response.preview.blockers.length || committing) return;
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
          startBeat,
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
        setCommitting(false);
      }
    }
  };

  if (wrongProject) return null;
  return (
    <ClipsDialog
      title={clipId ? 'Place Clip in Score' : 'Place Scene in Score'}
      onClose={onClose}
      action="Place in Score"
      onAccept={() => {
        void place();
      }}
      disabled={loading || committing || stale || !proposal || proposal.blockers.length > 0}
      error={stale ? 'The project changed. Refresh the preview.' : error}
    >
      <p>Insertion beat {startBeat}</p>
      <label htmlFor={durationId} className="block">
        Duration in beats
      </label>
      <div>
        <div className="flex gap-2">
          <DraftNumberInput
            className={clipField}
            containerClassName="min-w-0 flex-1"
            id={durationId}
            step="any"
            value={duration}
            placeholder={proposal?.durationBeats ? String(proposal.durationBeats) : undefined}
            disabled={committing}
            onChange={(value) => {
              activeRequest.current = null;
              setDuration(value);
              setResult(null);
              setError('');
              setPreviewStatus('durationChanged');
            }}
          />
          <button
            type="button"
            className={clipButton + ' shrink-0'}
            onClick={refresh}
            disabled={loading || committing}
            aria-describedby={durationChanged ? statusId : undefined}
          >
            Refresh Preview
          </button>
        </div>
        <div id={statusId} role="status">
          {loading ? <p className="mt-3">Calculating placement…</p> : null}
          {durationChanged ? (
            <p className="mt-3">Duration changed. Refresh the preview before placing in Score.</p>
          ) : null}
        </div>
      </div>
      {!!proposal?.tracks.length && (
        <>
          <p>
            Beats [{proposal.startBeat}, {proposal.endBeat})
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
                      [{interval.startBeat}, {interval.endBeat})
                      {interval.partial ? ' · Partial' : ''}
                    </li>
                  ))}
                </ul>
              </li>
            ))}
          </ul>
        </>
      )}
      {!!proposal?.blockers.length && (
        <ul aria-label="Placement blockers" className="space-y-1 text-app-error">
          {proposal.blockers.map((blocker, index) => (
            <li key={index}>{blocker}</li>
          ))}
        </ul>
      )}
    </ClipsDialog>
  );
}
