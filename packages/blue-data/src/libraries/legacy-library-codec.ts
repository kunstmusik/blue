import { Element } from '../serialization/xml-reader';
import { XmlLoadContext } from '../serialization/xml-load';
import type { XmlDiagnostic, XmlSource } from '../serialization/xml-load';
import { checkShape, parseXmlBoolean } from '../utilities/xml';
import {
  LEGACY_LIBRARY_FORMATS,
  LegacyLibraryDocumentPlan,
  LegacyLibraryFolderPlan,
  LegacyLibraryFormatDescriptor,
  LegacyLibraryItemPlan,
  LegacyLibraryTreeNode,
  RawXmlElement,
} from './library-types';
import { classifyLibraryPayload, stableTextHash } from './library-payload-adapters';
import { parseRawXmlDocument } from './raw-xml-document';

function descriptorForRoot(rootName: string): LegacyLibraryFormatDescriptor {
  const descriptor = Object.values(LEGACY_LIBRARY_FORMATS).find(
    (candidate) => candidate.rootElement === rootName,
  );
  if (!descriptor) throw new Error(`Unsupported legacy library root: ${rootName}`);
  return descriptor;
}

function escapeAttribute(value: string): string {
  for (const character of value) {
    const code = character.codePointAt(0)!;
    if (
      (code < 0x20 && code !== 9 && code !== 10 && code !== 13) ||
      (code >= 0xd800 && code <= 0xdfff) ||
      code === 0xfffe ||
      code === 0xffff
    ) {
      throw new Error('A legacy library folder name contains an invalid XML character');
    }
  }
  return value
    .replace(/&/g, '&amp;')
    .replace(/"/g, '&quot;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

function parseFolder(
  descriptor: LegacyLibraryFormatDescriptor,
  element: RawXmlElement,
  isRoot: boolean,
  source: XmlSource,
  path: string,
  diagnostics: XmlDiagnostic[],
  folderIndex = 0,
): LegacyLibraryFolderPlan {
  const children: LegacyLibraryTreeNode[] = [];
  let sourceIndex = 0;
  const counts = new Map<string, number>();
  for (const child of element.children) {
    const count = (counts.get(child.name) ?? 0) + 1;
    counts.set(child.name, count);
    const childPath = `${path}/${child.name}[${count}]`;
    if (child.name === descriptor.categoryElement) {
      children.push(
        parseFolder(descriptor, child, false, source, childPath, diagnostics, sourceIndex),
      );
    } else if (child.name === descriptor.leafElement) {
      const payload = classifyLibraryPayload(descriptor.libraryType, child, source, childPath);
      diagnostics.push(...(payload.diagnostics ?? []));
      const item: LegacyLibraryItemPlan = {
        kind: 'item',
        displayName: payload.embeddedName ?? `Unsupported ${descriptor.libraryType}`,
        sourceIndex,
        payload,
      };
      children.push(item);
    }
    sourceIndex += 1;
  }

  return {
    kind: 'folder',
    name: element.attributes.categoryName ?? `${descriptor.libraryType} Library`,
    isRoot,
    sourceIndex: descriptor.ordering === 'mixed' ? folderIndex : 0,
    children,
  };
}

function walkCounts(node: LegacyLibraryFolderPlan): {
  folders: number;
  items: number;
  unsupported: number;
} {
  let folders = 0;
  let items = 0;
  let unsupported = 0;
  for (const child of node.children) {
    if (child.kind === 'folder') {
      const nested = walkCounts(child);
      folders += 1 + nested.folders;
      items += nested.items;
      unsupported += nested.unsupported;
    } else {
      items += 1;
      if (child.payload.supportStatus === 'unsupported') unsupported += 1;
    }
  }
  return { folders, items, unsupported };
}

function createEnvelopeElement(raw: RawXmlElement, leafName: string): Element {
  const el = new Element(raw.name);
  // checkShape examines the envelope; the raw tree still owns the complete payload.
  if (raw.name === leafName) return el;
  for (const [key, value] of Object.entries(raw.attributes)) {
    el.setAttribute(key, value);
  }
  if (raw.text.length > 0) {
    el.setText(raw.text);
  }
  for (const child of raw.children) {
    el.addElement(createEnvelopeElement(child, leafName));
  }
  return el;
}

function readLegacyLibraryEnvelope(source: string, sourceInfo: XmlSource) {
  return validateEnvelope(parseRawXmlDocument(source).root, sourceInfo);
}

function validateEnvelope(root: RawXmlElement, sourceInfo: XmlSource) {
  const descriptor = descriptorForRoot(root.name);
  const candidate = createEnvelopeElement(root, descriptor.leafElement);
  const context = new XmlLoadContext(candidate, sourceInfo);
  let matchedCategory: RawXmlElement;
  try {
    checkShape(candidate, [], [descriptor.categoryElement], context);
    const validateCategory = (node: Element, root: boolean): void => {
      checkShape(
        node,
        descriptor.libraryType === 'soundObject' ? ['categoryName'] : ['categoryName', 'isRoot'],
        [descriptor.categoryElement, descriptor.leafElement],
        context,
        [descriptor.categoryElement, descriptor.leafElement],
      );
      const name = node.getAttribute('categoryName');
      if (name === null || !name.trim())
        throw context.at(node).error({
          code: 'value',
          member: '@categoryName',
          value: name ?? '',
          message: 'Library category requires a nonempty name.',
          recovery: 'Supply a valid category name.',
        });
      const flag = node.getAttribute('isRoot');
      if (flag !== null && parseXmlBoolean(flag, context.at(node), '@isRoot') !== root)
        throw context.at(node).error({
          code: 'conflict',
          member: '@isRoot',
          value: flag,
          message: 'Category root flag disagrees with its structural position.',
          recovery: 'Correct the root flag.',
        });
      for (const child of node.getElements(descriptor.categoryElement))
        validateCategory(child, false);
    };
    const rootCategory = candidate.getElement(descriptor.categoryElement);
    if (rootCategory) validateCategory(rootCategory, true);
    const category = root.children.find((child) => child.name === descriptor.categoryElement);
    if (!category) {
      throw context.at(candidate).error({
        code: 'cardinality',
        member: descriptor.categoryElement,
        message: `Missing ${descriptor.categoryElement} root category`,
        recovery: 'Supply the complete library envelope.',
      });
    }
    matchedCategory = category;
  } finally {
    context.disposeObserver();
  }

  return { descriptor, category: matchedCategory };
}

/** Validate the XML and library envelope before writing already stored payloads. */
export function validateLegacyLibraryEnvelope(
  source: string,
  sourceInfo: XmlSource = { kind: 'library', label: 'in-memory library' },
): void {
  readLegacyLibraryEnvelope(source, sourceInfo);
}

/** Parses historical library XML into a classified tree and import diagnostics. */
export function parseLegacyLibraryDocument(
  source: string,
  sourceInfo: XmlSource = { kind: 'library', label: 'in-memory library' },
): LegacyLibraryDocumentPlan {
  return planLegacyLibraryDocument(
    parseRawXmlDocument(source).root,
    stableTextHash(source),
    sourceInfo,
  );
}

/** Build the same import plan from a validated streamed XML tree and its source hash. */
export function planLegacyLibraryDocument(
  documentRoot: RawXmlElement,
  sourceRawHash: string,
  sourceInfo: XmlSource,
): LegacyLibraryDocumentPlan {
  const { descriptor, category } = validateEnvelope(documentRoot, sourceInfo);
  const diagnostics: XmlDiagnostic[] = [];
  const root = parseFolder(
    descriptor,
    category,
    true,
    sourceInfo,
    `/${descriptor.rootElement}/${descriptor.categoryElement}[1]`,
    diagnostics,
  );
  const counts = walkCounts(root);
  return {
    libraryType: descriptor.libraryType,
    descriptor,
    root,
    folderCount: counts.folders,
    itemCount: counts.items,
    unsupportedCount: counts.unsupported,
    diagnostics,
    sourceRawHash,
  };
}

function serializeFolder(
  descriptor: LegacyLibraryFormatDescriptor,
  folder: LegacyLibraryFolderPlan,
  validatePayload: ((xml: string, expectedRoot: string) => void) | undefined,
): string {
  const rootAttribute =
    descriptor.ordering === 'categoriesFirst'
      ? ` isRoot="${folder.isRoot ? 'true' : 'false'}"`
      : '';
  const open = `<${descriptor.categoryElement} categoryName="${escapeAttribute(folder.name)}"${rootAttribute}>`;
  const orderedChildren =
    descriptor.ordering === 'categoriesFirst'
      ? [
          ...folder.children.filter((child) => child.kind === 'folder'),
          ...folder.children.filter((child) => child.kind === 'item'),
        ]
      : folder.children;
  const body = orderedChildren
    .map((child) => {
      if (child.kind === 'folder') return serializeFolder(descriptor, child, validatePayload);
      const xml = child.payload.rawXml;
      validatePayload?.(xml, descriptor.leafElement);
      return xml;
    })
    .join('');
  return `${open}${body}</${descriptor.categoryElement}>`;
}

function serializeLibraryDocument(
  plan: LegacyLibraryDocumentPlan,
  validatePayload?: (xml: string, expectedRoot: string) => void,
): string {
  return `<${plan.descriptor.rootElement}>${serializeFolder(plan.descriptor, plan.root, validatePayload)}</${plan.descriptor.rootElement}>`;
}

/** Builds historical library XML from the supplied resource tree. */
export function exportLegacyLibraryDocument(plan: LegacyLibraryDocumentPlan): string {
  return serializeLibraryDocument(plan);
}

/** Check each raw payload before appending it to the generated envelope. */
export function exportValidatedLegacyLibraryDocument(
  plan: LegacyLibraryDocumentPlan,
  validatePayload: (xml: string, expectedRoot: string) => void,
): string {
  return serializeLibraryDocument(plan, validatePayload);
}
