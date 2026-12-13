import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Check, ArrowRight } from 'lucide-react';
import { Effect, Element, type StereoPanMode } from '@blue/data';
import type {
  EffectEditorRequest,
  EffectEditorSnapshot,
  EffectEditablePatch,
  MixerChainEntrySnapshot,
  MixerChainKind,
  MixerChannelSnapshot,
  MixerEffectEntrySnapshot,
  MixerPannerParameterId,
  MixerSendEntrySnapshot,
  MixerSnapshot,
  ProjectEffectRef,
  UdoDefinitionSnapshot,
} from '../../../../../shared/project-editor';
import {
  getLibraryTransferSourceType,
  type LibraryBrowseNode,
} from '../../../../../shared/unified-library';
import {
  applyEffectEditablePatchToEffect,
  createEffectEditorSnapshot,
} from '../../../../../shared/project-editor';
import {
  getValidOutputTargets,
  getValidSendTargets,
  validateOutputTarget,
  validateSendTarget,
  type MixerRoutingIssue,
} from '../../../../../shared/mixer-routing-validation';
import { cn } from '../../../../lib/cn';
import EffectEditorPanel from '../../../effect-editor/EffectEditorPanel';
import { createDefaultEffectXml } from '../../../../utils/program-settings-defaults';
import EffectsChainContextMenu from './EffectsChainContextMenu';
import { LibraryBlockDropMarker, LibraryDropZone } from '../../../libraries/LibraryDropMarker';
import { useLibraryStore } from '../../../../stores/library-store';
import {
  useProjectStore,
  getProjectDocumentId,
  getProjectDocumentRevision,
} from '../../../../stores/project-store';
import { registerHistoryEditorSettlement } from '../../../../lib/history-scope-router';
import { isTextEditingTarget } from '../../../../hooks/use-keyboard-shortcuts';
import { ProjectLibraryDragSource } from '../../../libraries/ProjectLibraryDragSource';
import { PopoutContextMenuPortal, PopoutDropdownMenuPortal } from '../../../../hooks/host-portals';
import { useHostDocument } from '../../../../hooks/use-host-document';
import { meterStore } from '../../../../stores/meter-store';
import { AppSelect } from '../../../AppSelect';
import { MeterCanvas } from './MeterCanvas';
import { MeterScaleRuler } from './MeterScaleRuler';
import { MixerSendDestinationDialog, MixerSendEditorDialog } from './MixerSendDialogs';
import { nextMixerGestureSequence } from './mixer-gesture-sequence';
import { MixerLevelSlider } from './MixerLevelSlider';
import { MixerPanSlider } from './MixerPanSlider';
import { METER_PROFILES, type MeterProfileKey } from './meter-profiles';

export const PeakReadout = React.memo(function PeakReadout({
  stripId,
}: {
  stripId: string;
}): React.ReactElement {
  const numericPeak = useSyncExternalStore(
    useCallback((cb) => meterStore.subscribeStrip(stripId, cb), [stripId]),
    () => meterStore.getNumericPeak(stripId),
  );
  const isClipped = useSyncExternalStore(
    useCallback((cb) => meterStore.subscribeStrip(stripId, cb), [stripId]),
    () => meterStore.getIsClipped(stripId),
  );

  const handleClick = useCallback(() => {
    meterStore.clearStrip(stripId);
  }, [stripId]);

  return (
    <button
      type="button"
      className={cn(
        'mixer-peak-readout text-role-subheadline font-mono px-1 py-0.5 my-0.5 rounded cursor-pointer select-none text-center min-w-[36px] transition-colors',
        isClipped
          ? 'bg-red-900/80 text-red-200 font-bold border border-red-500/70'
          : 'bg-blue-surface/70 text-blue-muted hover:text-blue-text hover:bg-blue-surface border border-blue-border/40',
      )}
      onClick={handleClick}
      title="Held peak in dBFS (Click to clear)"
      aria-label={`Held peak readout ${numericPeak} dBFS${isClipped ? ' clipped' : ''}`}
    >
      {numericPeak}
    </button>
  );
});

interface StripMeterAreaProps {
  stripId: string;
  isMaster: boolean;
  height: number;
  profileKey?: MeterProfileKey;
  onSelectProfile: (key: MeterProfileKey) => void;
  onDisableMeters?: () => void;
}

const StripMeterArea = React.memo(function StripMeterArea({
  stripId,
  isMaster,
  height,
  profileKey,
  onSelectProfile,
  onDisableMeters,
}: StripMeterAreaProps): React.ReactElement {
  const [open, setOpen] = useState(false);
  const [menuPoint, setMenuPoint] = useState({ x: 0, y: 0 });

  const handleClear = useCallback(() => {
    meterStore.clearStrip(stripId);
  }, [stripId]);

  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    setMenuPoint({ x: e.clientX, y: e.clientY });
    setOpen(true);
  }, []);

  return (
    <>
      <div
        className="mixer-strip-meter-area flex flex-row items-center gap-[1px] cursor-pointer"
        onContextMenu={handleContextMenu}
      >
        <MeterScaleRuler height={height} profileKey={profileKey} />
        <MeterCanvas
          height={height}
          stripId={stripId}
          isMaster={isMaster}
          profileKey={profileKey}
        />
      </div>
      {open && (
        <DropdownMenu.Root open={true} onOpenChange={setOpen}>
          <DropdownMenu.Trigger asChild>
            <div
              style={{
                position: 'fixed',
                left: menuPoint.x,
                top: menuPoint.y,
                width: 1,
                height: 1,
                pointerEvents: 'none',
              }}
            />
          </DropdownMenu.Trigger>
          <PopoutDropdownMenuPortal>
            <DropdownMenu.Content className="editor-context-menu" align="start">
              <DropdownMenu.Item className="editor-context-menu__item" onSelect={handleClear}>
                Clear Meter
              </DropdownMenu.Item>
              {onDisableMeters && (
                <DropdownMenu.Item className="editor-context-menu__item" onSelect={onDisableMeters}>
                  Disable Meters
                </DropdownMenu.Item>
              )}
              <DropdownMenu.Separator className="editor-context-menu__separator" />
              <DropdownMenu.Label className="editor-context-menu__label px-2 py-1 text-role-subheadline font-semibold text-blue-muted">
                Meter Profile
              </DropdownMenu.Label>
              {Object.values(METER_PROFILES).map((p) => {
                const isSelected = p.key === (profileKey ?? 'peak-rms-mixing-plus-6');
                return (
                  <DropdownMenu.CheckboxItem
                    key={p.key}
                    className="editor-context-menu__item"
                    checked={isSelected}
                    onSelect={() => onSelectProfile(p.key)}
                    aria-label={`${p.label}. ${p.description}`}
                    title={p.description}
                  >
                    <span>{p.label}</span>
                    <DropdownMenu.ItemIndicator className="editor-context-menu__item-indicator">
                      <Check size={12} strokeWidth={2.5} />
                    </DropdownMenu.ItemIndicator>
                  </DropdownMenu.CheckboxItem>
                );
              })}
            </DropdownMenu.Content>
          </PopoutDropdownMenuPortal>
        </DropdownMenu.Root>
      )}
    </>
  );
});

const BLUE_MIXER_EFFECT_DRAG_MIME = 'application/x-blue-mixer-effect';

export interface MixerChainSelection {
  readonly channelId: string;
  readonly chain: MixerChainKind;
  readonly entryId: string;
}

