import { type CSSProperties, type KeyboardEvent, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { portalEventIsolationProps } from '../../hooks/host-portals';
import type { HostSurfaceSession } from './use-host-surface';

interface HostSurfacePortalProps {
  session: HostSurfaceSession;
  /** An open native dialog keeps its embedded popup in the modal top layer. */
  container?: HTMLElement | null;
  className?: string;
  style?: CSSProperties;
  /** Accessibility role; `menu`/`tooltip` values also exempt the surface's
   * targets in ancestor capture handlers via `isEventInsidePortalPopup`. */
  role?: string;
  /** Accessibility label for the surface root. */
  ariaLabel?: string;
  /** false for informational surfaces (tooltips, readouts) that must never
   * take pointer input (spec Story 2.4). Default true. */
  interactive?: boolean;
  /** Key handling on the surface root — e.g. nested-surface Escape rules. */
  onKeyDown?: (event: KeyboardEvent<HTMLDivElement>) => void;
  children: ReactNode;
}

/**
 * Renders a host-surface session into its host document at the computed
 * placement. A supplied modal container keeps the popup inside its dialog. Mounts hidden while the first
 * placement is being measured, keeps oversized content internally scrollable
 * (FR-003), and isolates its events from React ancestors behind it (FR-007).
 */
export function HostSurfacePortal({
  session,
  container: explicitContainer,
  className,
  style,
  role,
  ariaLabel,
  interactive = true,
  onKeyDown,
  children,
}: HostSurfacePortalProps): React.ReactElement | null {
  const container =
    explicitContainer && explicitContainer.ownerDocument === session.hostDocument
      ? explicitContainer
      : (session.hostDocument?.body ?? null);
  if (!container || session.phase === 'closed') {
    return null;
  }
  const placement = session.placement;
  const positioned: CSSProperties = {
    position: 'fixed',
    left: placement?.left ?? 0,
    top: placement?.top ?? 0,
    maxHeight: placement?.maxHeight ?? undefined,
    overflowY: 'auto',
    pointerEvents: interactive ? undefined : 'none',
    visibility: session.phase === 'open' ? undefined : 'hidden',
  };
  return createPortal(
    <div
      ref={session.setSurfaceElement}
      role={role}
      aria-label={ariaLabel}
      data-host-surface="true"
      data-placement={placement?.placement}
      className={className}
      style={{ ...positioned, ...style }}
      onKeyDown={onKeyDown}
      {...portalEventIsolationProps}
    >
      {children}
    </div>,
    container,
  );
}
