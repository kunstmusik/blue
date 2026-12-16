import React from 'react';
import * as Tooltip from '@radix-ui/react-tooltip';
import {
  CircleAlert,
  CircleCheck,
  Clock,
  Pause,
  Play,
  Repeat,
  Rewind,
  SkipBack,
  SkipForward,
  Square,
} from 'lucide-react';
import { cn } from '../../lib/cn';
import { selectPreparingAudition, usePlaybackStore } from '../../stores/playback-store';
import { useProjectStore } from '../../stores/project-store';
import { isTerminalRuntimeScoreTransport } from '../../../shared/runtime-score-playback';

function ToolbarIconButton({
  active,
  pressed,
  disabled,
  pending,
  title,
  children,
  onClick,
}: {
  active?: boolean;
  pressed?: boolean;
  disabled?: boolean;
  pending?: boolean;
  title: string;
  children: React.ReactElement;
  onClick?: () => void | Promise<void>;
}): React.ReactElement {
  return (
    <button
      type="button"
      className={cn(
        'toolbar-icon-button shrink-0',
        (active || pressed) && 'is-active',
        pending && 'cursor-not-allowed opacity-40',
      )}
      disabled={disabled}
      title={title}
      aria-label={title}
      aria-pressed={pressed}
      aria-disabled={pending || undefined}
      onKeyDown={(event) => {
        if (event.key === 'Enter' && event.repeat) event.preventDefault();
      }}
      onClick={() => {
        if (!pending) void onClick?.();
      }}
    >
      {children}
    </button>
  );
}

type RuntimeScoreStatusState = 'applied' | 'pending' | 'failed' | 'unavailable';

interface RuntimeScoreStatusView {
  state: RuntimeScoreStatusState;
  stateLabel: string;
  revisionLabel: string;
  detailText: string | null;
  fullText: string;
}

const RUNTIME_SCORE_STATUS_STYLES: Record<RuntimeScoreStatusState, string> = {
  applied: 'border-app-success/40 bg-app-success/10 text-app-text',
  pending: 'border-app-accent/40 bg-app-accent/10 text-app-text-bright',
  failed: 'border-app-danger/50 bg-app-danger/10 text-app-error',
  unavailable: 'border-app-warning/50 bg-app-warning/10 text-app-warning',
};

const RUNTIME_SCORE_STATUS_ICONS = {
  applied: CircleCheck,
  pending: Clock,
  failed: CircleAlert,
  unavailable: CircleAlert,
};

function buildRuntimeScoreStatusView(
  status: ReturnType<typeof usePlaybackStore.getState>['runtimeScoreStatus'],
  runtimeControlError: string | null,
): RuntimeScoreStatusView | null {
  if (status?.path !== 'runtime') return null;

  const applied =
    status.appliedRevision === null ? 'Preparing' : `Revision ${status.appliedRevision} applied`;
  const requested =
    status.requestedRevision !== null && status.appliedRevision !== status.requestedRevision
      ? `Revision ${status.requestedRevision} requested`
      : null;
  const revisionLabel = requested ? `${applied} · ${requested}` : applied;
  const detailText =
    [runtimeControlError, status.diagnostic?.reason, status.connectionError]
      .filter(Boolean)
      .join(' · ') || null;
  const state: RuntimeScoreStatusState =
    runtimeControlError || status.connectionError
      ? 'failed'
      : (status.diagnostic?.kind ?? 'applied');
  const stateLabel =
    state === 'failed'
      ? 'Failed'
      : state === 'unavailable'
        ? 'Unavailable'
        : state === 'pending'
          ? 'Pending'
          : 'Applied';

  return {
    state,
    stateLabel,
    revisionLabel,
    detailText,
    fullText: ['Runtime Score', state !== 'applied' ? stateLabel : null, revisionLabel, detailText]
      .filter(Boolean)
      .join(' · '),
  };
}

