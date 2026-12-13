import '../styles/index.css';
import { BlueData, Channel, GenericInstrument, Send } from '@blue/data';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { describe, expect, it, vi } from 'vite-plus/test';
import { userEvent } from 'vite-plus/test/browser';
import { applyProjectDocumentPatch, createMixerSnapshot } from '../../shared/project-editor';
import type { MixerPatch } from '../../shared/project-editor/contract';
import ChannelStrip from '../components/workbench/panels/mixer/ChannelStrip';
import { HostDocumentContext } from '../hooks/use-host-document';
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
    const mixer = createMixerSnapshot(project.getMixer());
    try {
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
