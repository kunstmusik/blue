import { useEffect, useRef } from 'react';
import { toast } from 'sonner';
import { OscCommandRouter } from '../services/osc-command-router';
import { useBlueLiveStore } from '../stores/blue-live-store';
import { usePlaybackStore } from '../stores/playback-store';
import { getProjectDocumentRevision, useProjectStore } from '../stores/project-store';
import { getSharedPlaybackStatusSnapshot, requestSharedPlayback } from './use-shared-playback';

/** Installs the sole OSC command consumer in the primary workbench renderer. */
export function useOscControlCommands(): void {
  const routerRef = useRef<OscCommandRouter | null>(null);
  if (!routerRef.current) {
    routerRef.current = new OscCommandRouter({
      getProject: () => useProjectStore.getState(),
      getPlayback: () => usePlaybackStore.getState(),
      getBlueLive: () => useBlueLiveStore.getState(),
      blueLiveApi: {
        async toggleProjectAudio() {
          const audio =
            getSharedPlaybackStatusSnapshot() ?? (await window.blueAPI.getSharedPlaybackStatus?.());
          if (!audio?.available || !audio.fence) throw new Error('Project Audio is unavailable.');
          const { fence } = audio;
          const type =
            audio.readiness === 'ready' || audio.readiness === 'preparing'
              ? 'audio-off'
              : 'audio-on';
          if (type === 'audio-on') await useProjectStore.getState().flushPendingPatches();
          const project = useProjectStore.getState();
          if (project.documentId !== fence.documentId || project.sessionId !== fence.sessionId)
            return;
          await requestSharedPlayback(
            { ...fence, documentRevision: getProjectDocumentRevision() },
            { type },
          );
        },
        sendBlueLiveAllNotesOff: () =>
          window.blueAPI.sendBlueLiveAllNotesOff(useBlueLiveStore.getState().sessionId),
      },
      onError: (error) => {
        toast.error(
          `OSC command failed: ${error instanceof Error ? error.message : String(error)}`,
        );
      },
    });
  }

  useEffect(() => {
    if (!window.blueAPI?.onOscCommand) return;
    const router = routerRef.current!;
    return window.blueAPI.onOscCommand((event) => {
      void router.dispatch(event);
    });
  }, []);
}
