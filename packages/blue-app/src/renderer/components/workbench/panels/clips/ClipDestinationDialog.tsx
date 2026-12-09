import { createClipId } from '@blue/data';
import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import {
  clipsPatchActionLabel,
  type TrackItemRef,
  type TrackRef,
} from '../../../../../shared/project-editor';
import { useProjectStore, getProjectDocumentRevision } from '../../../../stores/project-store';
import { AppSelect } from '../../../AppSelect';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { ClipsDialog } from './ClipsDialog';
import {
  captureClipsContext,
  type ClipsContext,
  clipBinTransferTarget,
  clipCellAt,
  clipTrackColumns,
  commitClipsPatch,
  describeClipBinTransfer,
} from './clip-commands';

export type ClipDestinationSource =
  | { kind: 'score'; item: TrackItemRef }
  | { kind: 'blueLive'; liveObjectId: string }
  | { kind: 'duplicate' | 'move' | 'copy'; sceneId: string; clipId: string; track: TrackRef };

export default function ClipDestinationDialog({
  source,
  context: sourceContext,
  onClose,
  returnFocus,
  getFallbackFocus,
  onCommitted,
}: {
  source: ClipDestinationSource;
  context?: ClipsContext;
  onClose: () => void;
  returnFocus?: HTMLElement | null;
  getFallbackFocus?: () => HTMLElement | null;
  onCommitted?: (target: { sceneId: string; groupId: string; trackId: string }) => void;
}) {
  const [context] = useState(() => sourceContext ?? captureClipsContext());
  const documentId = useProjectStore((s) => s.documentId);
  const sessionId = useProjectStore((s) => s.sessionId);
  const revision = useProjectStore(getProjectDocumentRevision);
  const scenes = useProjectStore((s) => s.clips.scenes);
  const columns = clipTrackColumns(useProjectStore((s) => s.score.layerGroups));
  const live = useProjectStore((s) => s.blueLive);
  const [sceneId, setSceneId] = useState('');
  const [trackKey, setTrackKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const fixedTrackReasonId = useId();
  const active = useRef(true);
  const submitting = useRef(false);
  const host = useHostDocument();
  useLayoutEffect(() => {
    active.current = true;
    const close = () => {
      active.current = false;
    };
    host?.defaultView?.addEventListener('pagehide', close);
    return () => {
      close();
      host?.defaultView?.removeEventListener('pagehide', close);
    };
  }, [host]);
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
  const sameBin =
    (source.kind === 'move' || source.kind === 'copy') &&
    sceneId === source.sceneId &&
    column?.groupId === source.track.rootGroupId &&
    column.trackId === source.track.trackId;
  const action =
    source.kind === 'move' ? 'Move' : source.kind === 'duplicate' ? 'Duplicate' : 'Copy';
  const title =
    source.kind === 'move'
      ? 'Move to bin'
      : source.kind === 'copy'
        ? 'Copy to bin'
        : source.kind === 'duplicate'
          ? 'Duplicate clip'
          : 'Copy to Clips';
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
  const sourceTrack =
    source.kind === 'score' ? source.item.track : source.kind !== 'blueLive' ? source.track : null;
  const stale =
    !context ||
    context.revision !== revision ||
    !sourceExists ||
    (sourceTrack &&
      (sourceTrack.projectSessionId !== sessionId || sourceTrack.projectRevision !== revision));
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
    if (!active.current || submitting.current || reason || sameBin || !scene || !column || !context)
      return;
    submitting.current = true;
    setBusy(true);
    const slot = clipBinTransferTarget(context, scene.id, column, cell);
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
            : source.kind === 'blueLive'
              ? { ...slot, type: 'copyLive' as const, liveObjectId: source.liveObjectId }
              : {
                  ...slot,
                  type: 'transferClip' as const,
                  source: { sceneId: source.sceneId, track: source.track, clipId: source.clipId },
                  ...(source.kind === 'move'
                    ? { intent: 'move' as const }
                    : { intent: 'copy' as const, newClipId: createClipId() }),
                };
      await commitClipsPatch(
        context,
        command,
        clipsPatchActionLabel(command),
        undefined,
        () => active.current,
      );
      if (active.current) {
        if (onCommitted)
          onCommitted({ sceneId: scene.id, groupId: column.groupId, trackId: column.trackId });
        else onClose();
      }
    } catch (cause) {
      if (active.current) {
        setError(cause instanceof Error ? cause.message : String(cause));
        submitting.current = false;
        setBusy(false);
      }
    }
  }
  return (
    <ClipsDialog
      title={title}
      onClose={onClose}
      returnFocus={returnFocus}
      getFallbackFocus={getFallbackFocus}
      onAccept={() => void accept()}
      disabled={busy || !!reason || sameBin || !column || !scene}
      action={action}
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
      <p role="status">
        {scene &&
          column &&
          (sameBin
            ? 'This is the source bin.'
            : describeClipBinTransfer(action, scene, column, cell))}
      </p>
    </ClipsDialog>
  );
}
