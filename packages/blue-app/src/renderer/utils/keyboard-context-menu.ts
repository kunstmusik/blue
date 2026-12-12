import type { KeyboardEvent } from 'react';

export function isContextMenuKey(event: KeyboardEvent<HTMLElement>): boolean {
  return event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10');
}

export function openKeyboardContextMenu(event: KeyboardEvent<HTMLElement>): void {
  event.preventDefault();
  event.stopPropagation();
  const trigger = event.currentTarget;
  const host = trigger.ownerDocument.defaultView;
  if (!host) return;
  const bounds = trigger.getBoundingClientRect();
  trigger.dispatchEvent(
    new host.MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: bounds.left,
      clientY: bounds.top + bounds.height / 2,
    }),
  );
}