const MIXER_SLIDER_WIDTH = 32;
const MIXER_TRACK_W = 4;
const MIXER_THUMB_R = 7;
const MIXER_SLIDER_MIN_H = 60;

const EMPTY_CHANNELS: MixerChannelSnapshot[] = [];

function readProjectUdos(): readonly UdoDefinitionSnapshot[] {
  return typeof useProjectStore.getState === 'function'
    ? useProjectStore.getState().projectUdos
    : [];
}

interface ChannelStripProps {
  mixer?: MixerSnapshot;
  channel: MixerChannelSnapshot;
  unnamedDisplayName?: string;
  isMaster: boolean;
  isSubChannel: boolean;
  onPatch: (patch: Record<string, unknown>) => void;
  projectSessionId: number;
  projectRevision?: number;
  getMixer?: () => MixerSnapshot;
  getProjectRevision?: () => number;
  mixerEnabled?: boolean;
  enableMeters?: boolean;
  meterProfileKey?: MixerSnapshot['meterProfileKey'];
  validOutputTargets?: MixerChannelSnapshot[];
  outputRoutingWarning?: MixerRoutingIssue | null;
  onOpenEffectInterface: (request: EffectEditorRequest) => void;
  onRemoveSubChannel?: (channelId: string) => void;
  selection?: MixerChainSelection | null;
  onSelectionChange?: (selection: MixerChainSelection | null) => void;
  projectEffectNodes?: readonly LibraryBrowseNode[];
  renderMeter?: boolean;
  panningEnabled?: boolean;
}

type SerializedEffectEditorSnapshot = EffectEditorSnapshot & { effectXml: string };

interface EffectDialogState {
  mode: 'create' | 'edit';
  chain: MixerChainKind;
  entryId: string;
  snapshot: SerializedEffectEditorSnapshot;
}

function getLevelDisplay(level: number): string {
  return `${level.toFixed(2)} dB`;
}

function buildEffectRequest(
  channelId: string,
  entry: MixerEffectEntrySnapshot,
): EffectEditorRequest {
  return entry.projectRef
    ? { ownerType: 'project', effectId: entry.entryId, projectRef: entry.projectRef }
    : entry.libraryRef
      ? { ownerType: 'library', effectId: entry.entryId, libraryRef: entry.libraryRef }
      : {
          ownerType: 'project',
          effectId: entry.entryId,
          projectRef: { channelId, chain: 'pre' as MixerChainKind, entryId: entry.entryId },
        };
}

function createProjectEffectSnapshotFromXml(
  effectXml: string,
  entryId: string,
  projectRef: ProjectEffectRef,
  projectUdos: readonly UdoDefinitionSnapshot[],
): SerializedEffectEditorSnapshot {
  const effect = Effect.loadFromXML(Element.parse(effectXml));
  return createEffectEditorSnapshot(effect, entryId, 'project', {
    projectRef,
    projectUdos: [...projectUdos],
  });
}

function applyEffectPatchToSnapshot(
  snapshot: SerializedEffectEditorSnapshot,
  patch: EffectEditablePatch,
  projectUdos: readonly UdoDefinitionSnapshot[],
): SerializedEffectEditorSnapshot {
  const effect = Effect.loadFromXML(Element.parse(snapshot.effectXml));
  applyEffectEditablePatchToEffect(effect, patch);
  return createEffectEditorSnapshot(effect, snapshot.effectId, snapshot.ownerType, {
    projectRef: snapshot.projectRef,
    libraryRef: snapshot.libraryRef,
    projectUdos: snapshot.ownerType === 'project' ? [...projectUdos] : [],
  });
}

function ChainEntry({ entry }: { entry: MixerChainEntrySnapshot }): React.ReactElement {
  if (entry.kind === 'send') {
    return (
      <div className={cn('mixer-chain-entry', !entry.enabled && 'mixer-chain-entry--disabled')}>
        <span className="mixer-chain-entry__send-icon">S</span>
        <span className="mixer-chain-entry__name">{entry.sendChannel}</span>
      </div>
    );
  }
  return (
    <div className={cn('mixer-chain-entry', !entry.enabled && 'mixer-chain-entry--disabled')}>
      <span className="mixer-chain-entry__name">{entry.name || 'Unnamed'}</span>
    </div>
  );
}

