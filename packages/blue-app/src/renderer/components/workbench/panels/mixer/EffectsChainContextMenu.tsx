import React, { useState } from 'react';
import * as ContextMenu from '@radix-ui/react-context-menu';
import type {
  MixerChainEntrySnapshot,
  MixerChainKind,
  MixerEffectEntrySnapshot,
  MixerPatch,
  MixerSendEntrySnapshot,
} from '../../../../../shared/project-editor';
import {
  PopoutContextMenuPortal,
  navigatePopoutMenu,
  portalEventIsolationProps,
} from '../../../../hooks/host-portals';

interface EffectsChainContextMenuProps {
  children: React.ReactNode;
  entries: MixerChainEntrySnapshot[];
  selectedIndex: number;
  chain: MixerChainKind;
  channelId: string;
  isMaster: boolean;
  onPatch: (patch: MixerPatch) => void;
  onAddNewEffect: () => void;
  onAddSend: () => void;
  onOpenEffectEditor: (entry: MixerEffectEntrySnapshot) => void;
  onOpenSendEditor: (entry: MixerSendEntrySnapshot, chain: MixerChainKind) => void;
  onOpenEditEffectDialog: (entry: MixerEffectEntrySnapshot, chain: MixerChainKind) => void;
  onMoveSend: (entry: MixerSendEntrySnapshot) => void;
  canPaste: boolean;
  getPasteIssue: () => string | undefined;
  onPaste: () => void;
  onProjectClipboardCapture: (operation: 'copy' | 'cut') => void;
}

function MenuItem({
  children,
  disabled,
  onSelect,
}: {
  children: React.ReactNode;
  disabled?: boolean;
  onSelect: () => void;
}): React.ReactElement {
  return (
    <ContextMenu.Item className="editor-context-menu__item" disabled={disabled} onSelect={onSelect}>
      {children}
    </ContextMenu.Item>
  );
}

export default function EffectsChainContextMenu({
  children,
  entries,
  selectedIndex,
  chain,
  channelId,
  isMaster,
  onPatch,
  onAddNewEffect,
  onAddSend,
  onOpenEffectEditor,
  onOpenSendEditor,
  onOpenEditEffectDialog,
  onMoveSend,
  canPaste,
  getPasteIssue,
  onPaste,
  onProjectClipboardCapture,
}: EffectsChainContextMenuProps): React.ReactElement {
  const selected =
    selectedIndex >= 0 && selectedIndex < entries.length ? entries[selectedIndex] : null;
  const isEffect = selected?.kind === 'effect';
  const hasSelection = selected !== null;
  const [open, setOpen] = useState(false);
  const pasteIssue = open ? getPasteIssue() : undefined;

  return (
    <ContextMenu.Root onOpenChange={setOpen}>
      <ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>
      <PopoutContextMenuPortal>
        <ContextMenu.Content
          {...portalEventIsolationProps}
          onKeyDownCapture={navigatePopoutMenu}
          className="editor-context-menu"
        >
          <MenuItem onSelect={onAddNewEffect}>Add New Effect</MenuItem>

          <MenuItem disabled={isMaster} onSelect={onAddSend}>
            Add Send
          </MenuItem>

          <ContextMenu.Separator className="editor-context-menu__separator" />

          <MenuItem
            disabled={selectedIndex <= 0}
            onSelect={() => {
              if (!selected) return;
              onPatch({
                type: 'reorderChainEntry',
                channelId,
                chain,
                entryId: selected.entryId,
                from: selectedIndex,
                to: selectedIndex - 1,
              });
            }}
          >
            Push Up
          </MenuItem>
          <MenuItem
            disabled={!hasSelection || selectedIndex >= entries.length - 1}
            onSelect={() => {
              if (!selected) return;
              onPatch({
                type: 'reorderChainEntry',
                channelId,
                chain,
                entryId: selected.entryId,
                from: selectedIndex,
                to: selectedIndex + 1,
              });
            }}
          >
            Push Down
          </MenuItem>

          {selected?.kind === 'send' && (
            <MenuItem onSelect={() => onMoveSend(selected)}>Move Send…</MenuItem>
          )}

          <ContextMenu.Separator className="editor-context-menu__separator" />

          <MenuItem
            disabled={!hasSelection}
            onSelect={() => {
              if (!selected) return;
              if (selected.kind === 'effect') {
                onOpenEffectEditor(selected);
              } else {
                onOpenSendEditor(selected, chain);
              }
            }}
          >
            {isEffect
              ? 'Open Editor for Effect'
              : hasSelection
                ? 'Open Editor for Send'
                : 'Open Editor'}
          </MenuItem>

          <MenuItem
            disabled={!isEffect || !hasSelection}
            onSelect={() => {
              if (isEffect && selected) {
                onOpenEditEffectDialog(selected, chain);
              }
            }}
          >
            Edit Effect Definition
          </MenuItem>

          <MenuItem
            disabled={!hasSelection}
            onSelect={() => {
              if (!selected) return;
              onPatch({
                type: selected.kind === 'effect' ? 'updateEffect' : 'updateSend',
                channelId,
                chain,
                entryId: selected.entryId,
                patch: { enabled: !selected.enabled },
              });
            }}
          >
            {selected?.enabled
              ? isEffect
                ? 'Disable Effect'
                : 'Disable Send'
              : isEffect
                ? 'Enable Effect'
                : 'Enable Send'}
          </MenuItem>

          <ContextMenu.Separator className="editor-context-menu__separator" />

          <MenuItem
            disabled={!hasSelection}
            onSelect={() => {
              if (!selected) return;
              onPatch({
                type: 'duplicateChainEntry',
                channelId,
                chain,
                entryId: selected.entryId,
              });
            }}
          >
            Duplicate
          </MenuItem>

          <ContextMenu.Separator className="editor-context-menu__separator" />

          <MenuItem
            disabled={!isEffect}
            onSelect={() => {
              onProjectClipboardCapture('cut');
            }}
          >
            Cut
          </MenuItem>
          <MenuItem
            disabled={!hasSelection}
            onSelect={() => {
              onProjectClipboardCapture('copy');
            }}
          >
            Copy
          </MenuItem>
          <MenuItem disabled={!canPaste || Boolean(pasteIssue)} onSelect={onPaste}>
            Paste
            {pasteIssue && <span className="ml-2 text-role-callout">{pasteIssue}</span>}
          </MenuItem>

          <ContextMenu.Separator className="editor-context-menu__separator" />

          <MenuItem
            disabled={!hasSelection}
            onSelect={() => {
              if (!selected) return;
              onPatch({
                type: 'removeChainEntry',
                channelId,
                chain,
                entryId: selected.entryId,
              });
            }}
          >
            Remove
          </MenuItem>
        </ContextMenu.Content>
      </PopoutContextMenuPortal>
    </ContextMenu.Root>
  );
}
