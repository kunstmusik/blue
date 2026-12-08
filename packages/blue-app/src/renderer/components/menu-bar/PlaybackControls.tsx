import React from 'react';
import { SkipBack, SkipForward, Rewind, Play, Pause, Square, Repeat } from 'lucide-react';
import { cn } from '../../lib/cn';
import { usePlaybackStore } from '../../stores/playback-store';
import { useProjectStore } from '../../stores/project-store';
import { isTerminalRuntimeScoreTransport } from '../../../shared/runtime-score-playback';
import { requestSharedPlayback } from '../../hooks/use-shared-playback';

function ToolbarIconButton({
  active,
  disabled,
  pending,
  title,
  children,
  onClick,
}: {
  active?: boolean;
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
        'toolbar-icon-button',
        active && 'is-active',
        pending && 'cursor-not-allowed opacity-40',
      )}
      disabled={disabled}
      title={title}
      aria-label={title}
      aria-pressed={active}
      aria-disabled={pending || undefined}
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

const RUNTIME_SCORE_BADGE_STYLES: Record<RuntimeScoreStatusState, string> = {
  applied: 'text-app-success',
  pending: 'text-app-accent',
  failed: 'text-app-error',
  unavailable: 'text-app-warning',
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
    return <span role="status" className="sr-only" />;
  }

  return (
    <div
      role="status"
      data-runtime-state={view.state}
      className={cn(
        'inline-flex min-w-0 max-w-52 flex-col justify-center rounded-md border px-2 py-0.5 text-role-subheadline',
        RUNTIME_SCORE_STATUS_STYLES[view.state],
      )}
      title={view.fullText}
    >
      <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5">
        <span className={cn('font-semibold', RUNTIME_SCORE_BADGE_STYLES[view.state])}>
          Runtime · {view.stateLabel}
        </span>
        <span className="text-app-text-soft">{view.revisionLabel}</span>
      </div>
      {view.detailText ? (
        <div className="whitespace-normal break-words text-app-text">{view.detailText}</div>
      ) : null}
    </div>
  );
}

export default function PlaybackControls(): React.ReactElement {
  const hasProject = useProjectStore((s) => s.loaded);
  const isLoading = useProjectStore((s) => s.isLoading);
  const loopRendering = useProjectStore((s) => s.transport.loopRendering);
  const setLoopRendering = useProjectStore((s) => s.setLoopRendering);
  const flushPatches = useProjectStore((s) => s.flushPendingPatches);
  const isPlaying = usePlaybackStore((s) => s.isPlaying);
  const status = usePlaybackStore((s) => s.status);
  const followPlayback = usePlaybackStore((s) => s.followPlayback);
  const toggleFollowPlayback = usePlaybackStore((s) => s.toggleFollowPlayback);
  const togglePlay = usePlaybackStore((s) => s.togglePlay);
  const stopPlayback = usePlaybackStore((s) => s.stop);
  const runtimeTransport = usePlaybackStore((s) =>
    s.runtimeScoreStatus?.path === 'runtime' ? s.runtimeScoreStatus.transport : null,
  );
  const pendingRuntimeControl = usePlaybackStore((s) => s.runtimeControlPending?.type ?? null);
  const controlRuntimeScore = usePlaybackStore((s) => s.controlRuntimeScore);
  const shared = usePlaybackStore((s) => s.sharedPlaybackStatus);

  const navigateToNextMarker = useProjectStore((s) => s.navigateToNextMarker);
  const navigateToPreviousMarker = useProjectStore((s) => s.navigateToPreviousMarker);
  const rewindToStart = useProjectStore((s) => s.rewindToStart);

  const isBusy = status === 'starting' || status === 'stopping';
  const canControl = hasProject && !isLoading;
  const showStop =
    isPlaying ||
    status === 'starting' ||
    status === 'stopping' ||
    (runtimeTransport !== null && !isTerminalRuntimeScoreTransport(runtimeTransport));
  const activeTransport = shared?.readiness === 'ready' ? shared.transport : runtimeTransport;
  const canPauseResume = activeTransport === 'playing' || activeTransport === 'paused';
  const paused = activeTransport === 'paused';
  const canJoin = shared?.transport === 'playing' && !shared.scoreParticipating;

  const handlePlay = async () => {
    await flushPatches();
    await togglePlay();
  };

  const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/.test(navigator.platform);
  const followPlaybackShortcut = isMac ? 'Command+Shift+F' : 'Control+Shift+F';

  return (
    <div className="toolbar-group" role="group" aria-label="Transport controls">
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
      {(!showStop || runtimeTransport === 'draining') && (
        <ToolbarIconButton title="Play" disabled={!canControl || isBusy} onClick={handlePlay}>
          <Play className="h-4 w-4" aria-hidden="true" />
        </ToolbarIconButton>
      )}
      {canJoin && shared.fence && (
        <ToolbarIconButton
          title="Join Score"
          onClick={() =>
            requestSharedPlayback(shared.fence!, { type: 'join-score' }).catch(() => {})
          }
        >
          <Play className="h-4 w-4" aria-hidden="true" />
        </ToolbarIconButton>
      )}
      {showStop && (
        <ToolbarIconButton
          title={
            status === 'stopping' || pendingRuntimeControl === 'stop'
              ? 'Stopping playback...'
              : 'Stop playback'
          }
          active
          disabled={!canControl || status === 'stopping' || pendingRuntimeControl === 'stop'}
          onClick={stopPlayback}
        >
          <Square className="h-4 w-4" aria-hidden="true" />
        </ToolbarIconButton>
      )}
      {canPauseResume ? (
        <ToolbarIconButton
          title={paused ? 'Resume playback' : 'Pause playback'}
          disabled={!canControl || isBusy}
          pending={pendingRuntimeControl !== null}
          onClick={() =>
            shared?.readiness === 'ready' && shared.fence
              ? requestSharedPlayback(shared.fence, { type: paused ? 'resume' : 'pause' }).catch(
                  () => {},
                )
              : controlRuntimeScore(paused ? 'resume' : 'pause')
          }
        >
          {paused ? (
            <Play className="h-4 w-4" aria-hidden="true" />
          ) : (
            <Pause className="h-4 w-4" aria-hidden="true" />
          )}
        </ToolbarIconButton>
      ) : null}
      <ToolbarIconButton
        title={`${followPlayback ? 'Follow playback on' : 'Follow playback off'} (${followPlaybackShortcut})`}
        active={followPlayback}
        disabled={!hasProject}
        onClick={toggleFollowPlayback}
      >
        <span className="font-mono text-role-body font-semibold">F</span>
      </ToolbarIconButton>
      <ToolbarIconButton
        title={loopRendering ? 'Loop rendering on' : 'Loop rendering off'}
        active={loopRendering}
        disabled={!hasProject || isLoading}
        onClick={() => setLoopRendering(!loopRendering)}
      >
        <Repeat className="h-4 w-4" aria-hidden="true" />
      </ToolbarIconButton>
      <RuntimeScoreStatus />
    </div>
  );
}
