import '../styles/index.css';
import { BlueData, BSBFileSelector, Channel, Effect, GenericInstrument, Send } from '@blue/data';
import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { userEvent } from 'vite-plus/test/browser';
import {
  applyProjectDocumentPatch,
  createEffectEditorSnapshot,
  createMixerSnapshot,
} from '../../shared/project-editor';
import type { MixerPatch } from '../../shared/project-editor/contract';
import { getMixerEntrySnapshotId } from '../../shared/project-editor/identity';
import { useLibraryStore } from '../stores/library-store';
import { BLUE_LIBRARY_DRAG_MIME } from '../components/libraries/library-drag-drop';
import type { LibraryBrowseNode } from '../../shared/unified-library';
import ChannelStrip from '../components/workbench/panels/mixer/ChannelStrip';
import EffectInterfacePanel from '../components/effect-editor/EffectInterfacePanel';

describe('Mixer effect gestures', () => {
  let host: HTMLDivElement;
  let root: Root;
  let data: BlueData;
  let patches: MixerPatch[];
  let libraryNodes: LibraryBrowseNode[];
  const unchangedLibrary = useLibraryStore.getState();
  let priorApi: typeof window.blueAPI;

  beforeEach(() => {
    priorApi = window.blueAPI;
    window.blueAPI = {
      ...priorApi,
      beginLibraryDrag: vi.fn(async () => ({
        ok: true as const,
        value: { expiresAt: Date.now() + 30000 },
      })),
      cancelLibraryDrag: vi.fn(async () => ({ ok: true as const, value: undefined })),
    };
    host = document.createElement('div');
    document.body.appendChild(host);
    root = createRoot(host);
    data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setName('Bass');
    data.getArrangement().addInstrumentWithId(instrument, '1');
    const bass = new Channel();
    bass.setName('Bass');
    bass.setAssociation('1');
    const echo = new Effect();
    echo.setName('Echo');
    getMixerEntrySnapshotId(echo, 'echo');
    const send = new Send();
    send.setSendChannel('Master');
    bass.getPreEffects().push(echo, send);
    data.getMixer().getChannels().push(bass);
    patches = [];
    libraryNodes = [];
    render();
  });
  afterEach(() => {
    act(() => root.unmount());
    host.remove();
    window.blueAPI = priorApi;
    useLibraryStore.setState(unchangedLibrary, true);
  });

  function render() {
    const mixer = createMixerSnapshot(data.getMixer());
    const onPatch = (value: Record<string, unknown>) => {
      const patch = value as MixerPatch;
      if (!applyProjectDocumentPatch(data, { mixer: patch }))
        throw new Error('Invalid mixer gesture');
      patches.push(patch);
      render();
    };
    act(() => {
      root.render(
        <>
          {[mixer.channels[0]!, mixer.master].map((channel) => (
            <ChannelStrip
              key={channel.id}
              channel={channel}
              mixer={mixer}
              isMaster={channel.channelKind === 'master'}
              isSubChannel={false}
              projectSessionId={1}
              projectRevision={patches.length}
              onPatch={onPatch}
              projectEffectNodes={libraryNodes}
            />
          ))}
        </>,
      );
    });
  }

  function chain(name: string): HTMLElement {
    const element = host.querySelector<HTMLElement>('[aria-label="' + name + '"]');
    if (!element) throw new Error('Missing ' + name);
    return element;
  }
  function drag(element: Element, event: string, dataTransfer: DataTransfer) {
    act(() =>
      element.dispatchEvent(
        new DragEvent(event, { bubbles: true, cancelable: true, dataTransfer }),
      ),
    );
  }
  async function menu(element: Element, command: string) {
    act(() =>
      element.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })),
    );
    const item = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (node) => node.textContent === command,
    );
    expect(item).toBeDefined();
    await act(async () => userEvent.click(item!));
  }

  it('keeps long Post chains scrollable without extending the surrounding dock', () => {
    // Like Dockview, the panel provides a positioned, scrollable ancestor.
    host.className = 'relative flex overflow-auto';
    host.style.height = '375px';
    for (const strip of [data.getMixer().getChannels()[0]!, data.getMixer().getMaster()]) {
      for (let i = 0; i < 8; i++) {
        const effect = new Effect();
        effect.setName(`Delay ${i}`);
        strip.getPostEffects().push(effect);
      }
    }
    render();

    expect(host.scrollHeight).toBe(host.clientHeight);
    for (const name of ['Bass', 'Master']) {
      const list = chain(`Post chain for ${name}`);
      expect(list.scrollHeight).toBeGreaterThan(list.clientHeight);
      list.scrollTop = list.scrollHeight;
      expect(list.scrollTop).toBeGreaterThan(0);
      expect(host.scrollTop).toBe(0);
    }
  });

  it('keeps cancelled and adjacent drops neutral and moves an effect across strips in one patch', () => {
    const source = chain('Pre chain for Bass');
    const echo = source.querySelector<HTMLElement>('[role="option"]')!;
    const target = chain('Post chain for Master');
    const transfer = new DataTransfer();
    drag(echo, 'dragstart', transfer);
    drag(echo, 'dragend', transfer);
    expect(patches).toEqual([]);
    drag(echo, 'dragstart', transfer);
    drag(echo, 'dragover', transfer);
    drag(echo, 'drop', transfer);
    expect(patches).toEqual([]);
    drag(echo, 'dragstart', transfer);
    drag(target, 'dragover', transfer);
    drag(target, 'drop', transfer);
    expect(patches).toEqual([
      {
        type: 'moveChainEntryAcrossChains',
        fromChannelId: '1',
        fromChain: 'pre',
        toChannelId: 'master',
        toChain: 'post',
        entryId: 'echo',
        index: 0,
      },
    ]);
    expect(source.textContent).not.toContain('Echo');
    expect(target.querySelector('[role="option"]')?.textContent).toBe('Echo');
  });

  it('commits a new definition only when its editor is confirmed', async () => {
    const target = chain('Post chain for Master');
    for (const action of ['Cancel', 'OK']) {
      await menu(target, 'Add New Effect');
      const button = () =>
        Array.from(host.querySelectorAll('button')).find((el) => el.textContent === action);
      await vi.waitFor(() => expect(button()).toBeDefined());
      expect(patches).toEqual([]);
      await act(async () => userEvent.click(button()!));
      await vi.waitFor(() => expect(button()).toBeUndefined());
    }
    await vi.waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0]).toMatchObject({
      type: 'addEffectFromLibrary',
      channelId: 'master',
      chain: 'post',
      effectXml: expect.stringContaining('<effect>'),
    });
    expect(target.querySelectorAll('[role="option"]')).toHaveLength(1);
  });

  it('edits the selected copy through the real file selector after it moves to another strip', async () => {
    const file = new BSBFileSelector();
    file.id = 'same-selector';
    file.objectName = 'sampleFile';
    file.fileName = 'original.wav';
    const original = data.getMixer().getChannels()[0]!.getPreEffects()[0] as Effect;
    original.getGraphicInterface().getRootGroup().addChild(file);
    const pasted = original.deepCopy('history') as Effect;
    const fileChooser = vi.fn(async () => 'moved-copy.wav');
    window.blueAPI.openBsbFileSelector = fileChooser;
    const patchOriginal = vi.fn();
    const patchMoved = vi.fn();
    const snapshot = (effect: Effect, entryId: string, channelId: string, chain: 'pre' | 'post') =>
      createEffectEditorSnapshot(effect, entryId, 'project', {
        projectRef: { channelId, chain, entryId },
      });
    act(() => {
      root.render(
        <>
          <section aria-label="Original effect interface">
            <EffectInterfacePanel
              snapshot={snapshot(original, 'echo', '1', 'pre')}
              onPatch={patchOriginal}
            />
          </section>
          <section aria-label="Moved copy interface">
            <EffectInterfacePanel
              snapshot={snapshot(pasted, 'copy', 'master', 'post')}
              onPatch={patchMoved}
            />
          </section>
        </>,
      );
    });
    const copy = chain('Moved copy interface');
    const browse = () =>
      [...copy.querySelectorAll('button')].find((button) => button.textContent === '...');
    await vi.waitFor(() => expect(browse()).toBeDefined());
    await act(async () => userEvent.click(browse()!));
    expect(fileChooser).toHaveBeenCalledWith('original.wav');
    expect(patchMoved).toHaveBeenCalledOnce();
    expect(patchMoved.mock.lastCall?.[0]).toEqual({
      bsbInterface: {
        type: 'updateWidgetProperties',
        widgetId: 'same-selector',
        properties: { fileName: 'moved-copy.wav' },
      },
    });
    expect(patchOriginal).not.toHaveBeenCalled();
  });

  it('uses the selected entry for Duplicate, Push Down, and Remove', async () => {
    const source = chain('Pre chain for Bass');
    const first = source.querySelector<HTMLElement>('[role="option"]')!;
    await act(async () => userEvent.click(first));
    await menu(first, 'Duplicate');
    expect(source.querySelectorAll('[role="option"]')).toHaveLength(3);
    await menu(first, 'Push Down');
    await menu(first, 'Remove');
    expect(patches.map((patch) => patch.type)).toEqual([
      'duplicateChainEntry',
      'reorderChainEntry',
      'removeChainEntry',
    ]);
    expect(patches[2]).toMatchObject({ entryId: 'echo' });
    expect(source.querySelectorAll('[role="option"]')).toHaveLength(2);
  });
  it('routes Library drop, Cut and Paste gestures using their resolved destination and entry identity', async () => {
    const source = chain('Pre chain for Bass');
    const target = chain('Post chain for Master');
    const node: LibraryBrowseNode = {
      key: {
        scope: 'projectOwned',
        libraryType: 'effect',
        projectSessionId: 1,
        locator: { kind: 'effect', channelId: '1', chain: 'pre', entryId: 'echo' },
      },
      nodeId: 'project-echo',
      parentId: 'project-effects',
      libraryType: 'effect',
      scope: 'projectOwned',
      nodeKind: 'item',
      displayName: 'Echo',
      breadcrumb: ['Bass', 'Pre', 'Echo'],
      supportStatus: 'supported',
      objectType: 'Effect',
      revision: 'echo-payload',
      hasChildren: false,
    };
    libraryNodes = [node];
    const transfer = vi.fn(async () => true);
    const capture = vi.fn(async () => true);
    act(() =>
      useLibraryStore.setState({
        transferToProject: transfer,
        captureClipboard: capture,
        clipboard: {
          operation: 'cut',
          capturedAt: 1,
          source: { kind: 'buffer', clipboardId: 'effect-buffer', libraryType: 'effect' },
        },
      }),
    );
    render();
    const row = source.querySelector<HTMLElement>('[role="option"]')!;
    await act(async () => userEvent.click(row));
    await menu(row, 'Cut');
    expect(capture).toHaveBeenCalledWith(node, 'cut');
    await menu(target, 'Paste');
    expect(transfer).toHaveBeenCalledWith(
      {
        kind: 'clipboard',
        source: { kind: 'buffer', clipboardId: 'effect-buffer', libraryType: 'effect' },
      },
      expect.objectContaining({
        kind: 'effectChain',
        channelId: 'master',
        chain: 'post',
        insertIndex: 0,
        projectSessionId: 1,
      }),
    );
    const dragData = new DataTransfer();
    dragData.setData(
      BLUE_LIBRARY_DRAG_MIME,
      JSON.stringify({ dragSessionId: 'user-library-effect', libraryType: 'effect' }),
    );
    const marker = target.querySelector<HTMLElement>('[aria-label^="Insert Effect at end"]')!;
    drag(marker, 'dragover', dragData);
    drag(marker, 'drop', dragData);
    await vi.waitFor(() =>
      expect(transfer).toHaveBeenCalledWith(
        { kind: 'drag', dragSessionId: 'user-library-effect' },
        expect.objectContaining({
          kind: 'effectChain',
          channelId: 'master',
          chain: 'post',
          insertIndex: 0,
        }),
      ),
    );
    expect(patches).toEqual([]); // The Library owns these transactions.
  });
});
