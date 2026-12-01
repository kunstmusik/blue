import { describe, expect, it, vi } from 'vite-plus/test';
import { BlueSynthBuilder } from '../blue-synth-builder';
import { BSBHSlider } from './bsb-hslider';
import { BSBHSliderBank } from './bsb-hslider-bank';
import { BSBKnob } from './bsb-knob';
import { BSBXYController } from './bsb-xy-controller';

describe('BSB explicit value edits', () => {
  it('uses the snapped slider value when updating by object name', () => {
    const builder = new BlueSynthBuilder();
    const slider = new BSBHSlider();
    slider.id = 'slider';
    slider.objectName = 'gain';
    slider.setResolutionText('0.25');
    builder.getGraphicInterface().getRootGroup().addChild(slider);
    builder.getParameters();

    expect(builder.updateWidgetValue('gain', 0.62)).toBe(true);
    expect(slider.value).toBe(0.5);
    expect(builder.getParameters()[0].getFixedValue()).toBe(0.5);
  });

  it('updates the fixed value when a resolution edit snaps a slider', () => {
    const builder = new BlueSynthBuilder();
    const slider = new BSBHSlider();
    slider.id = 'slider';
    slider.objectName = 'gain';
    slider.setResolutionText('0.01');
    slider.setValue(0.62);
    builder.getGraphicInterface().getRootGroup().addChild(slider);
    builder.getParameters();

    expect(builder.updateWidgetProperties('slider', { resolution: '0.25' })).toBe(true);
    expect(slider.value).toBe(0.5);
    expect(builder.getParameters()[0].getFixedValue()).toBe(0.5);
  });

  it('updates the normalized parameter for an authored name with surrounding whitespace', () => {
    const builder = new BlueSynthBuilder();
    const knob = new BSBKnob();
    knob.objectName = ' gain ';
    builder.getGraphicInterface().getRootGroup().addChild(knob);
    builder.getParameters();

    expect(builder.updateWidgetValue(' gain ', 0.8)).toBe(true);
    expect(builder.getParameters()[0].getFixedValue()).toBe(0.8);
  });

  it('keeps XY fixed values aligned when an axis range changes', () => {
    const builder = new BlueSynthBuilder();
    const xy = new BSBXYController();
    xy.id = 'xy';
    xy.objectName = 'xy';
    builder.getGraphicInterface().getRootGroup().addChild(xy);
    builder.getParameters();

    builder.updateWidgetProperties('xy', { xMin: 0.2 });
    expect(
      builder
        .getParameters()
        .find((parameter) => parameter.getName() === 'xyX')
        ?.getFixedValue(),
    ).toBe(xy.xValue);
    expect(
      builder
        .getParameters()
        .find((parameter) => parameter.getName() === 'xyY')
        ?.getFixedValue(),
    ).toBe(xy.yValue);
  });

  it('randomizes scalar, bank and XY values without changing untouched or automated parameters', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();
    const knob = new BSBKnob();
    knob.objectName = 'knob';
    knob.value = 0.2;
    const untouched = new BSBKnob();
    untouched.objectName = 'untouched';
    untouched.value = 0.2;
    untouched.randomizable = false;
    const automated = new BSBKnob();
    automated.objectName = 'automated';
    automated.value = 0.2;
    const bank = new BSBHSliderBank();
    bank.objectName = 'bank';
    bank.numberOfSliders = 2;
    const xy = new BSBXYController();
    xy.objectName = 'xy';
    for (const widget of [knob, untouched, automated, bank, xy]) root.addChild(widget);
    const parameters = builder.getParameters();
    const byName = (name: string) => parameters.find((parameter) => parameter.getName() === name)!;
    byName('untouched').setFixedValue(0.4);
    byName('automated').setAutomationEnabled(true);
    byName('automated').setFixedValue(0.3);
    const random = vi.spyOn(Math, 'random').mockReturnValue(0.75);
    try {
      builder.randomizeGraphicInterface();
    } finally {
      random.mockRestore();
    }
    expect(byName('knob').getFixedValue()).toBe(0.75);
    expect(byName('bank_0').getFixedValue()).toBe(bank.sliders[0].value);
    expect(byName('bank_1').getFixedValue()).toBe(bank.sliders[1].value);
    expect(byName('xyX').getFixedValue()).toBe(xy.xValue);
    expect(byName('xyY').getFixedValue()).toBe(xy.yValue);
    expect(byName('untouched').getFixedValue()).toBe(0.4);
    expect(byName('automated').getFixedValue()).toBe(0.3);
  });
});
