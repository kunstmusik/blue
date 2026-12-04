import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from 'react';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { ChevronDown, Plus, Square } from 'lucide-react';
import type {
  ClipCellSnapshot,
  ClipSceneSnapshot,
  ClipsPatch,
} from '../../../../shared/project-editor';
import { clipsPatchActionLabel } from '../../../../shared/project-editor';
import { getProjectDocumentRevision, useProjectStore } from '../../../stores/project-store';
import {
  PopoutDropdownMenuPortal,
  navigatePopoutMenu,
  portalEventIsolationProps,
} from '../../../hooks/host-portals';
import { useHostDocument } from '../../../hooks/use-host-document';
import ClipDestinationDialog from './clips/ClipDestinationDialog';
import ClipMetadataDialog from './clips/ClipMetadataDialog';
import ScenePlacementDialog from './clips/ScenePlacementDialog';
import { ClipsDialog, clipButton } from './clips/ClipsDialog';
import { ClipsMenuItem } from './clips/ClipsMenuItem';
import {
  captureClipsContext,
  clipCellAt,
  clipCellName,
  clipTrackColumns,
  clipTrackRef,
  commitClipsPatch,
  expectedClipCell,
  type ClipsContext,
  type ClipColumn,
} from './clips/clip-commands';

type GridTarget = { sceneId: string; groupId?: string; trackId?: string };
type Action = { label: string; run: (context: ClipsContext) => void; disabledReason?: string };
type Dialog =
  | {
      kind: 'edit' | 'duplicate' | 'place';
      target: GridTarget;
      context: ClipsContext;
      clipId?: string;
    }
  | {
      kind: 'confirm';
      target: GridTarget;
      context: ClipsContext;
      command: ClipsPatch;
      label: string;
      description: string;
    };

function targetKey(target: GridTarget) {
  return JSON.stringify([target.sceneId, target.groupId, target.trackId]);
}

function GridActions({
  label,
  children,
  actions,
  selected,
  onFocus,
  navigate,
  color,
}: {
  label: string;
  children: ReactNode;
  actions: Action[];
  selected: boolean;
  onFocus: () => void;
  navigate: (e: KeyboardEvent<HTMLButtonElement>) => void;
  color?: string;
}) {
  const host = useHostDocument();
  const [context, setContext] = useState<ClipsContext | null>(null);
  return (
    <DropdownMenu.Root
      modal={false}
      open={!!context}
      onOpenChange={(open) => setContext(open ? captureClipsContext() : null)}
    >
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          tabIndex={selected ? 0 : -1}
          aria-label={label}
          className="flex min-h-10 w-full items-center gap-2 rounded border border-app-border bg-app-surface px-2 py-1.5 text-left text-role-body hover:bg-app-hover focus-visible:outline-2 focus-visible:outline-app-focus"
          style={color ? { borderLeftColor: color, borderLeftWidth: 4 } : undefined}
          onFocus={onFocus}
          onPointerDown={(event) => event.currentTarget.focus()}
          onKeyDown={(e) => {
            if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
              e.preventDefault();
              setContext(captureClipsContext());
            } else navigate(e);
          }}
          onContextMenu={(e) => {
            e.preventDefault();
            e.currentTarget.focus();
            setContext(captureClipsContext());
          }}
        >
          {children}
          <ChevronDown
            size={12}
            aria-hidden="true"
            className="ml-auto shrink-0 text-app-text-muted"
          />
        </button>
      </DropdownMenu.Trigger>
      {host && context && (
        <PopoutDropdownMenuPortal>
          <DropdownMenu.Content
            className="editor-context-menu"
            onKeyDownCapture={navigatePopoutMenu}
            align="start"
            sideOffset={2}
            {...portalEventIsolationProps}
          >
            {actions.map((action) => (
              <ClipsMenuItem
                key={action.label}
                as={DropdownMenu.Item}
                label={action.label}
                disabledReason={action.disabledReason}
                onSelect={() => action.run(context)}
              />
            ))}
          </DropdownMenu.Content>
        </PopoutDropdownMenuPortal>
      )}
    </DropdownMenu.Root>
  );
}

