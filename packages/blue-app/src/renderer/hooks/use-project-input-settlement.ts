import { useLayoutEffect, useRef, type RefObject } from 'react';
import { registerHistoryEditorSettlement } from '../lib/history-scope-router';

/** Shares the focused input's commit path with native project history commands. */
export function useProjectInputSettlement(
  ref: RefObject<HTMLInputElement | null>,
  commit: () => void,
  enabled = true,
): void {
  const commitRef = useRef(commit);
  useLayoutEffect(() => {
    commitRef.current = commit;
  }, [commit]);

  useLayoutEffect(() => {
    const input = ref.current;
    if (!enabled || !input) return;
    return registerHistoryEditorSettlement(input.ownerDocument, () => {
      // Dockview can adopt the mounted input into a different document.
      if (input.ownerDocument.activeElement === input) commitRef.current();
    });
  }, [enabled, ref]);
}
