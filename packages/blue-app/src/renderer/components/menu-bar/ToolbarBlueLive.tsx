import React from 'react';

export default function ToolbarBlueLive({
  sessionId,
}: {
  sessionId: number | null;
}): React.ReactElement {
  return (
    <div className="toolbar-group flex-wrap justify-end" aria-label="Blue Live controls">
      <button
        type="button"
        className="toolbar-text-button"
        title="Send All Notes Off"
        disabled={sessionId === null}
        onClick={() => {
          if (sessionId !== null) void window.blueAPI?.sendBlueLiveAllNotesOff(sessionId);
        }}
      >
        All Notes Off
      </button>
    </div>
  );
}
