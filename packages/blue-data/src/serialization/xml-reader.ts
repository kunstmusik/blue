/**
 * Element class that mirrors the Java electric.xml.Element API.
 * Wraps parse-xml output to provide the same interface the Java code uses:
 *   - getName(): string
 *   - getAttribute(name: string): string | null
 *   - getAttribute(name: string, defaultVal: string): string
 *   - getAttributeValue(name: string): string | null  (alias used in some Java code)
 *   - getTextString(): string
 *   - getElements(): Elements
 *   - getElements(name: string): Elements  (filter by child name)
 *   - getElement(name: string): Element | null  (first child by name)
 *   - removeElement(name: string): Element | null
 *   - removeElements(name: string): Elements
 *   - addElement(name: string): Element
 *   - addElement(child: Element): Element
 *   - setText(text: string): void
 *   - setAttribute(name: string, value: string): void
 *
 * This is the core serialization primitive used by all data classes.
 */
import { parseXml, XmlNode, XmlElement } from '@rgrove/parse-xml';

/**
 * Checks an unescaped string intended for XML 1.0 element text or an attribute value.
 * @returns A diagnostic for the first forbidden character, or undefined when all characters are allowed.
 */
export function describeInvalidXmlCharacter(value: string): string | undefined {
  // XML 1.0 Char production. Unicode matching accepts paired surrogates as one code point.
  const invalid = /[^\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]/u.exec(value);
  if (!invalid) return undefined;
  const code = invalid[0].codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0');
  return 'U+' + code + ' is invalid in XML 1.0.';
}

/**
 * Iterable collection of Element children, mirroring Java's Elements.
 */
export class Elements implements Iterable<Element> {
  private _children: Element[];
  private _index: number;

  /** Creates a cursor over the supplied child elements. */
  constructor(children: Element[] = []) {
    this._children = children;
    this._index = 0;
  }

  /** Reports whether another element is available at the current cursor. */
  hasMoreElements(): boolean {
    return this._index < this._children.length;
  }

  /** Returns the next element and advances the cursor. Throws when the cursor is exhausted. */
  next(): Element {
    if (this._index >= this._children.length) {
      throw new Error('No more elements');
    }
    return this._children[this._index++];
  }

  // Reset iterator
  /** Moves the cursor back to the beginning of the element sequence. */
  reset(): void {
    this._index = 0;
  }

  // Get size
  /** Number of elements in this view. */
  get size(): number {
    return this._children.length;
  }

  // Iterator protocol
  /** Returns an iterator over the stored entries in order. */
  [Symbol.iterator](): Iterator<Element> {
    let i = 0;
    const children = this._children;
    return {
      next(): IteratorResult<Element> {
        if (i < children.length) {
          return { value: children[i++], done: false };
        }
        return { value: undefined as unknown as Element, done: true };
      },
    };
  }

  // Convert to array
  /** Returns a shallow snapshot of the element sequence. */
  toArray(): Element[] {
    return [...this._children];
  }
}

/**
 * Element class wrapping an XML node with the electric.xml API.
 */
interface RootMutationObserverState {
  active: boolean;
}

interface RootMutationObserverEntry {
  readonly hook: () => void;
  readonly state: RootMutationObserverState;
}

const rootMutationObservers = new WeakMap<Element, Set<RootMutationObserverEntry>>();
let pendingMutationObserverCount = 0;
// Register only the minimal state flag as the held/unregister token so the
// FinalizationRegistry never strongly retains `hook` (which may capture `root`).
const rootMutationRegistry =
  typeof FinalizationRegistry !== 'undefined'
    ? new FinalizationRegistry<RootMutationObserverState>((state) => {
        if (state.active) {
          state.active = false;
          pendingMutationObserverCount = Math.max(0, pendingMutationObserverCount - 1);
        }
      })
    : null;

function notifyMutationObservers(element: Element): void {
  if (pendingMutationObserverCount === 0) return;
  let current: Element | null = element;
  while (current) {
    const observers = rootMutationObservers.get(current);
    if (observers && observers.size > 0) {
      rootMutationObservers.delete(current);
      for (const entry of observers) {
        if (!entry.state.active) continue;
        entry.state.active = false;
        pendingMutationObserverCount = Math.max(0, pendingMutationObserverCount - 1);
        rootMutationRegistry?.unregister(entry.state);
        entry.hook();
      }
    }
    current = current.getParent();
  }
}

