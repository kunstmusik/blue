/**
 * Parity regression coverage for Java Blue commit 8cfbcea1
 * ("fix: preserve timeline automation when grouping and ungrouping BSB widgets").
 *
 * The Java bug existed because BSBGroup's ObservableSet listener destroyed the
 * backing Parameter on any removal (including structural reparents), and the
 * Swing group/ungroup actions deep-copied widgets. The TypeScript port is
 * architecturally immune: BSBGroup holds no live ParameterList coupling, and
 * BlueSynthBuilder.syncParametersFromWidgets() reconciles Parameters by name,
 * reusing the same Parameter instances (with automation-enabled flag and line
 * points) across structural moves. The makeGroup/breakGroup patches move widget
 * references directly without touching objectName or automationAllowed.
 *
 * These tests lock in that invariant so a future refactor cannot silently
 * reintroduce the Java-style coupling.
 */
import { describe, expect, it } from 'vite-plus/test';
import { BlueSynthBuilder } from '../blue-synth-builder';
import { Element } from '../../serialization/xml-reader';
import { BSBGroup } from './bsb-group';
import { BSBKnob } from './bsb-knob';
import { BSBHSliderBank } from './bsb-hslider-bank';
import { BSBHSlider } from './bsb-hslider';
import { BSBDropdown } from './bsb-dropdown';
import { BSBXYController } from './bsb-xy-controller';
import type { Parameter } from '../../automation/parameter';

function findParamByName(builder: BlueSynthBuilder, name: string): Parameter | undefined {
  return builder.getParameters().find((candidate) => candidate.getName() === name);
}

