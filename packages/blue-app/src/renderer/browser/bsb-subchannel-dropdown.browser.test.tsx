import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vite-plus/test';
import { createDefaultBsbWidgetSnapshot } from '../../shared/project-editor';
import BSBSubChannelDropdownWidget from '../components/workbench/panels/orchestra/bsb/widgets/BSBSubChannelDropdownWidget';
import { HostDocumentContext } from '../hooks/use-host-document';
import { useProjectStore } from '../stores/project-store';
import '../styles/index.css';

it.each(['docked', 'detached'] as const)(
  'opens and changes a BSB subchannel in the %s interface',
  async (location) => {
    const mixer = useProjectStore.getState().mixer;
    const frame = location === 'detached' ? document.createElement('iframe') : undefined;
    if (frame) {
      frame.width = '640';
      frame.height = '320';
      document.body.appendChild(frame);
    }
    const hostDocument = frame?.contentDocument ?? document;
    if (frame) {
      for (const stylesheet of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
        hostDocument.head.appendChild(stylesheet.cloneNode(true));
    }
    const hostWindow = hostDocument.defaultView!;
    const parent = hostDocument.createElement('div');
    hostDocument.body.appendChild(parent);
    const root = createRoot(parent);
    const widget = createDefaultBsbWidgetSnapshot('BSBSubChannelDropdown')!;
    widget.id = 'output';
    widget.objectName = 'subChannelOut';
    widget.x = 130;
    widget.y = 10;
    const onPatch = vi.fn();
    const onSelect = vi.fn();
    const onEditorPointer = vi.fn();

    try {
      useProjectStore.setState({
        mixer: {
          ...mixer,
          subChannels: [
            { ...mixer.master, id: 'room', name: 'Room Return', channelKind: 'subChannel' },
          ],
        },
      });
      await act(async () => {
        root.render(
          <HostDocumentContext.Provider value={hostDocument}>
            <div onMouseDown={onEditorPointer}>
              <BSBSubChannelDropdownWidget
                node={widget}
                isSelected={false}
                editEnabled={false}
                onWidgetSelect={onSelect}
                onBsbInterfacePatch={onPatch}
              />
            </div>
          </HostDocumentContext.Provider>,
        );
      });

      const trigger = parent.querySelector<HTMLButtonElement>('[role="combobox"]')!;
      expect(trigger.disabled).toBe(false);
      expect(trigger.textContent).toContain('Master');
      const text = trigger.querySelector<HTMLElement>('.truncate')!;
      expect(text.getBoundingClientRect().width).toBeGreaterThan(0);
      expect(text.scrollWidth).toBe(text.clientWidth);

      const open = async () => {
        trigger.focus();
        await act(async () => {
          trigger.dispatchEvent(
            new hostWindow.PointerEvent('pointerdown', {
              button: 0,
              pointerType: 'mouse',
              bubbles: true,
              cancelable: true,
            }),
          );
        });
        return hostDocument.querySelector<HTMLElement>('[role="listbox"]');
      };
      const list = await open();
      expect(list).not.toBeNull();
      if (frame) expect(document.querySelector('[role="listbox"]')).toBeNull();
      const options = [...list!.querySelectorAll<HTMLElement>('[role="option"]')];
      expect(options.map((item) => item.textContent)).toEqual(['Master', 'Room Return']);
      await act(async () => {
        options[1]!.dispatchEvent(new hostWindow.MouseEvent('mousedown', { bubbles: true }));
      });
      expect(onEditorPointer).not.toHaveBeenCalled();
      expect(hostDocument.querySelector('[role="listbox"]')).toBe(list);
      await act(async () => {
        options[1]!.dispatchEvent(
          new hostWindow.KeyboardEvent('keydown', {
            key: 'Escape',
            bubbles: true,
          }),
        );
      });
      expect(hostDocument.querySelector('[role="listbox"]')).toBeNull();
      expect(onPatch).not.toHaveBeenCalled();

      const reopened = await open();
      const selected = reopened?.querySelectorAll<HTMLElement>('[role="option"]')[1];
      await act(async () => {
        selected?.dispatchEvent(
          new hostWindow.PointerEvent('pointermove', {
            pointerType: 'mouse',
            bubbles: true,
          }),
        );
        selected?.dispatchEvent(
          new hostWindow.PointerEvent('pointerup', {
            pointerType: 'mouse',
            bubbles: true,
          }),
        );
      });
      expect(onPatch).toHaveBeenCalledExactlyOnceWith(
        {
          type: 'updateWidgetProperties',
          widgetId: 'output',
          properties: { channelOutput: 'Room Return' },
        },
        expect.objectContaining({ label: 'Change instrument subchannel output', phase: 'single' }),
      );
      expect(onSelect).not.toHaveBeenCalled();
    } finally {
      await act(async () => root.unmount());
      parent.remove();
      frame?.remove();
      useProjectStore.setState({ mixer });
    }
  },
);
