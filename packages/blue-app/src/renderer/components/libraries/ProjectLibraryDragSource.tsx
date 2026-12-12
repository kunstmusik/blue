import { clipTransferGesture } from '../workbench/panels/clips/clip-transfers';
import { captureClipsContext } from '../workbench/panels/clips/clip-commands';
import {
  cloneElement,
  forwardRef,
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactElement,
} from 'react';
import { createPortal } from 'react-dom';

import type { LibraryBrowseNode, LibraryDragDescriptor } from '../../../shared/unified-library';
import {
  beginLibraryNodeDrag,
  cancelLibraryNodeDrag,
  writeLibraryDragDescriptor,
} from './library-drag-drop';

interface ProjectLibraryDragSourceProps extends React.HTMLAttributes<HTMLElement> {
  readonly node: LibraryBrowseNode | null;
  readonly children: ReactElement<
    React.HTMLAttributes<HTMLElement> & React.RefAttributes<HTMLElement>
  >;
}

export const ProjectLibraryDragSource = forwardRef<HTMLElement, ProjectLibraryDragSourceProps>(
  function ProjectLibraryDragSource(
    { node, children, ...forwardedProps },
    forwardedRef,
  ): React.ReactElement {
    const descriptorRef = useRef<LibraryDragDescriptor | null>(null);
    const feedbackDragId = useRef<string | null>(null);
    const [feedback, setFeedback] = useState<{ document: Document; message: string } | null>(null);
    useEffect(
      () => () => {
        const id = feedbackDragId.current;
        if (!id) return;
        clipTransferGesture.finishLibraryDrag(id, true);
        clipTransferGesture.clearLibraryResult(id);
      },
      [],
    );
    const prepare = useCallback(() => {
      if (!descriptorRef.current && node) descriptorRef.current = beginLibraryNodeDrag(node);
    }, [node]);

    const {
      draggable: forwardedDraggable,
      onDragEnd: forwardedDragEnd,
      onDragStart: forwardedDragStart,
      onMouseEnter: forwardedMouseEnter,
      onPointerDown: forwardedPointerDown,
      ...restForwardedProps
    } = forwardedProps;

    const trigger = cloneElement(children, {
      ...restForwardedProps,
      ref: forwardedRef,
      draggable: Boolean(node) || Boolean(forwardedDraggable) || Boolean(children.props.draggable),
      onPointerDown: (event: React.PointerEvent<HTMLElement>) => {
        children.props.onPointerDown?.(event);
        forwardedPointerDown?.(event);
        prepare();
      },
      onMouseEnter: (event: React.MouseEvent<HTMLElement>) => {
        children.props.onMouseEnter?.(event);
        forwardedMouseEnter?.(event);
        prepare();
      },
      onDragStart: (event: React.DragEvent<HTMLElement>) => {
        children.props.onDragStart?.(event);
        forwardedDragStart?.(event);
        if (event.defaultPrevented) return;
        if (!node) return;
        const descriptor = descriptorRef.current;
        if (!descriptor) {
          event.preventDefault();
          prepare();
          return;
        }
        writeLibraryDragDescriptor(event.dataTransfer, descriptor);
        const context = captureClipsContext();
        const document = event.currentTarget.ownerDocument;
        const host = document.defaultView;
        if (context && host) {
          const announce = (message: string) => setFeedback(message ? { document, message } : null);
          feedbackDragId.current = clipTransferGesture.start(
            event.dataTransfer,
            { kind: 'library', descriptor },
            context,
            host,
            announce,
          );
          announce(`Dragging ${node.displayName}`);
        }
      },
      onDragEnd: (event: React.DragEvent<HTMLElement>) => {
        children.props.onDragEnd?.(event);
        forwardedDragEnd?.(event);
        const descriptor = descriptorRef.current;
        const reported =
          descriptor &&
          clipTransferGesture.finishLibraryDrag(
            descriptor.dragSessionId,
            event.dataTransfer.dropEffect === 'none',
          );
        if (descriptor && clipTransferGesture.wasLibraryDragClaimed(descriptor.dragSessionId)) {
          descriptorRef.current = null;
          return;
        }
        if (event.dataTransfer.dropEffect === 'move') {
          void cancelLibraryNodeDrag(descriptor);
        } else if (event.dataTransfer.dropEffect === 'none') {
          event.currentTarget.ownerDocument.defaultView?.setTimeout(
            () => void cancelLibraryNodeDrag(descriptor),
            5_000,
          );
        }
        if (!reported && descriptor)
          clipTransferGesture.clearLibraryResult(descriptor.dragSessionId);
        descriptorRef.current = null;
      },
    });
    return (
      <>
        {trigger}
        {feedback &&
          createPortal(
            <span role="status" className="sr-only">
              {feedback.message}
            </span>,
            feedback.document.body,
          )}
      </>
    );
  },
);
