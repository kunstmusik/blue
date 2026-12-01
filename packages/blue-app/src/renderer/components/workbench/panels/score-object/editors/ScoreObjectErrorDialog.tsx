import React, { useId } from 'react';
import { createPortal } from 'react-dom';
import { ConfirmationDialog } from '../../../../dialogs/ConfirmationDialog';
import { portalEventIsolationProps } from '../../../../../hooks/host-portals';
import { useHostDocument } from '../../../../../hooks/use-host-document';

export default function ScoreObjectErrorDialog({
  error,
  title = 'Score generation failed',
  onClose,
}: {
  error: string | null;
  title?: string;
  onClose: () => void;
}): React.ReactPortal | null {
  const hostDocument = useHostDocument();
  const messageId = useId();
  if (!error || !hostDocument) return null;

  return createPortal(
    <div {...portalEventIsolationProps}>
      <ConfirmationDialog
        open
        role="alertdialog"
        title={title}
        actions={[{ id: 'close', label: 'Close', intent: 'cancel' }]}
        cancelActionId="close"
        initialFocusActionId="close"
        onDecision={onClose}
        surfaceAttributes={{ 'aria-describedby': messageId }}
        className="max-w-2xl"
      >
        <pre
          id={messageId}
          className="max-h-[45vh] overflow-auto whitespace-pre-wrap wrap-anywhere rounded bg-app-surface p-3 text-role-body"
          tabIndex={0}
        >
          {error}
        </pre>
      </ConfirmationDialog>
    </div>,
    hostDocument.body,
  );
}