function ChainList({
  label,
  entries,
  channel,
  chain,
  isMaster,
  onPatch,
  onAddNewEffect,
  onAddSend,
  onOpenEffectInterface,
  onOpenSendEditor,
  onOpenEditEffectDialog,
  projectSessionId,
  projectRevision,
  getProjectRevision,
  selection,
  onSelectionChange,
  projectEffectNodes,
}: {
  label: string;
  entries: MixerChainEntrySnapshot[];
  channel: MixerChannelSnapshot;
  chain: MixerChainKind;
  isMaster: boolean;
  onPatch: (patch: Record<string, unknown>) => void;
  onAddNewEffect: (chain: MixerChainKind) => void;
  onAddSend: (chain: MixerChainKind, opener: HTMLDivElement | null) => void;
  onOpenEffectInterface: (entry: MixerEffectEntrySnapshot) => void;
  onOpenSendEditor: (entry: MixerSendEntrySnapshot, chain: MixerChainKind) => void;
  onOpenEditEffectDialog: (entry: MixerEffectEntrySnapshot, chain: MixerChainKind) => void;
  projectSessionId: number;
  projectRevision?: number;
  getProjectRevision?: () => number;
  selection: MixerChainSelection | null;
  onSelectionChange: (selection: MixerChainSelection | null) => void;
  projectEffectNodes: readonly LibraryBrowseNode[];
}): React.ReactElement {
  const selectedIndex =
    selection?.channelId === channel.id && selection.chain === chain
      ? entries.findIndex((entry) => entry.entryId === selection.entryId)
      : -1;
  const libraryEffectAvailable = useLibraryStore((state) =>
    state.clipboard ? getLibraryTransferSourceType(state.clipboard.source) === 'effect' : false,
  );
  const transferLibraryItem = useLibraryStore((state) => state.transferToProject);
  const captureClipboard = useLibraryStore((state) => state.captureClipboard);
  const chainRevision = useMemo(
    () => entries.map((candidate) => candidate.entryId).join(':'),
    [entries],
  );
  const libraryTargetChannelId = channel.id;
  const listRef = useRef<HTMLDivElement>(null);
  const resolveRevision = useCallback(
    () => (getProjectRevision ? getProjectRevision() : (projectRevision ?? 0)),
    [getProjectRevision, projectRevision],
  );
  const pasteLibraryEffect = useCallback(
    (insertIndex: number) => {
      const clipboard = useLibraryStore.getState().clipboard;
      if (!clipboard || getLibraryTransferSourceType(clipboard.source) !== 'effect') return;
      void transferLibraryItem(
        { kind: 'clipboard', source: clipboard.source },
        {
          kind: 'effectChain',
          projectSessionId,
          projectRevision: resolveRevision(),
          channelId: libraryTargetChannelId,
          chain,
          insertIndex,
          chainRevision,
        },
      );
    },
    [
      chain,
      chainRevision,
      libraryTargetChannelId,
      projectSessionId,
      resolveRevision,
      transferLibraryItem,
    ],
  );

  const handleItemClick = useCallback(
    (index: number) => {
      const entry = entries[index];
      if (!entry) return;
      onSelectionChange(
        selectedIndex === index ? null : { channelId: channel.id, chain, entryId: entry.entryId },
      );
    },
    [chain, channel.id, entries, onSelectionChange, selectedIndex],
  );

  const handleItemDoubleClick = useCallback(
    (index: number) => {
      const entry = entries[index];
      if (!entry) return;
      if (entry.kind === 'effect') {
        onOpenEffectInterface(entry);
      } else {
        onOpenSendEditor(entry, chain);
      }
    },
    [entries, onOpenEffectInterface, onOpenSendEditor, chain],
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (
        !isMaster &&
        ((e.key === 'Insert' && !e.altKey) || (e.key === 'Enter' && e.altKey)) &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.shiftKey
      ) {
        e.preventDefault();
        onAddSend(chain, listRef.current);
        return;
      }
      if (
        (e.metaKey || e.ctrlKey) &&
        e.key.toLocaleLowerCase() === 'v' &&
        libraryEffectAvailable &&
        !isTextEditingTarget(e.target)
      ) {
        e.preventDefault();
        pasteLibraryEffect(selectedIndex >= 0 ? selectedIndex + 1 : entries.length);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        const next = Math.min(selectedIndex + 1, entries.length - 1);
        const entry = entries[next];
        if (entry) onSelectionChange({ channelId: channel.id, chain, entryId: entry.entryId });
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        const next = Math.max(selectedIndex - 1, 0);
        const entry = entries[next];
        if (entry) onSelectionChange({ channelId: channel.id, chain, entryId: entry.entryId });
      } else if (e.key === 'Enter' && selectedIndex >= 0) {
        handleItemDoubleClick(selectedIndex);
      }
    },
    [
      chain,
      channel.id,
      entries,
      handleItemDoubleClick,
      isMaster,
      libraryEffectAvailable,
      onAddSend,
      onSelectionChange,
      pasteLibraryEffect,
      selectedIndex,
    ],
  );

  const captureSelectedEffect = useCallback(
    (operation: 'copy' | 'cut') => {
      const selected = entries[selectedIndex];
      if (!selected || selected.kind !== 'effect') return;
      const node = projectEffectNodes.find(
        (candidate) =>
          candidate.key?.scope === 'projectOwned' &&
          candidate.key.locator.kind === 'effect' &&
          candidate.key.locator.channelId === channel.id &&
          candidate.key.locator.chain === chain &&
          candidate.key.locator.entryId === selected.entryId,
      );
      if (node) void captureClipboard(node, operation);
    },
    [captureClipboard, chain, channel.id, entries, projectEffectNodes, selectedIndex],
  );

  const handleInternalDragOver = useCallback((event: React.DragEvent<HTMLElement>) => {
    if (!event.dataTransfer.types.includes(BLUE_MIXER_EFFECT_DRAG_MIME)) return;
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = 'move';
  }, []);

  const handleInternalDrop = useCallback(
    (event: React.DragEvent<HTMLElement>) => {
      const raw = event.dataTransfer.getData(BLUE_MIXER_EFFECT_DRAG_MIME);
      if (!raw) return;
      event.preventDefault();
      event.stopPropagation();
      try {
        const source = JSON.parse(raw) as Partial<MixerChainSelection>;
        const marker = (event.target as HTMLElement).closest<HTMLElement>(
          '[data-mixer-insert-index]',
        );
        const insertIndex = Number(marker?.dataset.mixerInsertIndex ?? entries.length);
        if (
          typeof source.channelId !== 'string' ||
          (source.chain !== 'pre' && source.chain !== 'post') ||
          typeof source.entryId !== 'string' ||
          !Number.isInteger(insertIndex)
        )
          return;
        const sourceIndex =
          source.channelId === channel.id && source.chain === chain
            ? entries.findIndex((entry) => entry.entryId === source.entryId)
            : -1;
        const destinationIndex =
          sourceIndex >= 0 && sourceIndex < insertIndex ? insertIndex - 1 : insertIndex;
        if (sourceIndex === destinationIndex) return;
        onPatch({
          type: 'moveChainEntryAcrossChains',
          fromChannelId: source.channelId,
          fromChain: source.chain,
          toChannelId: channel.id,
          toChain: chain,
          entryId: source.entryId,
          index: destinationIndex,
        });
        onSelectionChange({ channelId: channel.id, chain, entryId: source.entryId });
      } catch {
        return;
      }
    },
    [chain, channel.id, entries.length, onPatch, onSelectionChange],
  );

  return (
    <div className="mixer-chain-section">
      <div className="mixer-chain-label">{label}</div>
      <EffectsChainContextMenu
        entries={entries}
        selectedIndex={selectedIndex}
        chain={chain}
        channelId={channel.id}
        isMaster={isMaster}
        onPatch={onPatch}
        onAddNewEffect={() => onAddNewEffect(chain)}
        onAddSend={() => onAddSend(chain, listRef.current)}
        onOpenEffectEditor={onOpenEffectInterface}
        onOpenSendEditor={onOpenSendEditor}
        onOpenEditEffectDialog={onOpenEditEffectDialog}
        canPasteLibraryEffect={libraryEffectAvailable}
        onPasteLibraryEffect={() =>
          pasteLibraryEffect(selectedIndex >= 0 ? selectedIndex + 1 : entries.length)
        }
        onProjectClipboardCapture={captureSelectedEffect}
      >
        <div
          className={cn(
            // Keep absolute drop-marker announcements inside this scroll area.
            'mixer-chain-list relative focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus focus-visible:ring-inset',
          )}
          ref={listRef}
          tabIndex={0}
          onKeyDown={handleKeyDown}
          role="listbox"
          aria-label={`${label} chain for ${channel.name}`}
          aria-keyshortcuts={isMaster ? undefined : 'Insert Alt+Enter'}
          onDragOverCapture={handleInternalDragOver}
          onDropCapture={handleInternalDrop}
        >
          {entries.map((entry, index) => {
            const projectNode =
              entry.kind === 'effect'
                ? (projectEffectNodes.find(
                    (candidate) =>
                      candidate.key?.scope === 'projectOwned' &&
                      candidate.key.locator.kind === 'effect' &&
                      candidate.key.locator.channelId === channel.id &&
                      candidate.key.locator.chain === chain &&
                      candidate.key.locator.entryId === entry.entryId,
                  ) ?? null)
                : null;
            return (
              <React.Fragment key={entry.entryId}>
                <div data-mixer-insert-index={index}>
                  <LibraryBlockDropMarker
                    target={{
                      kind: 'effectChain',
                      projectSessionId,
                      projectRevision: projectRevision ?? 0,
                      channelId: libraryTargetChannelId,
                      chain,
                      insertIndex: index,
                      chainRevision,
                    }}
                    resolveProjectRevision={resolveRevision}
                    label={`Insert Effect before ${entry.kind === 'effect' ? entry.name : entry.sendChannel}`}
                    pasteContextMenu={false}
                  />
                </div>
                <LibraryDropZone
                  target={{
                    kind: 'effectChain',
                    projectSessionId,
                    projectRevision: projectRevision ?? 0,
                    channelId: libraryTargetChannelId,
                    chain,
                    insertIndex: index + 1,
                    chainRevision,
                  }}
                  resolveProjectRevision={resolveRevision}
                >
                  {({ active, dropProps }) => (
                    <ProjectLibraryDragSource node={projectNode}>
                      <div
                        {...dropProps}
                        data-library-drop-target="effect-row"
                        className={cn(
                          'mixer-chain-entry-wrapper',
                          index === selectedIndex && 'mixer-chain-entry-wrapper--selected',
                          active && 'ring-1 ring-inset ring-app-accent',
                        )}
                        onClick={() => handleItemClick(index)}
                        onDoubleClick={() => handleItemDoubleClick(index)}
                        role="option"
                        aria-selected={index === selectedIndex}
                        draggable={entry.kind === 'effect'}
                        data-mixer-insert-index={index + 1}
                        onDragStart={(event) => {
                          if (entry.kind !== 'effect') return;
                          event.dataTransfer.setData(
                            BLUE_MIXER_EFFECT_DRAG_MIME,
                            JSON.stringify({
                              channelId: channel.id,
                              chain,
                              entryId: entry.entryId,
                            }),
                          );
                        }}
                      >
                        <ChainEntry entry={entry} />
                      </div>
                    </ProjectLibraryDragSource>
                  )}
                </LibraryDropZone>
              </React.Fragment>
            );
          })}
          <div className="flex min-h-8 flex-1 flex-col" data-mixer-insert-index={entries.length}>
            <LibraryBlockDropMarker
              target={{
                kind: 'effectChain',
                projectSessionId,
                projectRevision: projectRevision ?? 0,
                channelId: libraryTargetChannelId,
                chain,
                insertIndex: entries.length,
                chainRevision,
              }}
              resolveProjectRevision={resolveRevision}
              label={`Insert Effect at end of ${label} chain`}
              fillRemaining
              pasteContextMenu={false}
            />
          </div>
        </div>
      </EffectsChainContextMenu>
    </div>
  );
}

