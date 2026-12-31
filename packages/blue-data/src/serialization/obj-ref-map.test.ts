import { describe, expect, it } from 'vite-plus/test';
import { ObjRefLoadMap, ObjRefSaveMap } from './obj-ref-map';

describe('ObjRefSaveMap stable IDs', () => {
  it('uses a seeded Java-compatible ID without renumbering it', () => {
    const map = new ObjRefSaveMap();
    const object = {};

    map.seed(object, 'lib_42');

    expect(map.getId(object)).toBe('lib_42');
    expect(map.hasId(object)).toBe(true);
  });

  it('preserves large seeds and skips occupied IDs after the last exact suffix', () => {
    const map = new ObjRefSaveMap();
    const huge = {};
    const id = 'ref_' + '9'.repeat(400);
    map.seed(huge, id);
    expect(map.getId(huge)).toBe(id);
    expect(map.getId({})).toBe('ref_1');
    map.seed({}, 'ref_9007199254740990');
    expect(map.getId({})).toBe('ref_9007199254740991');
    expect(map.getId({})).toBe('ref_2');
    expect(map.getId({})).toBe('ref_3');
  });

  it('does not allocate a generated ID that collides with a seed', () => {
    const map = new ObjRefSaveMap();
    const seeded = {};
    const generated = {};
    map.seed(seeded, 'ref_1');

    expect(map.getId(generated)).toBe('ref_2');
  });
});

it('resolves historical references without authorizing generated input keys', () => {
  const map = new ObjRefLoadMap();
  const definition = {};
  map.registerLoader('0', () => definition, 'lib_1');
  expect(map.resolve('0')).toEqual({ id: 'lib_1', object: definition });
  expect(map.resolve('lib_1')).toBeUndefined();
  map.register('0', definition);
  expect(map.resolve('0')?.id).toBe('0');
  map.register('1', definition, 'lib_2');
  map.clear();
  map.registerLoader('1', () => definition);
  expect(map.resolve('1')?.id).toBe('1');
});
