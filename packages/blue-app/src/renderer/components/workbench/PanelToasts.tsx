import {
  createContext,
  useCallback,
  useContext,
  useId,
  useLayoutEffect,
  useRef,
  type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import { toast, Toaster } from 'sonner';
import { useHostDocument } from '../../hooks/use-host-document';
import { rendererToastIcons, rendererToastOptions } from '../../lib/toast-styles';

const noGlobalHotkey: string[] = [];

const PanelErrorToast = createContext<(message: string) => void>((message) => {
  toast.error(message);
});

export function usePanelErrorToast() {
  return useContext(PanelErrorToast);
}

/** Gives detached panels a toaster in their host window and retires it when they move or close. */
export function PanelToasts({ children }: { readonly children: ReactNode }) {
  const host = useHostDocument();
  const toasterId = useId();
  const detached = host && host !== globalThis.document ? host : null;
  const report = useRef<((message: string) => void) | null>(null);

  useLayoutEffect(() => {
    if (!host) return;
    const owned = new Set<string | number>();
    const dismiss = () => {
      report.current = null;
      for (const id of owned) toast.dismiss(id);
      owned.clear();
    };
    report.current = detached
      ? (message) => {
          const forget = ({ id }: { id: string | number }) => {
            owned.delete(id);
          };
          owned.add(toast.error(message, { toasterId, onDismiss: forget, onAutoClose: forget }));
        }
      : (message) => {
          toast.error(message);
        };
    detached?.defaultView?.addEventListener('pagehide', dismiss);
    return () => {
      detached?.defaultView?.removeEventListener('pagehide', dismiss);
      dismiss();
    };
  }, [host, detached, toasterId]);

  // An async command may finish after Dockview adopts the panel into another
  // document. Deliver to the current host and ignore completions after close.
  const reportError = useCallback((message: string) => report.current?.(message), []);

  return (
    <PanelErrorToast.Provider value={reportError}>
      {children}
      {detached &&
        createPortal(
          <Toaster
            id={toasterId}
            position="bottom-right"
            theme="dark"
            hotkey={noGlobalHotkey}
            closeButton
            toastOptions={rendererToastOptions}
            icons={rendererToastIcons}
          />,
          detached.body,
        )}
    </PanelErrorToast.Provider>
  );
}
