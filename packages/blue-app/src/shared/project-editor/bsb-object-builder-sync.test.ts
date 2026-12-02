import { describe, expect, it } from 'vite-plus/test';
import { ObjectBuilder } from '@blue/data';
import { applyObjectBuilderBsbInterfacePatch } from './snapshot-mixer-orchestra';

describe('ObjectBuilder BSB edits', () => {
  it('updates the canonical template and its parameters through the editor adapter', () => {
    const builder = new ObjectBuilder();
    const template = builder.getBlueSynthBuilder();
    const widget = builder.getGraphicInterface().createWidgetByType('BSBKnob')!;
    widget.id = 'gain';
    widget.objectName = 'gain';
    widget.value = 0.2;
    builder.getGraphicInterface().getRootGroup().addChild(widget);
    const parameter = template.getParameters()[0];

    expect(
      applyObjectBuilderBsbInterfacePatch(builder, {
        type: 'updateWidgetProperties',
        widgetId: 'gain',
        properties: { value: 0.8 },
      }),
    ).toBe(true);
    expect(builder.getBlueSynthBuilder()).toBe(template);
    expect(widget.value).toBe(0.8);
    expect(parameter.getFixedValue()).toBe(0.8);
  });
});
