import {
  Fragment,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type DragEvent,
} from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import { Clock, Play, Square } from 'lucide-react';
import type {
  ClipInstanceFeedbackStatus,
  ClipPlaybackTimingMode,
  ClipPlaybackTimingStatus,
} from '../../../../../shared/clip-playback';
import type { ClipCellSnapshot } from '../../../../../shared/project-editor';
import {
  navigatePopoutMenu,
  PopoutContextMenuPortal,
  portalEventIsolationProps,
} from '../../../../hooks/host-portals';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { cn } from '../../../../lib/cn';
import { registerHistoryEditorSettlement } from '../../../../lib/history-scope-router';
import { containsNode } from '../../../../utils/cross-realm-dom';
import { captureClipsContext, clipCellName, type ClipsContext } from './clip-commands';
import { ClipsMenuItem } from './ClipsMenuItem';
import { useClipInstancePhase } from './use-clip-playback';

export type ClipGridAction = {
  label: string;
  run: (context: ClipsContext) => void;
  shortcut?: 'x' | 'c' | 'v';
  disabledReason?: string;
  onDisabled?: (reason: string) => void;
};

// Mouse clicks in the body wait through the double-click window. A press that
// the host identifies as the second click cancels the timer before mouseup.
const doubleClickWindowMs = 1000;

