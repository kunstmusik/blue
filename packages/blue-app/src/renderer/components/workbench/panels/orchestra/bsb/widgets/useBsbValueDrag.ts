import { useContext, useLayoutEffect, useRef, type MouseEvent as ReactMouseEvent } from 'react';
import { attachHostGesture } from '../../../../../../lib/host-gesture';
import type { BsbWidgetNodeSnapshot } from '../../../../../../../shared/project-editor';
import { BsbGestureAuthorityContext, BsbPerformanceDragContext } from '../bsb-history';

// One live drag per widget. The editor owns history and can revoke input on settlement.
// Idle + press -> active on the pressed element's host. A new press replaces the old drag.
// Active + move -> patch through the latest committed props while the target is current.
// Release, blur, Escape, pointer cancellation, replacement or disposal -> idle. Values
// are applied live, so each terminal keeps the last patch and closes its history group.
export function useBsbValueDrag(
  node: BsbWidgetNodeSnapshot,
  editEnabled: boolean,
  update: (rect: DOMRect, event: MouseEvent, sliderIndex: number) => void,
  sliderCount = 1,
) {
  const captureAuthority = useContext(BsbGestureAuthorityContext);
  const bindDrag = useContext(BsbPerformanceDragContext);
  const finish = useRef<(() => void) | null>(null);
  const latest = useRef(update);
  useLayoutEffect(() => {
    latest.current = update;
  }, [update]);
  useLayoutEffect(
    () => () => finish.current?.(),
    [node.id, node.gestureTargetId, editEnabled, sliderCount],
  );

  return (event: ReactMouseEvent<Element>, sliderIndex = 0) => {
    if (editEnabled || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    finish.current?.();
    const host = event.currentTarget;
    const isCurrent = captureAuthority?.([node.id]) ?? (() => true);
    const dispose = attachHostGesture({
      host,
      ownsEscape: isCurrent,
      onMove(move) {
        if (!isCurrent()) {
          finish.current?.();
          return;
        }
        move.preventDefault();
        latest.current(host.getBoundingClientRect(), move, sliderIndex);
      },
      onTerminal: () => finish.current?.(),
    });
    const stop = () => {
      if (finish.current === end) finish.current = null;
      dispose();
    };
    const end =
      bindDrag?.({ widgetId: node.id, hostDocument: host.ownerDocument, isCurrent, stop }) ?? stop;
    finish.current = end;
    latest.current(host.getBoundingClientRect(), event.nativeEvent, sliderIndex);
  };
}
