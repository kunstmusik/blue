import { useEffect, useId, useRef, useState } from 'react';
import {
  clipsPatchActionLabel,
  type TrackItemRef,
  type TrackRef,
} from '../../../../../shared/project-editor';
import { useProjectStore, getProjectDocumentRevision } from '../../../../stores/project-store';
import { AppSelect } from '../../../AppSelect';
import { ClipsDialog } from './ClipsDialog';
import {
  captureClipsContext,
  clipCellAt,
  clipTrackColumns,
  clipTrackRef,
  commitClipsPatch,
  expectedClipCell,
} from './clip-commands';

export type ClipDestinationSource =
  | { kind: 'score'; item: TrackItemRef }
  | { kind: 'blueLive'; liveObjectId: string }
  | { kind: 'duplicate'; sceneId: string; clipId: string; track: TrackRef };

export default function ClipDestinationDialog({
  source,
  onClose,
  returnFocus,
  getFallbackFocus,
}: {
  source: ClipDestinationSource;
  onClose: () => void;
  returnFocus?: HTMLElement | null;
  getFallbackFocus?: () => HTMLElement | null;
}) {
  const [context] = useState(captureClipsContext);
  const documentId = useProjectStore((s) => s.documentId);
  const sessionId = useProjectStore((s) => s.sessionId);
  const scenes = useProjectStore((s) => s.clips.scenes);
  const columns = clipTrackColumns(useProjectStore((s) => s.score.layerGroups));
  const live = useProjectStore((s) => s.blueLive);
  const [sceneId, setSceneId] = useState('');
  const [trackKey, setTrackKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const fixedTrackReasonId = useId();
  const active = useRef(true);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  const fixed =
    source.kind === 'score'
      ? source.item.track
      : source.kind === 'duplicate'
        ? source.track
        : undefined;
  const fixedTrackReason =
    source.kind === 'score'
      ? 'Score copies stay on the source Track to keep its routing.'
      : source.kind === 'duplicate'
        ? 'Clip duplicates stay on the source Track to keep its routing.'
        : undefined;
  const key = (groupId: string, trackId: string) => JSON.stringify([groupId, trackId]);
  const selectedKey = fixed ? key(fixed.rootGroupId, fixed.trackId) : trackKey;
  const column = columns.find((c) => key(c.groupId, c.trackId) === selectedKey);
  const scene = scenes.find((s) => s.id === sceneId);
  const cell = scene && column ? clipCellAt(scene, column) : undefined;
  const eligibleScenes = scenes.filter(
    (s) => source.kind !== 'duplicate' || s.id !== source.sceneId,
  );
  const sourceExists =
    source.kind === 'score'
      ? column?.items.some((i) => i.objectId === source.item.objectId)
      : source.kind === 'blueLive'
        ? live?.bins.cells.some((col) =>
            col.some((c) => c?.uniqueId === source.liveObjectId && c.hasSoundObject),
          )
        : scenes
            .find((s) => s.id === source.sceneId)
            ?.cells.some(
              (c) =>
                c.kind === 'clip' &&
                c.clipId === source.clipId &&
                c.groupId === source.track.rootGroupId &&
                c.trackId === source.track.trackId,
            );
  const revision = getProjectDocumentRevision();
  const stale =
    !context ||
    context.revision !== revision ||
    !sourceExists ||
    (fixed && (fixed.projectSessionId !== sessionId || fixed.projectRevision !== revision));
  const reason = stale
    ? 'The source or project changed. Cancel and choose the source again.'
    : !eligibleScenes.length
      ? 'Create a destination scene in Clips first.'
      : !columns.length
        ? 'Add a Track Layer in Clips first.'
        : '';
  useEffect(() => {
    if (!context || context.documentId !== documentId || context.sessionId !== sessionId) onClose();
  }, [context, documentId, sessionId, onClose]);

  async function accept() {
    if (busy || reason || !scene || !column || !context) return;
    setBusy(true);
    const slot = {
      sceneId: scene.id,
      track: clipTrackRef(column, context),
      expected: expectedClipCell(cell),
    };
    try {
      const command =
        source.kind === 'duplicate'
          ? {
              ...slot,
              type: 'duplicateClip' as const,
              sceneId: source.sceneId,
              clipId: source.clipId,
              destinationSceneId: scene.id,
            }
          : source.kind === 'score'
            ? { ...slot, type: 'copyScore' as const, source: source.item }
            : { ...slot, type: 'copyLive' as const, liveObjectId: source.liveObjectId };
      await commitClipsPatch(
        context,
        command,
        clipsPatchActionLabel(command),
        undefined,
        () => active.current,
      );
      if (active.current) onClose();
    } catch (cause) {
      if (active.current) {
        setError(cause instanceof Error ? cause.message : String(cause));
        setBusy(false);
      }
    }
  }
  return (
    <ClipsDialog
      title={source.kind === 'duplicate' ? 'Duplicate clip' : 'Copy to Clips'}
      onClose={onClose}
      returnFocus={returnFocus}
      getFallbackFocus={getFallbackFocus}
      onAccept={() => void accept()}
      disabled={busy || !!reason || !column || !scene}
      action={source.kind === 'duplicate' ? 'Duplicate' : 'Copy'}
      error={reason || error}
    >
      <label className="block">
        Scene
        <AppSelect
          aria-label="Scene"
          className="w-full"
          disabled={!!stale}
          value={sceneId}
          onValueChange={setSceneId}
          options={[
            { value: '', label: 'Choose a scene' },
            ...eligibleScenes.map((s) => ({ value: s.id, label: s.name })),
          ]}
        />
      </label>
      <label className="block">
        Track
        <AppSelect
          aria-label="Track"
          aria-describedby={fixedTrackReason ? fixedTrackReasonId : undefined}
          className="w-full"
          disabled={!!fixed || !!stale}
          value={selectedKey}
          onValueChange={setTrackKey}
          options={[
            { value: '', label: 'Choose a Track' },
            ...columns.map((c) => ({
              value: key(c.groupId, c.trackId),
              label: `${c.groupName} / ${c.trackName}`,
            })),
          ]}
        />
        {fixedTrackReason && (
          <span
            id={fixedTrackReasonId}
            className="mt-1 block text-role-callout text-app-text-muted"
          >
            {fixedTrackReason}
          </span>
        )}
      </label>
    </ClipsDialog>
  );
}
