/**
 * SoundObjectLibrary — library of reusable sound objects.
 * Mirrors the Java SoundObjectLibrary class.
 *
 * Stores sound objects with stable objRefId values for cross-reference
 * resolution (e.g., Instance sound objects reference library entries by id).
 */
import { SoundObject } from './sound-object';
import { Instance } from './instance';
import { PolyObject } from './poly-object';
import { Element } from '../serialization/xml-reader';
import { XmlLoadContext, requireXmlValue } from '../serialization/xml-load';
import type { XmlDiagnosticSink } from '../serialization/xml-load';
import { checkRoot, checkShape } from '../utilities/xml';
import { ObjRefSaveMap, ObjRefLoadMap } from '../serialization/obj-ref-map';
import { BlueDataObject } from '../blue-data-object';
import type { CopyMode } from '../deep-copyable';
import { loadSoundObjectFromXML } from './sound-object-registry';

/** Persistent library identity and the corresponding shared sound object. */
export interface SoundObjectLibraryEntry {
  /** Stable identifier used by references to this entry. */
  libraryId: string;
  /** Shared sound object owned by the library entry. */
  object: SoundObject;
}

/** Content metadata used to compare sound-object library entries. */
export interface SoundObjectFingerprint {
  /** Hash of the canonicalized sound-object content. */
  canonicalHash: string;
  /** Human-readable display label. */
  displayName: string;
  /** Runtime class name used in fingerprint comparisons. */
  objectType: string;
}

