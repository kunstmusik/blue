import { loadEffectSnapshot } from '../../../../../shared/project-editor/snapshot-xml';
import React, {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Check, ArrowRight } from 'lucide-react';
import { type StereoPanMode } from '@blue/data';
import type {
  EffectEditorRequest,
  EffectEditorSnapshot,
  EffectEditablePatch,
  MixerChainClipboardPayload,
  MixerChainEntrySnapshot,
  MixerChainKind,
  MixerChannelSnapshot,
  MixerEffectEntrySnapshot,
  MixerPatch,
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
  getOutputTargetChoices,
  getSendTargetChoices,
  mixerChannels,
  validateChainEntryMove,
  validateChainEntryPaste,
  validateOutputTarget,
  validateSendTarget,
  validateSubChannelRename,
  type MixerRoutingIssue,
  type MixerTargetChoice,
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
import {
  navigatePopoutMenu,
  PopoutContextMenuPortal,
  PopoutDropdownMenuPortal,
  portalEventIsolationProps,
} from '../../../../hooks/host-portals';
import { containsNode, isNodeLike } from '../../../../utils/cross-realm-dom';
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

const BLUE_MIXER_ENTRY_DRAG_MIME = 'application/x-blue-mixer-entry';

export interface MixerChainSelection {
  readonly channelId: string;
  readonly chain: MixerChainKind;
  readonly entryId: string;
}

const MIXER_SLIDER_WIDTH = 32;
const MIXER_TRACK_W = 4;
const MIXER_THUMB_R = 7;
const MIXER_SLIDER_MIN_H = 60;

const EMPTY_TARGET_CHOICES: MixerTargetChoice[] = [];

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
  onPatch: (patch: MixerPatch) => void;
  projectSessionId: number;
  projectRevision?: number;
  getMixer?: () => MixerSnapshot;
  getProjectRevision?: () => number;
  mixerEnabled?: boolean;
  enableMeters?: boolean;
  meterProfileKey?: MixerSnapshot['meterProfileKey'];
  outputTargetChoices?: MixerTargetChoice[];
  outputRoutingWarning?: MixerRoutingIssue | null;
  onRoutingIssue?: (message?: string) => void;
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
  const effect = loadEffectSnapshot(effectXml);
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
  const effect = loadEffectSnapshot(snapshot.effectXml);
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

function focusMixerChain(opener: HTMLElement | null, channelId: string, chain: MixerChainKind) {
  if (!opener?.isConnected) return;
  const scope = opener.closest('.mixer-main') ?? opener.ownerDocument;
  scope
    .querySelector<HTMLElement>(
      `[data-mixer-channel-id="${CSS.escape(channelId)}"][data-mixer-chain="${chain}"]`,
    )
    ?.focus();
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
  getMixer,
  onRoutingIssue,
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
  onPatch: (patch: MixerPatch) => void;
  onAddNewEffect: (chain: MixerChainKind) => void;
  onAddSend: (chain: MixerChainKind, opener: HTMLDivElement | null) => void;
  onOpenEffectInterface: (entry: MixerEffectEntrySnapshot) => void;
  onOpenSendEditor: (
    entry: MixerSendEntrySnapshot,
    chain: MixerChainKind,
    opener: HTMLDivElement | null,
  ) => void;
  onOpenEditEffectDialog: (entry: MixerEffectEntrySnapshot, chain: MixerChainKind) => void;
  getMixer: () => MixerSnapshot | undefined;
  onRoutingIssue: (message?: string) => void;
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
  const selectedEntry = entries[selectedIndex];
  const listId = useId();
  const [moveRequest, setMoveRequest] = useState<{ entryId: string; sessionId: number } | null>(
    null,
  );
  const [moveFocus, setMoveFocus] = useState<{ channelId: string; chain: MixerChainKind } | null>(
    null,
  );
  const moveTopology = useProjectStore((state) => (moveRequest ? state.mixer : undefined));
  const getCurrentSendClipboard = useCallback((): MixerChainClipboardPayload | undefined => {
    const copy = useLibraryStore.getState().mixerSendClipboard;
    return copy?.projectSessionId === projectSessionId
      ? { sourceKind: 'project', entries: [copy.entry] }
      : undefined;
  }, [projectSessionId]);
  const hasSendClipboard = useLibraryStore((state) =>
    Boolean(
      state.mixerSendClipboard && state.mixerSendClipboard.projectSessionId === projectSessionId,
    ),
  );
  const libraryEffectAvailable = useLibraryStore((state) =>
    state.clipboard ? getLibraryTransferSourceType(state.clipboard.source) === 'effect' : false,
  );
  const transferLibraryItem = useLibraryStore((state) => state.transferToProject);
  const captureClipboard = useLibraryStore((state) => state.captureClipboard);
  const captureMixerSend = useLibraryStore((state) => state.captureMixerSend);
  const chainRevision = useMemo(
    () => entries.map((candidate) => candidate.entryId).join(':'),
    [entries],
  );
  const libraryTargetChannelId = channel.id;
  const listRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!moveFocus) return;
    focusMixerChain(listRef.current, moveFocus.channelId, moveFocus.chain);
    setMoveFocus(null);
  }, [moveFocus]);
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
      listRef.current?.focus();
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
        onOpenSendEditor(entry, chain, listRef.current);
      }
    },
    [entries, onOpenEffectInterface, onOpenSendEditor, chain],
  );

  const captureSelectedEntry = useCallback(
    (operation: 'copy' | 'cut') => {
      const selected = selectedEntry;
      if (!selected) return;
      if (selected.kind === 'send') {
        if (operation !== 'copy') return;
        const mixer = getMixer();
        const target =
          mixer &&
          [...mixer.subChannels, mixer.master].filter(
            (candidate) =>
              candidate.name === selected.sendChannel ||
              (candidate === mixer.master && selected.sendChannel === 'master'),
          );
        if (target?.length !== 1) {
          onRoutingIssue(`Send destination “${selected.sendChannel}” is unavailable or ambiguous.`);
          return;
        }
        void captureMixerSend({
          kind: 'mixerSend',
          projectSessionId,
          entry: { ...selected, targetChannelId: target[0]!.id },
        }).then((copied) => {
          if (!copied && useProjectStore.getState().sessionId === projectSessionId) {
            onRoutingIssue('Unable to copy this Send.');
          }
        });
        onRoutingIssue();
        return;
      }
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
    [
      captureClipboard,
      captureMixerSend,
      chain,
      channel.id,
      getMixer,
      onRoutingIssue,
      projectEffectNodes,
      projectSessionId,
      selectedEntry,
    ],
  );

  const inspectPaste = (payload: MixerChainClipboardPayload) => {
    const current = getMixer();
    return current
      ? validateChainEntryPaste(current, channel.id, payload)?.message
      : 'The Mixer is unavailable.';
  };
  const paste = () => {
    const insertIndex = selectedIndex >= 0 ? selectedIndex + 1 : entries.length;
    const payload = getCurrentSendClipboard();
    if (!payload) {
      pasteLibraryEffect(insertIndex);
      return;
    }
    const issue = inspectPaste(payload);
    onRoutingIssue(issue);
    if (issue) return;
    const entryId = crypto.randomUUID();
    onPatch({
      type: 'pasteChainEntries',
      channelId: channel.id,
      chain,
      index: insertIndex,
      payload,
      newEntryIds: [entryId],
    });
    onSelectionChange({ channelId: channel.id, chain, entryId });
  };

  const openMoveSend = (entry: MixerSendEntrySnapshot) => {
    listRef.current?.focus();
    setMoveRequest({ entryId: entry.entryId, sessionId: projectSessionId });
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (!containsNode(event.currentTarget, event.target) || isTextEditingTarget(event.target))
      return;
    const { key, altKey, shiftKey, ctrlKey, metaKey } = event;
    const command = ctrlKey || metaKey;
    if (
      !command &&
      !shiftKey &&
      !isMaster &&
      ((key === 'Insert' && !altKey) || (key === 'Enter' && altKey))
    ) {
      onAddSend(chain, listRef.current);
    } else if (
      command &&
      !altKey &&
      !shiftKey &&
      key.toLowerCase() === 'v' &&
      (hasSendClipboard || libraryEffectAvailable)
    ) {
      paste();
    } else if (command && !altKey && !shiftKey && key.toLowerCase() === 'c' && selectedEntry) {
      captureSelectedEntry('copy');
    } else if (
      command &&
      !altKey &&
      !shiftKey &&
      key.toLowerCase() === 'd' &&
      selectedEntry?.kind === 'send'
    ) {
      onPatch({
        type: 'duplicateChainEntry',
        channelId: channel.id,
        chain,
        entryId: selectedEntry.entryId,
      });
    } else if (
      !command &&
      altKey &&
      !shiftKey &&
      key.toLowerCase() === 'm' &&
      selectedEntry?.kind === 'send'
    ) {
      openMoveSend(selectedEntry);
    } else if (!command && !shiftKey && (key === 'ArrowDown' || key === 'ArrowUp')) {
      const next = Math.min(
        Math.max(0, selectedIndex + (key === 'ArrowDown' ? 1 : -1)),
        entries.length - 1,
      );
      if (altKey) {
        if (selectedEntry && selectedIndex !== next)
          onPatch({
            type: 'reorderChainEntry',
            channelId: channel.id,
            chain,
            entryId: selectedEntry.entryId,
            from: selectedIndex,
            to: next,
          });
      } else if (entries[next]) {
        onSelectionChange({ channelId: channel.id, chain, entryId: entries[next].entryId });
      }
    } else if (!command && !altKey && !shiftKey && key === 'Enter' && selectedEntry) {
      handleItemDoubleClick(selectedIndex);
    } else if (!command && !altKey && !shiftKey && key === ' ' && selectedEntry?.kind === 'send') {
      onPatch({
        type: 'updateSend',
        channelId: channel.id,
        chain,
        entryId: selectedEntry.entryId,
        patch: { enabled: !selectedEntry.enabled },
      });
    } else if (
      !command &&
      !altKey &&
      !shiftKey &&
      (key === 'Delete' || key === 'Backspace') &&
      selectedEntry
    ) {
      onPatch({
        type: 'removeChainEntry',
        channelId: channel.id,
        chain,
        entryId: selectedEntry.entryId,
      });
      const nearby = entries[selectedIndex + 1] ?? entries[selectedIndex - 1];
      onSelectionChange(nearby ? { channelId: channel.id, chain, entryId: nearby.entryId } : null);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const moveEntry = (
    source: MixerChainSelection,
    destination: { channelId: string; chain: MixerChainKind; index?: number },
  ): boolean => {
    const current = getMixer();
    if (!current) return false;
    const from = mixerChannels(current).find(({ id }) => id === source.channelId);
    const sourceEntries = source.chain === 'pre' ? from?.preChain : from?.postChain;
    if (!sourceEntries?.some(({ entryId }) => entryId === source.entryId)) return false;
    const issue = validateChainEntryMove(
      current,
      source.channelId,
      source.entryId,
      destination.channelId,
    );
    onRoutingIssue(issue?.message);
    if (issue) return false;
    onPatch({
      type: 'moveChainEntryAcrossChains',
      fromChannelId: source.channelId,
      fromChain: source.chain,
      toChannelId: destination.channelId,
      toChain: destination.chain,
      entryId: source.entryId,
      index: destination.index,
    });
    onSelectionChange({
      channelId: destination.channelId,
      chain: destination.chain,
      entryId: source.entryId,
    });
    return true;
  };

  const handleInternalDragOver = (event: React.DragEvent<HTMLElement>) => {
    if (!event.dataTransfer.types.includes(BLUE_MIXER_ENTRY_DRAG_MIME)) return;
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = 'move';
  };

  const handleInternalDrop = (event: React.DragEvent<HTMLElement>) => {
    const raw = event.dataTransfer.getData(BLUE_MIXER_ENTRY_DRAG_MIME);
    if (!raw) return;
    event.preventDefault();
    event.stopPropagation();
    let source: Partial<MixerChainSelection & { sessionId: number }>;
    try {
      source = JSON.parse(raw);
    } catch {
      return;
    }
    if (
      !source ||
      source.sessionId !== projectSessionId ||
      typeof source.channelId !== 'string' ||
      (source.chain !== 'pre' && source.chain !== 'post') ||
      typeof source.entryId !== 'string'
    )
      return;
    const target =
      isNodeLike(event.target) && event.target.nodeType === 1
        ? (event.target as HTMLElement)
        : null;
    const marker = target?.closest<HTMLElement>('[data-mixer-insert-index]');
    const insertIndex = Number(marker?.dataset.mixerInsertIndex ?? entries.length);
    const sourceIndex =
      source.channelId === channel.id && source.chain === chain
        ? entries.findIndex((entry) => entry.entryId === source.entryId)
        : -1;
    const destinationIndex =
      sourceIndex >= 0 && sourceIndex < insertIndex ? insertIndex - 1 : insertIndex;
    if (sourceIndex === destinationIndex) return;
    const moved = moveEntry(
      { channelId: source.channelId, chain: source.chain, entryId: source.entryId },
      { channelId: channel.id, chain, index: destinationIndex },
    );
    if (moved) listRef.current?.focus();
  };

  const moveEntryId =
    moveRequest &&
    moveRequest.sessionId === projectSessionId &&
    entries.some((entry) => entry.entryId === moveRequest.entryId && entry.kind === 'send')
      ? moveRequest.entryId
      : undefined;
  const moveMixer = moveEntryId ? (getMixer() ?? moveTopology) : undefined;
  const moveChoices =
    moveMixer && moveEntryId
      ? mixerChannels(moveMixer).flatMap((targetChannel) => {
          const moveIssue = validateChainEntryMove(
            moveMixer,
            channel.id,
            moveEntryId,
            targetChannel.id,
          );
          return (['pre', 'post'] as const)
            .filter((targetChain) => targetChannel.id !== channel.id || targetChain !== chain)
            .map((targetChain) => ({
              id: `${targetChannel.id}:${targetChain}`,
              label: `${targetChannel.name || targetChannel.association || 'Unnamed'} ${targetChain === 'pre' ? 'Pre' : 'Post'}`,
              target: { channelId: targetChannel.id, chain: targetChain },
              reason: moveIssue?.message,
            }));
        })
      : [];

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
        onOpenSendEditor={(entry, targetChain) =>
          onOpenSendEditor(entry, targetChain, listRef.current)
        }
        onOpenEditEffectDialog={onOpenEditEffectDialog}
        onMoveSend={openMoveSend}
        canPaste={hasSendClipboard || libraryEffectAvailable}
        getPasteIssue={() => {
          const payload = getCurrentSendClipboard();
          return payload ? inspectPaste(payload) : undefined;
        }}
        onPaste={paste}
        onProjectClipboardCapture={captureSelectedEntry}
      >
        <div
          className={cn(
            // Keep absolute drop-marker announcements inside this scroll area.
            'mixer-chain-list relative focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus focus-visible:ring-inset',
          )}
          ref={listRef}
          tabIndex={0}
          onKeyDown={handleKeyDown}
          onContextMenu={(event) => event.stopPropagation()}
          role="listbox"
          aria-label={`${label} chain for ${channel.name}`}
          aria-activedescendant={selectedEntry ? `${listId}-${selectedIndex}` : undefined}
          aria-keyshortcuts={
            isMaster
              ? undefined
              : 'Insert Alt+Enter Alt+M Alt+ArrowUp Alt+ArrowDown Control+C Meta+C Control+V Meta+V Control+D Meta+D Space Delete'
          }
          data-mixer-channel-id={channel.id}
          data-mixer-chain={chain}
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
                        onContextMenu={() =>
                          onSelectionChange({
                            channelId: channel.id,
                            chain,
                            entryId: entry.entryId,
                          })
                        }
                        role="option"
                        id={`${listId}-${index}`}
                        aria-selected={index === selectedIndex}
                        draggable
                        data-mixer-insert-index={index + 1}
                        onDragStart={(event) => {
                          event.dataTransfer.setData(
                            BLUE_MIXER_ENTRY_DRAG_MIME,
                            JSON.stringify({
                              sessionId: projectSessionId,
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
      {moveEntryId && (
        <MixerSendDestinationDialog
          title="Move Send"
          prompt="Choose a destination chain"
          choices={moveChoices}
          onClose={() => setMoveRequest(null)}
          onSelect={(destination) => {
            if (moveEntry({ channelId: channel.id, chain, entryId: moveEntryId }, destination)) {
              setMoveRequest(null);
              setMoveFocus(destination);
            }
          }}
        />
      )}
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
  outputTargetChoices: controlledOutputTargetChoices,
  outputRoutingWarning: controlledOutputRoutingWarning,
  onRoutingIssue: controlledOnRoutingIssue,
  onOpenEffectInterface,
  onRemoveSubChannel,
  selection: controlledSelection,
  onSelectionChange: controlledOnSelectionChange,
  projectEffectNodes = [],
  renderMeter = true,
  panningEnabled = true,
}: ChannelStripProps): React.ReactElement {
  const [localSelection, setLocalSelection] = useState<MixerChainSelection | null>(null);
  const [localRoutingIssue, setLocalRoutingIssue] = useState<string>();
  const onRoutingIssue = controlledOnRoutingIssue ?? setLocalRoutingIssue;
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
  const [nameDraft, setNameDraft] = useState<{
    sessionId: number;
    original: string;
    value: string;
  } | null>(null);
  const [nameIssue, setNameIssue] = useState<string>();
  const nameIssueId = useId();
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
  const nameInputRef = useRef<HTMLInputElement>(null);
  const restoreNameFocus = useRef(false);
  const editingName =
    nameDraft !== null &&
    nameDraft.sessionId === projectSessionId &&
    nameDraft.original === channel.name;
  useEffect(() => {
    if (editingName) {
      nameInputRef.current?.focus();
      nameInputRef.current?.select();
    } else if (restoreNameFocus.current) {
      restoreNameFocus.current = false;
      nameRef.current?.focus();
    }
  }, [editingName]);
  useEffect(() => {
    if (nameDraft && !editingName) setNameDraft(null);
  }, [editingName, nameDraft]);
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

  const outputTargetChoices = useMemo(
    () =>
      controlledOutputTargetChoices ??
      (mixer ? getOutputTargetChoices(mixer, channel.id) : EMPTY_TARGET_CHOICES),
    [controlledOutputTargetChoices, mixer, channel.id],
  );
  const selectedOutput = outputTargetChoices.find(
    ({ target }) => target.name === channel.outChannel,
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

  const sendTargetChoices = useMemo(
    () =>
      sendDialogMixer
        ? getSendTargetChoices(sendDialogMixer, channel.id, sendEditorEntryId ?? undefined)
        : EMPTY_TARGET_CHOICES,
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

  const handleOpenSendEditorForEntry = useCallback(
    (entry: MixerSendEntrySnapshot, _chain: MixerChainKind, opener: HTMLDivElement | null) => {
      opener?.focus();
      setSendEditorEntryId(entry.entryId);
    },
    [],
  );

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

  const beginNameEdit = () => {
    if (!canRename) return;
    onRoutingIssue();
    setNameIssue(undefined);
    setNameDraft({ sessionId: projectSessionId, original: channel.name, value: channel.name });
  };

  const finishNameEdit = (restoreFocus: boolean) => {
    restoreNameFocus.current = restoreFocus;
    setNameDraft(null);
    setNameIssue(undefined);
  };

  const commitNameEdit = (restoreFocus: boolean) => {
    if (!editingName || !nameDraft) return;
    const trimmed = nameDraft.value.trim();
    if (trimmed !== channel.name) {
      const current = resolveMixer();
      const issue =
        isSubChannel && current ? validateSubChannelRename(current, channel.id, trimmed) : null;
      if (issue) {
        if (restoreFocus) {
          setNameIssue(issue.message);
          return;
        }
        onRoutingIssue(issue.message);
      } else if (trimmed) {
        onPatch({ type: 'updateChannel', channelId: channel.id, patch: { name: trimmed } });
      }
    }
    finishNameEdit(restoreFocus);
  };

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
        className={cn(
          channelNameClassName,
          canRename && 'focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-app-focus',
        )}
        title={canRename ? `${displayName} (double-click to rename)` : displayName}
        aria-label={canRename && !editingName ? `Rename ${displayName}` : undefined}
        aria-keyshortcuts={
          canRename && !editingName ? (isSubChannel ? 'Enter F2 Delete' : 'Enter F2') : undefined
        }
        data-mixer-rename={canRename && !editingName ? '' : undefined}
        role={canRename && !editingName ? 'button' : undefined}
        tabIndex={canRename && !editingName ? 0 : undefined}
        onDoubleClick={(event) => {
          if (event.target === event.currentTarget) beginNameEdit();
        }}
        onClick={(event) => {
          if (!editingName && event.target === event.currentTarget && event.detail === 0)
            beginNameEdit();
        }}
        onKeyDown={(event) => {
          if (
            !canRename ||
            editingName ||
            event.target !== event.currentTarget ||
            event.altKey ||
            event.ctrlKey ||
            event.metaKey ||
            event.shiftKey
          )
            return;
          if (event.key === 'F2' || event.key === 'Enter' || event.key === ' ') beginNameEdit();
          else if (isSubChannel && event.key === 'Delete') onRemoveSubChannel?.(channel.id);
          else return;
          event.stopPropagation();
          event.preventDefault();
        }}
        ref={nameRef}
      >
        {editingName && nameDraft ? (
          <input
            ref={nameInputRef}
            type="text"
            className="mixer-channel-name-input"
            value={nameDraft.value}
            aria-label={isSubChannel ? 'Subchannel name' : 'Channel name'}
            aria-invalid={Boolean(nameIssue)}
            aria-describedby={nameIssue ? nameIssueId : undefined}
            onChange={(event) => {
              setNameDraft({ ...nameDraft, value: event.target.value });
              setNameIssue(undefined);
            }}
            onBlur={() => commitNameEdit(false)}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return;
              if (event.key === 'Enter') commitNameEdit(true);
              else if (event.key === 'Escape') finishNameEdit(true);
              else return;
              event.stopPropagation();
              event.preventDefault();
            }}
          />
        ) : (
          displayName
        )}
      </div>
      {editingName && nameIssue && (
        <p id={nameIssueId} role="alert" className="px-1 text-role-callout text-app-warning">
          {nameIssue}
        </p>
      )}
      {!controlledOnRoutingIssue && localRoutingIssue && (
        <p role="status" className="px-1 text-role-callout text-app-warning">
          {localRoutingIssue}
        </p>
      )}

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
        getMixer={resolveMixer}
        onRoutingIssue={onRoutingIssue}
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
        getMixer={resolveMixer}
        onRoutingIssue={onRoutingIssue}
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
            value={selectedOutput?.target.id ?? ''}
            onValueChange={(id) => {
              const choice = outputTargetChoices.find(({ target }) => target.id === id);
              if (choice && !choice.issue) handleOutChannelChange(choice.target.name);
            }}
            title={channel.outChannel}
            aria-label={`Output for ${displayName}`}
            options={[
              ...(!selectedOutput
                ? [{ value: '', label: channel.outChannel, disabled: true }]
                : []),
              ...outputTargetChoices.map(({ target, issue }) => ({
                value: target.id,
                label: target.name,
                disabled: Boolean(issue),
                description: issue?.message,
              })),
            ]}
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
            <div className="mixer-channel-strip" data-mixer-strip-id={channel.id}>
              {stripContent}
            </div>
          </ContextMenu.Trigger>
          <PopoutContextMenuPortal>
            <ContextMenu.Content
              {...portalEventIsolationProps}
              onKeyDownCapture={navigatePopoutMenu}
              className="editor-context-menu"
            >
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
        <div className="mixer-channel-strip" data-mixer-strip-id={channel.id}>
          {stripContent}
        </div>
      )}

      {addSend && addSend.sessionId === projectSessionId && (
        <MixerSendDestinationDialog
          title="Add Send"
          prompt="Choose a destination"
          choices={sendTargetChoices.map(({ target, issue }) => ({
            id: target.id,
            label: target.name,
            target,
            reason: issue?.message,
          }))}
          onClose={closeAddSend}
          onSelect={(target) => {
            const current = resolveMixer();
            if (
              !current ||
              !getSendTargetChoices(current, channel.id).some(
                (candidate) =>
                  candidate.target.id === target.id &&
                  candidate.target.name === target.name &&
                  !candidate.issue,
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
          targets={sendTargetChoices}
          channelId={channel.id}
          projectSessionId={projectSessionId}
          getRevision={
            getProjectRevision ?? (() => projectRevision ?? getProjectDocumentRevision())
          }
          onRetarget={(target) => {
            const current = resolveMixer();
            if (
              !current ||
              validateSendTarget(current, channel.id, target, sendEditorEntry.entryId)
            )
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
