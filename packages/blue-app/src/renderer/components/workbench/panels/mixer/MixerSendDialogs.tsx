import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import type {
  MixerRealtimeSendUpdate,
  MixerSendEntrySnapshot,
} from '../../../../../shared/project-editor';
import type { MixerTargetChoice } from '../../../../../shared/mixer-routing-validation';
import { portalEventIsolationProps } from '../../../../hooks/host-portals';
import { usePortalContainer } from '../../../../hooks/use-host-document';
import { registerHistoryEditorSettlement } from '../../../../lib/history-scope-router';
import { getProjectDocumentId } from '../../../../stores/project-store';
import { AppSelect } from '../../../AppSelect';
import { useDialogFocus } from '../../../dialogs/use-dialog-focus';
import { nextMixerGestureSequence } from './mixer-gesture-sequence';

function MixerSendDialog({
  title,
  onDismiss,
  children,
}: {
  title: string;
  onDismiss: () => void;
  children: ReactNode;
}) {
  const container = usePortalContainer();
  const backdropPress = useRef(false);
  const ref = useDialogFocus(Boolean(container), onDismiss, {
    initialFocusSelector: '[data-initial-focus]',
  });
  if (!container) return null;
  return createPortal(
    <div
      {...portalEventIsolationProps}
      className="fixed inset-0 z-[80] grid place-items-center bg-black/50 p-4"
      onPointerDown={(event) => {
        portalEventIsolationProps.onPointerDown(event);
        backdropPress.current = event.target === event.currentTarget;
      }}
      onClick={(event) => {
        portalEventIsolationProps.onClick(event);
        if (backdropPress.current && event.target === event.currentTarget) onDismiss();
        backdropPress.current = false;
      }}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="w-full max-w-xs rounded border border-app-border bg-app-overlay p-4 text-app-text shadow-2xl"
      >
        <h2 className="mb-3 text-role-title-2 font-bold">{title}</h2>
        {children}
      </div>
    </div>,
    container,
  );
}

export function MixerSendDestinationDialog<T>({
  title,
  prompt,
  choices,
  onSelect,
  onClose,
}: {
  title: string;
  prompt: string;
  choices: readonly { id: string; label: string; target: T; reason?: string }[];
  onSelect: (target: T) => void;
  onClose: () => void;
}) {
  return (
    <MixerSendDialog title={title} onDismiss={onClose}>
      <p className="mb-2 text-role-body text-app-text-muted">{prompt}</p>
      <ul className="max-h-[45vh] overflow-y-auto">
        {choices.map(({ id, label, target, reason }) => (
          <li key={id}>
            <button
              type="button"
              disabled={Boolean(reason)}
              className="w-full rounded px-2 py-1.5 text-left text-role-body enabled:hover:bg-app-hover focus-visible:outline-app-focus disabled:text-app-text-muted"
              onClick={() => onSelect(target)}
            >
              {label}
              {reason && (
                <span className="block text-role-callout text-app-text-soft">{reason}</span>
              )}
            </button>
          </li>
        ))}
      </ul>
      {choices.every(({ reason }) => reason) && (
        <p role="status" className="text-role-body">
          No valid destination is available.
        </p>
      )}
      <div className="mt-3 flex justify-end">
        <button type="button" className="toolbar-text-button" onClick={onClose} data-initial-focus>
          Cancel
        </button>
      </div>
    </MixerSendDialog>
  );
}

type SendPreviewIdentity = Omit<MixerRealtimeSendUpdate, 'phase' | 'amount'>;

interface SendAmountGesture {
  identity?: SendPreviewIdentity;
  amount: number;
  phase: 'previewing' | 'finishing' | 'committing';
}

const keyboardSteps = new Set([
  'ArrowLeft',
  'ArrowRight',
  'ArrowDown',
  'ArrowUp',
  'Home',
  'End',
  'PageDown',
  'PageUp',
]);

