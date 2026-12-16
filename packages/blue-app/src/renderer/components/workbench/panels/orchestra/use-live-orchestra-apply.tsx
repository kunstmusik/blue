import { useCallback, useId, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';
import * as Tooltip from '@radix-ui/react-tooltip';
import { completionStatus } from '@codemirror/autocomplete';
import { EditorView } from '@codemirror/view';
import { cn } from '../../../../lib/cn';
import { RotateCw } from 'lucide-react';
import { toast, Toaster } from 'sonner';
import {
  sameLiveOrchestraOwner,
  type LiveOrchestraOwnerStatus,
} from '../../../../../shared/live-orchestra';
import { PROJECT_MESSAGES_TAB } from '../../../../../shared/xml-diagnostics';
import { PopoutTooltipPortal } from '../../../../hooks/host-portals';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { settleHistoryEditors } from '../../../../lib/history-scope-router';
import { rendererToastIcons, rendererToastOptions } from '../../../../lib/toast-styles';
import { useOutputStore } from '../../../../stores/output-store';
import { useWorkbenchStore } from '../../../../stores/workbench-store';
import { containsNode } from '../../../../utils/cross-realm-dom';
import type { SelectedCodeEditorInput } from '../editors/editor-adapter-types';
import type { LiveOrchestraEditorTarget } from './types';

async function digestBody(text: string): Promise<string> {
  const bytes = new TextEncoder().encode(text.replace(/\r\n?/g, '\n'));
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  return Array.from(digest, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

function canApply(status: LiveOrchestraOwnerStatus | undefined): boolean {
  return status?.state === 'current' || status?.state === 'edited' || status?.state === 'failed';
}

function conciseReason(message: string | undefined): string | undefined {
  const firstLine = message
    ?.trim()
    .split(/\r?\n/, 1)[0]
    ?.replace(/\s+Reopen audio\b.*$/i, '');
  if (!firstLine || firstLine.length > 160 || /\breopen(?:ing)?\b/i.test(firstLine)) return;
  return firstLine;
}

function unavailableReason(
  status: LiveOrchestraOwnerStatus | undefined,
  editorReady: boolean,
  applying: boolean,
): string | undefined {
  if (status?.state === 'preparing') return 'Preparing the instrument for audio…';
  if (applying) return 'Applying…';
  if (!status) return 'Project audio status is unavailable.';
  if (status.state === 'audio-off') return 'Project audio is off.';
  if (status.state === 'inactive') return 'This instrument is inactive.';
  if (!canApply(status))
    return conciseReason(status.reason?.message) ?? 'Live editing is unavailable.';
  if (!editorReady) return 'Loading the instrument editor…';
}

type Observation = LiveOrchestraEditorTarget['observation'];

interface ApplyRequest {
  scope: symbol;
  sequence: string;
  authoredVersion: string;
  correlation: string;
}

export function useLiveOrchestraApply(liveOrchestra: LiveOrchestraEditorTarget | undefined) {
  const hostDocument = useHostDocument();
  const hostWindow = hostDocument?.defaultView;
  const api = hostWindow?.blueAPI;
  const isMac = /Mac|iPhone|iPad|iPod/.test(hostWindow?.navigator.platform ?? '');
  const toastId = useId();
  const popout = hostDocument && hostDocument !== globalThis.document ? hostDocument.body : null;
  const toasterId = popout ? toastId : undefined;
  const bodyInput = useRef<SelectedCodeEditorInput>(null);
  const [editorReady, setEditorReady] = useState(false);
  const onBodyInput = useCallback((input: SelectedCodeEditorInput | null) => {
    bodyInput.current = input;
    setEditorReady(input !== null);
  }, []);
  const [applyingScope, setApplyingScope] = useState<symbol | null>(null);
  const scopeRef = useRef<symbol | null>(null);
  const applyingRef = useRef<symbol | null>(null);
  const submittedRef = useRef<ApplyRequest | null>(null);
  const latestObservation = useRef<Observation>(undefined);
  const lastDiagnostic = useRef('');
  const documentId = liveOrchestra?.documentId;
  const observation = liveOrchestra?.observation;
  const status = observation?.status;
  const identity =
    documentId && observation
      ? JSON.stringify([documentId, observation.generation, status?.owner])
      : null;

  // These are panel-local gestures. Only a change of owner, generation or
  // hosting window revokes them. Switching tabs keeps the body editor alive.
  useLayoutEffect(() => {
    if (!identity) return;
    scopeRef.current = Symbol();
    const revoke = () => {
      scopeRef.current = null;
      submittedRef.current = null;
      lastDiagnostic.current = '';
      toast.dismiss(toastId);
    };
    hostWindow?.addEventListener('pagehide', revoke);
    return () => {
      hostWindow?.removeEventListener('pagehide', revoke);
      revoke();
    };
  }, [identity, hostWindow, toastId]);

  const showDiagnostic = liveOrchestra?.showDiagnostic;
  const reportError = useCallback(
    (active: LiveOrchestraOwnerStatus, message: string, code?: string) => {
      const output = useOutputStore.getState();
      const diagnostic = `Instrument ${active.publicId} · ${active.authored.label}\n${message}\n`;
      if (diagnostic !== lastDiagnostic.current) {
        if (!showDiagnostic) output.appendToTab(PROJECT_MESSAGES_TAB, diagnostic, 'stderr');
        lastDiagnostic.current = diagnostic;
      }
      const compileFailed = code === 'compile-failure';
      toast.error(`Could not apply instrument ${active.publicId}`, {
        id: toastId,
        toasterId,
        description: compileFailed
          ? 'Csound could not compile this instrument.'
          : (conciseReason(message) ?? 'This instrument could not be updated during playback.'),
        action: {
          label: 'Show Output',
          onClick: () => {
            if (showDiagnostic) return showDiagnostic(diagnostic, compileFailed);
            const currentOutput = useOutputStore.getState();
            currentOutput.selectTab(
              compileFailed && currentOutput.tabs.Csound ? 'Csound' : PROJECT_MESSAGES_TAB,
            );
            useWorkbenchStore.getState().openPanel('OutputTopComponent');
          },
        },
      });
    },
    [toastId, toasterId, showDiagnostic],
  );

  const observeCompletion = useCallback(
    (incoming: Observation) => {
      const submitted = submittedRef.current;
      if (
        !submitted ||
        scopeRef.current !== submitted.scope ||
        !incoming ||
        BigInt(incoming.sequence) <= BigInt(submitted.sequence)
      )
        return;
      const { status: next } = incoming;
      if (
        next.authored.version !== submitted.authoredVersion ||
        (next.pendingCorrelation && next.pendingCorrelation !== submitted.correlation)
      ) {
        submittedRef.current = null;
        return;
      }
      if (next.pendingCorrelation) return;
      if (next.state === 'failed' || next.state === 'reopen-audio') {
        submittedRef.current = null;
        if (next.reason) reportError(next, next.reason.message, next.reason.code);
      } else if (next.state === 'inactive' || next.state === 'audio-off') {
        submittedRef.current = null;
      }
      // An accepted definition can fail when its first note initializes.
      // Keep observing this version until the editor or Apply intent changes.
    },
    [reportError],
  );

  useLayoutEffect(() => {
    latestObservation.current = observation;
    observeCompletion(observation);
  }, [observation, observeCompletion]);

  const busy = applyingScope !== null && applyingScope === scopeRef.current;
  const unavailable = unavailableReason(api && documentId ? status : undefined, editorReady, busy);
  const available = unavailable === undefined && canApply(status);

  const apply = async () => {
    const scope = scopeRef.current;
    const editor = bodyInput.current;
    if (
      !available ||
      !scope ||
      !api ||
      !editor ||
      !liveOrchestra ||
      !documentId ||
      !observation ||
      applyingRef.current === scope
    )
      return;
    applyingRef.current = scope;
    submittedRef.current = null;
    setApplyingScope(scope);
    toast.dismiss(toastId);
    const current = () =>
      scopeRef.current === scope && bodyInput.current === editor && !hostWindow?.closed;
    let owner = observation.status;
    try {
      await settleHistoryEditors(hostDocument ?? undefined);
      if (!current()) return;
      const text = editor.readText();
      if (text === null) return;
      await liveOrchestra.flushPatches();
      if (!current()) return;

      const [snapshot, digest] = await Promise.all([
        api.getLiveOrchestraStatus(),
        digestBody(text),
      ]);
      if (!current()) return;
      if (editor.readText() !== text) {
        reportError(owner, 'The instrument changed before its edits finished saving. Apply again.');
        return;
      }
      if (snapshot?.documentId !== documentId || snapshot.generation !== observation.generation)
        return;
      const canonical = snapshot.owners.find((row) =>
        sameLiveOrchestraOwner(row.owner, owner.owner),
      );
      if (!canonical) return;
      if (canonical.authoredDigest !== undefined && canonical.authoredDigest !== digest) {
        reportError(
          canonical,
          'The instrument changed in another editor. Check the current code and apply again.',
        );
        return;
      }
      if (!canApply(canonical)) {
        reportError(
          canonical,
          canonical.reason?.message ?? 'Project audio is unavailable for this instrument.',
        );
        return;
      }
      owner = canonical;
      const correlation = crypto.randomUUID();
      const result = await api.applyLiveOrchestra({
        documentId: snapshot.documentId,
        generation: snapshot.generation,
        owner: owner.owner,
        expectedVersion: owner.authored.version,
        correlation,
      });
      if (!current()) return;
      if (result.status === 'refused') {
        reportError(owner, result.reason.message, result.reason.code);
      } else if (result.status === 'accepted') {
        submittedRef.current = {
          scope,
          sequence: snapshot.sequence,
          authoredVersion: owner.authored.version,
          correlation,
        };
        observeCompletion(latestObservation.current);
      }
    } catch (error) {
      if (current())
        reportError(owner, error instanceof Error ? error.message : 'Apply to Audio failed.');
    } finally {
      if (applyingRef.current === scope) {
        applyingRef.current = null;
        setApplyingScope(null);
      }
    }
  };

  const handleShortcut = (event: KeyboardEvent) => {
    if (
      !liveOrchestra ||
      event.defaultPrevented ||
      !containsNode(event.currentTarget, event.target) ||
      event.key !== 'Enter' ||
      !event.shiftKey ||
      event.altKey ||
      event.nativeEvent.isComposing ||
      (isMac ? !event.metaKey || event.ctrlKey : !event.ctrlKey || event.metaKey)
    )
      return;
    const view = EditorView.findFromDOM(event.target as HTMLElement);
    if (view && (view.composing || completionStatus(view.state) === 'active')) return;
    event.preventDefault();
    event.stopPropagation();
    if (!event.repeat) void apply();
  };

  const versionInfo =
    status && status.state !== 'audio-off'
      ? [
          status.state === 'reopen-audio'
            ? 'Fixed'
            : status.state.charAt(0).toUpperCase() + status.state.slice(1),
          'Project ' + status.authored.label,
          status.accepted && 'New notes ' + status.accepted.label,
        ]
          .filter(Boolean)
          .join(' · ')
      : undefined;

  const control = liveOrchestra ? (
    <>
      <Tooltip.Provider>
        <Tooltip.Root>
          <Tooltip.Trigger asChild>
            <button
              type="button"
              aria-label="Apply to Audio"
              aria-description={[versionInfo, unavailable].filter(Boolean).join('. ') || undefined}
              aria-keyshortcuts={isMac ? 'Meta+Shift+Enter' : 'Control+Shift+Enter'}
              aria-disabled={!available}
              aria-busy={busy || status?.state === 'preparing'}
              className={cn(
                'ml-auto flex size-7 shrink-0 items-center justify-center rounded text-blue-muted hover:bg-app-hover hover:text-app-text-strong focus-visible:outline-2 focus-visible:outline-app-focus aria-disabled:opacity-50 aria-disabled:hover:bg-transparent aria-disabled:hover:text-blue-muted',
                status?.state === 'failed' && 'text-app-danger',
                status?.state === 'edited' && 'text-app-accent',
              )}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && event.repeat) event.preventDefault();
              }}
              onClick={() => void apply()}
            >
              <RotateCw
                aria-hidden="true"
                className={cn(
                  'size-4',
                  (busy || status?.state === 'preparing') && 'motion-safe:animate-spin',
                )}
              />
            </button>
          </Tooltip.Trigger>
          <PopoutTooltipPortal>
            <Tooltip.Content
              side="bottom"
              align="end"
              sideOffset={5}
              className="z-50 max-w-72 rounded border border-app-border bg-app-surface px-2 py-1 text-role-callout text-app-text shadow-md"
            >
              <div className="flex items-center gap-2">
                Apply to Audio
                <kbd className="text-app-text-muted">{isMac ? 'Cmd' : 'Ctrl'}+Shift+Enter</kbd>
              </div>
              {versionInfo && <div className="mt-1 text-app-text-muted">{versionInfo}</div>}
              {unavailable && <div className="mt-1 text-app-text-muted">{unavailable}</div>}
            </Tooltip.Content>
          </PopoutTooltipPortal>
        </Tooltip.Root>
      </Tooltip.Provider>
      {popout &&
        createPortal(
          <Toaster
            id={toasterId}
            position="bottom-right"
            theme="dark"
            toastOptions={rendererToastOptions}
            icons={rendererToastIcons}
            closeButton
          />,
          popout,
        )}
    </>
  ) : null;

  return { control, handleShortcut, onBodyInput };
}