export default function ClipBin({
  label,
  address,
  cell,
  playing,
  queued,
  pendingStop,
  activeInstance,
  timing,
  timingMode,
  selected,
  actions,
  onFocus,
  onSelect,
  onEdit,
  onToggleStop,
  onTransport,
  onDragStart,
  onDragEnd,
  navigate,
}: {
  label: string;
  address: string;
  cell?: ClipCellSnapshot;
  playing: boolean;
  queued: boolean;
  pendingStop?: { quantizationLabel: string };
  activeInstance?: ClipInstanceFeedbackStatus | null;
  timing?: ClipPlaybackTimingStatus;
  timingMode?: ClipPlaybackTimingMode;
  selected: boolean;
  actions: ClipGridAction[];
  onFocus: () => void;
  onSelect: () => void;
  onEdit: (context: ClipsContext) => void;
  onToggleStop: (context: ClipsContext) => Promise<void>;
  onTransport: () => void;
  onDragStart?: (event: DragEvent<HTMLButtonElement>) => void;
  onDragEnd?: (event: DragEvent<HTMLButtonElement>) => void;
  navigate: (event: KeyboardEvent<HTMLButtonElement>) => void;
}) {
  const hostDocument = useHostDocument();
  const projectedPhaseFrames = useClipInstancePhase(
    playing ? activeInstance : null,
    timing,
    timingMode,
    hostDocument,
    true,
  );
  const staleTiming = playing && timingMode === 'stale';
  const progressRatio =
    playing &&
    activeInstance?.cycleFrames &&
    projectedPhaseFrames !== null &&
    timingMode !== 'v5-fallback' &&
    timingMode !== 'unavailable'
      ? Math.max(0, Math.min(1, projectedPhaseFrames / activeInstance.cycleFrames))
      : null;
  const body = useRef<HTMLButtonElement>(null);
  const bin = useRef<HTMLDivElement>(null);
  const pending = useRef<{ cancel: () => void; settle: () => Promise<void> } | null>(null);
  const [previewStop, setPreviewStop] = useState<boolean | null>(null);
  const secondPress = useRef(false);
  const suppressDragClick = useRef(false);
  const [menuContext, setMenuContext] = useState<ClipsContext | null>(null);
  const kind = cell?.kind ?? 'keep';
  const markedStop = previewStop ?? kind === 'stop';
  const clipId = cell?.kind === 'clip' ? cell.clipId : null;
  const mode = cell?.kind === 'clip' ? (cell.mode === 'loop' ? 'Loop' : 'One-shot') : null;
  const name = clipCellName(cell);
  const transportLabel =
    cell?.kind === 'clip'
      ? (queued ? 'Cancel queued launch of ' : playing ? 'Stop ' : 'Launch ') +
        name +
        ' in ' +
        address
      : (cell?.kind === 'stop' ? 'Remove' : 'Add') + ' stop marker in ' + address;

  useLayoutEffect(() => {
    setPreviewStop(null);
    return () => pending.current?.cancel();
  }, [kind, clipId]);

  function deferToggle(context: ClipsContext) {
    const button = body.current;
    const host = button?.ownerDocument.defaultView;
    if (!button || !host) return;
    setPreviewStop(kind === 'keep');
    function cancelOnEscape(event: globalThis.KeyboardEvent) {
      if (event.key !== 'Escape' || button?.ownerDocument.activeElement !== button) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      cancel();
    }
    const release = () => {
      unregister();
      host.clearTimeout(timer);
      host.removeEventListener('keydown', cancelOnEscape, true);
      host.removeEventListener('blur', cancel);
      pending.current = null;
    };
    const cancel = () => {
      release();
      setPreviewStop(null);
    };
    const settle = () => {
      release();
      return onToggleStop(context).finally(() => {
        if (!pending.current) setPreviewStop(null);
      });
    };
    const unregister = registerHistoryEditorSettlement(button.ownerDocument, settle);
    const timer = host.setTimeout(() => void settle().catch(() => {}), doubleClickWindowMs);
    pending.current = { cancel, settle };
    host.addEventListener('keydown', cancelOnEscape, true);
    host.addEventListener('blur', cancel);
  }

  function handleKey(event: KeyboardEvent<HTMLButtonElement>) {
    if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey) {
      const action = actions.find((item) => item.shortcut === event.key.toLowerCase());
      if (action) {
        event.preventDefault();
        event.stopPropagation();
        pending.current?.cancel();
        const context = captureClipsContext();
        if (action.disabledReason) action.onDisabled?.(action.disabledReason);
        else if (context) action.run(context);
        return;
      }
    }
    if (event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) {
      navigate(event);
      return;
    }
    event.preventDefault();
    const opener = event.currentTarget;
    const host = opener.ownerDocument.defaultView;
    if (!host) return;
    const { left, bottom } = opener.getBoundingClientRect();
    opener.dispatchEvent(
      new host.MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        clientX: left,
        clientY: bottom,
      }),
    );
  }

  const bodyLabel = [
    label,
    playing && 'Playing',
    queued && 'Queued',
    pendingStop && `Stopping at ${pendingStop.quantizationLabel}`,
    staleTiming && 'Timing stale',
  ]
    .filter(Boolean)
    .join(', ');

  return (
    <ContextMenu.Root
      modal={false}
      onOpenChange={(open) => {
        pending.current?.cancel();
        secondPress.current = false;
        setMenuContext(open ? captureClipsContext() : null);
      }}
    >
      <ContextMenu.Trigger asChild>
        <div
          ref={bin}
          className={cn(
            'grid min-h-10 grid-cols-[2rem_minmax(0,1fr)] rounded border border-app-border bg-app-surface text-role-body focus-within:border-app-focus',
            cell?.kind === 'clip' && 'bg-app-surface-strong',
            playing && 'border-app-accent',
          )}
          data-playing={playing || undefined}
          data-queued={queued || undefined}
          data-stopping={Boolean(pendingStop) || undefined}
          data-stop-preview={previewStop ?? undefined}
          onContextMenu={() => body.current?.focus()}
        >
          <button
            type="button"
            aria-label={transportLabel}
            title={transportLabel}
            tabIndex={selected ? 0 : -1}
            className={cn(
              'grid place-items-center rounded-l border-r border-app-border text-app-text-muted hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus',
              playing && 'bg-app-accent text-app-accent-foreground hover:bg-app-accent-hover',
              queued && !playing && 'text-app-accent',
            )}
            onFocus={onFocus}
            onKeyDown={handleKey}
            onClick={(event) => {
              if (menuContext || (event.ctrlKey && event.detail > 0)) return;
              if (pending.current) {
                pending.current.cancel();
                return;
              }
              if (cell?.kind === 'clip') onTransport();
              else {
                const context = captureClipsContext();
                if (context) void onToggleStop(context).catch(() => {});
              }
            }}
          >
            {queued ? (
              <Clock size={13} aria-hidden="true" />
            ) : cell?.kind === 'clip' && !playing ? (
              <Play size={13} fill="currentColor" aria-hidden="true" />
            ) : playing || markedStop ? (
              <Square size={12} fill={playing ? 'currentColor' : 'none'} aria-hidden="true" />
            ) : null}
          </button>
          <button
            ref={body}
            data-grid-focus
            draggable={onDragStart !== undefined}
            onDragStart={(event) => {
              if (!onDragStart) return;
              pending.current?.cancel();
              secondPress.current = false;
              suppressDragClick.current = true;
              onDragStart(event);
            }}
            onDragEnd={onDragEnd}
            type="button"
            aria-label={bodyLabel}
            aria-keyshortcuts={
              cell?.kind === 'clip'
                ? 'Shift+F10 Control+C Meta+C Control+X Meta+X Control+V Meta+V'
                : 'Shift+F10 Control+V Meta+V'
            }
            title={
              cell?.kind === 'clip'
                ? 'Drag to transfer. Double-click to open the SoundObject'
                : 'Double-click to create a PianoRoll. Right-click for other SoundObjects.'
            }
            tabIndex={selected ? 0 : -1}
            className="min-w-0 rounded-r px-2 py-1 text-left hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus"
            style={cell?.kind === 'clip' ? { boxShadow: 'inset 0 -2px ' + cell.color } : undefined}
            onFocus={onFocus}
            onKeyDown={handleKey}
            onBlur={(event) => {
              if (event.relatedTarget && !containsNode(bin.current, event.relatedTarget)) {
                void pending.current?.settle().catch(() => {});
              }
            }}
            onMouseDown={(event) => {
              if (event.detail === 1) suppressDragClick.current = false;
              if (event.button === 0 && event.detail > 1) {
                secondPress.current = pending.current !== null;
                pending.current?.cancel();
              }
            }}
            onClick={(event) => {
              if (suppressDragClick.current && event.detail > 0) return;
              if (menuContext || (event.ctrlKey && event.detail > 0)) return;
              if (cell?.kind === 'clip') {
                onSelect();
                return;
              }
              if (event.detail > 1) return;
              secondPress.current = false;
              const context = captureClipsContext();
              if (!context) return;
              if (event.detail === 0) {
                pending.current?.cancel();
                void onToggleStop(context).catch(() => {});
              } else {
                pending.current?.cancel();
                deferToggle(context);
              }
            }}
            onDoubleClick={(event) => {
              if (suppressDragClick.current) return;
              if (event.ctrlKey || event.button !== 0) return;
              const canCreate = secondPress.current || pending.current !== null;
              secondPress.current = false;
              pending.current?.cancel();
              if (cell?.kind !== 'clip' && !canCreate) return;
              const context = captureClipsContext();
              if (context) onEdit(context);
            }}
          >
            {cell?.kind === 'clip' && (
              <>
                <span className="block truncate font-semibold">{name}</span>
                <small className="block truncate text-role-callout text-app-text-muted">
                  {mode} · {cell.durationBeats} {cell.durationBeats === 1 ? 'beat' : 'beats'}
                </small>
                {playing && queued && (
                  <small className="block truncate text-role-callout text-app-text">
                    Playing · Queued
                  </small>
                )}
                {!playing && queued && (
                  <small className="block truncate text-role-callout text-app-text">Queued</small>
                )}
                {pendingStop && (
                  <small className="block truncate text-role-callout text-app-text">
                    Stopping · {pendingStop.quantizationLabel}
                  </small>
                )}
                {staleTiming && (
                  <small className="block truncate text-role-callout text-app-text-muted">
                    Timing stale
                  </small>
                )}
                {progressRatio !== null && (
                  <div
                    aria-hidden="true"
                    data-clip-progress={staleTiming ? 'stale' : 'active'}
                    className={cn(
                      'pointer-events-none mt-0.5 h-0.5 rounded-full',
                      staleTiming ? 'bg-app-text-muted/50' : 'bg-app-accent',
                    )}
                    style={{ width: `${(progressRatio * 100).toFixed(2)}%` }}
                  />
                )}
              </>
            )}
          </button>
        </div>
      </ContextMenu.Trigger>
      <PopoutContextMenuPortal>
        <ContextMenu.Content
          aria-label={cell?.kind === 'clip' ? 'Clip actions' : 'New SoundObject'}
          className="editor-context-menu max-h-[var(--radix-context-menu-content-available-height)] overflow-auto"
          onKeyDownCapture={navigatePopoutMenu}
          {...portalEventIsolationProps}
        >
          {actions.map((action, index) => (
            <Fragment key={action.label}>
              {index > 0 && !!action.shortcut !== !!actions[index - 1]!.shortcut && (
                <ContextMenu.Separator className="editor-context-menu__separator" />
              )}
              {cell?.kind !== 'clip' && !action.shortcut && actions[index - 1]?.shortcut && (
                <ContextMenu.Label className="px-2 py-1 text-role-callout text-app-text-muted">
                  New SoundObject
                </ContextMenu.Label>
              )}
              <ClipsMenuItem
                as={ContextMenu.Item}
                label={action.label}
                disabledReason={action.disabledReason}
                onSelect={() => {
                  if (menuContext) action.run(menuContext);
                }}
              />
            </Fragment>
          ))}
        </ContextMenu.Content>
      </PopoutContextMenuPortal>
    </ContextMenu.Root>
  );
}
