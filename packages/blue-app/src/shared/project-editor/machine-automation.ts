import type { BsbInterfacePatch } from './contract';

/** Parameter names addressed by one performance gesture, shared with the optimistic editor. */
export function machineGestureValues(name: string, patch: BsbInterfacePatch): Map<string, number> {
  const values = new Map<string, number>();
  const base = name.trim();
  if (!base) return values;
  const add = (key: string, value: unknown) => {
    if (typeof value === 'number' && Number.isFinite(value)) values.set(key, value);
  };
  if (patch.type === 'updateSliderBankValue') add(base + '_' + patch.sliderIndex, patch.value);
  if (patch.type === 'updateWidgetProperties') {
    const { value, selected, selectedIndex, xValue, yValue } = patch.properties;
    add(base, value);
    add(base, patch.properties.defaultValue);
    if (typeof selected === 'boolean') add(base, Number(selected));
    add(base, selectedIndex);
    add(base + 'X', xValue);
    add(base + 'Y', yValue);
  }
  return values;
}

/** Insert at local phase or update the effective point at a discontinuity. */
export function editMachinePoint(
  points: readonly { x: number; y: number }[],
  phase: number,
  value: number,
) {
  const result = points.slice();
  const next = result.findIndex((p) => p.x > phase);
  const index = next < 0 ? result.length : next;
  if (result[index - 1]?.x === phase) result[index - 1] = { x: phase, y: value };
  else result.splice(index, 0, { x: phase, y: value });
  return result;
}