function hashText(value: string): string {
  let hash = 0x811c9dc5;
  for (const byte of new TextEncoder().encode(value)) {
    hash ^= byte;
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash.toString(16).padStart(8, '0');
}

export class SoundObjectLibrary implements BlueDataObject {
  private _objects: SoundObject[] = [];
  private _idMap = new Map<SoundObject, string>();
  private _nextId = 0;

  /** Creates a default sound object library or copies a supplied instance. The copy mode controls identity preservation. */
  constructor(other?: SoundObjectLibrary, mode: CopyMode = 'duplication') {
    if (other) {
      for (const obj of other._objects) {
        const copy = obj.deepCopy(mode);
        this._objects.push(copy);
        const id = other._idMap.get(obj);
        if (id) {
          this._idMap.set(copy, id);
        }
      }
      this._nextId = other._nextId;
    }
  }

  /** Stores a sound object and assigns or records its library ID. */
  addObject(obj: SoundObject): string {
    const id = this.generateId();
    this._objects.push(obj);
    this._idMap.set(obj, id);
    return id;
  }

  /** Returns the entry at the supplied index in the sound object library’s objects. */
  getObject(index: number): SoundObject | undefined {
    return this._objects[index];
  }

  /** Finds the sound object stored under the supplied library ID. */
  getObjectById(id: string, objRefMap?: ObjRefLoadMap): SoundObject | undefined {
    if (objRefMap) {
      const obj = objRefMap.get(id);
      if (obj && obj instanceof Object && 'generateForCSD' in obj) {
        return obj as SoundObject;
      }
    }
    for (const [obj, lid] of this._idMap) {
      if (lid === id) return obj;
    }
    return undefined;
  }

  /** Returns library sound objects in their current order. */
  getAllObjects(): SoundObject[] {
    return [...this._objects];
  }

  /** Returns the number of entries stored in the sound object library. */
  size(): number {
    return this._objects.length;
  }

  /** Removes the supplied sound object from the library. */
  removeObject(index: number): boolean {
    if (index < 0 || index >= this._objects.length) return false;
    const obj = this._objects[index];
    this._objects.splice(index, 1);
    this._idMap.delete(obj);
    return true;
  }

  /** Removes the entry with the supplied library ID. */
  removeObjectById(id: string): boolean {
    const index = this._objects.findIndex((object) => this._idMap.get(object) === id);
    return this.removeObject(index);
  }

  /** Replaces the sound object associated with an existing library ID. */
  replaceObjectById(id: string, replacement: SoundObject): boolean {
    const index = this._objects.findIndex((object) => this._idMap.get(object) === id);
    if (index < 0) return false;
    const previous = this._objects[index];
    this._objects[index] = replacement;
    this._idMap.delete(previous);
    this._idMap.set(replacement, id);
    return true;
  }

  /** Returns the library entries with their persistent IDs. */
  getEntries(): SoundObjectLibraryEntry[] {
    return this._objects.map((obj, i) => ({
      libraryId: this._idMap.get(obj) ?? `lib_${i}`,
      object: obj,
    }));
  }

  /** Finds the library ID associated with the supplied object instance. */
  findIdForObject(object: SoundObject): string | null {
    return this._idMap.get(object) ?? null;
  }

  /** Reports whether the supplied object instance is already in the library. */
  containsObject(object: SoundObject): boolean {
    return this._idMap.has(object);
  }

  /** Detached registration state. Existing definitions are read-only in this fork. */
  forkForInstanceRegistration(): SoundObjectLibrary {
    const copy = new SoundObjectLibrary();
    copy._objects = this._objects.slice();
    copy._idMap = new Map(this._idMap);
    copy._nextId = this._nextId;
    return copy;
  }

  /** Creates content comparison metadata for a library sound object. */
  createFingerprint(object: SoundObject): SoundObjectFingerprint {
    return {
      canonicalHash: hashText(object.saveAsXML().toXml()),
      displayName: object.getName(),
      objectType: object.constructor.name,
    };
  }

  /**
   * Matches by content hash, display name, and runtime class.
   *
   * @returns The live library object if exactly one matches, or `undefined` if none or several match.
   */
  findUniqueByFingerprint(fingerprint: SoundObjectFingerprint): SoundObject | undefined {
    const matches = this._objects.filter((object) => {
      const candidate = this.createFingerprint(object);
      return (
        candidate.canonicalHash === fingerprint.canonicalHash &&
        candidate.displayName === fingerprint.displayName &&
        candidate.objectType === fingerprint.objectType
      );
    });
    return matches.length === 1 ? matches[0] : undefined;
  }

  /** Copies missing source objects into the library and updates instances to share the corresponding library entry. */
  checkAndAddInstanceSoundObjects(instanceSoundObjects: Instance[]): void {
    const originalToCopyMap = new Map<SoundObject, SoundObject>();

    for (const instance of instanceSoundObjects) {
      const instanceSObj = instance.getSoundObject();
      if (!instanceSObj) continue;

      const existingId = this.findIdForObject(instanceSObj);
      if (existingId) {
        instance.setLibraryId(existingId);
        continue;
      }

      let copy = originalToCopyMap.get(instanceSObj);
      if (!copy) {
        copy = instanceSObj.deepCopy();
        const libraryId = this.addObject(copy);
        originalToCopyMap.set(instanceSObj, copy);
        instance.setLibraryId(libraryId);
      } else {
        const libraryId = this.findIdForObject(copy);
        if (libraryId) instance.setLibraryId(libraryId);
      }
      instance.setSoundObject(copy);
    }
  }

  private advanceId(): void {
    // Beyond MAX_SAFE_INTEGER, incrementing a number can leave it unchanged.
    this._nextId = this._nextId === Number.MAX_SAFE_INTEGER ? 0 : this._nextId + 1;
  }

  private generateId(reserved = new Set(this._idMap.values())): string {
    let id: string;
    do {
      id = `lib_${this._nextId}`;
      this.advanceId();
    } while (reserved.has(id));
    return id;
  }

  // ─── XML ───

  saveAsXML(objRefMap?: ObjRefSaveMap): Element {
    const map = objRefMap ?? new ObjRefSaveMap();
    const entries = this._objects.map((object) => {
      const id = this._idMap.get(object);
      if (!id) throw new Error('Project library object has no stable identity.');
      map.seed(object, id);
      return { object, id };
    });
    const root = new Element('soundObjectLibrary');
    for (const { object, id } of entries) {
      const payload = object.saveAsXML(map);
      payload.setAttribute('objRefId', id);
      root.addElement(payload);
    }
    return root;
  }

  /**
   * Reconstructs the library and publishes only unambiguous source keys to the
   * supplied map. Generated IDs belong to the new library and its next save.
   * @throws When an authored reference is missing, ambiguous or cyclic.
   */
  static loadFromXML(
    data: Element,
    objRefMap?: ObjRefLoadMap,
    providedContext?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): SoundObjectLibrary {
    const context = providedContext ?? new XmlLoadContext(data);
    checkRoot(data, 'soundObjectLibrary', context);
    checkShape(data, [], ['soundObject'], context, ['soundObject']);
    const nodes = data.getElements('soundObject').toArray();
    const ids = new Set<string>();
    const library = new SoundObjectLibrary();
    for (const node of nodes) {
      const id = node.getAttribute('objRefId');
      if (id !== null) {
        if (!id.trim() || ids.has(id))
          throw context.at(node).error({
            code: 'reference',
            member: '@objRefId',
            value: id,
            message: 'Project library ID is empty or duplicated.',
            recovery: 'Supply distinct nonempty object IDs.',
          });
        ids.add(id);
        const match = /^lib_(\d+)$/.exec(id);
        const number = match ? Number(match[1]) : NaN;
        if (Number.isSafeInteger(number) && number < Number.MAX_SAFE_INTEGER - 1)
          library._nextId = Math.max(library._nextId, number + 1);
      }
    }
    const { keys: sourceIds, ambiguous } = libraryReferenceKeys(nodes, context);
    const stableIds = nodes.map((node) => {
      const explicit = node.getAttribute('objRefId');
      if (explicit !== null) return explicit;
      const generated = library.generateId(ids);
      ids.add(generated);
      return generated;
    });
    const map = new ObjRefLoadMap();
    const values: Array<SoundObject | undefined> = Array.from({ length: nodes.length });
    const loading = new Set<number>();
    const resolve = (index: number): SoundObject => {
      const existing = values[index];
      if (existing) return existing;
      const node = nodes[index];
      if (loading.has(index))
        throw context.at(node).error({
          code: 'reference',
          member: '@objRefId',
          value: stableIds[index],
          message: 'Cyclic project library reference.',
          recovery: 'Remove the cycle in a compatible editor.',
        });
      loading.add(index);
      const payload = node.clone();
      payload.removeAttribute('objRefId');
      context.anchor(payload, node);
      const object = loadSoundObjectFromXML(payload, map, context);
      values[index] = object;
      loading.delete(index);
      return object;
    };
    for (const [key, index] of sourceIds)
      map.registerLoader(key, () => resolve(index), stableIds[index]);
    for (let index = 0; index < nodes.length; index++) {
      const object = resolve(index);
      library._objects.push(object);
      library._idMap.set(object, stableIds[index]);
    }
    while (ids.has(`lib_${library._nextId}`)) library.advanceId();
    if (!providedContext) requireXmlValue(context.result(library), sink);
    // Publish reference identities only after every nested owner accepted.
    if (objRefMap)
      for (const [key, index] of sourceIds)
        if (!ambiguous.has(key)) objRefMap.register(key, values[index]!, stableIds[index]);
    return library;
  }

  deepCopy(mode: CopyMode = 'duplication'): BlueDataObject {
    return new SoundObjectLibrary(this, mode);
  }
}

// Historical Electron used the physical slot. Java Blue assigned ordinals
// only to anonymous entries and counted skipped, qualified Instances.
// Compare only references actually used, retaining explicit forward links.
function libraryReferenceKeys(nodes: Element[], context: XmlLoadContext) {
  const ambiguous = new Set<string>();
  const keys = new Map<string, number>();
  // Reserve every explicit key before diagnosing the anonymous row that
  // would otherwise shadow it, regardless of document order.
  for (const [index, node] of nodes.entries()) {
    const explicit = node.getAttribute('objRefId');
    if (explicit !== null) keys.set(explicit, index);
  }
  if (keys.size === nodes.length) return { keys, ambiguous };
  for (const [index, node] of nodes.entries()) {
    if (node.hasAttribute('objRefId')) continue;
    const key = String(index);
    if (keys.has(key))
      throw context.at(node).error({
        code: 'reference',
        value: key,
        message: 'Historical library index conflicts with an explicit ID.',
        recovery: 'Supply explicit nonconflicting library identities.',
      });
    keys.set(key, index);
  }

  const java = new Map<string, number>();
  function checkLinks(node: Element): void {
    const type = node.getName() === 'soundObject' ? node.getAttribute('type') : null;
    if (type === 'Instance' || type === 'blue.soundObject.Instance') {
      const ref = node.getElement('soundObjectReference');
      const key = ref?.getAttribute('soundObjectLibraryID');
      if (!ref || !key || key === 'null') return;
      const slot = keys.get(key);
      const old = java.get(key);
      const missing = old === undefined && slot === undefined;
      if (missing || (old !== undefined && slot !== undefined && old !== slot))
        throw context.at(ref).error({
          code: 'reference',
          value: key,
          message: missing
            ? 'Instance dependency is unresolved.'
            : 'Ambiguous historical library index.',
          recovery: 'Assign explicit IDs and update the affected references.',
        });
      return;
    }
    for (const child of node.getElements().toArray()) checkLinks(child);
  }
  // The Java reader bound nested Instances immediately, before registering
  // their owner. A later explicit ID can replace one of its earlier ordinals.
  let ordinal = 0;
  for (const [index, node] of nodes.entries()) {
    checkLinks(node);
    if (node.getAttribute('type') === 'blue.soundObject.Instance') ordinal++;
    else java.set(node.getAttribute('objRefId') ?? String(ordinal++), index);
  }
  // Other owners load through the published map. They must never see
  // an ambiguous key, even if the library itself did not reference it.
  for (const [key, index] of java) {
    if (keys.has(key) && keys.get(key) !== index) ambiguous.add(key);
    else keys.set(key, index);
  }
  return { keys, ambiguous };
}

/** Collects shared source objects referenced within a sound-object tree. */
export function collectInstanceSoundObjects(sObjs: SoundObject[]): Instance[] {
  const instances: Instance[] = [];
  for (const sObj of sObjs) {
    if (sObj instanceof Instance) {
      instances.push(sObj);
    } else if (sObj instanceof PolyObject) {
      instances.push(...collectInstanceSoundObjects(sObj.getSoundObjects(true)));
    }
  }
  return instances;
}
