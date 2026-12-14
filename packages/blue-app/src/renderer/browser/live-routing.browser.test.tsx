import '../styles/index.css';
import { BlueData, Channel, Effect, GenericInstrument, Send } from '@blue/data';
import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { userEvent } from 'vite-plus/test/browser';
import { applyProjectDocumentPatch, createMixerSnapshot } from '../../shared/project-editor';
import type { MixerPatch } from '../../shared/project-editor/contract';
import { getMixerEntrySnapshotId } from '../../shared/project-editor/identity';
import type { LibraryServiceSnapshot } from '../../shared/unified-library';
import MixerPanel from '../components/workbench/panels/MixerPanel';
import ChannelStrip from '../components/workbench/panels/mixer/ChannelStrip';
import { HostDocumentContext } from '../hooks/use-host-document';
import { useLibraryStore } from '../stores/library-store';
import { useProjectStore } from '../stores/project-store';

describe('live Mixer Send editing', () => {
  it.each(['main', 'detached'])(
    'chooses the first destination and cancels in the %s host',
    async (host) => {
      const frame = host === 'detached' ? document.createElement('iframe') : null;
      if (frame) document.body.appendChild(frame);
      const hostDocument = frame?.contentDocument ?? document;
      const mount = hostDocument.createElement('div');
      hostDocument.body.appendChild(mount);
      const root = createRoot(mount);
      const project = new BlueData();
      project.getArrangement().addInstrumentWithId(new GenericInstrument(), 'lead');
      const lead = new Channel();
      lead.setName('Lead');
      lead.setAssociation('lead');
      const room = new Channel();
      room.setName('Room');
      project.getMixer().getChannels().push(lead);
      project.getMixer().getSubChannels().push(room);
      const applied: MixerPatch[] = [];
      function render() {
        const mixer = createMixerSnapshot(project.getMixer());
        root.render(
          <HostDocumentContext.Provider value={hostDocument}>
            <ChannelStrip
              mixer={mixer}
              channel={mixer.channels[0]!}
              isMaster={false}
              isSubChannel={false}
              projectSessionId={1}
              onPatch={(patch) => {
                applied.push(patch as MixerPatch);
                applyProjectDocumentPatch(project, { mixer: patch as MixerPatch });
                render();
              }}
            />
          </HostDocumentContext.Provider>,
        );
      }
      const key = (element: EventTarget, value: string, type = 'keydown') => {
        const Key = hostDocument.defaultView!.KeyboardEvent;
        act(() => {
          element.dispatchEvent(
            new Key(type, {
              key: value === 'Alt+Enter' ? 'Enter' : value,
              altKey: value === 'Alt+Enter',
              bubbles: true,
              cancelable: true,
            }),
          );
        });
      };
      try {
        act(render);
        const list = mount.querySelector<HTMLElement>('[aria-label="Post chain for Lead"]')!;
        // Insert is available without selecting an existing effect or Send.
        list.focus();
        key(list, 'Alt+Enter');
        const dialog = hostDocument.querySelector('[role="dialog"][aria-label="Add Send"]')!;
        expect(dialog).toBeTruthy();
        if (frame)
          expect(document.querySelector('[role="dialog"][aria-label="Add Send"]')).toBeNull();
        expect(applied).toEqual([]);
        key(hostDocument.activeElement!, 'Escape');
        expect(hostDocument.querySelector('[role="dialog"]')).toBeNull();
        expect(hostDocument.activeElement).toBe(list);
        expect(applied).toEqual([]);

        if (host === 'main') {
          act(() => {
            list.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
          });
          const addSend = Array.from(
            hostDocument.querySelectorAll<HTMLElement>('[role="menuitem"]'),
          ).find((item) => item.textContent === 'Add Send')!;
          await act(async () => userEvent.click(addSend));
        } else {
          key(list, 'Insert');
        }
        const chooser = hostDocument.querySelector('[role="dialog"]')!;
        const buttons = [...chooser.querySelectorAll('button')];
        expect(buttons.some((button) => button.textContent === 'Master')).toBe(true);
        await act(async () => {
          buttons.find((button) => button.textContent === 'Room')!.click();
        });
        expect(applied).toEqual([
          expect.objectContaining({ type: 'addSend', sendChannel: 'Room', chain: 'post' }),
        ]);
        expect((lead.getPostEffects()[0] as Send).getSendChannel()).toBe('Room');
      } finally {
        act(() => root.unmount());
        mount.remove();
        frame?.remove();
      }
    },
  );

  it('uses a transient amount preview and Escape restores the initial display without a patch', async () => {
    const mount = document.createElement('div');
    document.body.appendChild(mount);
    const root = createRoot(mount);
    const {
      documentId,
      applyProjectDocumentPatch: previousApply,
      flushPendingPatches: previousFlush,
    } = useProjectStore.getState();
    const commit = vi.fn(async () => {});
    const priorApi = window.blueAPI;
    const preview = vi.fn(async () => ({ status: 'applied' as const }));
    const onPatch = vi.fn();
    useProjectStore.setState({
      documentId: 'routing-test',
      applyProjectDocumentPatch: commit,
      flushPendingPatches: async () => {},
    });
    window.blueAPI = { ...priorApi, sendMixerRealtimeSendUpdate: preview };
    const project = new BlueData();
    const lead = new Channel();
    lead.setName('Lead');
    lead.setAssociation('lead');
    const send = new Send();
    send.setLevel(0.5);
    lead.getPostEffects().push(send);
    project.getMixer().getChannels().push(lead);
    const renderMixer = () => {
      const mixer = createMixerSnapshot(project.getMixer());
      act(() =>
        root.render(
          <HostDocumentContext.Provider value={document}>
            <ChannelStrip
              mixer={mixer}
              channel={mixer.channels[0]!}
              isMaster={false}
              isSubChannel={false}
              projectSessionId={1}
              projectRevision={7}
              onPatch={onPatch}
            />
          </HostDocumentContext.Provider>,
        ),
      );
    };
    try {
      renderMixer();
      const list = mount.querySelector<HTMLElement>('[aria-label="Post chain for Lead"]')!;
      list.focus();
      await act(async () => userEvent.keyboard('{ArrowDown}{Enter}'));
      const input = document.querySelector<HTMLInputElement>(
        'input[aria-label="Send amount for Master"]',
      )!;
      expect(input.value).toBe('50');
      input.focus();
      const setNativeValue = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        'value',
      )!.set!;
      await act(async () => {
        setNativeValue.call(input, '65');
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      expect(preview).toHaveBeenLastCalledWith(
        expect.objectContaining({ phase: 'preview', amount: 0.65 }),
      );
      await act(async () => userEvent.keyboard('{Escape}'));
      expect(preview).toHaveBeenLastCalledWith(expect.objectContaining({ phase: 'cancel' }));
      expect(onPatch).not.toHaveBeenCalled();
      expect(input.value).toBe('50');
      expect(commit).not.toHaveBeenCalled();

      // After Escape the thumb can still emit input until pointer release.
      await act(async () => {
        vi.spyOn(input, 'setPointerCapture').mockImplementation(() => {});
        input.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 2, bubbles: true }));
        setNativeValue.call(input, '38');
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      await act(async () => userEvent.keyboard('{Escape}'));
      await act(async () => {
        setNativeValue.call(input, '39');
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.dispatchEvent(new PointerEvent('pointerup', { pointerId: 2, bubbles: true }));
      });
      expect(preview).toHaveBeenLastCalledWith(expect.objectContaining({ phase: 'cancel' }));
      expect(commit).not.toHaveBeenCalled();
      expect(input.value).toBe('50');

      const capture = vi.mocked(input.setPointerCapture);
      capture.mockClear();
      await act(async () => {
        input.dispatchEvent(
          new PointerEvent('pointerdown', { button: 2, pointerId: 3, bubbles: true }),
        );
      });
      expect(capture).not.toHaveBeenCalled();
      capture.mockImplementationOnce(() => {
        throw new DOMException('Pointer is no longer active', 'NotFoundError');
      });
      const lost = new PointerEvent('pointerdown', {
        button: 0,
        pointerId: 4,
        bubbles: true,
        cancelable: true,
      });
      await act(async () => input.dispatchEvent(lost));
      expect(lost.defaultPrevented).toBe(true);

      await act(async () => {
        input.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 5, bubbles: true }));
        setNativeValue.call(input, '70');
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      expect(preview).toHaveBeenLastCalledWith(
        expect.objectContaining({ phase: 'preview', amount: 0.7 }),
      );
      send.setLevel(0.25);
      renderMixer();
      expect(preview).toHaveBeenLastCalledWith(expect.objectContaining({ phase: 'cancel' }));
      expect(input.value).toBe('25');
      await act(async () => {
        setNativeValue.call(input, '74');
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.dispatchEvent(new PointerEvent('pointerup', { pointerId: 5, bubbles: true }));
      });
      expect(input.value).toBe('25');
      expect(commit).not.toHaveBeenCalled();

      await act(async () => {
        setNativeValue.call(input, '30');
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      const finish = Promise.withResolvers<{ status: 'applied' }>();
      preview.mockReturnValueOnce(finish.promise);
      await act(async () => {
        input.dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowRight', bubbles: true }));
      });
      expect(preview).toHaveBeenLastCalledWith(expect.objectContaining({ phase: 'finish' }));
      send.setLevel(0.4);
      renderMixer();
      expect(preview).toHaveBeenLastCalledWith(expect.objectContaining({ phase: 'cancel' }));
      await act(async () => finish.resolve({ status: 'applied' }));
      expect(input.value).toBe('40');
      expect(commit).not.toHaveBeenCalled();

      send.setLevel(0.5);
      renderMixer();

      const receipt = Promise.withResolvers<void>();
      commit.mockImplementationOnce(() => receipt.promise);
      // Multiple updates while the key is held still produce one history commit.
      await act(async () => {
        for (const amount of ['60', '63', '66']) {
          setNativeValue.call(input, amount);
          input.dispatchEvent(new Event('input', { bubbles: true }));
        }
        input.dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowRight', bubbles: true }));
      });
      expect(preview).toHaveBeenLastCalledWith(expect.objectContaining({ phase: 'finish' }));
      expect(commit).toHaveBeenCalledExactlyOnceWith(
        { mixer: expect.objectContaining({ type: 'updateSend', patch: { level: 0.66 } }) },
        expect.objectContaining({ label: 'Set Send Amount', expectedRevision: 7 }),
      );
      // The last step can even restore the original value before React renders the first receipt.
      await act(async () => {
        for (const amount of ['67', '50']) {
          setNativeValue.call(input, amount);
          input.dispatchEvent(new Event('input', { bubbles: true }));
          input.dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowLeft', bubbles: true }));
        }
        expect(commit).toHaveBeenCalledOnce();
        send.setLevel(0.66);
        renderMixer();
        receipt.resolve();
      });
      await vi.waitFor(() => expect(commit).toHaveBeenCalledTimes(2));
      expect(commit).toHaveBeenLastCalledWith(
        { mixer: expect.objectContaining({ type: 'updateSend', patch: { level: 0.5 } }) },
        expect.anything(),
      );
    } finally {
      act(() => root.unmount());
      mount.remove();
      useProjectStore.setState({
        documentId,
        applyProjectDocumentPatch: previousApply,
        flushPendingPatches: previousFlush,
      });
      window.blueAPI = priorApi;
    }
  });
});

describe('Live mixer routing gestures', () => {
  let data: BlueData;
  let patches: MixerPatch[];
  let root: Root | undefined;
  let host: HTMLDivElement | undefined;
  let frame: HTMLIFrameElement | undefined;
  let ownerDocument: Document;
  const projectState = useProjectStore.getState();
  const libraryState = useLibraryStore.getState();
  let priorApi: typeof window.blueAPI;
  let sessionId = 100;

  beforeEach(async () => {
    priorApi = window.blueAPI;
    sessionId++;
    let publishSnapshot: ((snapshot: LibraryServiceSnapshot) => void) | undefined;
    const librarySnapshot: LibraryServiceSnapshot = {
      phase: 'ready',
      contentRevision: 0,
      migrationState: 'never',
      userItemCounts: { instrument: 0, udo: 0, soundObject: 0, effect: 0 },
      projectSessionId: sessionId,
      writable: true,
      clipboard: null,
    };
    window.blueAPI = {
      ...priorApi,
      getLibraryServiceSnapshot: async () => librarySnapshot,
      onLibraryServiceSnapshot: (listener) => {
        publishSnapshot = listener;
        return () => {
          publishSnapshot = undefined;
        };
      },
      onLibraryChanged: () => () => {},
      browseLibraries: async ({ parent: { libraryType } }) => ({
        ok: true,
        value: {
          contentRevision: 0,
          parent: {
            key: null,
            nodeId: `root-${libraryType}`,
            parentId: null,
            libraryType,
            scope: 'user',
            nodeKind: 'root',
            displayName: libraryType,
            breadcrumb: [],
            supportStatus: 'supported',
            hasChildren: false,
          },
          children: [],
          nextCursor: null,
        },
      }),
      setLibraryClipboard: vi.fn(async (clipboard) => {
        publishSnapshot?.({ ...librarySnapshot, clipboard });
        return true;
      }),
    };
    await useLibraryStore.getState().initialize();
    data = new BlueData();
    patches = [];
    const mixer = data.getMixer();
    const instrument = new GenericInstrument();
    instrument.setName('Bass');
    data.getArrangement().addInstrumentWithId(instrument, '1');
    const source = new Channel();
    source.setName('Bass');
    source.setAssociation('1');
    source.setOutChannel('Master');
    const echo = new Effect();
    echo.setName('Echo');
    const send = new Send();
    getMixerEntrySnapshotId(send, 'original-tap');
    send.setSendChannel('Room');
    send.setLevel(0.4);
    send.setEnabled(false);
    source.getPreEffects().push(send, echo);
    mixer.getChannels().push(source);
    for (const name of ['Room', 'Hall']) {
      const sub = new Channel();
      sub.setName(name);
      sub.setOutChannel(name === 'Hall' ? 'Room' : 'Master');
      mixer.getSubChannels().push(sub);
    }
  });

  afterEach(() => {
    act(() => root?.unmount());
    frame?.remove();
    host?.remove();
    root = undefined;
    frame = undefined;
    useProjectStore.setState(projectState, true);
    useLibraryStore.getState().dispose();
    useLibraryStore.setState(libraryState, true);
    window.blueAPI = priorApi;
  });

  function mount(detached = false): void {
    ownerDocument = document;
    if (detached) {
      frame = document.createElement('iframe');
      frame.style.width = '900px';
      frame.style.height = '500px';
      document.body.append(frame);
      ownerDocument = frame.contentDocument!;
      for (const style of document.head.querySelectorAll('style')) {
        ownerDocument.head.append(style.cloneNode(true));
      }
    }
    host = ownerDocument.createElement('div');
    host.style.height = '410px';
    ownerDocument.body.append(host);
    root = createRoot(host);
    useProjectStore.setState({
      loaded: true,
      mixer: createMixerSnapshot(data.getMixer()),
      sessionId,
      applyProjectDocumentPatch: async (patch) => {
        if (!patch.mixer) throw new Error('Missing mixer patch');
        if (!applyProjectDocumentPatch(data, { mixer: patch.mixer })) {
          throw new Error('Invalid mixer gesture');
        }
        patches.push(patch.mixer);
        useProjectStore.setState({ mixer: createMixerSnapshot(data.getMixer()) });
      },
    });
    act(() =>
      root!.render(
        <HostDocumentContext.Provider value={ownerDocument}>
          <MixerPanel />
        </HostDocumentContext.Provider>,
      ),
    );
  }

  function byLabel(label: string): HTMLElement {
    const element = ownerDocument.querySelector<HTMLElement>(`[aria-label="${label}"]`);
    if (!element) throw new Error(`Missing control ${label}`);
    return element;
  }

  function button(text: string): HTMLButtonElement {
    const element = [
      ...ownerDocument.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'),
    ].find((candidate) => candidate.textContent?.trim() === text);
    if (!element) throw new Error(`Missing button ${text}`);
    return element;
  }

  function key(element: HTMLElement, value: string, modifiers?: KeyboardEventInit): void {
    const Keyboard = (ownerDocument.defaultView as Window & typeof globalThis).KeyboardEvent;
    act(() =>
      element.dispatchEvent(
        new Keyboard('keydown', {
          key: value,
          bubbles: true,
          cancelable: true,
          ...modifiers,
        }),
      ),
    );
  }

  function click(element: HTMLElement): void {
    act(() => element.click());
  }

  function enterText(input: HTMLInputElement, value: string): void {
    const { HTMLInputElement, Event } = ownerDocument.defaultView as Window & typeof globalThis;
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
  }

  function drag(element: Element, event: string, dataTransfer: DataTransfer): void {
    act(() =>
      element.dispatchEvent(
        new DragEvent(event, { bubbles: true, cancelable: true, dataTransfer }),
      ),
    );
  }

  const selected = (list: HTMLElement) =>
    list.querySelector('[role="option"][aria-selected="true"]');
  const rows = (list: HTMLElement) =>
    Array.from(list.querySelectorAll<HTMLElement>('[role="option"]'));

  it('moves one Send after an effect and across the fader and strips, with neutral cancellation', () => {
    mount();
    const pre = byLabel('Pre chain for Bass');
    const post = byLabel('Post chain for Bass');
    const hall = byLabel('Pre chain for Hall');
    const tap = rows(pre)[0]!;
    const transfer = new DataTransfer();
    drag(tap, 'dragstart', transfer);
    drag(tap, 'dragend', transfer);
    expect(patches).toEqual([]);

    pre.focus();
    key(pre, 'ArrowDown');
    key(pre, 'ArrowDown', { altKey: true });
    expect(rows(pre).map((row) => row.textContent)).toEqual(['Echo', 'SRoom']);
    key(pre, 'm', { altKey: true });
    key(ownerDocument.activeElement as HTMLElement, 'Escape');
    expect(ownerDocument.querySelector('[role="dialog"]')).toBeNull();
    expect(ownerDocument.activeElement).toBe(pre);
    expect(patches.map(({ type }) => type)).toEqual(['reorderChainEntry']);

    key(pre, 'm', { altKey: true });
    click(button('Bass Post'));
    expect(rows(pre).map((row) => row.textContent)).toEqual(['Echo']);
    expect(selected(post)?.textContent).toBe('SRoom');
    expect(ownerDocument.activeElement).toBe(post);

    const secondTransfer = new DataTransfer();
    const moved = rows(post)[0]!;
    drag(moved, 'dragstart', secondTransfer);
    const room = byLabel('Pre chain for Room');
    drag(room, 'dragover', secondTransfer);
    drag(room, 'drop', secondTransfer);
    expect(rows(post)[0]).toBe(moved);
    expect(rows(room)).toHaveLength(0);
    expect(patches).toHaveLength(2);
    drag(hall, 'dragover', secondTransfer);
    drag(hall, 'drop', secondTransfer);
    expect(rows(post)).toHaveLength(0);
    expect(selected(hall)?.textContent).toBe('SRoom');
    expect(ownerDocument.activeElement).toBe(hall);
    expect(patches.slice(1)).toEqual([
      expect.objectContaining({
        type: 'moveChainEntryAcrossChains',
        fromChain: 'pre',
        toChain: 'post',
        entryId: 'original-tap',
      }),
      expect.objectContaining({
        type: 'moveChainEntryAcrossChains',
        fromChain: 'post',
        toChain: 'pre',
        entryId: 'original-tap',
      }),
    ]);
  });

  it('offers Master explicitly, exposes unsafe nested destinations, and guards keyboard paste', async () => {
    mount();
    const room = byLabel('Pre chain for Room');
    room.focus();
    key(room, 'Insert');
    const invalid = [
      ...ownerDocument.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'),
    ].find((candidate) => candidate.textContent?.startsWith('Hall'))!;
    expect(invalid.disabled).toBe(true);
    expect(invalid.textContent).toMatch(/cycle|feedback/i);
    expect(patches).toEqual([]);
    click(button('Master'));
    expect(rows(room)[0]?.textContent).toBe('SMaster');

    const output = byLabel('Output for Room');
    output.focus();
    key(output, 'Enter');
    const hall = [...ownerDocument.querySelectorAll<HTMLElement>('[role="option"]')].find(
      (candidate) => candidate.textContent?.startsWith('Hall'),
    )!;
    expect(hall.getAttribute('aria-disabled')).toBe('true');
    expect(hall.textContent).toMatch(/cycle|feedback/i);
    await act(async () => userEvent.keyboard('{Escape}'));
    expect(output.getAttribute('aria-expanded')).toBe('false');

    const bass = byLabel('Pre chain for Bass');
    bass.focus();
    key(bass, 'ArrowDown');
    await act(async () => key(bass, 'c', { ctrlKey: true }));
    expect(useLibraryStore.getState().mixerSendClipboard?.entry).toMatchObject({
      kind: 'send',
      sendChannel: 'Room',
    });
    expect(window.blueAPI.setLibraryClipboard).toHaveBeenCalledWith(
      expect.objectContaining({ kind: 'mixerSend', projectSessionId: sessionId }),
    );
    expect(patches).toHaveLength(1);
    room.focus();
    key(room, 'v', { ctrlKey: true });
    expect(patches).toHaveLength(1);
    const status = ownerDocument.querySelector('.mixer-panel > [role="status"]');
    expect(status?.textContent).toMatch(/self|itself|cycle|feedback/i);

    const post = byLabel('Post chain for Bass');
    post.focus();
    key(post, 'v', { ctrlKey: true });
    expect(patches[1]?.type).toBe('pasteChainEntries');
    expect(rows(post)[0]?.textContent).toBe('SRoom');
    const snapshot = createMixerSnapshot(data.getMixer());
    const original = snapshot.channels[0]!.preChain[0]!;
    const duplicate = snapshot.channels[0]!.postChain[0]!;
    expect(duplicate).toMatchObject({
      kind: 'send',
      sendChannel: 'Room',
      level: 0.4,
      enabled: false,
    });
    expect(duplicate.entryId).not.toBe(original.entryId);
    key(post, 'd', { ctrlKey: true });
    expect(patches[2]?.type).toBe('duplicateChainEntry');
    expect(
      new Set(
        createMixerSnapshot(data.getMixer()).channels[0]!.postChain.map(({ entryId }) => entryId),
      ).size,
    ).toBe(2);
  });

  it('keeps a copied destination through rename and refuses a later strip reusing the name', async () => {
    mount(true);
    const bass = byLabel('Pre chain for Bass');
    bass.focus();
    key(bass, 'ArrowDown');
    await act(async () => key(bass, 'c', { ctrlKey: true }));
    const roomId = createMixerSnapshot(data.getMixer()).subChannels[0]!.id;
    const apply = (mixer: MixerPatch) =>
      act(() => {
        void useProjectStore.getState().applyProjectDocumentPatch({ mixer });
      });
    apply({ type: 'updateChannel', channelId: roomId, patch: { name: 'Chamber' } });
    const post = byLabel('Post chain for Bass');
    post.focus();
    key(post, 'v', { ctrlKey: true });
    expect(rows(post)[0]?.textContent).toBe('SChamber');
    apply({ type: 'removeSubChannel', channelId: roomId });
    apply({ type: 'addSubChannel', name: 'Room' });
    key(post, 'v', { ctrlKey: true });
    expect(rows(post).map((row) => row.textContent)).toEqual(['SMaster']);
    expect(patches.filter(({ type }) => type === 'pasteChainEntries')).toHaveLength(1);
  });

  it.each([false, true])(
    'returns focus to the output after ordinary keyboard selection (detached %s)',
    async (detached) => {
      mount(detached);
      const output = byLabel('Output for Hall');
      output.focus();
      key(output, 'Enter');
      const option = [...ownerDocument.querySelectorAll<HTMLElement>('[role="option"]')].find(
        (item) => item.textContent?.trim() === 'Master',
      )!;
      option.focus();
      key(option, 'Enter');
      await act(async () => new Promise<void>((resolve) => setTimeout(resolve, 0)));
      expect(output.getAttribute('aria-expanded')).toBe('false');
      expect(ownerDocument.activeElement).toBe(output);
    },
  );

  it.each([false, true])(
    'keeps removal focus when the output menu finishes closing (detached %s)',
    async (detached) => {
      mount(detached);
      const output = byLabel('Output for Hall');
      output.focus();
      key(output, 'Enter');
      const option = [...ownerDocument.querySelectorAll<HTMLElement>('[role="option"]')].find(
        (item) => item.textContent?.trim() === 'Room',
      )!;
      key(option, 'Enter');
      expect(output.getAttribute('aria-expanded')).toBe('false');
      const room = byLabel('Rename Room');
      room.focus();
      key(room, 'Delete');
      const neighbor = byLabel('Rename Hall');
      expect(ownerDocument.activeElement).toBe(neighbor);
      // Let the closed Select's deferred focus restoration run.
      await act(async () => new Promise<void>((resolve) => setTimeout(resolve, 0)));
      expect(ownerDocument.activeElement).toBe(neighbor);
    },
  );

  it('restores detached rename, move and removal focus inside the hosting document', () => {
    mount(true);
    const roomName = byLabel('Rename Room');
    roomName.focus();
    key(roomName, 'F2');
    const input = byLabel('Subchannel name') as HTMLInputElement;
    expect(ownerDocument.activeElement).toBe(input);
    enterText(input, 'Unused name');
    key(input, 'Escape');
    expect(ownerDocument.activeElement).toBe(roomName);
    expect(patches).toEqual([]);

    key(roomName, 'F2');
    const editor = byLabel('Subchannel name') as HTMLInputElement;
    enterText(editor, 'Hall');
    key(editor, 'Enter');
    expect(editor.getAttribute('aria-invalid')).toBe('true');
    expect(ownerDocument.activeElement).toBe(editor);
    expect(patches).toEqual([]);
    enterText(editor, 'Chamber');
    key(editor, 'Enter');
    const renamed = byLabel('Rename Chamber');
    expect(ownerDocument.activeElement).toBe(renamed);
    expect(rows(byLabel('Pre chain for Bass'))[0]?.textContent).toBe('SChamber');

    const bass = byLabel('Pre chain for Bass');
    bass.focus();
    key(bass, 'ArrowDown');
    key(bass, 'm', { altKey: true });
    expect(document.querySelector('[aria-label="Move Send"]')).toBeNull();
    expect(byLabel('Move Send').ownerDocument).toBe(ownerDocument);
    key(ownerDocument.activeElement as HTMLElement, 'Escape');
    expect(ownerDocument.activeElement).toBe(bass);

    key(renamed, 'Delete');
    expect(ownerDocument.activeElement).toBe(byLabel('Rename Hall'));
    expect(rows(byLabel('Pre chain for Bass'))[0]?.textContent).toBe('SMaster');
    expect(patches.map(({ type }) => type)).toEqual(['updateChannel', 'removeSubChannel']);
  });
});
