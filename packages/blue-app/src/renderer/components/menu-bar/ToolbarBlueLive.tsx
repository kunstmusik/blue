import React from 'react';
import { useBlueLiveStore } from '../../stores/blue-live-store';

export default function ToolbarBlueLive(): React.ReactElement {
  const running = useBlueLiveStore((state) => state.running);

  return (
    <div className="toolbar-group flex-wrap justify-end" aria-label="Blue Live controls">
      <button
        type="button"
        className="toolbar-text-button"
        title="Send All Notes Off"
        disabled={!running}
        onClick={() =>
          void window.blueAPI?.sendBlueLiveAllNotesOff(useBlueLiveStore.getState().sessionId)
        }
      >
        All Notes Off
      </button>
    </div>
  );
}
