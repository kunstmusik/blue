// @vitest-environment jsdom
import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import { it, vi, expect } from 'vite-plus/test';
import Knob from '../components/workbench/panels/orchestra/bsb/widgets/BSBKnobWidget';
import HSlider from '../components/workbench/panels/orchestra/bsb/widgets/BSBHSliderWidget';
import VSlider from '../components/workbench/panels/orchestra/bsb/widgets/BSBVSliderWidget';
import HBank from '../components/workbench/panels/orchestra/bsb/widgets/BSBHSliderBankWidget';
import VBank from '../components/workbench/panels/orchestra/bsb/widgets/BSBVSliderBankWidget';
import XY from '../components/workbench/panels/orchestra/bsb/widgets/BSBXYControllerWidget';

for (const [type, Widget, expected] of [
  ['BSBKnob', Knob, { properties: { value: 0.5 } }],
  ['BSBHSlider', HSlider, { properties: { value: 0.5 } }],
  ['BSBVSlider', VSlider, { properties: { value: 1 } }],
  ['BSBHSliderBank', HBank, { sliderIndex: 1, value: 0.5 }],
  ['BSBVSliderBank', VBank, { sliderIndex: 1, value: 1 }],
  ['BSBXYController', XY, { properties: { xValue: 0.5, yValue: 0.07 } }],
] as const) {
  it.each(['blur', 'unmount', 'mode change', 'replacement', 'mouseup', 'pointercancel', 'Escape'])(
    type + ' ignores mouse movement after %s',
    (terminal) => {
      const frame = document.body.appendChild(document.createElement('iframe'));
      const host = frame.contentWindow!;
      const container = frame.contentDocument!.body;
      const root = createRoot(container);
      const patch = vi.fn();
      const render = (editEnabled = false, gestureTargetId = 'original') =>
        act(() =>
          root.render(
            <Widget
              node={{
                id: 'gain',
                gestureTargetId,
                type,
                objectName: 'gain',
                x: 0,
                y: 0,
                width: 100,
                height: 100,
                value: 0.5,
                minimum: 0,
                maximum: 1,
                editable: true,
                properties: { sliderWidth: 100, sliderHeight: 100, numberOfSliders: 2 },
              }}
              editEnabled={editEnabled}
              isSelected={false}
              onWidgetSelect={vi.fn()}
              onBsbInterfacePatch={patch}
            />,
          ),
        );
      const added = vi.spyOn(host, 'addEventListener');
      const removed = vi.spyOn(host, 'removeEventListener');
      try {
        render();
        expect(added.mock.calls.some(([type]) => type === 'mousemove')).toBe(false);
        const sliders = container.querySelectorAll('[role="slider"]');
        const control =
          type === 'BSBXYController' ? sliders[0].parentElement! : sliders[sliders.length - 1];
        vi.spyOn(control, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, 100, 100));
        const press = () =>
          control.dispatchEvent(
            new MouseEvent('mousedown', { bubbles: true, buttons: 1, clientX: 20, clientY: 10 }),
          );
        const move = () => new MouseEvent('mousemove', { buttons: 1, clientX: 50, clientY: 7 });
        added.mockClear();
        act(() => {
          press();
          press();
        });
        const pressListeners = added.mock.calls.slice();
        expect(patch).toHaveBeenCalledTimes(2);
        patch.mockClear();
        window.dispatchEvent(move());
        expect(patch).not.toHaveBeenCalled();
        host.dispatchEvent(move());
        expect(patch).toHaveBeenCalledOnce();
        expect(patch.mock.calls[0][0]).toMatchObject({ widgetId: 'gain', ...expected });
        patch.mockClear();
        if (terminal === 'unmount') act(() => root.unmount());
        else if (terminal === 'mode change') {
          render(true);
          render(false);
        } else if (terminal === 'replacement') render(false, 'replacement');
        else if (terminal === 'Escape') {
          const escape = new KeyboardEvent('keydown', { key: 'Escape', cancelable: true });
          host.dispatchEvent(escape);
          expect(escape.defaultPrevented).toBe(true);
        } else host.dispatchEvent(new Event(terminal));
        host.dispatchEvent(move());
        expect(patch).not.toHaveBeenCalled();
        for (const event of ['mousemove', 'mouseup', 'pointercancel', 'blur', 'keydown']) {
          const listeners = pressListeners.filter(([type]) => type === event);
          expect(listeners).toHaveLength(2);
          for (const args of listeners) expect(removed).toHaveBeenCalledWith(...args);
        }
      } finally {
        added.mockRestore();
        removed.mockRestore();
        act(() => root.unmount());
        frame.remove();
      }
    },
  );
}