export function MixerSendEditorDialog({
  send,
  targets,
  channelId,
  projectSessionId,
  getRevision,
  onRetarget,
  onCommitAmount,
  onClose,
}: {
  send: MixerSendEntrySnapshot;
  targets: readonly MixerTargetChoice[];
  channelId: string;
  projectSessionId: number;
  getRevision: () => number;
  onRetarget: (target: string) => void;
  onCommitAmount: (amount: number, gesture?: SendPreviewIdentity) => Promise<void> | void;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState<number>();
  const gestureRef = useRef<SendAmountGesture | undefined>(undefined);
  const container = usePortalContainer();
  const readAmount = useRef(send.level);

  const pointer = useRef<number | null>(null);
  const cancelledDrag = useRef(false);
  // Commit each completed gesture first. Steps arriving during its receipt
  // start at the acknowledged revision and coalesce to the last value.
  const queued = useRef<{ amount: number; released: boolean } | undefined>(undefined);
  const cancel = useCallback(() => {
    cancelledDrag.current = pointer.current !== null;
    queued.current = undefined;
    const gesture = gestureRef.current;
    gestureRef.current = undefined;
    setDraft(undefined);
    if (gesture?.identity) {
      return window.blueAPI
        .sendMixerRealtimeSendUpdate?.({
          ...gesture.identity,
          phase: 'cancel',
        })
        .catch(() => {});
    }
  }, []);

  useLayoutEffect(() => {
    if (readAmount.current === send.level) return;
    readAmount.current = send.level;
    const gesture = gestureRef.current;
    // The project can broadcast our own patch before its IPC receipt arrives.
    if (gesture && !(gesture.phase === 'committing' && gesture.amount === send.level))
      void cancel();
  }, [send.level, cancel]);

  useEffect(() => {
    const ownerWindow = container?.ownerDocument.defaultView;
    ownerWindow?.addEventListener('blur', cancel);
    const release = container
      ? registerHistoryEditorSettlement(container.ownerDocument, async () => {
          await cancel();
        })
      : undefined;
    return () => {
      ownerWindow?.removeEventListener('blur', cancel);
      release?.();
      cancel();
    };
  }, [cancel, container]);

  const preview = (amount: number) => {
    if (cancelledDrag.current) return;
    let gesture = gestureRef.current;
    if (!gesture) {
      const documentId = getProjectDocumentId();
      const identity =
        documentId && window.blueAPI?.sendMixerRealtimeSendUpdate
          ? {
              documentId,
              sessionId: projectSessionId,
              channelId,
              entryId: send.entryId,
              gestureId: crypto.randomUUID(),
              gestureSequence: nextMixerGestureSequence(),
              baseRevision: getRevision(),
            }
          : undefined;
      gesture = { identity, amount, phase: 'previewing' };
      gestureRef.current = gesture;
    }
    if (gesture.phase !== 'previewing') {
      queued.current = { amount, released: false };
      setDraft(amount);
      return;
    }
    gesture.amount = amount;
    setDraft(amount);
    if (gesture.identity) {
      void window.blueAPI
        .sendMixerRealtimeSendUpdate?.({
          ...gesture.identity,
          phase: 'preview',
          amount,
        })
        .catch(() => {});
    }
  };

  const finish = async (baseline = readAmount.current) => {
    const gesture = gestureRef.current;
    if (!gesture) return;
    if (gesture.phase !== 'previewing') {
      if (queued.current) queued.current.released = true;
      return;
    }
    gesture.phase = 'finishing';
    if (gesture.amount === baseline) {
      cancel();
      return;
    }
    try {
      if (gesture.identity) {
        const result = await window.blueAPI.sendMixerRealtimeSendUpdate?.({
          ...gesture.identity,
          phase: 'finish',
        });
        if (result?.status !== 'applied') {
          if (gestureRef.current === gesture) cancel();
          return;
        }
      }
      if (gestureRef.current !== gesture) return;
      gesture.phase = 'committing';
      await onCommitAmount(gesture.amount, gesture.identity);
      if (gestureRef.current === gesture) {
        gestureRef.current = undefined;
        const next = queued.current;
        queued.current = undefined;
        if (next) {
          preview(next.amount);
          if (next.released) await finish(gesture.amount);
        } else setDraft(undefined);
      }
    } catch {
      if (gestureRef.current === gesture) cancel();
    }
  };

  const displayedAmount = draft ?? send.level;
  const currentTarget = targets.find(({ target }) => target.name === send.sendChannel);
  return (
    <MixerSendDialog
      title="Edit Send"
      onDismiss={() => (gestureRef.current || pointer.current !== null ? cancel() : onClose())}
    >
      <label className="mb-3 flex flex-col gap-1 text-role-body">
        <span>Send Channel</span>
        <AppSelect
          aria-label="Send Channel"
          value={currentTarget?.target.id ?? ''}
          onValueChange={(id) => {
            const choice = targets.find(({ target }) => target.id === id);
            if (choice && !choice.issue) onRetarget(choice.target.name);
          }}
          options={[
            ...(!currentTarget ? [{ value: '', label: send.sendChannel, disabled: true }] : []),
            ...targets.map(({ target, issue }) => ({
              value: target.id,
              label: target.name,
              disabled: Boolean(issue),
              description: issue?.message,
            })),
          ]}
        />
      </label>
      <label className="flex flex-col gap-1 text-role-body">
        <span>Amount</span>
        <span className="flex items-center gap-2">
          <span className="text-role-subheadline text-app-text-muted">0.0</span>
          <input
            type="range"
            data-initial-focus
            onKeyDown={(event) => {
              if (event.key !== 'Escape' || (!gestureRef.current && pointer.current === null))
                return;
              event.preventDefault();
              event.stopPropagation();
              void cancel();
            }}
            min={0}
            max={100}
            value={Math.round(displayedAmount * 100)}
            onChange={(event) => preview(Number(event.currentTarget.value) / 100)}
            onPointerDown={(event) => {
              if (event.button !== 0 || pointer.current !== null) return;
              try {
                event.currentTarget.setPointerCapture(event.pointerId);
              } catch {
                event.preventDefault();
                return;
              }
              pointer.current = event.pointerId;
              cancelledDrag.current = false;
            }}
            onPointerUp={(event) => {
              if (pointer.current !== event.pointerId) return;
              pointer.current = null;
              if (!cancelledDrag.current) void finish();
              cancelledDrag.current = false;
            }}
            onPointerCancel={(event) => {
              if (pointer.current !== event.pointerId) return;
              pointer.current = null;
              cancel();
            }}
            onLostPointerCapture={(event) => {
              if (pointer.current !== event.pointerId) return;
              pointer.current = null;
              cancel();
            }}
            onKeyUp={(event) => {
              if (keyboardSteps.has(event.key)) void finish();
            }}
            onBlur={() => {
              const gesture = gestureRef.current;
              if (!gesture || gesture.phase === 'previewing') cancel();
            }}
            aria-label={`Send amount for ${send.sendChannel}`}
            aria-valuetext={displayedAmount.toFixed(2)}
            className="min-w-0 flex-1 accent-app-focus"
          />
          <span className="text-role-subheadline text-app-text-muted">1.0</span>
        </span>
        <span className="text-center text-role-body">{displayedAmount.toFixed(2)}</span>
      </label>
      <div className="mt-3 flex justify-end">
        <button
          type="button"
          className="toolbar-text-button"
          onClick={() => {
            cancel();
            onClose();
          }}
        >
          Close
        </button>
      </div>
    </MixerSendDialog>
  );
}