/** Host-neutral XML element with attributes, text, and ordered children. */
export class Element {
  /** Register a one-shot hook fired before the first structural mutation inside root. */
  static registerRootMutationObserver(root: Element, hook: () => void): () => void {
    let observers = rootMutationObservers.get(root);
    if (!observers) {
      observers = new Set();
      rootMutationObservers.set(root, observers);
    }
    const state: RootMutationObserverState = { active: true };
    const entry: RootMutationObserverEntry = { hook, state };
    observers.add(entry);
    pendingMutationObserverCount += 1;
    rootMutationRegistry?.register(root, state, state);
    return () => {
      if (!state.active) return;
      state.active = false;
      pendingMutationObserverCount = Math.max(0, pendingMutationObserverCount - 1);
      rootMutationRegistry?.unregister(state);
      const current = rootMutationObservers.get(root);
      if (current) {
        current.delete(entry);
        if (current.size === 0) {
          rootMutationObservers.delete(root);
        }
      }
    };
  }

  private _name: string;
  private _attributes: Map<string, string>;
  private _children: Element[];
  private _text: string | null;
  private _parent: Element | null;

  /** Creates an empty element with the supplied XML name. */
  constructor(name: string) {
    this._name = name;
    this._attributes = new Map();
    this._children = [];
    this._text = null;
    this._parent = null;
  }

  // ─── Factory: Parse XML string to Element ───

  /**
   * Parse an XML string into an Element tree.
   * The root element of the document becomes the returned Element.
   */
  static parse(xmlString: string): Element {
    const doc = parseXml(xmlString);
    // Find the first element child of the document
    for (const child of doc.children) {
      if (child.type === 'element') {
        return Element.fromParseXmlNode(child);
      }
    }
    throw new Error('No root element found in XML');
  }

  /**
   * Recursively convert a parse-xml node to our Element tree.
   */
  private static fromParseXmlNode(node: XmlNode): Element {
    if (node.type !== 'element') {
      throw new Error(`Expected element node, got type ${node.type}`);
    }
    const elem = node as XmlElement;
    const el = new Element(elem.name);

    // Attributes
    if (elem.attributes) {
      for (const [key, value] of Object.entries(elem.attributes)) {
        el._attributes.set(key, String(value));
      }
    }

    // Children
    if (elem.children) {
      for (const child of elem.children) {
        if (child.type === 'element') {
          // Element
          const childEl = Element.fromParseXmlNode(child);
          childEl._parent = el;
          el._children.push(childEl);
        } else if (child.type === 'text' || child.type === 'cdata') {
          // Keep all direct text as evidence, including scalar code whitespace.
          const text = (child as { text: string }).text;
          el._text = (el._text ?? '') + text;
        }
      }
    }

    return el;
  }

  // ─── Read accessors ───

  /** Element name (tag name). */
  getName(): string {
    return this._name;
  }

  /** Parent used to derive contextual diagnostic paths for direct loaders. */
  getParent(): Element | null {
    return this._parent;
  }

  /** Set element name (used when renaming, e.g., setName("startTime")). */
  setName(name: string): Element {
    notifyMutationObservers(this);
    this._name = name;
    return this;
  }

  /**
   * Get attribute value. Returns null if not found.
   * Overload: getAttribute(name, defaultVal) returns default if missing.
   */
  getAttribute(name: string): string | null;
  getAttribute(name: string, defaultVal: string): string;
  getAttribute(name: string, defaultVal?: string): string | null {
    const val = this._attributes.get(name);
    return val ?? defaultVal ?? null;
  }

  /** Alias used by some Java code: getAttributeValue(name). */
  getAttributeValue(name: string): string | null {
    return this._attributes.get(name) ?? null;
  }

  /**
   * Get text content of this element, or the text content of a named child element.
   * Returns concatenated text of direct text child nodes.
   */
  getTextString(): string;
  getTextString(childName: string): string | null;
  getTextString(childName?: string): string | null {
    if (childName !== undefined) {
      const child = this.getElement(childName);
      return child?.getTextString() ?? null;
    }
    if (this._text !== null) {
      return this._text;
    }
    return '';
  }

  // ─── Child element access ───

  /**
   * Get all child elements.
   * With optional name parameter, filters by element name.
   */
  getElements(name?: string): Elements {
    if (name !== undefined) {
      return new Elements(this._children.filter((c) => c._name === name));
    }
    return new Elements([...this._children]);
  }

  /**
   * Get first child element by name.
   */
  getElement(name: string): Element | null {
    return this._children.find((c) => c._name === name) ?? null;
  }

  /**
   * Check if this element has a child element with the given name.
   */
  hasElement(name: string): boolean {
    return this._children.some((c) => c._name === name);
  }

  /**
   * Return the 1-based position of child among siblings sharing its tag name without array allocations.
   */
  getChildIndexByName(child: Element): number {
    const targetName = child._name;
    let count = 0;
    for (const candidate of this._children) {
      if (candidate._name === targetName) {
        count += 1;
        if (candidate === child) return count;
      }
    }
    return 0;
  }