function MixerEffectEditorDialog({
  title,
  snapshot,
  onPatch,
  onConfirm,
  onCancel,
}: {
  title: string;
  snapshot: EffectEditorSnapshot;
  onPatch: (patch: EffectEditablePatch) => void;
  onConfirm: () => void;
  onCancel: () => void;
}): React.ReactElement {
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60"
      onClick={onCancel}
    >
      <div
        className="flex h-[82vh] w-[88vw] max-w-7xl flex-col overflow-hidden rounded-md border border-blue-border bg-app-input shadow-2xl"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex flex-none items-center border-b border-blue-border bg-app-surface-strong px-4 py-3">
          <div className="text-role-headline font-bold text-app-text-strong">{title}</div>
        </div>

        <div className="min-h-0 flex-1 overflow-hidden">
          <EffectEditorPanel snapshot={snapshot} onPatch={onPatch} />
        </div>

        <div className="flex flex-none items-center justify-end gap-2 border-t border-blue-border bg-app-surface-strong px-4 py-3">
          <button type="button" className="toolbar-text-button" onClick={onCancel}>
            Cancel
          </button>
          <button type="button" className="toolbar-text-button" onClick={onConfirm}>
            OK
          </button>
        </div>
      </div>
    </div>
  );
}

interface MixerChannelGesture {
  gestureId: string;
  gestureSequence: number;
  baseRevision: number;
  documentId: string;
}

