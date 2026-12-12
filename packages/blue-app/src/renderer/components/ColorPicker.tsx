import {
  type CSSProperties,
  type InputHTMLAttributes,
  type ReactElement,
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import { useHostDocument } from '../hooks/use-host-document';
import { HostSurfacePortal } from './host-surface/HostSurfacePortal';
import { useHostSurface } from './host-surface/use-host-surface';
import { cn } from '../lib/cn';
import { attachHostGesture } from '../lib/host-gesture';
import { registerHistoryEditorSettlement } from '../lib/history-scope-router';
import { getProjectDocumentRevision, useProjectStore } from '../stores/project-store';
import {
  COLOR_PICKER_MARGIN,
  hexToHsl,
  hslToHex,
  normalizeHex,
  type ColorPickerAnchorRect,
} from './color-picker-utils';

export type { ColorPickerAnchorRect } from './color-picker-utils';

const PRESET_COLORS = [
  '#ef4444',
  '#f97316',
  '#eab308',
  '#22c55e',
  '#06b6d4',
  '#3b82f6',
  '#8b5cf6',
  '#ec4899',
  '#ffffff',
  '#94a3b8',
  '#475569',
  '#111827',
];

function PresetPalette({
  firstPresetRef,
  onChange,
}: {
  firstPresetRef: RefObject<HTMLButtonElement | null>;
  onChange: (value: string) => void;
}): ReactElement {
  return (
    <div className="mb-3 grid grid-cols-6 gap-1.5">
      {PRESET_COLORS.map((preset, index) => (
        <button
          key={preset}
          ref={index === 0 ? firstPresetRef : undefined}
          type="button"
          aria-label={`Set color ${preset}`}
          className="h-5 rounded border border-app-border hover:ring-1 hover:ring-app-accent"
          style={{ backgroundColor: preset }}
          onClick={() => onChange(preset)}
        />
      ))}
    </div>
  );
}

type SliderInteraction = Pick<
  InputHTMLAttributes<HTMLInputElement>,
  'onPointerDown' | 'onKeyDown' | 'onKeyUp' | 'onBlur'
>;

const HEX_COLOR = /^#[0-9a-f]{6}$/;
const RANGE_KEYS = new Set([
  'ArrowUp',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
  'Home',
  'End',
  'PageUp',
  'PageDown',
]);

type ProjectColorDraft = {
  readonly kind: 'pointer' | 'keyboard' | 'hex';
  readonly input: HTMLInputElement;
  readonly session: number;
  readonly revision: number;
  readonly baseline: string;
  color?: string;
  dispose?: () => void;
};

function ColorSlider({
  label,
  value,
  maximum,
  onChange,
  interaction,
  last = false,
}: {
  label: string;
  value: number;
  maximum: number;
  onChange: (value: number) => void;
  interaction?: SliderInteraction;
  last?: boolean;
}): ReactElement {
  return (
    <label
      className={cn(last ? 'mb-3' : 'mb-2', 'grid grid-cols-[54px_1fr_34px] items-center gap-2')}
    >
      <span>{label}</span>
      <input
        aria-label={label}
        type="range"
        min={0}
        max={maximum}
        value={value}
        className="w-full accent-app-accent"
        data-history-scope={interaction ? 'project' : undefined}
        {...interaction}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <span className="text-right tabular-nums text-app-text-muted">{value}</span>
    </label>
  );
}

interface ColorPickerPopoverProps {
  open: boolean;
  value: string;
  anchor: ColorPickerAnchorRect | null;
  /** Element used to resolve the hosting document (and, by default, hit containment). */
  anchorElement?: HTMLElement | null;
  /**
   * Element treated as "inside the picker" for dismissal. Defaults to
   * `anchorElement`. Canvas callers pass the timeline container as
   * `anchorElement` (document resolution) but `null` here — the whole
   * timeline must NOT count as inside the picker.
   */
  anchorHitTarget?: HTMLElement | null;
  /** Keep input gestures local until their final value can enter project history. */
  projectEdit?: boolean;
  focusOnOpen?: boolean;
  onChange: (value: string) => void;
  onClose: () => void;
}

export function ColorPickerPopover({
  open,
  value,
  anchor,
  anchorElement,
  anchorHitTarget,
  projectEdit = false,
  focusOnOpen = false,
  onChange,
  onClose,
}: ColorPickerPopoverProps): ReactElement | null {
  const firstPresetRef = useRef<HTMLButtonElement>(null);
  const normalizedValue = normalizeHex(value);
  const [draftHex, setDraftHex] = useState(normalizedValue);
  const editRef = useRef<ProjectColorDraft | null>(null);
  const closedRef = useRef(false);
  const visibleColor = projectEdit && HEX_COLOR.test(draftHex) ? draftHex : normalizedValue;
  const hsl = hexToHsl(visibleColor);
  // Floating workbench panels live in a popout document while sharing this
  // renderer context; the popover must render, listen, and dismiss within the
  // document that contains its anchor, not the main window's document. The
  // anchor's own document is authoritative; the panel-provided host document
  // is the fallback. Node/SSR environments have no document: render nothing.
  const contextHostDocument = useHostDocument({ fallbackToGlobal: true });
  const popoverDocument: Document | null = anchorElement?.ownerDocument ?? contextHostDocument;

  const finishEdit = (commit: boolean): void => {
    const edit = editRef.current;
    editRef.current = null;
    edit?.dispose?.();
    const next =
      commit &&
      edit?.color &&
      edit.input.isConnected &&
      edit.baseline === normalizedValue &&
      edit.session === useProjectStore.getState().sessionId &&
      edit.revision === getProjectDocumentRevision()
        ? edit.color
        : normalizedValue;
    setDraftHex(next);
    if (next !== normalizedValue) onChange(next);
  };

  const closePicker = (commit = false): void => {
    if (closedRef.current) return;
    closedRef.current = true;
    finishEdit(commit);
    onClose();
  };

  const restoreTriggerFocus = () => {
    if (anchorHitTarget !== null) anchorElement?.focus({ preventScroll: true });
  };
  const editActions = useRef({ finishEdit, closePicker, restoreTriggerFocus });
  editActions.current = { finishEdit, closePicker, restoreTriggerFocus };

  useLayoutEffect(() => {
    if (!projectEdit || !open || !popoverDocument) return;
    closedRef.current = false;
    const unregister = registerHistoryEditorSettlement(popoverDocument, (reason) => {
      if (editRef.current) editActions.current.closePicker(reason === 'save');
    });
    const window = popoverDocument.defaultView;
    const cancelOnEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || !editRef.current) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      editActions.current.closePicker();
      editActions.current.restoreTriggerFocus();
    };
    window?.addEventListener('keydown', cancelOnEscape, true);
    return () => {
      unregister();
      window?.removeEventListener('keydown', cancelOnEscape, true);
      editRef.current?.dispose?.();
      editRef.current = null;
    };
  }, [open, popoverDocument, projectEdit]);

  const beginEdit = (kind: ProjectColorDraft['kind'], input: HTMLInputElement) => {
    if (closedRef.current) return null;
    const active = editRef.current;
    if (active?.input === input && active.kind === kind) return active;
    if (active) finishEdit(false);
    const edit: ProjectColorDraft = {
      kind,
      input,
      session: useProjectStore.getState().sessionId,
      revision: getProjectDocumentRevision(),
      baseline: normalizedValue,
    };
    editRef.current = edit;
    return edit;
  };

  // Canvas callers pass `anchorHitTarget === null`: the whole timeline must
  // NOT count as inside the picker, so a plain rect anchor positions the
  // popover and every press outside it (canvas included) dismisses. Other
  // callers anchor to their trigger element, whose presses toggle the
  // picker instead of dismissing it.
  const rectAnchor = anchor
    ? {
        type: 'rect' as const,
        getRect: () => ({
          left: anchor.left,
          top: anchor.top,
          right: anchor.right,
          bottom: anchor.bottom,
        }),
      }
    : null;
  const surfaceAnchor =
    open && anchorHitTarget !== null && anchorElement
      ? { type: 'element' as const, element: anchorElement }
      : open && rectAnchor
        ? rectAnchor
        : null;
  const modal = anchorElement?.closest<HTMLDialogElement>('dialog[open]');
  const surface = useHostSurface(surfaceAnchor, {
    kind: 'popover',
    gap: COLOR_PICKER_MARGIN,
    align: 'center',
    consumeEscape: Boolean(modal),
    hostDocument: popoverDocument,
    onDismiss: (reason) => {
      if (projectEdit) closePicker(reason === 'outside-pointer' && editRef.current?.kind === 'hex');
      else onClose();
      if (reason === 'escape') restoreTriggerFocus();
    },
  });

  useLayoutEffect(() => {
    if (focusOnOpen && surface.phase === 'open') {
      firstPresetRef.current?.focus({ preventScroll: true });
    }
  }, [focusOnOpen, surface.phase]);

  useEffect(() => {
    if (!editRef.current) setDraftHex(normalizedValue);
  }, [normalizedValue]);

  if (!open || !anchor || !popoverDocument) return null;

  const updateHsl = (next: Partial<typeof hsl>): void => {
    const current = projectEdit ? hexToHsl(editRef.current?.baseline ?? normalizedValue) : hsl;
    const color = hslToHex(next.h ?? current.h, next.s ?? current.s, next.l ?? current.l);
    if (!projectEdit) {
      onChange(color);
    } else if (!closedRef.current) {
      const edit = editRef.current;
      if (edit) {
        edit.color = color;
        setDraftHex(color);
      } else if (color !== normalizedValue) {
        onChange(color);
      }
    }
  };

  const interaction: SliderInteraction | undefined = projectEdit
    ? {
        onPointerDown: (event) => {
          if (event.button !== 0 || !event.isPrimary) return;
          const edit = beginEdit('pointer', event.currentTarget);
          if (!edit || edit.dispose) return;
          edit.dispose = attachHostGesture({
            host: event.currentTarget,
            kind: 'pointer',
            pointerId: event.pointerId,
            capture: true,
            onTerminal: (reason) => {
              if (editRef.current !== edit) return;
              if (reason === 'release') editActions.current.finishEdit(true);
              else editActions.current.closePicker();
            },
          });
        },
        onKeyDown: (event) => {
          if (RANGE_KEYS.has(event.key)) beginEdit('keyboard', event.currentTarget);
        },
        onKeyUp: (event) => {
          const edit = editRef.current;
          if (
            RANGE_KEYS.has(event.key) &&
            edit?.kind === 'keyboard' &&
            edit.input === event.currentTarget
          ) {
            finishEdit(true);
          }
        },
        onBlur: (event) => {
          if (
            editRef.current?.kind === 'keyboard' &&
            editRef.current.input === event.currentTarget
          ) {
            finishEdit(true);
          }
        },
      }
    : undefined;

  return (
    <HostSurfacePortal
      session={surface}
      container={modal}
      role="dialog"
      ariaLabel="Color picker"
      className="z-[10000] w-60 rounded-md border border-app-border bg-app-menu p-3 text-role-body text-app-text shadow-xl"
    >
      <div
        className="mb-3 h-9 rounded border border-app-border"
        style={{ backgroundColor: visibleColor }}
      />
      <PresetPalette
        firstPresetRef={firstPresetRef}
        onChange={(next) => {
          if (!projectEdit || (!closedRef.current && next !== normalizedValue)) onChange(next);
        }}
      />
      <ColorSlider
        label="Hue"
        value={hsl.h}
        maximum={359}
        interaction={interaction}
        onChange={(h) => updateHsl({ h })}
      />
      <ColorSlider
        label="Saturation"
        value={hsl.s}
        maximum={100}
        interaction={interaction}
        onChange={(s) => updateHsl({ s })}
      />
      <ColorSlider
        label="Lightness"
        value={hsl.l}
        maximum={100}
        interaction={interaction}
        onChange={(l) => updateHsl({ l })}
        last
      />
      <label className="flex items-center gap-2">
        <span>Hex</span>
        <input
          aria-label="Hex color"
          data-history-scope={projectEdit ? 'project' : undefined}
          value={draftHex}
          maxLength={7}
          spellCheck={false}
          className="min-w-0 flex-1 rounded border border-app-border bg-app-input px-2 py-1 font-mono text-app-text outline-none focus:border-app-accent"
          onInput={(event) => {
            const next = event.currentTarget.value.toLowerCase();
            const valid = HEX_COLOR.test(next);
            if (projectEdit) {
              const edit = beginEdit('hex', event.currentTarget);
              if (!edit) return;
              edit.color = valid ? next : undefined;
            } else if (valid) {
              onChange(next);
            }
            setDraftHex(next);
          }}
          onBlur={() => {
            if (projectEdit && editRef.current?.kind === 'hex') finishEdit(true);
            else setDraftHex(normalizedValue);
          }}
          onKeyDown={(event) => {
            if ((projectEdit || modal) && event.key === 'Enter' && !event.nativeEvent.isComposing) {
              event.preventDefault();
              if (editRef.current?.kind === 'hex') finishEdit(true);
            }
          }}
        />
      </label>
    </HostSurfacePortal>
  );
}