  // ─── Child element modification ───

  /**
   * Remove first child element by name. Returns the removed element or null.
   */
  removeElement(name: string): Element | null {
    const idx = this._children.findIndex((c) => c._name === name);
    if (idx === -1) return null;
    notifyMutationObservers(this);
    const removed = this._children.splice(idx, 1)[0];
    removed._parent = null;
    return removed;
  }

  /**
   * Remove all child elements by name. Returns them as Elements.
   */
  removeElements(name: string): Elements {
    if (!this._children.some((c) => c._name === name)) {
      return new Elements([]);
    }
    notifyMutationObservers(this);
    const removed: Element[] = [];
    this._children = this._children.filter((c) => {
      if (c._name === name) {
        c._parent = null;
        removed.push(c);
        return false;
      }
      return true;
    });
    return new Elements(removed);
  }

  /**
   * Add a new child element by name, or add an existing element as a child.
   * Returns the added element.
   */
  addElement(arg: string | Element): Element {
    notifyMutationObservers(this);
    if (typeof arg === 'string') {
      const child = new Element(arg);
      child._parent = this;
      this._children.push(child);
      return child;
    }
    arg._parent = this;
    this._children.push(arg);
    return arg;
  }

  // ─── Text content ───

  /**
   * Set the text content of this element.
   * Replaces any existing text.
   */
  setText(text: string): void {
    this._text = text;
  }

  // ─── Attributes ───

  /**
   * Set an attribute.
   */
  setAttribute(name: string, value: string): void {
    this._attributes.set(name, value);
  }

  /**
   * Remove an attribute.
   */
  removeAttribute(name: string): boolean {
    return this._attributes.delete(name);
  }

  /**
   * Check if an attribute exists.
   */
  hasAttribute(name: string): boolean {
    return this._attributes.has(name);
  }

  /**
   * Get all attribute names.
   */
  getAttributeNames(): string[] {
    return Array.from(this._attributes.keys());
  }

  // ─── Serialization ───

  /**
   * Convert this Element tree back to an XML string.
   * Produces output compatible with Java Blue's electric.xml format.
   * Uses character references to preserve carriage returns in text and whitespace in attributes.
   * @throws If text or an attribute contains a character forbidden by XML 1.0.
   */
  toXml(): string {
    const parts: string[] = [];
    this._serializeTo(parts, 0);
    return parts.join('');
  }

  private _serializeTo(parts: string[], depth: number): void {
    const indent = '  '.repeat(depth);

    parts.push(`${indent}<${this._name}`);

    if (this._text !== null) this._validateCharacters(this._text);

    // Attributes
    for (const [key, value] of this._attributes) {
      this._validateCharacters(value, key);
      parts.push(` ${key}="${this._escapeAttr(value)}"`);
    }

    if (this._children.length === 0 && this._text === null) {
      parts.push('/>\n');
      return;
    }

    parts.push('>');

    // Text content (no children)
    if (this._text !== null && this._children.length === 0) {
      parts.push(this._escapeText(this._text));
      parts.push(`</${this._name}>\n`);
      return;
    }

    // Mixed content or only children
    if (this._text !== null && this._text.trim() !== '') {
      parts.push(this._escapeText(this._text));
    }

    if (this._children.length > 0) {
      parts.push('\n');
    }

    for (const child of this._children) {
      child._serializeTo(parts, depth + 1);
    }

    parts.push(`${indent}</${this._name}>\n`);
  }

  private _validateCharacters(value: string, attribute?: string): void {
    const reason = describeInvalidXmlCharacter(value);
    if (reason) {
      const member = attribute === undefined ? this._name : `${this._name}/@${attribute}`;
      throw new Error(`Cannot serialize ${member}: ${reason}`);
    }
  }

  private _escapeText(text: string): string {
    // XML normalizes literal carriage returns to line feeds before parsing.
    return text
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/\r/g, '&#13;');
  }

  private _escapeAttr(value: string): string {
    // XML normalizes literal attribute whitespace, but preserves character references.
    return value
      .replace(/&/g, '&amp;')
      .replace(/"/g, '&quot;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/\t/g, '&#9;')
      .replace(/\n/g, '&#10;')
      .replace(/\r/g, '&#13;');
  }

  /**
   * Create a deep copy of this Element tree.
   * Copies structure directly, preserving text evidence without reparsing.
   */
  clone(): Element {
    const copy = new Element(this._name);
    copy._attributes = new Map(this._attributes);
    copy._text = this._text;
    for (const child of this._children) copy.addElement(child.clone());
    return copy;
  }
}
