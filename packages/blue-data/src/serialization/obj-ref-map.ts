/**
 * ObjRefMap — bidirectional mapping for shared object references.
 *
 * During serialization (save):
 *   - Objects are assigned string IDs on first encounter
 *   - Subsequent references to the same object use the ID string
 *   - Map<Object, string> maps JS objects to their reference IDs
 *
 * During deserialization (load):
 *   - String IDs resolve to actual object instances
 *   - Map<string, Object> maps reference IDs to JS objects
 *
 * This mirrors the Java pattern where objRefMap is used in both directions
 * depending on whether we're saving or loading.
 */

/** Save-side: Object → string ID mapping */
export class ObjRefSaveMap {
  private _map = new Map<object, string>();
  private _ids = new Set<string>();
  private _counter = 0;

  /** Register a stable ID before serializing the object graph. */
  seed(obj: object, id: string): void {
    if (id.length === 0) throw new Error('Object reference ID must not be empty');
    const existing = this._map.get(obj);
    if (existing && existing !== id) {
      throw new Error(`Object reference already seeded as ${existing}`);
    }
    if (!existing && this._ids.has(id)) {
      throw new Error(`Object reference ID already belongs to another object: ${id}`);
    }
    this._map.set(obj, id);
    this._ids.add(id);
    const generated = /^ref_(\d+)$/.exec(id);
    const suffix = generated ? Number(generated[1]) : NaN;
    if (Number.isSafeInteger(suffix)) this._counter = Math.max(this._counter, suffix);
  }

  /** Get existing ID or assign a new one. */
  getId(obj: object): string {
    let id = this._map.get(obj);
    if (!id) {
      do {
        this._counter = this._counter === Number.MAX_SAFE_INTEGER ? 1 : this._counter + 1;
        id = `ref_${this._counter}`;
      } while (this._ids.has(id));
      this._map.set(obj, id);
      this._ids.add(id);
    }
    return id;
  }

  /** Check if an object already has an ID. */
  hasId(obj: object): boolean {
    return this._map.has(obj);
  }
}

/** Load-side: string ID → Object mapping */
export class ObjRefLoadMap {
  private _map = new Map<string, object>();
  private _loaders = new Map<string, () => object>();

  private _aliases = new Map<string, string>();

  /** Register the source key and, when different, its permanent library ID. */
  register(id: string, obj: object, permanentId = id): void {
    this._map.set(id, obj);
    this._loaders.delete(id);
    if (permanentId === id) this._aliases.delete(id);
    else this._aliases.set(id, permanentId);
  }

  /** Register a forward resolver, optionally mapping a historical key to its permanent ID. */
  registerLoader(id: string, loader: () => object, permanentId = id): void {
    if (this.has(id)) throw new Error(`Duplicate object reference ID: ${id}`);
    this._loaders.set(id, loader);
    if (permanentId !== id) this._aliases.set(id, permanentId);
  }

  /** Return a linked object and its persistent ID without adding the ID as a source key. */
  resolve(id: string):
    | {
        /** Shared target within the current load. */
        object: object;
        /** Permanent library ID for editing and detached serialization. */
        id: string;
      }
    | undefined {
    const object = this.get(id);
    return object ? { object, id: this._aliases.get(id) ?? id } : undefined;
  }

  /** Resolve a reference ID to an object, including a forward candidate reference. */
  get(id: string): object | undefined {
    const value = this._map.get(id);
    if (value) return value;
    const loader = this._loaders.get(id);
    if (!loader) return undefined;
    const object = loader();
    this._map.set(id, object);
    this._loaders.delete(id);
    return object;
  }

  /** Check if a reference ID exists. */
  has(id: string): boolean {
    return this._map.has(id) || this._loaders.has(id);
  }

  /** Clear all registered references. */
  clear(): void {
    this._map.clear();
    this._loaders.clear();
    this._aliases.clear();
  }
}
