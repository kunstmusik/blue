import { useEffect, useState } from 'react';
import type { ClipPlaybackRequest, ClipPlaybackStatus } from '../../../../../shared/clip-playback';
import { useProjectStore } from '../../../../stores/project-store';
import { captureClipsContext } from './clip-commands';

async function request(
  action:
    | { type: 'launch-scene'; sceneId: string }
    | {
        type: 'launch-clip' | 'stop-clip' | 'cancel-launch';
        sceneId: string;
        clipId: string;
      },
) {
  const context = captureClipsContext();
  if (!context) throw new Error('Open a project to launch clips.');
  const command: ClipPlaybackRequest = { ...context, ...action };
  const result = await window.blueAPI.requestClipPlayback(command);
  if (!result.ok) throw new Error(result.reason);
}

const launchScene = (sceneId: string) => request({ type: 'launch-scene', sceneId });
const launchClip = (sceneId: string, clipId: string) =>
  request({ type: 'launch-clip', sceneId, clipId });
const stopClip = (sceneId: string, clipId: string) =>
  request({ type: 'stop-clip', sceneId, clipId });
const cancelLaunch = (sceneId: string, clipId: string) =>
  request({ type: 'cancel-launch', sceneId, clipId });

export function useClipPlayback() {
  const documentId = useProjectStore((s) => s.documentId);
  const [status, setStatus] = useState<ClipPlaybackStatus | null>(null);
  useEffect(() => {
    let current = true;
    const receive = (next: ClipPlaybackStatus) => {
      if (current && (next.documentId === null || next.documentId === documentId)) {
        setStatus((previous) => (previous && previous.sequence >= next.sequence ? previous : next));
      }
    };
    const unsubscribe = window.blueAPI?.onClipPlaybackStatus?.(receive);
    void window.blueAPI
      ?.getClipPlaybackStatus?.()
      .then(receive)
      .catch(() => {});
    return () => {
      current = false;
      unsubscribe?.();
    };
  }, [documentId]);
  const current = status?.documentId === documentId ? status : null;
  return {
    playingClipIds: new Set(current?.playingClipIds),
    queuedClipIds: new Set(current?.queuedClipIds),
    error: current?.error,
    launchScene,
    launchClip,
    stopClip,
    cancelLaunch,
  };
}
