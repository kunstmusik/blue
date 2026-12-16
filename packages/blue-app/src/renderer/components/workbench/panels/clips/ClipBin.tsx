import { Fragment, useRef, useState, type KeyboardEvent, type DragEvent } from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import { Clock, Play, Square } from 'lucide-react';
import type {
  ClipInstanceFeedbackStatus,
  ClipPlaybackTimingMode,
  ClipPlaybackTimingStatus,
  SharedPlaybackTrackStatus,
} from '../../../../../shared/clip-playback';
import type { ClipCellSnapshot } from '../../../../../shared/project-editor';
import {
  navigatePopoutMenu,
  PopoutContextMenuPortal,
  portalEventIsolationProps,
} from '../../../../hooks/host-portals';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { cn } from '../../../../lib/cn';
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

const beatFormat = new Intl.NumberFormat(undefined, { maximumFractionDigits: 3 });

export default function ClipBin({
  label,
  address,
  cell,
  playing,
  queued,
  sharedPhase,
  stopBoundary,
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
  launchDisabledReason,
  onDragStart,
  onDragEnd,
  navigate,
}: {
  label: string;
  address: string;
  cell?: ClipCellSnapshot;
  playing: boolean;
  queued: boolean;
  sharedPhase?: SharedPlaybackTrackStatus['clipPhase'];
  stopBoundary?: string | null;
  activeInstance?: ClipInstanceFeedbackStatus | null;
  timing?: ClipPlaybackTimingStatus;
  timingMode?: ClipPlaybackTimingMode;
  selected: boolean;
  actions: ClipGridAction[];
  onFocus: () => void;
  onSelect: () => void;
  onEdit: (context: ClipsContext) => void;
  onToggleStop: (context: ClipsContext, menuIntent?: boolean) => Promise<void>;
  onTransport: () => void;
  launchDisabledReason?: string;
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
  const standaloneProgress =
    playing &&
    activeInstance?.cycleFrames &&
    projectedPhaseFrames !== null &&
    timingMode !== 'v5-fallback' &&
    timingMode !== 'unavailable'
      ? Math.max(0, Math.min(1, projectedPhaseFrames / activeInstance.cycleFrames))
      : null;
  const progressRatio = sharedPhase
    ? sharedPhase.phaseFrames / sharedPhase.cycleFrames
    : standaloneProgress;
  const body = useRef<HTMLButtonElement>(null);
  const suppressDragClick = useRef(false);
  const [menu, setMenu] = useState<{
    context: ClipsContext;
    stopIntent?: boolean;
    stopLabel?: string;
  } | null>(null);
  const markedStop = cell?.kind === 'stop';
  const stopping = stopBoundary !== undefined;
  const metadata =
    cell?.kind === 'clip'
      ? `${cell.mode === 'loop' ? 'Loop' : 'One-shot'} · ${beatFormat.format(cell.durationBeats)} ${cell.durationBeats === 1 ? 'beat' : 'beats'}`
      : undefined;
  const feedback = stopping
    ? stopBoundary
      ? `Stopping · ${stopBoundary}`
      : 'Stopping'
    : queued
      ? playing
        ? 'Playing · Queued'
        : 'Queued'
      : undefined;
  const name = clipCellName(cell);
  const launchDisabled = cell?.kind === 'clip' && !playing && !queued && launchDisabledReason;

  const transportLabel =
    cell?.kind === 'clip'
      ? (queued ? 'Cancel queued launch of ' : playing ? 'Stop ' : 'Launch ') +
        name +
        ' in ' +
        address
      : (cell?.kind === 'stop' ? 'Remove' : 'Add') + ' stop marker in ' + address;

  function activateTransport(context: ClipsContext | null) {
    if (launchDisabled) return;
    if (cell?.kind === 'clip') onTransport();
    else if (context) void onToggleStop(context).catch(() => {});
  }

  function edit() {
    const context = captureClipsContext();
    if (context) onEdit(context);
  }

  function handleKey(event: KeyboardEvent<HTMLButtonElement>) {
    if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey) {
      const action = actions.find((item) => item.shortcut === event.key.toLowerCase());
      if (action) {
        event.preventDefault();
        event.stopPropagation();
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
    stopping && (stopBoundary ? `Stopping at ${stopBoundary}` : 'Stopping'),
  ]
    .filter(Boolean)
    .join(', ');

  return (
    <ContextMenu.Root
      modal={false}
      onOpenChange={(open) => {
        const context = open ? captureClipsContext() : null;
        setMenu(
          context && {
            context,
            ...(cell?.kind !== 'clip' && { stopIntent: !markedStop, stopLabel: transportLabel }),
          },
        );
      }}
    >
      <ContextMenu.Trigger asChild>
        <div
          data-clip-bin
          className={cn(
            'grid h-12 grid-cols-[2rem_minmax(0,1fr)] rounded border border-app-border bg-app-surface text-role-body focus-within:border-app-focus',
            cell?.kind === 'clip' && 'bg-app-surface-strong',
            playing && 'border-app-accent',
            queued && !playing && 'border-app-warning',
          )}
          data-playing={playing || undefined}
          data-queued={queued || undefined}
          data-stopping={stopping || undefined}
          onContextMenu={() => body.current?.focus()}
        >
          <button
            type="button"
            aria-label={transportLabel}
            title={launchDisabled || transportLabel}
            aria-disabled={Boolean(launchDisabled) || undefined}
            tabIndex={-1}
            className={cn(
              'grid place-items-center rounded-l border-r border-app-border text-app-text-muted aria-disabled:opacity-50 hover:bg-app-hover active:bg-app-surface-strong focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus',
              playing && 'bg-app-accent text-app-accent-foreground hover:bg-app-accent-hover',
              queued && !playing && 'text-app-warning',
            )}
            onFocus={onFocus}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && event.repeat) {
                event.preventDefault();
                return;
              }
              handleKey(event);
            }}
            onClick={(event) => {
              if (menu || (event.ctrlKey && event.detail > 0)) return;
              activateTransport(captureClipsContext());
            }}
          >
            {queued ? (
              <Clock size={13} aria-hidden="true" />
            ) : cell?.kind === 'clip' && !playing ? (
              <Play size={13} fill="currentColor" aria-hidden="true" />
            ) : (
              <Square
                size={12}
                fill={playing || markedStop ? 'currentColor' : 'none'}
                aria-hidden="true"
              />
            )}
          </button>
          <button
            ref={body}
            data-grid-focus
            draggable={onDragStart !== undefined}
            onDragStart={(event) => {
              if (!onDragStart) return;
              suppressDragClick.current = true;
              onDragStart(event);
            }}
            onDragEnd={onDragEnd}
            type="button"
            aria-label={bodyLabel}
            aria-description={metadata}
            aria-keyshortcuts={
              cell?.kind === 'clip'
                ? 'Space Shift+F10 Control+C Meta+C Control+X Meta+X Control+V Meta+V'
                : 'Space Shift+F10 Control+V Meta+V'
            }
            title={
              cell?.kind === 'clip'
                ? 'Drag to transfer. Double-click or press Enter to open the SoundObject.'
                : 'Double-click or press Enter to create a PianoRoll. Use the left control to toggle Stop.'
            }
            tabIndex={selected ? 0 : -1}
            className="relative grid min-w-0 content-center rounded-r px-2 pb-1 text-left hover:bg-app-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-app-focus"
            style={cell?.kind === 'clip' ? { boxShadow: 'inset 0 -2px ' + cell.color } : undefined}
            onFocus={onFocus}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && event.repeat) {
                event.preventDefault();
                return;
              }
              if (
                event.key === ' ' &&
                !event.altKey &&
                !event.ctrlKey &&
                !event.metaKey &&
                !event.shiftKey
              ) {
                event.preventDefault();
                if (!event.repeat) activateTransport(captureClipsContext());
                return;
              }
              handleKey(event);
            }}
            onMouseDown={(event) => {
              if (event.detail === 1) suppressDragClick.current = false;
            }}
            onClick={(event) => {
              if (suppressDragClick.current && event.detail > 0) return;
              if (menu || (event.ctrlKey && event.detail > 0)) return;
              if (event.detail === 0) edit();
              else if (cell?.kind === 'clip') onSelect();
            }}
            onDoubleClick={(event) => {
              if (suppressDragClick.current) return;
              if (event.ctrlKey || event.button !== 0) return;
              edit();
            }}
          >
            {cell?.kind === 'clip' && (
              <>
                <span className="truncate font-semibold" title={name}>
                  {name}
                </span>
                <small
                  className={cn(
                    'truncate text-role-callout text-app-text-muted',
                    feedback && 'text-app-warning',
                  )}
                  title={feedback ? `${feedback} · ${metadata}` : metadata}
                >
                  {feedback ?? metadata}
                </small>
                {progressRatio !== null && (
                  <span
                    aria-hidden="true"
                    className="pointer-events-none absolute inset-x-2 bottom-1.5 h-0.5"
                  >
                    <span
                      data-clip-progress={staleTiming ? 'stale' : 'active'}
                      className={cn(
                        'block h-full rounded-full',
                        staleTiming ? 'bg-app-text-muted/50' : 'bg-app-accent',
                      )}
                      style={{ width: `${(progressRatio * 100).toFixed(2)}%` }}
                    />
                  </span>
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
                  if (menu) action.run(menu.context);
                }}
              />
            </Fragment>
          ))}
          <ContextMenu.Separator className="editor-context-menu__separator" />
          <ClipsMenuItem
            as={ContextMenu.Item}
            label={menu?.stopLabel ?? transportLabel}
            disabledReason={launchDisabled || undefined}
            onSelect={() => {
              if (!menu) return;
              if (menu.stopIntent !== undefined)
                void onToggleStop(menu.context, menu.stopIntent).catch(() => {});
              else if (cell?.kind === 'clip' && !launchDisabled) onTransport();
            }}
          />
        </ContextMenu.Content>
      </PopoutContextMenuPortal>
    </ContextMenu.Root>
  );
}