function RuntimeScoreStatus(): React.ReactElement {
  const status = usePlaybackStore((s) => s.runtimeScoreStatus);
  const runtimeControlError = usePlaybackStore((s) => s.runtimeControlError);
  const view = buildRuntimeScoreStatusView(status, runtimeControlError);

  if (!view) {
    return <span className="size-9 shrink-0" />;
  }

  const Icon = RUNTIME_SCORE_STATUS_ICONS[view.state];
  return (
    <Tooltip.Provider>
      <Tooltip.Root>
        <Tooltip.Trigger asChild>
          <span
            role="status"
            tabIndex={0}
            data-runtime-state={view.state}
            className={cn(
              'inline-grid size-9 shrink-0 place-items-center rounded-lg border focus-visible:outline-2 focus-visible:outline-app-focus',
              RUNTIME_SCORE_STATUS_STYLES[view.state],
            )}
          >
            <Icon size={16} aria-hidden="true" />
            <span className="sr-only">{view.fullText}</span>
          </span>
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content
            className="z-120 max-w-72 rounded-md border border-app-border bg-app-surface-strong px-3 py-2 text-role-callout text-app-text shadow-lg"
            side="bottom"
            sideOffset={4}
          >
            <div className="font-semibold">Runtime Score · {view.stateLabel}</div>
            <div className="text-app-text-muted">{view.revisionLabel}</div>
            {view.detailText && <div className="wrap-break-word">{view.detailText}</div>}
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </Tooltip.Provider>
  );
}