export default React.memo(function ChannelStrip({
  mixer,
  channel,
  unnamedDisplayName,
  isMaster,
  isSubChannel,
  onPatch,
  projectSessionId,
  projectRevision,
  getMixer,
  getProjectRevision,
  mixerEnabled: controlledMixerEnabled,
  enableMeters: controlledEnableMeters,
  meterProfileKey: controlledMeterProfileKey,
  validOutputTargets: controlledValidOutputTargets,
  outputRoutingWarning: controlledOutputRoutingWarning,
  onOpenEffectInterface,
  onRemoveSubChannel,
  selection: controlledSelection,
  onSelectionChange: controlledOnSelectionChange,
  projectEffectNodes = [],
  renderMeter = true,
  panningEnabled = true,
}: ChannelStripProps): React.ReactElement {
  const [localSelection, setLocalSelection] = useState<MixerChainSelection | null>(null);
  const selection = controlledSelection === undefined ? localSelection : controlledSelection;
  const onSelectionChange = controlledOnSelectionChange ?? setLocalSelection;
  const applyProjectDocumentPatch = useProjectStore((state) => state.applyProjectDocumentPatch);
  const flushPendingPatches = useProjectStore((state) => state.flushPendingPatches);
  const mixerEnabled = controlledMixerEnabled ?? mixer?.enabled ?? true;
  const enableMeters = controlledEnableMeters ?? (mixer ? mixer.enableMeters !== false : true);
  const meterProfileKey = controlledMeterProfileKey ?? mixer?.meterProfileKey;
  const resolveMixer = useCallback(() => getMixer?.() ?? mixer, [getMixer, mixer]);
  const hostDocument = useHostDocument({ fallbackToGlobal: true });
  const [editingLevel, setEditingLevel] = useState(false);
  const [levelInput, setLevelInput] = useState('');
  const [editingName, setEditingName] = useState(false);
  const [nameInput, setNameInput] = useState('');
  const [sendEditorEntryId, setSendEditorEntryId] = useState<string | null>(null);

  const [addSend, setAddSend] = useState<{
    chain: MixerChainKind;
    opener: HTMLDivElement | null;
    sessionId: number;
  } | null>(null);
  const handleAddSend = useCallback(
    (chain: MixerChainKind, opener: HTMLDivElement | null) => {
      opener?.focus();
      setAddSend({ chain, opener, sessionId: projectSessionId });
    },
    [projectSessionId],
  );
  useEffect(() => {
    setAddSend(null);
    setSendEditorEntryId(null);
  }, [projectSessionId]);
  const closeAddSend = () => {
    setAddSend(null);
    if (addSend?.opener?.isConnected) addSend.opener.focus();
  };
  const [effectDialog, setEffectDialog] = useState<EffectDialogState | null>(null);
  const nameRef = useRef<HTMLDivElement>(null);
  const levelControlsRef = useRef<HTMLDivElement>(null);
  const [sliderHeight, setSliderHeight] = useState(MIXER_SLIDER_MIN_H);
  const activeGestureRef = useRef<MixerChannelGesture | null>(null);
  const activePanGestureRef = useRef<MixerChannelGesture | null>(null);
  const activePanWidthGestureRef = useRef<MixerChannelGesture | null>(null);
  const activeDualLeftGestureRef = useRef<MixerChannelGesture | null>(null);
  const activeDualRightGestureRef = useRef<MixerChannelGesture | null>(null);
  const [previewLevel, setPreviewLevel] = useState<number | null>(null);
  const [previewPan, setPreviewPan] = useState<number | null>(null);
  const [previewPanWidth, setPreviewPanWidth] = useState<number | null>(null);
  const [previewDualPanLeft, setPreviewDualPanLeft] = useState<number | null>(null);
  const [previewDualPanRight, setPreviewDualPanRight] = useState<number | null>(null);
  const [isSettling, setIsSettling] = useState(false);

  const createPannerGestureHandlers = useCallback(
    (
      parameterId: MixerPannerParameterId,
      gestureRef: React.MutableRefObject<MixerChannelGesture | null>,
      setPreview: (val: number | null) => void,
      label: string,
      fieldKey: 'pan' | 'panWidth' | 'dualPanLeft' | 'dualPanRight',
      defaultResetValue: number,
    ) => {
      const onPreview = (val: number) => {
        setPreview(val);
        const sendRealtimePanUpdate = window.blueAPI?.sendMixerRealtimePanUpdate;
        const docId = getProjectDocumentId();
        if (!sendRealtimePanUpdate || !docId) return;

        if (!gestureRef.current) {
          gestureRef.current = {
            gestureId: crypto.randomUUID(),
            gestureSequence: nextMixerGestureSequence(),
            baseRevision: getProjectDocumentRevision(),
            documentId: docId,
          };
        }

        const gesture = gestureRef.current;
        void sendRealtimePanUpdate({
          documentId: gesture.documentId,
          channelId: channel.id,
          gestureId: gesture.gestureId,
          gestureSequence: gesture.gestureSequence,
          baseRevision: gesture.baseRevision,
          phase: 'preview',
          pan: val,
          parameterId,
        });
      };

      const onCancel = async () => {
        setPreview(null);
        const gesture = gestureRef.current;
        if (!gesture) return;
        gestureRef.current = null;

        try {
          await window.blueAPI?.sendMixerRealtimePanUpdate?.({
            documentId: gesture.documentId,
            channelId: channel.id,
            gestureId: gesture.gestureId,
            gestureSequence: gesture.gestureSequence,
            baseRevision: gesture.baseRevision,
            phase: 'cancel',
            parameterId,
          });
        } catch {
          // Safe fallback.
        }
      };

      const onCommit = (val: number) => {
        const gesture = gestureRef.current;
        const sendRealtimePanUpdate = window.blueAPI?.sendMixerRealtimePanUpdate;
        if (!gesture || !sendRealtimePanUpdate) {
          setPreview(null);
          onPatch({
            type: 'updateChannel',
            channelId: channel.id,
            patch: { [fieldKey]: val },
          });
          return;
        }

        gestureRef.current = null;
        setIsSettling(true);
        void (async () => {
          try {
            const finishResult = await sendRealtimePanUpdate({
              documentId: gesture.documentId,
              channelId: channel.id,
              gestureId: gesture.gestureId,
              gestureSequence: gesture.gestureSequence,
              baseRevision: gesture.baseRevision,
              phase: 'finish',
              parameterId,
            });

            if (finishResult.status === 'applied') {
              await applyProjectDocumentPatch(
                {
                  mixer: {
                    type: 'updateChannel',
                    channelId: channel.id,
                    patch: { [fieldKey]: val },
                  },
                },
                {
                  label,
                  gestureId: gesture.gestureId,
                  fieldId: `mixer:channel:${channel.id}:${fieldKey}`,
                  phase: 'end',
                  expectedRevision: gesture.baseRevision,
                },
              );
              await flushPendingPatches();
            } else {
              try {
                await sendRealtimePanUpdate({
                  documentId: gesture.documentId,
                  channelId: channel.id,
                  gestureId: gesture.gestureId,
                  gestureSequence: gesture.gestureSequence,
                  baseRevision: gesture.baseRevision,
                  phase: 'cancel',
                  parameterId,
                });
              } catch {
                // Safe fallback.
              }
            }
          } catch {
            try {
              await sendRealtimePanUpdate({
                documentId: gesture.documentId,
                channelId: channel.id,
                gestureId: gesture.gestureId,
                gestureSequence: gesture.gestureSequence,
                baseRevision: gesture.baseRevision,
                phase: 'cancel',
                parameterId,
              });
            } catch {
              // Safe fallback.
            }
          } finally {
            setPreview(null);
            setIsSettling(false);
          }
        })();
      };

      const onDoubleClick = () => {
        setPreview(null);
        onPatch({
          type: 'updateChannel',
          channelId: channel.id,
          patch: { [fieldKey]: defaultResetValue },
        });
      };

      return { onPreview, onCancel, onCommit, onDoubleClick };
    },
    [applyProjectDocumentPatch, channel.id, flushPendingPatches, onPatch],
  );

  const pannerGestureHandlers = useMemo(() => {
    const pan = createPannerGestureHandlers(
      'pan',
      activePanGestureRef,
      setPreviewPan,
      'Set Channel Pan',
      'pan',
      0.5,
    );
    const panWidth = createPannerGestureHandlers(
      'panWidth',
      activePanWidthGestureRef,
      setPreviewPanWidth,
      'Set Stereo Pan Width',
      'panWidth',
      1.0,
    );
    const dualPanLeft = createPannerGestureHandlers(
      'dualPanLeft',
      activeDualLeftGestureRef,
      setPreviewDualPanLeft,
      'Set Dual Pan Left',
      'dualPanLeft',
      0.0,
    );
    const dualPanRight = createPannerGestureHandlers(
      'dualPanRight',
      activeDualRightGestureRef,
      setPreviewDualPanRight,
      'Set Dual Pan Right',
      'dualPanRight',
      1.0,
    );
    return {
      pan: {
        onPreview: pan.onPreview,
        onCommit: pan.onCommit,
        onCancel: pan.onCancel,
        onDoubleClickReset: pan.onDoubleClick,
      },
      panWidth: {
        onPreview: panWidth.onPreview,
        onCommit: panWidth.onCommit,
        onCancel: panWidth.onCancel,
        onDoubleClickReset: panWidth.onDoubleClick,
      },
      dualPanLeft: {
        onPreview: dualPanLeft.onPreview,
        onCommit: dualPanLeft.onCommit,
        onCancel: dualPanLeft.onCancel,
        onDoubleClickReset: dualPanLeft.onDoubleClick,
      },
      dualPanRight: {
        onPreview: dualPanRight.onPreview,
        onCommit: dualPanRight.onCommit,
        onCancel: dualPanRight.onCancel,
        onDoubleClickReset: dualPanRight.onDoubleClick,
      },
    };
  }, [createPannerGestureHandlers]);

  const handleStereoPanModeChange = useCallback(
    (mode: StereoPanMode) => {
      onPatch({
        type: 'updateChannel',
        channelId: channel.id,
        patch: { stereoPanMode: mode },
      });
    },
    [channel.id, onPatch],
  );

  useEffect(() => {
    const el = levelControlsRef.current;
    if (!el) return;

    const updateSliderHeight = () => {
      const nextHeight = Math.max(
        MIXER_SLIDER_MIN_H,
        Math.round(el.getBoundingClientRect().height),
      );
      setSliderHeight((currentHeight) =>
        currentHeight === nextHeight ? currentHeight : nextHeight,
      );
    };

    updateSliderHeight();
    if (typeof ResizeObserver === 'undefined') return;
    const resizeObserver = new ResizeObserver(updateSliderHeight);
    resizeObserver.observe(el);
    return () => resizeObserver.disconnect();
  }, []);

  const canRename = isSubChannel || channel.association != null;
  const hasExplicitName = channel.name.trim().length > 0;
  const displayName = hasExplicitName ? channel.name : (unnamedDisplayName ?? 'Unnamed');
  const isUsingUnnamedDisplayName = !hasExplicitName && unnamedDisplayName !== undefined;
  const channelNameClassName = cn(
    'mixer-channel-name',
    canRename && 'mixer-channel-name--editable',
    isUsingUnnamedDisplayName && 'mixer-channel-name--fallback',
  );

  const validOutputTargets = useMemo(
    () =>
      controlledValidOutputTargets ??
      (mixer ? getValidOutputTargets(mixer, channel.id) : EMPTY_CHANNELS),
    [controlledValidOutputTargets, mixer, channel.id],
  );

  const outputRoutingWarning = useMemo(
    () =>
      controlledOutputRoutingWarning !== undefined
        ? controlledOutputRoutingWarning
        : mixer
          ? validateOutputTarget(mixer, channel.id, channel.outChannel)
          : null,
    [controlledOutputRoutingWarning, mixer, channel.id, channel.outChannel],
  );

  const storeSendDialogMixer = useProjectStore((state) =>
    mixer === undefined && (sendEditorEntryId || addSend) ? state.mixer : undefined,
  );
  const sendDialogMixer = useMemo(
    () =>
      sendEditorEntryId || addSend ? (mixer ?? storeSendDialogMixer ?? resolveMixer()) : undefined,
    [mixer, resolveMixer, sendEditorEntryId, addSend, storeSendDialogMixer],
  );

  const validSendTargets = useMemo(
    () =>
      sendDialogMixer
        ? getValidSendTargets(sendDialogMixer, channel.id, sendEditorEntryId ?? undefined)
        : EMPTY_CHANNELS,
    [sendEditorEntryId, sendDialogMixer, channel.id],
  );

  const handleSliderPreview = useCallback(
    (levelDb: number) => {
      setPreviewLevel(levelDb);
      const docId = getProjectDocumentId();
      if (!docId) return;

      if (!activeGestureRef.current) {
        activeGestureRef.current = {
          gestureId: crypto.randomUUID(),
          gestureSequence: nextMixerGestureSequence(),
          baseRevision: getProjectDocumentRevision(),
          documentId: docId,
        };
      }

      const gesture = activeGestureRef.current;
      void window.blueAPI.sendMixerRealtimeLevelUpdate({
        documentId: gesture.documentId,
        channelId: channel.id,
        gestureId: gesture.gestureId,
        gestureSequence: gesture.gestureSequence,
        baseRevision: gesture.baseRevision,
        phase: 'preview',
        level: levelDb,
      });
    },
    [channel.id],
  );

  const handleSliderCancel = useCallback(async () => {
    setPreviewLevel(null);
    const gesture = activeGestureRef.current;
    if (!gesture) return;
    activeGestureRef.current = null;

    try {
      await window.blueAPI.sendMixerRealtimeLevelUpdate({
        documentId: gesture.documentId,
        channelId: channel.id,
        gestureId: gesture.gestureId,
        gestureSequence: gesture.gestureSequence,
        baseRevision: gesture.baseRevision,
        phase: 'cancel',
      });
    } catch {
      // Safe fallback
    }
  }, [channel.id]);

  const handleSliderCommit = useCallback(
    (levelDb: number) => {
      const gesture = activeGestureRef.current;
      if (!gesture) {
        setPreviewLevel(null);
        onPatch({
          type: 'updateChannel',
          channelId: channel.id,
          patch: { level: levelDb },
        });
        return;
      }

      activeGestureRef.current = null;
      setIsSettling(true);
      void (async () => {
        try {
          const finishResult = await window.blueAPI.sendMixerRealtimeLevelUpdate({
            documentId: gesture.documentId,
            channelId: channel.id,
            gestureId: gesture.gestureId,
            gestureSequence: gesture.gestureSequence,
            baseRevision: gesture.baseRevision,
            phase: 'finish',
          });

          if (finishResult.status === 'applied') {
            await applyProjectDocumentPatch(
              {
                mixer: {
                  type: 'updateChannel',
                  channelId: channel.id,
                  patch: { level: levelDb },
                },
              },
              {
                label: 'Set Channel Level',
                gestureId: gesture.gestureId,
                fieldId: `mixer:channel:${channel.id}:level`,
                phase: 'end',
                expectedRevision: gesture.baseRevision,
              },
            );
            await flushPendingPatches();
          } else {
            try {
              await window.blueAPI.sendMixerRealtimeLevelUpdate({
                documentId: gesture.documentId,
                channelId: channel.id,
                gestureId: gesture.gestureId,
                gestureSequence: gesture.gestureSequence,
                baseRevision: gesture.baseRevision,
                phase: 'cancel',
              });
            } catch {
              // Safe fallback
            }
          }
        } catch {
          try {
            await window.blueAPI.sendMixerRealtimeLevelUpdate({
              documentId: gesture.documentId,
              channelId: channel.id,
              gestureId: gesture.gestureId,
              gestureSequence: gesture.gestureSequence,
              baseRevision: gesture.baseRevision,
              phase: 'cancel',
            });
          } catch {
            // Safe fallback
          }
        } finally {
          setPreviewLevel(null);
          setIsSettling(false);
        }
      })();
    },
    [applyProjectDocumentPatch, channel.id, flushPendingPatches, onPatch],
  );

  const handleSliderDoubleClick = useCallback(() => {
    setPreviewLevel(null);
    onPatch({ type: 'updateChannel', channelId: channel.id, patch: { level: 0 } });
  }, [channel.id, onPatch]);

  const handleLevelDoubleClick = useCallback(() => {
    setLevelInput(String(channel.level));
    setEditingLevel(true);
  }, [channel.level]);

  const commitLevelEdit = useCallback(() => {
    setEditingLevel((prev) => {
      if (!prev) return false;
      const val = parseFloat(levelInput);
      if (!isNaN(val)) {
        onPatch({
          type: 'updateChannel',
          channelId: channel.id,
          patch: { level: Math.max(-96, Math.min(12, val)) },
        });
      }
      return false;
    });
  }, [channel.id, levelInput, onPatch]);

  const levelEditSettlementRef = useRef({ editingLevel, commitLevelEdit });
  levelEditSettlementRef.current = { editingLevel, commitLevelEdit };

  useEffect(() => {
    const doc = hostDocument ?? (typeof document !== 'undefined' ? document : null);
    if (!doc) return;
    return registerHistoryEditorSettlement(doc, async () => {
      if (levelEditSettlementRef.current.editingLevel) {
        levelEditSettlementRef.current.commitLevelEdit();
      }
      if (activeGestureRef.current) {
        await handleSliderCancel();
      }
      if (activePanGestureRef.current) {
        await pannerGestureHandlers.pan.onCancel();
      }
      if (activePanWidthGestureRef.current) {
        await pannerGestureHandlers.panWidth.onCancel();
      }
      if (activeDualLeftGestureRef.current) {
        await pannerGestureHandlers.dualPanLeft.onCancel();
      }
      if (activeDualRightGestureRef.current) {
        await pannerGestureHandlers.dualPanRight.onCancel();
      }
    });
  }, [hostDocument, handleSliderCancel, pannerGestureHandlers]);

  const handleOutChannelChange = useCallback(
    (target: string) => {
      const currentMixer = resolveMixer();
      if (currentMixer) {
        const issue = validateOutputTarget(currentMixer, channel.id, target);
        if (issue && issue.severity === 'error') return;
      }
      onPatch({ type: 'updateChannel', channelId: channel.id, patch: { outChannel: target } });
    },
    [resolveMixer, channel.id, onPatch],
  );

  const handleOpenInterface = useCallback(
    (entry: MixerEffectEntrySnapshot) => {
      onOpenEffectInterface(buildEffectRequest(channel.id, entry));
    },
    [channel.id, onOpenEffectInterface],
  );

  const handleOpenSendEditorForEntry = useCallback((entry: MixerSendEntrySnapshot) => {
    setSendEditorEntryId(entry.entryId);
  }, []);

  const handleOpenEditDialog = useCallback(
    (entry: MixerEffectEntrySnapshot, chain: MixerChainKind) => {
      const projectRef = entry.projectRef ?? {
        channelId: channel.id,
        chain,
        entryId: entry.entryId,
      };
      if (entry.effectXml !== undefined) {
        setEffectDialog({
          mode: 'edit',
          chain,
          entryId: entry.entryId,
          snapshot: createProjectEffectSnapshotFromXml(
            entry.effectXml,
            entry.entryId,
            projectRef,
            readProjectUdos(),
          ),
        });
        return;
      }

      const openSessionId = useProjectStore.getState().sessionId;
      void (async () => {
        const snapshot = await window.blueAPI?.getEffectEditorDocument?.({
          effectId: entry.entryId,
          ownerType: 'project',
          projectRef,
        });
        if (
          snapshot?.effectXml === undefined ||
          useProjectStore.getState().sessionId !== openSessionId
        )
          return;
        setEffectDialog({
          mode: 'edit',
          chain,
          entryId: entry.entryId,
          snapshot: {
            ...snapshot,
            effectXml: snapshot.effectXml,
            projectUdos: [...readProjectUdos()],
          },
        });
      })();
    },
    [channel.id],
  );

  const handleAddNewEffectDialog = useCallback(
    (chain: MixerChainKind) => {
      void (async () => {
        const entryId = crypto.randomUUID();
        const effectXml = await createDefaultEffectXml();
        const projectRef = { channelId: channel.id, chain, entryId };
        setEffectDialog({
          mode: 'create',
          chain,
          entryId,
          snapshot: createProjectEffectSnapshotFromXml(
            effectXml,
            entryId,
            projectRef,
            readProjectUdos(),
          ),
        });
      })();
    },
    [channel.id],
  );

  const handleEffectDialogPatch = useCallback((patch: EffectEditablePatch) => {
    const projectUdos = readProjectUdos();
    setEffectDialog((current) => {
      if (!current) {
        return current;
      }

      return {
        ...current,
        snapshot: applyEffectPatchToSnapshot(current.snapshot, patch, projectUdos),
      };
    });
  }, []);

  const handleConfirmEffectDialog = useCallback(() => {
    if (!effectDialog) {
      return;
    }

    if (effectDialog.mode === 'create') {
      onPatch({
        type: 'addEffectFromLibrary',
        channelId: channel.id,
        chain: effectDialog.chain,
        libraryEffectId: '__new__',
        effectXml: effectDialog.snapshot.effectXml,
        entryId: effectDialog.entryId,
      });
    } else {
      onPatch({
        type: 'updateEffect',
        channelId: channel.id,
        chain: effectDialog.chain,
        entryId: effectDialog.entryId,
        patch: { effectXml: effectDialog.snapshot.effectXml },
      });
    }

    setEffectDialog(null);
  }, [channel.id, effectDialog, onPatch]);

  const handleNameDoubleClick = useCallback(() => {
    if (!canRename) return;
    setNameInput(channel.name);
    setEditingName(true);
  }, [canRename, channel.name]);

  const commitNameEdit = useCallback(() => {
    const trimmed = nameInput.trim();
    if (trimmed && trimmed !== channel.name) {
      onPatch({ type: 'updateChannel', channelId: channel.id, patch: { name: trimmed } });
    }
    setEditingName(false);
  }, [channel.id, channel.name, nameInput, onPatch]);

  const sendEditorChain: MixerChainKind = channel.preChain.some(
    (entry) => entry.entryId === sendEditorEntryId,
  )
    ? 'pre'
    : 'post';
  const sendEditorEntry = sendEditorEntryId
    ? ([...channel.preChain, ...channel.postChain].find(
        (e): e is MixerSendEntrySnapshot => e.kind === 'send' && e.entryId === sendEditorEntryId,
      ) ?? null)
    : null;

  const handleSelectMeterProfile = useCallback(
    (key: MeterProfileKey) => {
      const current = meterProfileKey ?? 'peak-rms-mixing-plus-6';
      if (key !== current) {
        onPatch({
          type: 'setMeterProfile',
          value: key,
        });
      }
    },
    [meterProfileKey, onPatch],
  );

  const handleDisableMeters = useCallback(() => {
    onPatch({
      type: 'setMeterEnabled',
      value: false,
    });
  }, [onPatch]);

  const stripContent = (
    <>
      <div
        className={channelNameClassName}
        title={canRename ? `${displayName} (double-click to rename)` : displayName}
        onDoubleClick={handleNameDoubleClick}
        ref={nameRef}
      >
        {editingName ? (
          <input
            type="text"
            className="mixer-channel-name-input"
            value={nameInput}
            onChange={(e) => setNameInput(e.target.value)}
            onBlur={commitNameEdit}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.nativeEvent.isComposing) commitNameEdit();
              if (e.key === 'Escape') setEditingName(false);
            }}
            autoFocus
          />
        ) : (
          displayName
        )}
      </div>

      <div className="mixer-strip-ms flex flex-row items-center justify-center gap-1">
        <button
          type="button"
          className={cn(
            'mixer-strip-mute w-5 h-4 text-role-callout font-bold rounded-sm border flex items-center justify-center transition-colors focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus disabled:opacity-40 disabled:cursor-not-allowed',
            channel.muted
              ? 'bg-app-warning text-app-warning-foreground border-transparent shadow-xs'
              : 'bg-transparent border-app-border/30 text-app-text-muted hover:text-app-text hover:border-app-border/60',
          )}
          aria-pressed={channel.muted}
          aria-label={`${displayName} Mute`}
          title={
            !mixerEnabled
              ? 'Mixer is disabled; enable the mixer for mute to affect audio'
              : channel.outputExcludedBySolo
                ? channel.hasIncludedSend
                  ? `${displayName} output is excluded by solo; its send is still audible`
                  : `${displayName} output is excluded by solo`
                : `${displayName} Mute`
          }
          disabled={!mixerEnabled}
          onClick={() =>
            onPatch({
              type: 'updateChannel',
              channelId: channel.id,
              patch: { muted: !channel.muted },
            })
          }
        >
          M
        </button>
        {!isMaster && (
          <button
            type="button"
            className={cn(
              'mixer-strip-solo w-5 h-4 text-role-callout font-bold rounded-sm border flex items-center justify-center transition-colors focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus disabled:opacity-40 disabled:cursor-not-allowed',
              channel.solo
                ? 'bg-app-success text-app-success-foreground border-transparent shadow-xs'
                : 'bg-transparent border-app-border/30 text-app-text-muted hover:text-app-text hover:border-app-border/60',
            )}
            aria-pressed={channel.solo}
            aria-label={`${displayName} Solo`}
            title={
              !mixerEnabled
                ? 'Mixer is disabled; enable the mixer for solo to affect audio'
                : `${displayName} Solo`
            }
            disabled={!mixerEnabled}
            onClick={() =>
              onPatch({
                type: 'updateChannel',
                channelId: channel.id,
                patch: { solo: !channel.solo },
              })
            }
          >
            S
          </button>
        )}
      </div>

      <ChainList
        label="Pre"
        entries={channel.preChain}
        channel={channel}
        chain="pre"
        isMaster={isMaster}
        onPatch={onPatch}
        onAddNewEffect={handleAddNewEffectDialog}
        onAddSend={handleAddSend}
        onOpenEffectInterface={handleOpenInterface}
        onOpenSendEditor={handleOpenSendEditorForEntry}
        onOpenEditEffectDialog={handleOpenEditDialog}
        projectSessionId={projectSessionId}
        projectRevision={projectRevision}
        getProjectRevision={getProjectRevision}
        selection={selection}
        onSelectionChange={onSelectionChange}
        projectEffectNodes={projectEffectNodes}
      />

      {panningEnabled && (
        <MixerPanSlider
          channelName={displayName}
          pan={previewPan ?? channel.pan}
          positionMode={channel.positionMode ?? 'balance'}
          stereoPanMode={channel.stereoPanMode ?? 'balance'}
          panWidth={previewPanWidth ?? channel.panWidth ?? 1.0}
          dualPanLeft={previewDualPanLeft ?? channel.dualPanLeft ?? 0.0}
          dualPanRight={previewDualPanRight ?? channel.dualPanRight ?? 1.0}
          disabled={isSettling}
          onModeChange={handleStereoPanModeChange}
          gestureHandlers={pannerGestureHandlers}
        />
      )}

      <div className="mixer-level-section">
        <div className="mixer-level-label">Level</div>
        {renderMeter && enableMeters && <PeakReadout stripId={channel.id} />}
        <div
          ref={levelControlsRef}
          className="mixer-level-controls flex flex-row items-center justify-center gap-0.5 flex-1 min-h-[60px] w-full overflow-hidden"
        >
          <MixerLevelSlider
            channelName={displayName}
            levelDb={previewLevel ?? channel.level}
            sliderHeight={sliderHeight}
            disabled={isSettling}
            onPreview={handleSliderPreview}
            onCommit={handleSliderCommit}
            onCancel={handleSliderCancel}
            onDoubleClickReset={handleSliderDoubleClick}
          />
          {renderMeter && enableMeters && (
            <StripMeterArea
              stripId={channel.id}
              isMaster={isMaster}
              height={sliderHeight}
              profileKey={meterProfileKey}
              onSelectProfile={handleSelectMeterProfile}
              onDisableMeters={handleDisableMeters}
            />
          )}
        </div>
        <div
          className="mixer-level-value"
          onDoubleClick={handleLevelDoubleClick}
          title="Double-click to edit"
        >
          {editingLevel ? (
            <input
              type="text"
              className="mixer-level-input"
              value={levelInput}
              onChange={(e) => setLevelInput(e.target.value)}
              onBlur={commitLevelEdit}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.nativeEvent.isComposing) commitLevelEdit();
                if (e.key === 'Escape') setEditingLevel(false);
              }}
              autoFocus
            />
          ) : (
            getLevelDisplay(previewLevel ?? channel.level)
          )}
        </div>
      </div>

      <ChainList
        label="Post"
        entries={channel.postChain}
        channel={channel}
        chain="post"
        isMaster={isMaster}
        onPatch={onPatch}
        onAddNewEffect={handleAddNewEffectDialog}
        onAddSend={handleAddSend}
        onOpenEffectInterface={handleOpenInterface}
        onOpenSendEditor={handleOpenSendEditorForEntry}
        onOpenEditEffectDialog={handleOpenEditDialog}
        projectSessionId={projectSessionId}
        projectRevision={projectRevision}
        getProjectRevision={getProjectRevision}
        selection={selection}
        onSelectionChange={onSelectionChange}
        projectEffectNodes={projectEffectNodes}
      />

      {!isMaster && (
        <div className="mixer-output-section">
          <ArrowRight
            className="mixer-output-arrow text-blue-muted flex-shrink-0"
            size={12}
            aria-hidden="true"
          />
          <AppSelect
            className="mixer-output-select"
            value={channel.outChannel}
            onValueChange={handleOutChannelChange}
            title={channel.outChannel}
            aria-label={`Output for ${displayName}`}
            options={validOutputTargets.map((target) => ({
              value: target.name,
              label: target.name,
            }))}
          />
          {outputRoutingWarning && (
            <div className="mixer-routing-warning" title={outputRoutingWarning.message}>
              ⚠
            </div>
          )}
        </div>
      )}
    </>
  );

  return (
    <>
      {isSubChannel ? (
        <ContextMenu.Root>
          <ContextMenu.Trigger asChild>
            <div className="mixer-channel-strip">{stripContent}</div>
          </ContextMenu.Trigger>
          <PopoutContextMenuPortal>
            <ContextMenu.Content className="editor-context-menu">
              <ContextMenu.Item
                className="editor-context-menu__item"
                onSelect={() => onRemoveSubChannel?.(channel.id)}
              >
                Remove SubChannel
              </ContextMenu.Item>
            </ContextMenu.Content>
          </PopoutContextMenuPortal>
        </ContextMenu.Root>
      ) : (
        <div className="mixer-channel-strip">{stripContent}</div>
      )}

      {addSend && addSend.sessionId === projectSessionId && (
        <MixerSendDestinationDialog
          targets={validSendTargets}
          onClose={closeAddSend}
          onSelect={(target) => {
            const current = resolveMixer();
            if (
              !current ||
              !getValidSendTargets(current, channel.id).some(
                (candidate) => candidate.id === target.id && candidate.name === target.name,
              )
            )
              return;
            onPatch({
              type: 'addSend',
              channelId: channel.id,
              chain: addSend.chain,
              sendChannel: target.name,
            });
            closeAddSend();
          }}
        />
      )}

      {sendEditorEntry && sendDialogMixer && (
        <MixerSendEditorDialog
          key={`${projectSessionId}:${channel.id}:${sendEditorEntry.entryId}:${sendEditorChain}`}
          send={sendEditorEntry}
          targets={validSendTargets}
          channelId={channel.id}
          projectSessionId={projectSessionId}
          getRevision={
            getProjectRevision ?? (() => projectRevision ?? getProjectDocumentRevision())
          }
          onRetarget={(target) => {
            if (validateSendTarget(sendDialogMixer, channel.id, target, sendEditorEntry.entryId))
              return;
            onPatch({
              type: 'updateSend',
              channelId: channel.id,
              chain: sendEditorChain,
              entryId: sendEditorEntry.entryId,
              patch: { sendChannel: target },
            });
          }}
          onCommitAmount={async (level, gesture) => {
            const patch = {
              type: 'updateSend' as const,
              channelId: channel.id,
              chain: sendEditorChain,
              entryId: sendEditorEntry.entryId,
              patch: { level },
            };
            if (!gesture) {
              onPatch(patch);
              return;
            }
            await applyProjectDocumentPatch(
              { mixer: patch },
              {
                label: 'Set Send Amount',
                gestureId: gesture.gestureId,
                fieldId: `mixer:send:${sendEditorEntry.entryId}:amount`,
                phase: 'end',
                expectedRevision: gesture.baseRevision,
              },
            );
            await flushPendingPatches();
          }}
          onClose={() => setSendEditorEntryId(null)}
        />
      )}

      {effectDialog && (
        <MixerEffectEditorDialog
          title={effectDialog.mode === 'create' ? 'New Effect' : 'Edit Effect Definition'}
          snapshot={effectDialog.snapshot}
          onPatch={handleEffectDialogPatch}
          onConfirm={handleConfirmEffectDialog}
          onCancel={() => setEffectDialog(null)}
        />
      )}
    </>
  );
});
