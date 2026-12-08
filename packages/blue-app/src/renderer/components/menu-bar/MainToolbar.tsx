import React, { useState } from 'react';
import ToolbarBlueLive from './ToolbarBlueLive';
import ToolbarDisplays from './ToolbarDisplays';
import PlaybackControls from './PlaybackControls';
import { requestSharedPlayback, useSharedPlaybackStatus } from '../../hooks/use-shared-playback';

export default function MainToolbar(): React.ReactElement {
  const audio = useSharedPlaybackStatus();
  const [failure, setFailure] = useState('');
  const on = audio?.readiness === 'ready' || audio?.readiness === 'preparing';
  return (
    <header className="toolbar-shell">
      <PlaybackControls />
      {audio?.available && audio.fence && (
        <div className="flex items-center gap-2 px-2">
          <button
            type="button"
            className="rounded border border-app-border bg-app-surface px-2 py-1 text-role-callout hover:bg-app-hover focus-visible:outline-2 focus-visible:outline-app-focus"
            onClick={() => {
              setFailure('');
              void requestSharedPlayback(audio.fence!, {
                type: on ? 'audio-off' : 'audio-on',
              }).catch((error: unknown) =>
                setFailure(error instanceof Error ? error.message : String(error)),
              );
            }}
          >
            {on ? 'Audio Off' : 'Audio On'}
          </button>
          {audio.matchingProfile && (
            <button
              type="button"
              className="rounded border border-app-border bg-app-surface px-2 py-1 text-role-callout hover:bg-app-hover focus-visible:outline-2 focus-visible:outline-app-focus"
              onClick={() => {
                setFailure('');
                void requestSharedPlayback(audio.fence!, { type: 'use-realtime-profile' }).catch(
                  (error: unknown) =>
                    setFailure(error instanceof Error ? error.message : String(error)),
                );
              }}
            >
              Use Realtime Format
            </button>
          )}
          <span role="status" className="text-role-callout text-app-text-muted">
            {failure ||
              (audio.readiness === 'ready'
                ? audio.transport === 'stopped'
                  ? 'Audio ready'
                  : ''
                : audio.readiness === 'preparing'
                  ? 'Preparing audio…'
                  : audio.reason)}
          </span>
        </div>
      )}
      <ToolbarDisplays />
      <ToolbarBlueLive />
    </header>
  );
}