export default function PlaybackControls({
  children,
}: {
  children?: React.ReactNode;
}): React.ReactElement {
  const hasProject = useProjectStore((s) => s.loaded);
  const isLoading = useProjectStore((s) => s.isLoading);
  const loopRendering = useProjectStore((s) => s.transport.loopRendering);
  const setLoopRendering = useProjectStore((s) => s.setLoopRendering);
  const flushPatches = useProjectStore((s) => s.flushPendingPatches);
  const isPlaying = usePlaybackStore((s) => s.isPlaying);
  const status = usePlaybackStore((s) => s.status);
  const auditioning = usePlaybackStore((s) => s.isAuditioning && s.isPlaying);
  const preparingAudition = usePlaybackStore(selectPreparingAudition);
  const followPlayback = usePlaybackStore((s) => s.followPlayback);
  const toggleFollowPlayback = usePlaybackStore((s) => s.toggleFollowPlayback);
  const togglePlay = usePlaybackStore((s) => s.togglePlay);
  const startFresh = usePlaybackStore((s) => s.startFresh);
  const stopPlayback = usePlaybackStore((s) => s.stop);
  const runtimeTransport = usePlaybackStore((s) =>
    s.runtimeScoreStatus?.path === 'runtime' ? s.runtimeScoreStatus.transport : null,
  );
  const pendingRuntimeControl = usePlaybackStore((s) => s.runtimeControlPending?.type ?? null);
  const controlRuntimeScore = usePlaybackStore((s) => s.controlRuntimeScore);
  const controlSharedPlayback = usePlaybackStore((s) => s.controlSharedPlayback);
  const shared = usePlaybackStore((s) =>
    s.sharedPlaybackStatus?.available ? s.sharedPlaybackStatus : null,
  );

  const navigateToNextMarker = useProjectStore((s) => s.navigateToNextMarker);
  const navigateToPreviousMarker = useProjectStore((s) => s.navigateToPreviousMarker);
  const rewindToStart = useProjectStore((s) => s.rewindToStart);

  const isBusy = status === 'starting' || status === 'stopping';
  const canControl = hasProject && !isLoading;
  const canStop =
    preparingAudition ||
    isPlaying ||
    status === 'starting' ||
    status === 'stopping' ||
    (runtimeTransport !== null && !isTerminalRuntimeScoreTransport(runtimeTransport));
  const activeTransport = shared?.readiness === 'ready' ? shared.transport : runtimeTransport;
  const runtimeAction = auditioning
    ? null
    : activeTransport === 'playing'
      ? 'pause'
      : activeTransport === 'paused'
        ? 'resume'
        : null;
  const canStart = auditioning || !isPlaying || runtimeTransport === 'draining';

  const handlePrimaryTransport = async () => {
    if (runtimeAction) {
      if (shared?.readiness === 'ready' && shared.fence) {
        await controlSharedPlayback(runtimeAction);
      } else {
        await controlRuntimeScore(runtimeAction);
      }
      return;
    }
    await flushPatches();
    if (auditioning && !shared?.audition?.sounding) await startFresh();
    else await togglePlay();
  };

  const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/.test(navigator.platform);
  const followPlaybackShortcut = isMac ? 'Command+Shift+F' : 'Control+Shift+F';

  return (
    <div className="toolbar-group flex-wrap gap-1.5" role="group" aria-label="Transport controls">
      <ToolbarIconButton
        title="Previous Marker"
        disabled={!canControl}
        onClick={navigateToPreviousMarker}
      >
        <SkipBack className="h-4 w-4" aria-hidden="true" />
      </ToolbarIconButton>
      <ToolbarIconButton title="Next Marker" disabled={!canControl} onClick={navigateToNextMarker}>
        <SkipForward className="h-4 w-4" aria-hidden="true" />
      </ToolbarIconButton>
      <ToolbarIconButton title="Rewind to Start" disabled={!canControl} onClick={rewindToStart}>
        <Rewind className="h-4 w-4" aria-hidden="true" />
      </ToolbarIconButton>
      <ToolbarIconButton
        title={
          auditioning
            ? 'Play project'
            : runtimeAction === 'pause'
              ? 'Pause playback'
              : runtimeAction === 'resume'
                ? 'Resume playback'
                : 'Play'
        }
        active={runtimeAction === 'pause'}
        disabled={!canControl || isBusy || (!runtimeAction && !canStart)}
        pending={pendingRuntimeControl !== null}
        onClick={handlePrimaryTransport}
      >
        {runtimeAction === 'pause' ? (
          <Pause className="h-4 w-4" aria-hidden="true" />
        ) : (
          <Play className="h-4 w-4" aria-hidden="true" />
        )}
      </ToolbarIconButton>
      <ToolbarIconButton
        title={
          status === 'stopping' || pendingRuntimeControl === 'stop'
            ? 'Stopping playback...'
            : 'Stop playback'
        }
        disabled={
          !canControl || !canStop || status === 'stopping' || pendingRuntimeControl === 'stop'
        }
        onClick={stopPlayback}
      >
        <Square className="h-4 w-4" fill="currentColor" aria-hidden="true" />
      </ToolbarIconButton>
      <ToolbarIconButton
        title={`${followPlayback ? 'Follow playback on' : 'Follow playback off'} (${followPlaybackShortcut})`}
        pressed={followPlayback}
        disabled={!hasProject}
        onClick={toggleFollowPlayback}
      >
        <span className="font-mono text-role-body font-semibold">F</span>
      </ToolbarIconButton>
      <ToolbarIconButton
        title={
          auditioning
            ? 'Stop auditioning to change project looping'
            : loopRendering
              ? 'Loop rendering on'
              : 'Loop rendering off'
        }
        pressed={loopRendering}
        disabled={!hasProject || isLoading || auditioning}
        onClick={() => setLoopRendering(!loopRendering)}
      >
        <Repeat className="h-4 w-4" aria-hidden="true" />
      </ToolbarIconButton>
      {children}
      {(preparingAudition || auditioning) && (
        <span
          role="status"
          className="flex flex-wrap gap-x-2 text-role-callout text-app-text-muted"
        >
          {auditioning && <span>Auditioning</span>}
          {preparingAudition && <span>Preparing audition</span>}
        </span>
      )}
      <RuntimeScoreStatus />
    </div>
  );
}