interface ColorPickerButtonProps {
  value: string;
  onChange: (value: string) => void;
  projectEdit?: boolean;
  onGestureComplete?: (context: { initialValue: string; finalValue: string }) => void;
  ariaLabel: string;
  id?: string;
  title?: string;
  className?: string;
  style?: CSSProperties;
}

export default function ColorPickerButton({
  value,
  onChange,
  projectEdit,
  onGestureComplete,
  ariaLabel,
  id,
  title,
  className = 'h-6 w-7 rounded border border-app-border',
  style,
}: ColorPickerButtonProps): ReactElement {
  const triggerRef: RefObject<HTMLButtonElement | null> = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const focusOnOpen = useRef(false);
  const [anchor, setAnchor] = useState<ColorPickerAnchorRect | null>(null);
  const initialValueRef = useRef<string | null>(null);
  const latestValueRef = useRef<string | null>(null);

  const handleChange = useCallback(
    (nextValue: string) => {
      latestValueRef.current = nextValue;
      onChange(nextValue);
    },
    [onChange],
  );

  const close = useCallback(() => {
    setOpen(false);
    const initial = initialValueRef.current;
    const final = latestValueRef.current ?? value;
    if (
      onGestureComplete &&
      initial !== null &&
      final !== null &&
      normalizeHex(initial) !== normalizeHex(final)
    ) {
      onGestureComplete({ initialValue: initial, finalValue: final });
    }
  }, [onGestureComplete, value]);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        id={id}
        aria-label={ariaLabel}
        aria-haspopup="dialog"
        aria-expanded={open}
        title={title}
        className={cn('cursor-pointer', className)}
        style={{ backgroundColor: normalizeHex(value), ...style }}
        onMouseDown={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation();
          if (open) {
            close();
            return;
          }
          focusOnOpen.current = event.detail === 0;
          initialValueRef.current = value;
          latestValueRef.current = value;
          const rect = event.currentTarget.getBoundingClientRect();
          setAnchor({ left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom });
          setOpen(true);
        }}
      />
      <ColorPickerPopover
        open={open}
        value={value}
        anchor={anchor}
        anchorElement={triggerRef.current}
        projectEdit={projectEdit}
        focusOnOpen={focusOnOpen.current}
        onChange={handleChange}
        onClose={close}
      />
    </>
  );
}