export default function ClipsPanel() {
  const sessionId = useProjectStore((s) => s.sessionId);
  const documentId = useProjectStore((s) => s.documentId);
  const replacedFocus = useRef<Element | null>(null);
  return <ClipsGrid key={JSON.stringify([sessionId, documentId])} replacedFocus={replacedFocus} />;
}

function ClipsGrid({ replacedFocus }: { replacedFocus: RefObject<Element | null> }) {
  const scenes = useProjectStore((s) => s.clips.scenes);
  const groups = useProjectStore((s) => s.score.layerGroups);
  const loaded = useProjectStore((s) => s.loaded);
  const columns = clipTrackColumns(groups);
  const section = useRef<HTMLElement>(null);
  const createButton = useRef<HTMLButtonElement>(null);
  const lastFocused = useRef<Element | null>(null);
  const [selection, select] = useState<GridTarget | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const active = useRef(true);
  const [beforeCreation, setBeforeCreation] = useState<Set<string> | null>(null);
  const priorScenes = useRef(scenes);
  const restoreFocus = useRef(false);
  const focusTarget = useCallback((target: GridTarget | null) => {
    const host = section.current;
    const button =
      target &&
      Array.from(
        host?.querySelectorAll<HTMLButtonElement>('[data-grid-target] > button') ?? [],
      ).find((b) => b.parentElement?.dataset.gridTarget === targetKey(target));
    (button || createButton.current)?.focus();
  }, []);
  const chosenScene = scenes.find((s) => s.id === selection?.sceneId) ?? scenes[0];
  const chosenColumn = columns.find(
    (c) => c.groupId === selection?.groupId && c.trackId === selection?.trackId,
  );
  const chosen = chosenScene
    ? { sceneId: chosenScene.id, groupId: chosenColumn?.groupId, trackId: chosenColumn?.trackId }
    : null;

  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
      const focused = lastFocused.current;
      const host = focused?.ownerDocument;
      if (host?.hasFocus() && host.activeElement === focused) replacedFocus.current = focused;
    };
  }, [replacedFocus]);
  useLayoutEffect(() => {
    const previous = replacedFocus.current;
    replacedFocus.current = null;
    const host = section.current?.ownerDocument;
    if (
      loaded &&
      previous &&
      !previous.isConnected &&
      previous.ownerDocument === host &&
      host.activeElement === host.body
    )
      focusTarget(chosen);
  }, [chosen, focusTarget, loaded, replacedFocus]);
  useLayoutEffect(() => {
    const created = beforeCreation && scenes.find((s) => !beforeCreation.has(s.id));
    const previous = priorScenes.current;
    priorScenes.current = scenes;
    if (created) {
      setBeforeCreation(null);
      focusTarget({ sceneId: created.id });
      return;
    }

    let target: GridTarget | null;
    if (selection && !scenes.some((s) => s.id === selection.sceneId)) {
      const index = previous.findIndex((s) => s.id === selection.sceneId);
      const neighbor = scenes[Math.min(Math.max(index, 0), scenes.length - 1)];
      target = neighbor ? { sceneId: neighbor.id } : null;
    } else if (selection?.trackId && !chosenColumn) {
      target = { sceneId: selection.sceneId };
    } else {
      return;
    }

    select(target);
    const focused = lastFocused.current;
    const host = section.current?.ownerDocument;
    if (
      !dialog &&
      host?.hasFocus() &&
      focused?.ownerDocument === host &&
      !focused.isConnected &&
      host.activeElement === host.body
    )
      focusTarget(target);
  }, [
    beforeCreation,
    scenes,
    selection,
    dialog,
    chosenColumn?.groupId,
    chosenColumn?.trackId,
    focusTarget,
  ]);

  function dismiss() {
    restoreFocus.current = true;
    setDialog(null);
  }
  useLayoutEffect(() => {
    if (!dialog && restoreFocus.current) {
      restoreFocus.current = false;
      focusTarget(chosen);
    }
  }, [dialog, chosen, focusTarget]);
  async function submit(context: ClipsContext, command: ClipsPatch) {
    setDialog(null);
    setBusy(true);
    setError('');
    const creating = command.type === 'createScene' || command.type === 'duplicateScene';
    try {
      await commitClipsPatch(
        context,
        command,
        clipsPatchActionLabel(command),
        undefined,
        () => active.current,
      );
      if (creating && active.current) setBeforeCreation(new Set(scenes.map((s) => s.id)));
    } catch (cause) {
      if (active.current) {
        setError(cause instanceof Error ? cause.message : String(cause));
      }
    } finally {
      if (active.current) setBusy(false);
    }
  }
  function navigate(e: KeyboardEvent<HTMLButtonElement>, row: number, column: number) {
    let nextRow = row,
      nextColumn = column;
    switch (e.key) {
      case 'ArrowLeft':
        nextColumn--;
        break;
      case 'ArrowRight':
        nextColumn++;
        break;
      case 'ArrowUp':
        nextRow--;
        break;
      case 'ArrowDown':
        nextRow++;
        break;
      case 'Home':
        nextColumn = -1;
        break;
      case 'End':
        nextColumn = columns.length - 1;
        break;
      default:
        return;
    }
    e.preventDefault();
    const dest = scenes[Math.max(0, Math.min(scenes.length - 1, nextRow))]!;
    const track = columns[Math.max(-1, Math.min(columns.length - 1, nextColumn))];
    focusTarget({ sceneId: dest.id, groupId: track?.groupId, trackId: track?.trackId });
  }
  function actions(
    scene: ClipSceneSnapshot,
    row: number,
    column?: ClipColumn,
    cell?: ClipCellSnapshot,
  ): Action[] {
    const target = { sceneId: scene.id, groupId: column?.groupId, trackId: column?.trackId };
    const open = (kind: 'edit' | 'duplicate' | 'place', context: ClipsContext) =>
      setDialog({ kind, context, target, clipId: cell?.kind === 'clip' ? cell.clipId : undefined });
    const confirm = (
      context: ClipsContext,
      command: ClipsPatch,
      label: string,
      description: string,
    ) => setDialog({ kind: 'confirm', context, target, command, label, description });
    if (!column)
      return [
        { label: 'Edit scene', run: (c) => open('edit', c) },
        {
          label: 'Duplicate scene',
          run: (c) => void submit(c, { type: 'duplicateScene', sceneId: scene.id }),
        },
        {
          label: 'Move up',
          disabledReason: row === 0 ? 'This is the first scene.' : undefined,
          run: (c) =>
            void submit(c, {
              type: 'moveScene',
              sceneId: scene.id,
              beforeSceneId: scenes[row - 1]!.id,
            }),
        },
        {
          label: 'Move down',
          disabledReason: row === scenes.length - 1 ? 'This is the last scene.' : undefined,
          run: (c) =>
            void submit(c, {
              type: 'moveScene',
              sceneId: scene.id,
              beforeSceneId: scenes[row + 2]?.id ?? null,
            }),
        },
        {
          label: 'Place in Score',
          run: (c) => open('place', c),
        },
        {
          label: 'Delete scene',
          run: (c) =>
            confirm(
              c,
              { type: 'removeScene', sceneId: scene.id },
              'Delete scene',
              scene.cells.length
                ? `Delete “${scene.name}” and its slots (${scene.cells.map(clipCellName).join(', ')})?`
                : `Delete “${scene.name}”?`,
            ),
        },
      ];
    const slot = (c: ClipsContext) => ({
      sceneId: scene.id,
      track: clipTrackRef(column, c),
      expected: expectedClipCell(cell),
    });
    const result: Action[] = [];
    if (cell?.kind === 'clip')
      result.push(
        { label: 'Edit clip', run: (c) => open('edit', c) },
        { label: 'Duplicate clip', run: (c) => open('duplicate', c) },
        { label: 'Place in Score', run: (c) => open('place', c) },
      );
    if (cell?.kind !== 'stop')
      result.push({
        label: 'Set Stop',
        run: (c) => {
          const patch = { type: 'setStop' as const, ...slot(c) };
          if (cell)
            confirm(
              c,
              patch,
              'Set Stop',
              `Replace ${clipCellName(cell)} with Stop on ${column.groupName} / ${column.trackName}?`,
            );
          else void submit(c, patch);
        },
      });
    if (cell)
      result.push({
        label: 'Clear slot',
        run: (c) =>
          confirm(
            c,
            { type: 'clearCell', ...slot(c) },
            'Clear slot',
            'Clear ' +
              clipCellName(cell) +
              ' in ' +
              scene.name +
              ' on ' +
              column.groupName +
              ' / ' +
              column.trackName +
              '?',
          ),
      });
    return result;
  }
  const dialogScene = scenes.find((s) => s.id === dialog?.target.sceneId);
  const dialogColumn = columns.find(
    (c) => c.groupId === dialog?.target.groupId && c.trackId === dialog?.target.trackId,
  );
  const dialogCell =
    dialogScene && dialogColumn ? clipCellAt(dialogScene, dialogColumn) : undefined;
  const dialogValid =
    dialog &&
    dialogScene &&
    (!dialog.target.trackId || dialogColumn) &&
    (dialog.kind === 'confirm' ||
      !dialog.clipId ||
      (dialogCell?.kind === 'clip' && dialogCell.clipId === dialog.clipId));
  const stale = dialog && dialog.context.revision !== getProjectDocumentRevision();
  useLayoutEffect(() => {
    if (dialog && dialog.kind !== 'place' && (!dialogValid || stale)) {
      restoreFocus.current = true;
      setDialog(null);
      setError('The project changed. Reopen the action to use the current scene and Track.');
    }
  }, [dialog, dialogValid, stale]);
  function addTrack() {
    const empty = groups.find((g) => g.groupType === 'track' && !g.layers.length);
    const store = useProjectStore.getState();
    if (empty) store.addLayer(empty.groupId, 0);
    else
      void store.applyProjectDocumentPatch(
        { score: { type: 'addLayerGroup', groupType: 'track' } },
        { label: 'Add Track Layer' },
      );
  }

  return (
    <section
      ref={section}
      aria-label="Clips panel"
      onFocusCapture={(event) => {
        // React also reports focus in this panel's portaled menus and dialogs.
        lastFocused.current = event.target;
      }}
      onBlurCapture={(event) => {
        if (event.relatedTarget && lastFocused.current === event.target) lastFocused.current = null;
      }}
      className="flex h-full min-h-0 flex-col bg-app-bg text-app-text"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-app-border bg-app-surface-strong px-3 py-2">
        <button
          className={clipButton + ' inline-flex items-center gap-1 aria-disabled:opacity-50'}
          ref={createButton}
          disabled={!loaded}
          aria-disabled={busy || undefined}
          onClick={() => {
            if (busy) return;
            const c = captureClipsContext();
            if (c) void submit(c, { type: 'createScene' });
          }}
        >
          <Plus size={14} aria-hidden="true" />
          Create Scene
        </button>
        {!columns.length && (
          <button className={clipButton} disabled={!loaded} onClick={addTrack}>
            Add Track Layer
          </button>
        )}
      </div>
      {error && (
        <p role="alert" className="px-3 py-1 text-role-body text-app-danger">
          {error}
        </p>
      )}
      {!columns.length && (
        <p className="px-3 pt-2 text-role-body text-app-text-muted">
          Add a Track Layer to give scenes a clip destination.
        </p>
      )}
      {!scenes.length && (
        <p className="px-3 py-2 text-role-body text-app-text-muted">
          Create a scene to organize clips across Tracks. Projects saved with scenes require Blue
          3.1 or later for editing.
        </p>
      )}
      <div className="min-h-0 flex-1 overflow-auto p-2">
        <table
          role="grid"
          aria-label="Clips"
          className="border-separate border-spacing-1 text-left"
        >
          <thead className="sticky top-0 z-10 bg-app-bg">
            <tr>
              <th scope="col" className="sticky left-0 min-w-32 bg-app-bg px-2 text-role-body">
                Scene
              </th>
              {columns.map((c) => (
                <th
                  scope="col"
                  key={JSON.stringify([c.groupId, c.trackId])}
                  className="min-w-36 px-2 pb-1"
                >
                  <span className="block text-role-callout text-app-text-muted">{c.groupName}</span>
                  <span className="text-role-body">{c.trackName}</span>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {scenes.map((s, row) => {
              const rowTarget = { sceneId: s.id };
              return (
                <tr key={s.id}>
                  <th
                    scope="row"
                    className="sticky left-0 bg-app-bg"
                    data-grid-target={targetKey(rowTarget)}
                  >
                    <GridActions
                      label={s.name + ', scene actions'}
                      actions={actions(s, row)}
                      selected={chosen?.sceneId === s.id && !chosenColumn}
                      navigate={(e) => navigate(e, row, -1)}
                      onFocus={() => select(rowTarget)}
                      color={s.color}
                    >
                      {s.name}
                    </GridActions>
                  </th>
                  {columns.map((c, col) => {
                    const target = { sceneId: s.id, groupId: c.groupId, trackId: c.trackId };
                    const cell = clipCellAt(s, c);
                    const name = clipCellName(cell);
                    const mode =
                      cell?.kind === 'clip'
                        ? cell.mode === 'loop'
                          ? 'Loop'
                          : 'One-shot'
                        : undefined;
                    return (
                      <td key={targetKey(target)} data-grid-target={targetKey(target)}>
                        <GridActions
                          label={[
                            s.name,
                            c.groupName + ' / ' + c.trackName,
                            cell?.kind === 'clip' ? 'Clip ' + name : name,
                            mode,
                          ]
                            .filter(Boolean)
                            .join(', ')}
                          actions={actions(s, row, c, cell)}
                          selected={chosen != null && targetKey(chosen) === targetKey(target)}
                          onFocus={() => select(target)}
                          navigate={(e) => navigate(e, row, col)}
                          color={cell?.kind === 'clip' ? cell.color : undefined}
                        >
                          {cell?.kind === 'stop' && (
                            <Square size={11} fill="currentColor" aria-hidden="true" />
                          )}
                          <span className={cell ? '' : 'text-app-text-muted'}>
                            {name}
                            {mode && (
                              <small className="block text-role-callout text-app-text-muted">
                                {mode} · {cell?.kind === 'clip' && cell.durationBeats} beats
                              </small>
                            )}
                          </span>
                        </GridActions>
                      </td>
                    );
                  })}
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      {dialog?.kind === 'place' && (
        <ScenePlacementDialog
          key={targetKey(dialog.target)}
          sceneId={dialog.target.sceneId}
          clipId={dialog.clipId}
          onClose={dismiss}
        />
      )}
      {dialog &&
        dialogScene &&
        dialogValid &&
        (dialog.kind === 'confirm' ? (
          <ClipsDialog
            title={dialog.label + '?'}
            onClose={dismiss}
            action={dialog.label}
            destructive
            onAccept={() => {
              restoreFocus.current = true;
              void submit(dialog.context, dialog.command);
            }}
          >
            <p>{dialog.description}</p>
          </ClipsDialog>
        ) : dialog.kind === 'edit' ? (
          <ClipMetadataDialog
            scene={dialogScene}
            column={dialogColumn}
            clip={dialogCell?.kind === 'clip' ? dialogCell : undefined}
            context={dialog.context}
            onClose={dismiss}
            onApply={(cmd) => {
              restoreFocus.current = true;
              void submit(dialog.context, cmd);
            }}
          />
        ) : dialog.kind === 'duplicate' && dialogColumn && dialog.clipId ? (
          <ClipDestinationDialog
            source={{
              kind: 'duplicate',
              sceneId: dialogScene.id,
              clipId: dialog.clipId,
              track: clipTrackRef(dialogColumn, dialog.context),
            }}
            onClose={dismiss}
          />
        ) : null)}
    </section>
  );
}
