import { createContext } from 'react';
import { reportProjectPatchError } from '../../../../../stores/project-store';
import { settleHistoryEditors } from '../../../../../lib/history-scope-router';
import type { BsbInterfacePatch } from '../../../../../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../../../../../shared/project-history';

export type BsbInterfacePatchHandler = (
  patch: BsbInterfacePatch,
  metadata?: ProjectDocumentCommitMetadata,
) => void;

/** Finish active input synchronously. Commands can still await the same submission. */
export function settleBeforeBsbEdit(hostDocument?: Document): void {
  void settleHistoryEditors(hostDocument).catch(reportProjectPatchError);
}

/** Synchronous begin/end submissions become one explicitly bounded queue batch. */
export function dispatchBsbAction(
  dispatch: BsbInterfacePatchHandler,
  patches: readonly BsbInterfacePatch[],
  label: string,
): void {
  settleBeforeBsbEdit();
  const gestureId = crypto.randomUUID();
  patches.forEach((patch, index) => {
    dispatch(patch, {
      label,
      gestureId,
      phase:
        patches.length === 1
          ? 'single'
          : index === 0
            ? 'begin'
            : index === patches.length - 1
              ? 'end'
              : 'update',
    });
  });
}

/** The editor owns the instrument; wrappers capture authority for their selected widgets. */
export const BsbGestureAuthorityContext = createContext<
  ((widgetIds: readonly string[]) => () => boolean) | null
>(null);

export interface BsbPerformanceDrag {
  widgetId: string;
  hostDocument: Document;
  isCurrent: () => boolean;
  stop: () => void;
}

/** Start one live history group for a value drag and return its terminal callback. */
export const BsbPerformanceDragContext = createContext<
  ((drag: BsbPerformanceDrag) => () => void) | null
>(null);
