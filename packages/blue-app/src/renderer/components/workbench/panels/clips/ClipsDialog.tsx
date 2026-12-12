import { useId, useLayoutEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { portalEventIsolationProps } from '../../../../hooks/host-portals';
import { cn } from '../../../../lib/cn';

export const clipButton =
  'rounded border border-app-border px-3 py-1.5 text-role-body hover:bg-app-hover disabled:opacity-50 focus-visible:outline-app-focus';
export const clipField =
  'w-full rounded border border-app-border bg-app-surface px-2 py-1.5 text-app-text';

interface Props {
  title: string;
  onClose: () => void;
  children: ReactNode;
  action: string;
  onAccept: () => void;
  disabled?: boolean;
  actionDescriptionId?: string;
  destructive?: boolean;
  error?: string;
  returnFocus?: HTMLElement | null;
  getFallbackFocus?: () => HTMLElement | null;
}

export function ClipsDialog({
  title,
  onClose,
  children,
  action,
  onAccept,
  disabled,
  actionDescriptionId,
  destructive,
  error,
  returnFocus,
  getFallbackFocus,
}: Props) {
  const host = useHostDocument();
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const focusOptions = useRef({ returnFocus, destructive, getFallbackFocus });
  focusOptions.current = { returnFocus, destructive, getFallbackFocus };
  useLayoutEffect(() => {
    const dialog = ref.current;
    if (!dialog || !host) return;
    const opener = focusOptions.current.returnFocus ?? (host.activeElement as HTMLElement | null);
    dialog.showModal();
    if (focusOptions.current.destructive)
      dialog.querySelector<HTMLButtonElement>('[data-cancel]')?.focus();
    return () => {
      const ownsFocus = dialog.contains(host.activeElement) || host.activeElement === host.body;
      dialog.close();
      if (!ownsFocus) return;
      const getFallbackFocus = focusOptions.current.getFallbackFocus;
      const restoreFocus = () => {
        const target =
          opener?.isConnected && opener.ownerDocument === host ? opener : getFallbackFocus?.();
        if (target?.isConnected && target.ownerDocument === host) target.focus();
      };
      if (!getFallbackFocus) {
        restoreFocus();
        return;
      }
      // A source canvas can disappear in this commit. Resolve its fallback
      // after refs settle, while the dialog still owns focus recovery.
      const focusAfterClose = host.activeElement;
      queueMicrotask(() => {
        if (host.activeElement === focusAfterClose || host.activeElement === host.body) {
          restoreFocus();
        }
      });
    };
  }, [host]);
  return host
    ? createPortal(
        <dialog
          {...portalEventIsolationProps}
          ref={ref}
          aria-labelledby={titleId}
          onCancel={(e) => {
            e.preventDefault();
            onClose();
          }}
          className="fixed inset-0 m-auto w-[min(28rem,90vw)] max-h-[90vh] overflow-auto overscroll-contain rounded border border-app-border bg-app-overlay p-4 text-app-text shadow-2xl backdrop:bg-black/50"
        >
          <h2 id={titleId} className="mb-3 text-role-title-2 font-bold">
            {title}
          </h2>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (!disabled) onAccept();
            }}
          >
            <div className="space-y-3 text-role-body">{children}</div>
            {error && (
              <p role="alert" className="mt-2 text-role-body text-app-danger">
                {error}
              </p>
            )}
            <div className="mt-4 flex justify-end gap-2">
              <button className={clipButton} type="button" data-cancel onClick={onClose}>
                Cancel
              </button>
              <button
                className={cn(
                  clipButton,
                  destructive
                    ? 'bg-app-danger text-app-danger-foreground hover:bg-app-danger/90'
                    : 'bg-app-accent text-app-accent-foreground hover:bg-app-accent-hover',
                )}
                type="submit"
                disabled={disabled}
                aria-describedby={actionDescriptionId}
              >
                {action}
              </button>
            </div>
          </form>
        </dialog>,
        host.body,
      )
    : null;
}