describe('BSB group/ungroup preserves timeline automation (Java 8cfbcea1 parity)', () => {
  it('preserves the same Parameter instance, automation flag, and line points through group/ungroup', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();

    const knob = new BSBKnob();
    knob.id = 'knob-1';
    knob.objectName = 'test1';
    knob.automationAllowed = true;
    root.addChild(knob);

    expect(findParamByName(builder, 'test1')).toBeTruthy();

    const parameter = findParamByName(builder, 'test1')!;
    parameter.setAutomationEnabled(true);
    parameter.addPoint(0.0, 0.0);
    parameter.addPoint(1.0, 0.75);

    // Structural move: reparent knob into a new group (mirrors makeGroup).
    const group = new BSBGroup();
    group.id = 'group-1';
    root.removeChildById(knob.id);
    group.addChild(knob);
    root.addChild(group);

    const afterGroup = findParamByName(builder, 'test1');
    expect(afterGroup).toBe(parameter);
    expect(knob.automationAllowed).toBe(true);
    expect(afterGroup!.isAutomationEnabled()).toBe(true);
    expect(afterGroup!.getPoints()).toHaveLength(2);

    // Structural move back: reparent knob to root, then delete empty group
    // (mirrors breakGroup: move children out while group is still attached,
    // then remove the empty group).
    group.removeChildById(knob.id);
    root.addChild(knob);
    expect(root.removeChildById(group.id)).toBe(true);

    const afterUngroup = findParamByName(builder, 'test1');
    expect(afterUngroup).toBe(parameter);
    expect(knob.automationAllowed).toBe(true);
    expect(afterUngroup!.isAutomationEnabled()).toBe(true);
    expect(afterUngroup!.getPoints()).toHaveLength(2);
  });

  it('keeps automation disabled and does not create a Parameter through group/ungroup', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();

    const knob = new BSBKnob();
    knob.id = 'knob-disabled';
    knob.objectName = 'test1';
    knob.automationAllowed = false;
    root.addChild(knob);

    expect(knob.automationAllowed).toBe(false);
    expect(findParamByName(builder, 'test1')).toBeUndefined();

    const group = new BSBGroup();
    group.id = 'group-disabled';
    root.removeChildById(knob.id);
    group.addChild(knob);
    root.addChild(group);

    expect(knob.automationAllowed).toBe(false);
    expect(findParamByName(builder, 'test1')).toBeUndefined();

    group.removeChildById(knob.id);
    root.addChild(knob);
    expect(root.removeChildById(group.id)).toBe(true);

    expect(knob.automationAllowed).toBe(false);
    expect(findParamByName(builder, 'test1')).toBeUndefined();
  });

  it('preserves both X and Y Parameters for a multi-parameter widget (BSBXYController)', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();

    const xy = new BSBXYController();
    xy.id = 'xy-1';
    xy.objectName = 'xy';
    xy.automationAllowed = true;
    root.addChild(xy);

    expect(
      builder.getParameters().filter((p) => p.getName() === 'xyX' || p.getName() === 'xyY'),
    ).toHaveLength(2);

    const xParameter = findParamByName(builder, 'xyX')!;
    const yParameter = findParamByName(builder, 'xyY')!;
    xParameter.setAutomationEnabled(true);
    xParameter.addPoint(0.0, 0.0);
    xParameter.addPoint(1.0, 0.25);
    yParameter.setAutomationEnabled(true);
    yParameter.addPoint(0.0, 1.0);
    yParameter.addPoint(1.0, 0.75);

    const group = new BSBGroup();
    group.id = 'group-xy';
    root.removeChildById(xy.id);
    group.addChild(xy);
    root.addChild(group);

    expect(findParamByName(builder, 'xyX')).toBe(xParameter);
    expect(findParamByName(builder, 'xyY')).toBe(yParameter);
    expect(xy.automationAllowed).toBe(true);
    expect(xParameter.isAutomationEnabled()).toBe(true);
    expect(yParameter.isAutomationEnabled()).toBe(true);
    expect(xParameter.getPoints()).toHaveLength(2);
    expect(yParameter.getPoints()).toHaveLength(2);

    group.removeChildById(xy.id);
    root.addChild(xy);
    expect(root.removeChildById(group.id)).toBe(true);

    expect(findParamByName(builder, 'xyX')).toBe(xParameter);
    expect(findParamByName(builder, 'xyY')).toBe(yParameter);
    expect(xParameter.getPoints()).toHaveLength(2);
    expect(yParameter.getPoints()).toHaveLength(2);
  });

  it('preserves automation when reparenting a nested child group', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();

    const childGroup = new BSBGroup();
    childGroup.id = 'child-group';
    const knob = new BSBKnob();
    knob.id = 'nested-knob';
    knob.objectName = 'test1';
    knob.automationAllowed = true;
    childGroup.addChild(knob);
    root.addChild(childGroup);

    const parameter = findParamByName(builder, 'test1')!;
    parameter.setAutomationEnabled(true);
    parameter.addPoint(0.0, 0.0);
    parameter.addPoint(1.0, 0.75);

    const parentGroup = new BSBGroup();
    parentGroup.id = 'parent-group';
    root.removeChildById(childGroup.id);
    parentGroup.addChild(childGroup);
    root.addChild(parentGroup);

    const afterMoveIn = findParamByName(builder, 'test1');
    expect(afterMoveIn).toBe(parameter);
    expect(knob.automationAllowed).toBe(true);
    expect(afterMoveIn!.isAutomationEnabled()).toBe(true);
    expect(afterMoveIn!.getPoints()).toHaveLength(2);

    parentGroup.removeChildById(childGroup.id);
    root.addChild(childGroup);
    expect(root.removeChildById(parentGroup.id)).toBe(true);

    const afterMoveOut = findParamByName(builder, 'test1');
    expect(afterMoveOut).toBe(parameter);
    expect(afterMoveOut!.getPoints()).toHaveLength(2);
  });

  it('destructive widget removal drops the backing Parameter', () => {
    const builder = new BlueSynthBuilder();
    const gi = builder.getGraphicInterface();

    const knob = new BSBKnob();
    knob.id = 'deleting-knob';
    knob.objectName = 'doomed';
    knob.automationAllowed = true;
    gi.getRootGroup().addChild(knob);

    const parameter = findParamByName(builder, 'doomed')!;
    parameter.setAutomationEnabled(true);
    parameter.addPoint(0.5, 0.5);
    expect(findParamByName(builder, 'doomed')).toBeTruthy();

    expect(builder.removeWidget(knob.id)).toBe(true);
    builder.invalidateGraphicInterfaceCache();

    expect(findParamByName(builder, 'doomed')).toBeUndefined();
  });

  it('removes only deleted group mappings, including XY and bank controls', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();
    const group = new BSBGroup();
    group.id = 'remove-group';
    const xy = new BSBXYController();
    xy.objectName = 'pad';
    xy.automationAllowed = true;
    const bank = new BSBHSliderBank();
    bank.objectName = 'bank';
    bank.numberOfSliders = 2;
    bank.automationAllowed = true;
    group.addChild(xy);
    group.addChild(bank);
    root.addChild(group);
    const survivor = new BSBKnob();
    survivor.objectName = 'keep';
    survivor.automationAllowed = true;
    root.addChild(survivor);
    expect(builder.getParameters().map((p) => p.getName())).toEqual([
      'padX',
      'padY',
      'bank_0',
      'bank_1',
      'keep',
    ]);
    expect(builder.removeWidget(group.id)).toBe(true);
    expect(builder.getParameters().map((p) => p.getName())).toEqual(['keep']);
  });

  it('keeps a shared mapping when another widget still uses the name', () => {
    const builder = new BlueSynthBuilder();
    const gi = builder.getGraphicInterface();
    for (const id of ['first', 'second']) {
      const knob = new BSBKnob();
      knob.id = id;
      knob.objectName = 'shared';
      knob.automationAllowed = true;
      gi.getRootGroup().addChild(knob);
    }
    const parameter = findParamByName(builder, 'shared');
    expect(builder.removeWidget('first')).toBe(true);
    expect(findParamByName(builder, 'shared')).toBe(parameter);
    expect(builder.removeWidget('second')).toBe(true);
    expect(findParamByName(builder, 'shared')).toBeUndefined();
  });

  it('removes explicitly shortened bank mappings and keeps renamed identities', () => {
    const builder = new BlueSynthBuilder();
    const bank = new BSBHSliderBank();
    bank.id = 'bank-id';
    bank.objectName = 'old';
    bank.numberOfSliders = 3;
    bank.automationAllowed = true;
    builder.getGraphicInterface().getRootGroup().addChild(bank);
    const ids = builder.getParameters().map((p) => p.getUniqueId());
    expect(builder.updateWidgetProperties(bank.id, { objectName: 'new', numberOfSliders: 2 })).toBe(
      true,
    );
    expect(builder.getParameters().map((p) => [p.getName(), p.getUniqueId()])).toEqual([
      ['new_0', ids[0]],
      ['new_1', ids[1]],
    ]);
  });

  it('does not rename a parameter still shared by another widget', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();
    for (const id of ['first', 'second']) {
      const knob = new BSBKnob();
      knob.id = id;
      knob.objectName = 'shared';
      knob.automationAllowed = true;
      root.addChild(knob);
    }
    const original = findParamByName(builder, 'shared');
    expect(builder.updateWidgetProperties('first', { objectName: 'separate' })).toBe(true);
    expect(findParamByName(builder, 'shared')).toBe(original);
    expect(findParamByName(builder, 'separate')).toBeDefined();
  });

  it.each([
    { objectName: 'renamed', value: 0.8 },
    { value: 0.8, objectName: 'renamed' },
  ])('updates renamed widget values regardless of property order', (properties) => {
    const builder = new BlueSynthBuilder();
    const knob = new BSBKnob();
    knob.id = 'knob';
    knob.objectName = 'old';
    knob.automationAllowed = true;
    knob.setValue(0.2);
    builder.getGraphicInterface().getRootGroup().addChild(knob);
    const id = findParamByName(builder, 'old')!.getUniqueId();
    expect(builder.updateWidgetProperties(knob.id, properties)).toBe(true);
    const renamed = findParamByName(builder, 'renamed');
    expect(renamed?.getUniqueId()).toBe(id);
    expect(renamed?.getFixedValue()).toBe(0.8);
  });

  it('rejects a rename into another widget mapping without partial changes', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();
    for (const name of ['old', 'occupied']) {
      const knob = new BSBKnob();
      knob.id = name;
      knob.objectName = name;
      knob.automationAllowed = true;
      root.addChild(knob);
    }
    builder.getParameters();
    const before = builder.saveAsXML().toXml();
    expect(() =>
      builder.updateWidgetProperties('old', { x: 40, objectName: 'occupied', value: 0.8 }),
    ).toThrow();
    expect(builder.saveAsXML().toXml()).toBe(before);
  });

  it('does not rename an unmatched accepted parameter when expanding and renaming a bank', () => {
    const builder = BlueSynthBuilder.loadFromXML(
      Element.parse(`<instrument type="blue.orchestra.BlueSynthBuilder">
      <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank" uniqueId="bank">
        <objectName>old</objectName><automationAllowed>true</automationAllowed><minimum>0</minimum><maximum>1</maximum>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" version="2"><objectName>old_0</objectName><value>0.1</value></bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" version="2"><objectName>old_1</objectName><value>0.2</value></bsbObject>
      </bsbObject></graphicInterface>
      <parameterList><parameter uniqueId="orphan" name="old_2" min="0" max="1" automationEnabled="false" value="0.4"/></parameterList>
    </instrument>`),
    );
    expect(builder.updateWidgetProperties('bank', { objectName: 'new', numberOfSliders: 3 })).toBe(
      true,
    );
    expect(findParamByName(builder, 'old_2')?.getUniqueId()).toBe('orphan');
    expect(findParamByName(builder, 'new_2')?.getUniqueId()).not.toBe('orphan');
  });

  it('rejects a rename into an accepted unmatched parameter without changing either', () => {
    const builder = BlueSynthBuilder.loadFromXML(
      Element.parse(`<instrument type="blue.orchestra.BlueSynthBuilder">
      <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="gain">
        <objectName>old</objectName><minimum>0</minimum><maximum>1</maximum><value>0.5</value><automationAllowed>true</automationAllowed>
      </bsbObject></graphicInterface>
      <parameterList><parameter uniqueId="orphan" name="occupied" min="0" max="1" automationEnabled="false" value="0.4"/></parameterList>
    </instrument>`),
    );
    const before = builder.saveAsXML().toXml();
    expect(() =>
      builder.updateWidgetProperties('gain', { objectName: 'occupied', x: 25 }),
    ).toThrow();
    expect(builder.saveAsXML().toXml()).toBe(before);
  });

  it('updates XY and dropdown values when renaming in the same patch', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();
    const xy = new BSBXYController();
    xy.id = 'xy';
    xy.objectName = 'oldPad';
    xy.automationAllowed = true;
    root.addChild(xy);
    const dropdown = new BSBDropdown();
    dropdown.id = 'dropdown';
    dropdown.objectName = 'oldChoice';
    dropdown.automationAllowed = true;
    dropdown.dropdownItems = [
      { name: 'A', value: '0', uniqueId: 'a' },
      { name: 'B', value: '1', uniqueId: 'b' },
    ];
    root.addChild(dropdown);
    builder.getParameters();

    expect(
      builder.updateWidgetProperties('xy', { objectName: 'pad', xValue: 0.3, yValue: 0.7 }),
    ).toBe(true);
    expect(findParamByName(builder, 'padX')?.getFixedValue()).toBe(0.3);
    expect(findParamByName(builder, 'padY')?.getFixedValue()).toBe(0.7);
    expect(
      builder.updateWidgetProperties('dropdown', { objectName: 'choice', selectedIndex: 1 }),
    ).toBe(true);
    expect(findParamByName(builder, 'choice')?.getFixedValue()).toBe(1);
  });

  it('updates only the renamed widget value when its old parameter is shared', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();
    for (const id of ['first', 'second']) {
      const knob = new BSBKnob();
      knob.id = id;
      knob.objectName = 'shared';
      knob.automationAllowed = true;
      knob.setValue(0.2);
      root.addChild(knob);
    }
    const shared = findParamByName(builder, 'shared')!;
    expect(builder.updateWidgetProperties('first', { value: 0.8, objectName: 'separate' })).toBe(
      true,
    );
    expect(shared.getFixedValue()).toBe(0.2);
    expect(findParamByName(builder, 'separate')?.getFixedValue()).toBe(0.8);
  });

  it('updates resolution after renaming without changing the shared old parameter', () => {
    const builder = new BlueSynthBuilder();
    const root = builder.getGraphicInterface().getRootGroup();
    for (const id of ['first', 'second']) {
      const slider = new BSBHSlider();
      slider.id = id;
      slider.objectName = 'shared';
      slider.automationAllowed = true;
      slider.setResolutionText('0.1');
      root.addChild(slider);
    }
    const shared = findParamByName(builder, 'shared')!;
    expect(
      builder.updateWidgetProperties('first', {
        resolutionDecimal: '0.01',
        objectName: 'separate',
      }),
    ).toBe(true);
    expect(shared.getResolutionText()).toBe('0.1');
    expect(findParamByName(builder, 'separate')?.getResolutionText()).toBe('0.01');
  });

  it('rejects an occupied destination introduced by expanding a renamed bank', () => {
    const builder = BlueSynthBuilder.loadFromXML(
      Element.parse(`<instrument type="blue.orchestra.BlueSynthBuilder">
      <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank" uniqueId="bank">
        <objectName>old</objectName><automationAllowed>true</automationAllowed><minimum>0</minimum><maximum>1</maximum>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" version="2"><objectName>old_0</objectName><value>0.1</value></bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" version="2"><objectName>old_1</objectName><value>0.2</value></bsbObject>
      </bsbObject></graphicInterface>
      <parameterList><parameter uniqueId="orphan" name="new_2" min="0" max="1" automationEnabled="false" value="0.4"/></parameterList>
    </instrument>`),
    );
    const before = builder.saveAsXML().toXml();
    expect(() =>
      builder.updateWidgetProperties('bank', { numberOfSliders: 3, objectName: 'new' }),
    ).toThrow();
    expect(builder.saveAsXML().toXml()).toBe(before);
  });
});
