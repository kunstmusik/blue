import { toast } from 'sonner';
import type { ClipPlaybackStatus } from '../../../../../shared/clip-playback';
import { PROJECT_MESSAGES_TAB } from '../../../../../shared/xml-diagnostics';
import {
  clipLaunchAddress,
  getSharedPlaybackStatusSnapshot,
  StandaloneClipLaunchError,
  type ClipLaunchTarget,
} from '../../../../hooks/use-shared-playback';
import { useOutputStore } from '../../../../stores/output-store';
import { useWorkbenchStore } from '../../../../stores/workbench-store';
import { captureClipsContext, type ClipsContext } from './clip-commands';

function retryNoticeId(context: ClipsContext, target: ClipLaunchTarget): string {
  return 'standalone-clip-retry:' + clipLaunchAddress(context, target);
}

/** Withdraws only the old instruction to retry this bin or scene. */
export function dismissStandaloneClipRetry(context: ClipsContext, target: ClipLaunchTarget): void {
  const id = retryNoticeId(context, target);
  if (toast.getToasts().some((item) => item.id === id)) toast.dismiss(id);
}

/** Consumes a rejected first shared launch, including replies superseded in another view. */
export function handleStandaloneClipLaunchError(
  error: unknown,
  standalone: ClipPlaybackStatus | null,
): boolean {
  if (!(error instanceof StandaloneClipLaunchError)) return false;
  const { trackIds, status } = error.retry;
  const fence = status.fence;
  if (!fence || error.superseded) return true;
  const { clipId } = error.launch;
  if (
    clipId &&
    standalone?.performanceId &&
    standalone.documentId === fence.documentId &&
    standalone.sessionId === fence.sessionId &&
    standalone.playingClipIds.includes(clipId)
  )
    return true;

  const context = captureClipsContext();
  const observed = getSharedPlaybackStatusSnapshot();
  const latest = observed?.fence;
  if (
    !observed?.available ||
    observed.readiness !== 'failed' ||
    observed.transport !== 'stopped' ||
    observed.scoreParticipating ||
    observed.tracks.some((track) => track.source === 'clip' || track.pending) ||
    context?.documentId !== fence.documentId ||
    context.sessionId !== fence.sessionId ||
    context.revision !== fence.documentRevision ||
    latest?.documentId !== fence.documentId ||
    latest.sessionId !== fence.sessionId ||
    latest.documentRevision !== fence.documentRevision ||
    latest.generation !== fence.generation ||
    latest.runToken !== fence.runToken ||
    !trackIds.length ||
    trackIds.some(
      (id) => !fence.trackIntents?.[id] || latest.trackIntents?.[id] !== fence.trackIntents[id],
    )
  ) {
    return true;
  }

  const title = 'Clips did not launch';
  useOutputStore
    .getState()
    .appendToTab(PROJECT_MESSAGES_TAB, `${title}\n${error.message}\n`, 'stderr');
  toast.error(title, {
    id: retryNoticeId(context, error.launch),
    description: 'Launch again to play Clips separately.',
    action: {
      label: 'Show details',
      onClick: () => {
        const project = captureClipsContext();
        if (project?.documentId !== fence.documentId || project.sessionId !== fence.sessionId)
          return;
        useOutputStore.getState().selectTab(PROJECT_MESSAGES_TAB);
        useWorkbenchStore.getState().openPanel('OutputTopComponent');
      },
    },
  });
  return true;
}
