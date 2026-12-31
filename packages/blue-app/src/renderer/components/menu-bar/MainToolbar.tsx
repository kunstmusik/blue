import React, { useCallback, useLayoutEffect, useRef, useState } from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import { Check, LoaderCircle, Power } from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '../../lib/cn';
import {
  isProjectAudioLifetime,
  PROJECT_AUDIO_LIFETIME_LABELS,
  type ProjectAudioLifetime,
} from '../../../shared/program-settings';
import { PROJECT_MESSAGES_TAB } from '../../../shared/xml-diagnostics';
import ToolbarBlueLive from './ToolbarBlueLive';
import ToolbarDisplays from './ToolbarDisplays';
import PlaybackControls from './PlaybackControls';
import { PopoutContextMenuPortal, portalEventIsolationProps } from '../../hooks/host-portals';
import { requestSharedPlayback, useSharedPlaybackStatus } from '../../hooks/use-shared-playback';
import { useOutputStore } from '../../stores/output-store';
import { getProjectDocumentRevision, useProjectStore } from '../../stores/project-store';
import { useWorkbenchStore } from '../../stores/workbench-store';

type AudioAction =
  | { type: 'audio-on' | 'audio-off' }
  | { type: 'set-lifetime'; lifetime: ProjectAudioLifetime };

export default function MainToolbar(): React.ReactElement {
  const audio = useSharedPlaybackStatus();
  const fence = audio?.fence;
  const attempt = useRef(0);
  const inFlight = useRef<AudioAction['type'] | null>(null);
  const [pendingAction, setPendingAction] = useState<AudioAction['type'] | null>(null);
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
  useLayoutEffect(() => {
    setPendingAction(null);
    return () => {
      attempt.current++;
      inFlight.current = null;
      dismissAudioError();
    };
  }, [dismissAudioError, fence?.documentId, fence?.sessionId]);
  const audioStatusText = preparing
    ? 'Preparing project audio'
    : audio?.readiness === 'failed'
      ? 'Project Audio failed. Press Power to retry.'
      : audio?.readiness === 'ready'
        ? audio.liveOnly
          ? 'Project Audio ready for Live only. Turn it off before playing Score.'
          : audio.powerHeld
            ? 'Project Audio ready. Power held.'
            : 'Project Audio ready in automatic mode.'
        : 'Project Audio off';
  const audioAction = on ? 'audio-off' : 'audio-on';
  const audioDisabled = pendingAction !== null && (!on || pendingAction === 'audio-off');

  async function runAudioAction(action: AudioAction, failureTitle: string): Promise<void> {
    const { type } = action;
    if (!fence || (inFlight.current && (type !== 'audio-off' || inFlight.current === 'audio-off')))
      return;
    const request = ++attempt.current;
    inFlight.current = type;
    setPendingAction(type);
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
      if (type === 'audio-on') await useProjectStore.getState().flushPendingPatches();
      if (!stillCurrent()) return;
      const currentFence =
        type === 'audio-on' ? { ...fence, documentRevision: getProjectDocumentRevision() } : fence;
      await requestSharedPlayback(currentFence, action);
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
    } finally {
      if (request === attempt.current) {
        inFlight.current = null;
        setPendingAction(null);
      }
    }
  }

  return (
    <header className="toolbar-shell grid items-center gap-2.5 min-[700px]:grid-cols-[3fr_2fr] min-[1190px]:grid-cols-[minmax(max-content,1fr)_auto_minmax(max-content,1fr)]">
      <div className="col-start-1 row-start-2 min-w-0 min-[1190px]:row-start-1">
        <PlaybackControls>
          <span className="inline-grid size-9 shrink-0">
            {audio?.available && fence && (
              <ContextMenu.Root key={`${fence.documentId}:${fence.sessionId}`}>
                <ContextMenu.Trigger asChild>
                  <button
                    type="button"
                    aria-label="Project Audio"
                    aria-pressed={on}
                    aria-disabled={audioDisabled || undefined}
                    title={`${audioStatusText} · Right-click for audio mode`}
                    className={cn(
                      'toolbar-icon-button focus-visible:outline-2 focus-visible:outline-app-focus aria-disabled:cursor-not-allowed aria-disabled:opacity-60',
                      on && 'is-active',
                      audio.readiness === 'failed' && 'text-app-danger',
                    )}
                    onContextMenu={(event) => {
                      if (event.button !== 2 && !event.ctrlKey) event.preventDefault();
                    }}
                    onKeyDown={(event) => {
                      // The focused button owns Space when the transport shortcut is active.
                      if (event.code === 'Space') event.stopPropagation();
                      if (
                        (event.key === 'Enter' && event.repeat) ||
                        event.key === 'ContextMenu' ||
                        (event.shiftKey && event.key === 'F10')
                      ) {
                        event.preventDefault();
                      }
                    }}
                    onClick={(event) => {
                      // Preparing can arrive between the two clicks and turn the second into Cancel.
                      if (event.detail > 1) return;
                      void runAudioAction(
                        { type: audioAction },
                        on ? 'Could not turn off project audio' : 'Could not turn on project audio',
                      );
                    }}
                  >
                    {preparing ? (
                      <LoaderCircle
                        size={16}
                        className="motion-safe:animate-spin"
                        aria-hidden="true"
                      />
                    ) : (
                      <Power size={16} aria-hidden="true" />
                    )}
                  </button>
                </ContextMenu.Trigger>
                <PopoutContextMenuPortal>
                  <ContextMenu.Content
                    {...portalEventIsolationProps}
                    aria-label="Project Audio mode"
                    className="toolbar-context-menu"
                  >
                    <ContextMenu.RadioGroup
                      value={audio.desired}
                      onValueChange={(lifetime) => {
                        if (isProjectAudioLifetime(lifetime) && lifetime !== audio.desired) {
                          void runAudioAction(
                            { type: 'set-lifetime', lifetime },
                            'Could not save project audio mode',
                          );
                        }
                      }}
                    >
                      {Object.entries(PROJECT_AUDIO_LIFETIME_LABELS).map(([value, label]) => (
                        <ContextMenu.RadioItem
                          key={value}
                          value={value}
                          disabled={pendingAction !== null}
                          className="toolbar-context-menu__item"
                        >
                          {label}
                          <ContextMenu.ItemIndicator className="toolbar-context-menu__item-indicator">
                            <Check size={12} aria-hidden="true" />
                          </ContextMenu.ItemIndicator>
                        </ContextMenu.RadioItem>
                      ))}
                    </ContextMenu.RadioGroup>
                    {audio.desired !== audio.effective && (
                      <ContextMenu.Label className="border-t border-app-border-subtle px-3 py-1.5 text-role-callout text-app-text-muted">
                        Applies after Stop
                      </ContextMenu.Label>
                    )}
                  </ContextMenu.Content>
                </PopoutContextMenuPortal>
              </ContextMenu.Root>
            )}
          </span>
          {audio?.available && fence && (
            <span role="status" className="sr-only">
              {audioStatusText}
            </span>
          )}
        </PlaybackControls>
      </div>
      <div className="col-span-full row-start-1 min-w-0 min-[1190px]:col-span-1 min-[1190px]:col-start-2">
        <ToolbarDisplays />
      </div>
      <div className="row-start-3 min-w-0 justify-self-end min-[700px]:col-start-2 min-[700px]:row-start-2 min-[1190px]:col-start-3 min-[1190px]:row-start-1">
        <ToolbarBlueLive sessionId={audio?.inputReady && fence ? Number(fence.generation) : null} />
      </div>
    </header>
  );
}
