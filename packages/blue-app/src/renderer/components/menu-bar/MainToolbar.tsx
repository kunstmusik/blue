import React, { useCallback, useEffect, useRef } from 'react';
import { LoaderCircle } from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '../../lib/cn';
import { PROJECT_MESSAGES_TAB } from '../../../shared/xml-diagnostics';
import ToolbarBlueLive from './ToolbarBlueLive';
import ToolbarDisplays from './ToolbarDisplays';
import PlaybackControls from './PlaybackControls';
import { requestSharedPlayback, useSharedPlaybackStatus } from '../../hooks/use-shared-playback';
import { useOutputStore } from '../../stores/output-store';
import { useProjectStore } from '../../stores/project-store';
import { useWorkbenchStore } from '../../stores/workbench-store';

export default function MainToolbar(): React.ReactElement {
  const audio = useSharedPlaybackStatus();
  const fence = audio?.fence;
  const attempt = useRef(0);
  const errorToast = useRef<ReturnType<typeof toast.error> | null>(null);
  const dismissAudioError = useCallback(() => {
    const id = errorToast.current;
    errorToast.current = null;
    if (id !== null && toast.getToasts().some((item) => item.id === id)) {
      toast.dismiss(id);
    }
  }, []);
  const preparing = audio?.readiness === 'preparing';
  const on = audio?.readiness === 'ready' || preparing;
  useEffect(
    () => () => {
      attempt.current++;
      dismissAudioError();
    },
    [dismissAudioError, fence?.documentId, fence?.sessionId],
  );

  async function runAudioAction(
    type: 'audio-on' | 'audio-off' | 'use-realtime-profile',
    failureTitle: string,
  ): Promise<void> {
    if (!fence) return;
    const request = ++attempt.current;
    dismissAudioError();
    const stillCurrent = () => {
      const project = useProjectStore.getState();
      return (
        request === attempt.current &&
        project.documentId === fence.documentId &&
        project.sessionId === fence.sessionId
      );
    };
    try {
      await requestSharedPlayback(fence, { type });
    } catch (error) {
      if (!stillCurrent()) return;
      const reason = error instanceof Error ? error.message : String(error);
      useOutputStore
        .getState()
        .appendToTab(PROJECT_MESSAGES_TAB, [failureTitle, reason, ''].join('\n'), 'stderr');
      errorToast.current = toast.error(failureTitle, {
        action: {
          label: 'Show details',
          onClick: () => {
            if (!stillCurrent()) return;
            useOutputStore.getState().selectTab(PROJECT_MESSAGES_TAB);
            useWorkbenchStore.getState().openPanel('OutputTopComponent');
          },
        },
      });
    }
  }

  return (
    <header className="toolbar-shell">
      <PlaybackControls />
      {audio?.available && fence && (
        <div className="flex items-center gap-2 px-2">
          <button
            type="button"
            aria-label="Project Audio"
            aria-pressed={on}
            className={cn(
              'inline-flex items-center gap-1 rounded border px-2 py-1 text-role-callout focus-visible:outline-2 focus-visible:outline-app-focus',
              on
                ? 'border-app-accent bg-app-accent/15 text-app-text-strong hover:bg-app-accent/25'
                : 'border-app-border bg-app-surface hover:bg-app-hover',
            )}
            onClick={() =>
              void runAudioAction(
                on ? 'audio-off' : 'audio-on',
                on ? 'Could not turn off project audio' : 'Could not turn on project audio',
              )
            }
          >
            <LoaderCircle
              size={12}
              aria-hidden="true"
              className={preparing ? 'motion-safe:animate-spin' : 'invisible'}
            />
            Project Audio{' '}
            <span aria-hidden="true" className="w-[4.5rem] text-left text-app-text-muted">
              {preparing ? 'Preparing…' : on ? 'On' : 'Off'}
            </span>
          </button>
          {audio.matchingProfile && (
            <button
              type="button"
              className="rounded border border-app-border bg-app-surface px-2 py-1 text-role-callout hover:bg-app-hover focus-visible:outline-2 focus-visible:outline-app-focus"
              onClick={() =>
                void runAudioAction('use-realtime-profile', 'Could not use the realtime format')
              }
            >
              Use Realtime Format
            </button>
          )}
          <span role="status" className="sr-only">
            {preparing ? 'Preparing project audio' : ''}
          </span>
        </div>
      )}
      <ToolbarDisplays />
      <ToolbarBlueLive />
    </header>
  );
}
