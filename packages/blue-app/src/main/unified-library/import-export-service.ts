import * as fs from 'node:fs';
import * as path from 'node:path';
import { createHash, randomUUID } from 'node:crypto';
import { SaxesParser } from 'saxes';
import {
  LEGACY_LIBRARY_FORMATS,
  XmlLoadError,
  exportValidatedLegacyLibraryDocument,
  planLegacyLibraryDocument,
  type LegacyLibraryDocumentPlan,
  type LegacyLibraryFolderPlan,
  type LegacyLibraryTreeNode,
  type LibraryType,
  type XmlDiagnostic,
  type XmlSource,
  type RawXmlElement,
} from '@blue/data';
import type {
  ManualImportSourcePreview,
  ManualLibraryImportPreview,
  ManualLibraryImportResult,
} from '../../shared/unified-library';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { LibraryMigrationStateStore, shouldRunAutomaticMigration } from './migration-state-store';

export interface AutomaticMigrationSourceSummary {
  readonly diagnostics?: readonly XmlDiagnostic[];
  readonly libraryType: LibraryType;
  readonly sourcePath: string;
  readonly status: 'imported' | 'absent' | 'failed';
  readonly folderCount: number;
  readonly itemCount: number;
  readonly unsupportedCount: number;
  readonly error?: string;
  readonly backupAvailable: boolean;
}

export interface AutomaticMigrationReport {
  readonly batchId: string | null;
  readonly status: 'complete' | 'partial' | 'failed' | 'skipped';
  readonly message: string;
  readonly sources: readonly AutomaticMigrationSourceSummary[];
  readonly startedAt: string;
  readonly completedAt: string;
}

interface PendingManualPreview {
  readonly expiresAt: number;
  readonly expiration: ReturnType<typeof setTimeout>;
  readonly sources: readonly {
    readonly preview: ManualImportSourcePreview;
    readonly plan?: LegacyLibraryDocumentPlan;
    readonly folderResolutionKeys?: Readonly<Record<string, string>>;
  }[];
}

const MANUAL_PREVIEW_TTL_MS = 5 * 60_000;
const MAX_MANUAL_PREVIEWS = 32;

export interface AtomicExportOutput {
  readonly targetPath: string;
  readonly contents: string;
}

export interface LibraryExportPreflight {
  readonly outputs: readonly {
    readonly libraryType: LibraryType;
    readonly targetPath: string;
    readonly itemCount: number;
    readonly unsupportedPreservedCount: number;
    readonly overwritesExisting: boolean;
  }[];
  readonly unrepresentableCount: 0;
}

export class UnconfirmedLibraryExchangeError extends Error {}

export function commitAtomicExport(
  outputs: readonly AtomicExportOutput[],
  options: {
    readonly failAfterPromotions?: number;
    readonly validateDestinations?: () => void;
  } = {},
): void {
  if (outputs.length === 0) return;
  const transactionId = randomUUID();
  const prepared = outputs.map((output) => ({
    ...output,
    stagedPath: `${output.targetPath}.${transactionId}.tmp`,
    backupPath: `${output.targetPath}.${transactionId}.bak`,
    existed: fs.existsSync(output.targetPath),
  }));
  const journalPath = path.join(
    path.dirname(outputs[0]!.targetPath),
    `.blue-library-export-${transactionId}.json`,
  );
  const promoted: typeof prepared = [];
  const backedUp: typeof prepared = [];
  try {
    for (const output of prepared) {
      fs.mkdirSync(path.dirname(output.targetPath), { recursive: true });
      const descriptor = fs.openSync(output.stagedPath, 'w', 0o600);
      try {
        fs.writeFileSync(descriptor, output.contents, 'utf8');
        fs.fsyncSync(descriptor);
      } finally {
        fs.closeSync(descriptor);
      }
    }
    fs.writeFileSync(
      journalPath,
      JSON.stringify({
        transactionId,
        outputs: prepared.map(({ targetPath, stagedPath, backupPath, existed }) => ({
          targetPath,
          stagedPath,
          backupPath,
          existed,
        })),
      }),
      'utf8',
    );
    options.validateDestinations?.();
    for (const output of prepared) {
      if (output.existed) {
        fs.renameSync(output.targetPath, output.backupPath);
        backedUp.push(output);
      }
    }
    for (const output of prepared) {
      fs.renameSync(output.stagedPath, output.targetPath);
      promoted.push(output);
      if (options.failAfterPromotions === promoted.length)
        throw new Error('Injected export promotion failure');
    }
  } catch (error) {
    try {
      for (const output of promoted.reverse()) {
        if (fs.existsSync(output.targetPath)) fs.unlinkSync(output.targetPath);
      }
      for (const output of backedUp.reverse()) {
        if (fs.existsSync(output.backupPath)) fs.renameSync(output.backupPath, output.targetPath);
      }
      for (const output of prepared) {
        if (fs.existsSync(output.stagedPath)) fs.unlinkSync(output.stagedPath);
      }
      if (fs.existsSync(journalPath)) fs.unlinkSync(journalPath);
    } catch (cleanupError) {
      throw new UnconfirmedLibraryExchangeError('Library export rollback was incomplete.', {
        cause: cleanupError,
      });
    }
    throw error;
  }
  // All destinations have been published. A cleanup failure must not roll
  // those files back after some of their originals have been removed.
  try {
    for (const output of backedUp) fs.unlinkSync(output.backupPath);
    fs.unlinkSync(journalPath);
  } catch (error) {
    throw new UnconfirmedLibraryExchangeError('Library export completed with incomplete cleanup.', {
      cause: error,
    });
  }
}

type StreamedLibraryElement = {
  -readonly [Key in keyof RawXmlElement]: Key extends 'children'
    ? StreamedLibraryElement[]
    : RawXmlElement[Key];
};

export function createLegacyLibraryStream(source: XmlSource) {
  const parser = new SaxesParser({ xmlns: false });
  const stack: Array<StreamedLibraryElement | null> = [];
  let root: StreamedLibraryElement | undefined;
  let leaf: StreamedLibraryElement | undefined;
  let leafName: string | undefined;
  let embeddedNameField: string | undefined;
  let leafDepth = -1;
  let rawStart: number | undefined;
  let buffer = '';
  let offset = 0;
  let sourceTextHash = 0x811c9dc5;
  let declarationTail = '';

  // Preserve the existing prohibition on DOCTYPE markers, including a marker
  // split across writes, before the parser can process any declaration.
  const rejectDoctype = () => {
    throw new Error('XML document type declarations are not allowed');
  };
  parser.on('doctype', rejectDoctype);
  parser.on('opentagstart', (tag) => {
    if (leaf || tag.name !== leafName || stack.length < 2) return;
    const start = buffer.lastIndexOf('<', parser.position - offset - 1);
    if (start < 0) throw new Error('Unable to locate library resource XML');
    rawStart = offset + start;
  });
  parser.on('opentag', ({ name, attributes }) => {
    const parent = stack.at(-1);
    // Payload classification reads the root and its direct name fields. Retain
    // a child tag under a name field as evidence that the field is not scalar.
    const record =
      !leaf ||
      (stack.length === leafDepth + 1 && name === embeddedNameField) ||
      (stack.length === leafDepth + 2 && parent && parent.children.length === 0);
    const node: StreamedLibraryElement | null = record
      ? { name, attributes, rawXml: '', startCodeUnit: 0, endCodeUnit: 0, text: '', children: [] }
      : null;
    if (node) {
      if (parent) parent.children.push(node);
      if (!root) {
        root = node;
        const descriptor = Object.values(LEGACY_LIBRARY_FORMATS).find(
          (candidate) => candidate.rootElement === name,
        );
        if (!descriptor) throw new Error(`Unsupported legacy library root: ${name}`);
        leafName = descriptor.leafElement;
        embeddedNameField = descriptor.libraryType === 'udo' ? 'opcodeName' : 'name';
      }
      if (!leaf && rawStart !== undefined) {
        leaf = node;
        leafDepth = stack.length;
      }
    }
    stack.push(node);
  });
  const appendText = (value: string) => {
    const node = stack.at(-1);
    if (node && (!leaf || stack.length === leafDepth + 2)) node.text += value;
  };
  parser.on('text', appendText);
  parser.on('cdata', appendText);
  parser.on('closetag', () => {
    const node = stack.pop();
    if (!node || node !== leaf) return;
    if (rawStart === undefined) throw new Error('Missing source span for library resource');
    // Flatten the retained fragment into its own buffer before releasing input.
    const end = parser.position;
    node.rawXml = Buffer.from(buffer.slice(rawStart - offset, end - offset)).toString('utf8');
    node.startCodeUnit = rawStart;
    node.endCodeUnit = end;
    leaf = undefined;
    leafDepth = -1;
    rawStart = undefined;
  });

  return {
    write(text: string) {
      if (!text) return;
      const declaration = declarationTail + text;
      if (/<!DOCTYPE(?=[^a-z0-9_])/i.test(declaration)) rejectDoctype();
      declarationTail = declaration.slice(-9);
      for (const byte of Buffer.from(text, 'utf8')) {
        sourceTextHash = Math.imul(sourceTextHash ^ byte, 0x01000193) >>> 0;
      }
      buffer += text;
      parser.write(text);
      // Keep an open resource verbatim. Otherwise only the latest '<' may
      // belong to a resource opening tag arriving in the next chunk.
      let keepFrom = rawStart;
      if (keepFrom === undefined) {
        const opening = buffer.lastIndexOf('<');
        const partialLeaf =
          leafName &&
          opening >= 0 &&
          buffer.length - opening <= leafName.length + 1 &&
          `<${leafName}`.startsWith(buffer.slice(opening));
        keepFrom = offset + (partialLeaf ? opening : buffer.length);
      }
      buffer = buffer.slice(keepFrom - offset);
      offset = keepFrom;
    },
    finish(): LegacyLibraryDocumentPlan {
      if (/<!DOCTYPE$/i.test(declarationTail)) rejectDoctype();
      parser.close();
      if (!root) throw new Error('No root element found in XML document');
      return planLegacyLibraryDocument(root, sourceTextHash.toString(16).padStart(8, '0'), source);
    },
  };
}

async function readLegacyLibrarySource(sourcePath: string) {
  const hash = createHash('sha256');
  // Keep a leading UTF-8 BOM as the previous streaming reader did so
  // the text hash stays stable for valid legacy files.
  const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
  const decode = (chunk?: Buffer) => {
    try {
      return decoder.decode(chunk, { stream: chunk !== undefined });
    } catch (cause) {
      throw new Error('Library XML must contain valid UTF-8.', { cause });
    }
  };
  const parser = createLegacyLibraryStream({
    kind: 'library',
    label: sourcePath,
    nativePath: sourcePath,
  });
  let parseError: unknown;
  for await (const chunk of fs.createReadStream(sourcePath)) {
    hash.update(chunk);
    if (parseError !== undefined) continue;
    try {
      parser.write(decode(chunk));
    } catch (error) {
      parseError = error;
    }
  }
  const sourceHash = hash.digest('hex');
  try {
    if (parseError !== undefined) throw parseError;
    parser.write(decode());
    return { sourceHash, plan: parser.finish() };
  } catch (error) {
    return { sourceHash, error };
  }
}

function serializeValidatedLegacyExport(
  plan: LegacyLibraryDocumentPlan,
  targetPath: string,
): string {
  // The writer owns the envelope. Only stored fragments can introduce markup
  // into it, so validate each fragment without projecting or reparsing the file.
  const parser = new SaxesParser({ xmlns: false });
  let rootName: string | undefined;
  parser.on('opentag', ({ name, attributes }) => {
    rootName ??= name;
    if (
      name === 'soundObject' &&
      (attributes.type === 'Machine' || attributes.type === 'blue.soundObject.Machine')
    ) {
      throw new Error('Java Blue libraries cannot load Machine resources.');
    }
  });
  parser.on('xmldecl', () => {
    throw new Error('XML declarations are not allowed inside library items');
  });
  try {
    return exportValidatedLegacyLibraryDocument(plan, (xml, expectedRoot) => {
      if (xml.charCodeAt(0) === 0xfeff) {
        throw new Error('A library item cannot contain a leading byte order mark');
      }
      if (/<!DOCTYPE\b/i.test(xml)) {
        throw new Error('XML document type declarations are not allowed');
      }
      rootName = undefined;
      parser.write(xml).close();
      if (rootName !== expectedRoot) {
        throw new Error(`Expected an XML library item named ${expectedRoot}`);
      }
    });
  } catch (error) {
    throw new Error(`Cannot export legacy library to ${targetPath}: ${String(error)}`, {
      cause: error,
    });
  }
}

async function hashFile(sourcePath: string): Promise<string> {
  const hash = createHash('sha256');
  for await (const chunk of fs.createReadStream(sourcePath)) hash.update(chunk);
  return hash.digest('hex');
}

function safeMessage(error: unknown): string {
  return (error instanceof Error ? error.message : String(error)).slice(0, 1000);
}

async function pathExists(targetPath: string): Promise<boolean> {
  try {
    await fs.promises.access(targetPath);
    return true;
  } catch {
    return false;
  }
}

export class UnifiedLibraryImportExportService {
  private operationActive = false;
  private disposed = false;
  private readonly manualPreviews = new Map<string, PendingManualPreview>();

  constructor(private readonly repository: UnifiedLibraryRepositoryClient) {}

  dispose(): void {
    this.disposed = true;
    for (const preview of this.manualPreviews.values()) clearTimeout(preview.expiration);
    this.manualPreviews.clear();
  }

  async previewManualImport(sourcePaths: readonly string[]): Promise<ManualLibraryImportPreview> {
    if (this.disposed) throw new Error('Library import service is closed');
    if (this.operationActive)
      throw new Error('A library interchange operation is already in progress');
    const sources: {
      preview: ManualImportSourcePreview;
      plan?: LegacyLibraryDocumentPlan;
      folderResolutionKeys?: Readonly<Record<string, string>>;
    }[] = [];
    for (const [sourceIndex, sourcePath] of sourcePaths.entries()) {
      const source = await readLegacyLibrarySource(sourcePath);
      const { sourceHash } = source;
      try {
        if ('error' in source) throw source.error;
        const { plan } = source;
        const conflicts = await this.analyzeManualPlan(plan, sourceIndex);
        sources.push({
          plan,
          folderResolutionKeys: conflicts.folderResolutionKeys,
          preview: {
            sourcePath,
            sourceHash,
            libraryType: plan.libraryType,
            diagnostics: plan.diagnostics,
            folderCount: plan.folderCount,
            itemCount: plan.itemCount,
            unsupportedCount: plan.unsupportedCount,
            ...conflicts,
          },
        });
      } catch (error) {
        sources.push({
          preview: {
            sourcePath,
            sourceHash,
            libraryType: null,
            folderCount: 0,
            itemCount: 0,
            unsupportedCount: 0,
            exactDuplicateCount: 0,
            aliasConflictCount: 0,
            ambiguousFolderCount: 0,
            folderConflicts: [],
            error: safeMessage(error),
            ...(error instanceof XmlLoadError ? { diagnostics: error.diagnostics } : {}),
          },
        });
      }
    }
    if (this.disposed) throw new Error('Library import service is closed');
    if (this.manualPreviews.size >= MAX_MANUAL_PREVIEWS) {
      const oldestToken = this.manualPreviews.keys().next().value;
      if (oldestToken !== undefined) this.takeManualPreview(oldestToken);
    }
    const previewToken = randomUUID();
    const expiresAt = Date.now() + MANUAL_PREVIEW_TTL_MS;
    const expiration = setTimeout(() => {
      this.manualPreviews.delete(previewToken);
    }, MANUAL_PREVIEW_TTL_MS).unref();
    this.manualPreviews.set(previewToken, { expiresAt, expiration, sources });
    return { previewToken, expiresAt, sources: sources.map((source) => source.preview) };
  }

  async executeManualImport(
    previewToken: string,
    folderSelections: Readonly<Record<string, string>> = {},
    expectedContentRevision?: number,
  ): Promise<ManualLibraryImportResult> {
    const pending = this.takeManualPreview(previewToken);
    if (!pending || pending.expiresAt <= Date.now()) throw new Error('Import preview expired');
    if (this.operationActive)
      throw new Error('A library interchange operation is already in progress');
    this.operationActive = true;
    const batchId = randomUUID();
    const startedAt = new Date().toISOString();
    let batchStarted = false;
    try {
      const knownConflicts = new Set(
        pending.sources.flatMap((source) =>
          source.preview.folderConflicts.map((conflict) => conflict.conflictId),
        ),
      );
      for (const conflictId of Object.keys(folderSelections)) {
        if (!knownConflicts.has(conflictId)) {
          throw new Error('Unknown import folder choice. Review the selected sources again.');
        }
      }
      for (const source of pending.sources) {
        if ((await hashFile(source.preview.sourcePath)) !== source.preview.sourceHash) {
          throw new Error(`Import source changed after preview: ${source.preview.sourcePath}`);
        }
        for (const conflict of source.preview.folderConflicts) {
          const selectedNodeId = folderSelections[conflict.conflictId];
          if (!selectedNodeId) {
            throw new Error(`Choose a destination for ${conflict.sourceBreadcrumb.join(' / ')}`);
          }
          if (!conflict.candidates.some((candidate) => candidate.nodeId === selectedNodeId)) {
            throw new Error(
              `The selected destination for ${conflict.sourceBreadcrumb.join(' / ')} is no longer valid`,
            );
          }
        }
      }
      await this.repository.startImportBatch({
        id: batchId,
        mode: 'manualXmlFiles',
        sourceCount: pending.sources.length,
        startedAt,
        expectedContentRevision,
      });
      batchStarted = true;
      let createdNodeCount = 0;
      let exactDuplicateCount = 0;
      let aliasCount = 0;
      let successfulSources = 0;
      let failedSources = 0;
      for (const source of pending.sources) {
        const sourceId = randomUUID();
        if (!source.plan) {
          failedSources += 1;
          await this.repository.recordImportSourceFailure({
            batchId,
            sourceId,
            sourcePath: source.preview.sourcePath,
            sourceKind: 'selectedFile',
            sourceRawHash: source.preview.sourceHash,
            diagnostic: source.preview.error ?? 'Unrecognized source',
          });
          continue;
        }
        try {
          const folderResolutions = Object.fromEntries(
            Object.entries(source.folderResolutionKeys ?? {}).map(([conflictId, resolutionKey]) => [
              resolutionKey,
              folderSelections[conflictId]!,
            ]),
          );
          const result = await this.repository.importLegacyDocument({
            batchId,
            sourceId,
            sourcePath: source.preview.sourcePath,
            sourceKind: 'selectedFile',
            plan: source.plan,
            conflictPolicy: 'merge',
            folderResolutions,
            expectedContentRevision,
          });
          if (expectedContentRevision !== undefined) expectedContentRevision += 1;
          createdNodeCount += result.createdNodeIds.length;
          exactDuplicateCount += result.exactDuplicateCount;
          aliasCount += result.aliasCount;
          successfulSources += 1;
        } catch (error) {
          failedSources += 1;
          await this.repository.recordImportSourceFailure({
            batchId,
            sourceId,
            sourcePath: source.preview.sourcePath,
            sourceKind: 'selectedFile',
            libraryType: source.plan.libraryType,
            sourceRawHash: source.preview.sourceHash,
            diagnostic: safeMessage(error),
          });
        }
      }
      const status: ManualLibraryImportResult['status'] =
        successfulSources > 0 ? (failedSources > 0 ? 'partial' : 'completed') : 'failed';
      await this.repository.finishImportBatch({
        batchId,
        status,
        completedAt: new Date().toISOString(),
        counts: {
          createdNodeCount,
          exactDuplicateCount,
          aliasCount,
          successfulSources,
          failedSources,
        },
        report: { previewToken },
      });
      return {
        batchId,
        status,
        createdNodeCount,
        exactDuplicateCount,
        aliasCount,
        diagnostics: pending.sources.flatMap((source) => source.preview.diagnostics ?? []),
      };
    } catch (error) {
      if (batchStarted) {
        throw new UnconfirmedLibraryExchangeError(
          'Library import may have published some sources.',
          {
            cause: error,
          },
        );
      }
      throw error;
    } finally {
      this.operationActive = false;
    }
  }

  async undoManualImport(batchId: string): Promise<readonly string[]> {
    if (this.operationActive)
      throw new Error('A library interchange operation is already in progress');
    this.operationActive = true;
    try {
      return (await this.repository.undoImportBatch(batchId)).removedNodeIds;
    } finally {
      this.operationActive = false;
    }
  }

  async exportCurrent(
    libraryType: LibraryType,
    targetPath: string,
    approve: (preflight: LibraryExportPreflight) => Promise<boolean> = async () => true,
    validateDestinations?: () => void,
  ): Promise<boolean> {
    if (this.operationActive)
      throw new Error('A library interchange operation is already in progress');
    this.operationActive = true;
    try {
      const plan = await this.buildExportPlan(libraryType);
      const contents = serializeValidatedLegacyExport(plan, targetPath);
      if (
        !(await approve({
          outputs: [
            {
              libraryType,
              targetPath,
              itemCount: plan.itemCount,
              unsupportedPreservedCount: plan.unsupportedCount,
              overwritesExisting: await pathExists(targetPath),
            },
          ],
          unrepresentableCount: 0,
        }))
      )
        return false;
      commitAtomicExport([{ targetPath, contents }], { validateDestinations });
      return true;
    } finally {
      this.operationActive = false;
    }
  }

  async exportAll(
    destinationDirectory: string,
    approve: (preflight: LibraryExportPreflight) => Promise<boolean> = async () => true,
    validateDestinations?: () => void,
  ): Promise<boolean> {
    if (this.operationActive)
      throw new Error('A library interchange operation is already in progress');
    this.operationActive = true;
    try {
      const outputs: AtomicExportOutput[] = [];
      const summaries: LibraryExportPreflight['outputs'][number][] = [];
      for (const descriptor of Object.values(LEGACY_LIBRARY_FORMATS)) {
        const plan = await this.buildExportPlan(descriptor.libraryType);
        const targetPath = path.join(destinationDirectory, descriptor.fileName);
        const contents = serializeValidatedLegacyExport(plan, targetPath);
        outputs.push({ targetPath, contents });
        summaries.push({
          libraryType: descriptor.libraryType,
          targetPath,
          itemCount: plan.itemCount,
          unsupportedPreservedCount: plan.unsupportedCount,
          overwritesExisting: await pathExists(targetPath),
        });
      }
      if (!(await approve({ outputs: summaries, unrepresentableCount: 0 }))) return false;
      commitAtomicExport(outputs, { validateDestinations });
      return true;
    } finally {
      this.operationActive = false;
    }
  }

  async runAutomaticMigration(
    configurationDirectory: string,
    stateStore: LibraryMigrationStateStore,
  ): Promise<AutomaticMigrationReport> {
    if (this.operationActive)
      throw new Error('A library interchange operation is already in progress');
    this.operationActive = true;
    const startedAt = new Date().toISOString();
    try {
      const snapshot = await this.repository.getSnapshot();
      const itemCount = Object.values(snapshot.itemCounts).reduce((sum, count) => sum + count, 0);
      const hasUserContent = itemCount > 0 || snapshot.contentRevision > 0;
      const state = stateStore.load();
      if (
        hasUserContent &&
        state.legacyMigrationState === 'never' &&
        state.attemptStatus === 'idle'
      ) {
        stateStore.finishAttempt({ state: 'skipped', resultKind: 'noSources', batchId: null });
        return this.emptyReport(
          startedAt,
          'skipped',
          'Automatic migration was skipped because the user library is nonempty.',
        );
      }
      if (!shouldRunAutomaticMigration(state, hasUserContent ? Math.max(1, itemCount) : 0)) {
        return this.emptyReport(
          startedAt,
          'skipped',
          'Automatic migration was already attempted; use manual import to retry.',
        );
      }

      const descriptors = Object.values(LEGACY_LIBRARY_FORMATS);
      const available = descriptors.filter((descriptor) =>
        fs.existsSync(path.join(configurationDirectory, descriptor.fileName)),
      );
      stateStore.beginAttempt(startedAt);
      if (available.length === 0) {
        stateStore.finishAttempt({ state: 'skipped', resultKind: 'noSources', batchId: null });
        return {
          ...this.emptyReport(
            startedAt,
            'skipped',
            'No recognized Java Blue library files were found.',
          ),
          sources: descriptors.map((descriptor) => ({
            libraryType: descriptor.libraryType,
            sourcePath: path.join(configurationDirectory, descriptor.fileName),
            status: 'absent' as const,
            folderCount: 0,
            itemCount: 0,
            unsupportedCount: 0,
            backupAvailable: fs.existsSync(
              path.join(configurationDirectory, `${descriptor.fileName}~`),
            ),
          })),
        };
      }

      const batchId = randomUUID();
      await this.repository.startImportBatch({
        id: batchId,
        mode: 'automatic',
        sourceCount: available.length,
        startedAt,
      });
      const sources: AutomaticMigrationSourceSummary[] = [];
      for (const descriptor of descriptors) {
        const sourcePath = path.join(configurationDirectory, descriptor.fileName);
        const backupAvailable = fs.existsSync(`${sourcePath}~`);
        if (!fs.existsSync(sourcePath)) {
          sources.push({
            libraryType: descriptor.libraryType,
            sourcePath,
            status: 'absent',
            folderCount: 0,
            itemCount: 0,
            unsupportedCount: 0,
            backupAvailable,
          });
          continue;
        }
        const sourceId = randomUUID();
        let sourceHash: string | undefined;
        try {
          const source = await readLegacyLibrarySource(sourcePath);
          sourceHash = source.sourceHash;
          if ('error' in source) throw source.error;
          const { plan } = source;
          if (plan.libraryType !== descriptor.libraryType)
            throw new Error('Library type does not match the source filename');
          const result = await this.repository.importLegacyDocument({
            batchId,
            sourceId,
            sourcePath,
            sourceKind: 'primary',
            plan,
          });
          sources.push({
            libraryType: descriptor.libraryType,
            sourcePath,
            status: 'imported',
            diagnostics: plan.diagnostics,
            folderCount: result.folderCount,
            itemCount: result.itemCount,
            unsupportedCount: result.unsupportedCount,
            backupAvailable,
          });
        } catch (error) {
          const message = safeMessage(error);
          await this.repository.recordImportSourceFailure({
            batchId,
            sourceId,
            sourcePath,
            sourceKind: 'primary',
            libraryType: descriptor.libraryType,
            sourceRawHash: sourceHash,
            status: backupAvailable ? 'backupOffered' : 'failed',
            diagnostic: message,
          });
          sources.push({
            libraryType: descriptor.libraryType,
            sourcePath,
            status: 'failed',
            folderCount: 0,
            itemCount: 0,
            unsupportedCount: 0,
            error: message,
            ...(error instanceof XmlLoadError ? { diagnostics: error.diagnostics } : {}),
            backupAvailable,
          });
        }
      }

      const imported = sources.filter((source) => source.status === 'imported');
      const failed = sources.filter((source) => source.status === 'failed');
      const status =
        imported.length > 0
          ? failed.length > 0
            ? ('partial' as const)
            : ('complete' as const)
          : ('failed' as const);
      const completedAt = new Date().toISOString();
      const counts = {
        folders: imported.reduce((sum, source) => sum + source.folderCount, 0),
        items: imported.reduce((sum, source) => sum + source.itemCount, 0),
        unsupported: imported.reduce((sum, source) => sum + source.unsupportedCount, 0),
        importedSources: imported.length,
        failedSources: failed.length,
      };
      await this.repository.finishImportBatch({
        batchId,
        status: status === 'complete' ? 'completed' : status,
        completedAt,
        counts,
        report: { sources },
      });
      stateStore.finishAttempt({
        state: imported.length > 0 ? 'completed' : 'failed',
        resultKind:
          status === 'partial' ? 'partial' : status === 'complete' ? 'complete' : 'pipelineFailure',
        batchId,
        error:
          failed.length > 0
            ? `${failed.length} source${failed.length === 1 ? '' : 's'} failed.`
            : null,
        at: completedAt,
      });
      return {
        batchId,
        status,
        message:
          status === 'complete'
            ? 'Java Blue libraries were imported successfully.'
            : status === 'partial'
              ? 'Some Java Blue libraries were imported; review the failed sources.'
              : 'No Java Blue library source could be imported.',
        sources,
        startedAt,
        completedAt,
      };
    } catch (error) {
      stateStore.finishAttempt({
        state: 'failed',
        resultKind: 'pipelineFailure',
        batchId: null,
        error: safeMessage(error),
        ...(error instanceof XmlLoadError ? { diagnostics: error.diagnostics } : {}),
      });
      throw error;
    } finally {
      this.operationActive = false;
    }
  }

  private emptyReport(
    startedAt: string,
    status: AutomaticMigrationReport['status'],
    message: string,
  ): AutomaticMigrationReport {
    return {
      batchId: null,
      status,
      message,
      sources: [],
      startedAt,
      completedAt: new Date().toISOString(),
    };
  }

  private async analyzeManualPlan(
    plan: LegacyLibraryDocumentPlan,
    sourceIndex: number,
  ): Promise<{
    exactDuplicateCount: number;
    aliasConflictCount: number;
    ambiguousFolderCount: number;
    folderConflicts: ManualImportSourcePreview['folderConflicts'];
    folderResolutionKeys: Readonly<Record<string, string>>;
  }> {
    let exactDuplicateCount = 0;
    let aliasConflictCount = 0;
    const folderConflicts: ManualImportSourcePreview['folderConflicts'][number][] = [];
    const folderResolutionKeys: Record<string, string> = {};
    const root = await this.repository.getRoot(plan.libraryType);
    const walk = async (
      parentId: string,
      children: readonly LegacyLibraryTreeNode[],
      sourceBreadcrumb: readonly string[],
      sourceIndices: readonly number[],
      countItems: boolean,
    ): Promise<void> => {
      const siblings = await this.repository.listChildren(parentId);
      let itemHashes: Set<string> | undefined;
      let itemNames: Set<string> | undefined;
      for (const [childIndex, child] of children.entries()) {
        const childIndices = [...sourceIndices, childIndex];
        if (child.kind === 'folder') {
          const matches = siblings.filter(
            (candidate) => candidate.nodeKind === 'folder' && candidate.displayName === child.name,
          );
          const childBreadcrumb = [...sourceBreadcrumb, child.name];
          if (matches.length > 1) {
            // A choice applies only within the named destination parent. Same-name
            // folders in different parents are independent, unique destinations.
            const resolutionKey = `${parentId}:${childIndices.join('.')}`;
            const conflictId = `${sourceIndex}:${resolutionKey}`;
            folderResolutionKeys[conflictId] = resolutionKey;
            folderConflicts.push({
              conflictId,
              sourceBreadcrumb: childBreadcrumb,
              candidates: await Promise.all(
                matches.map(async (candidate) => ({
                  nodeId: candidate.id,
                  breadcrumb: await this.repository.getBreadcrumb(candidate.id),
                })),
              ),
            });
          }
          for (const candidate of matches) {
            await walk(
              candidate.id,
              child.children,
              childBreadcrumb,
              childIndices,
              countItems && matches.length === 1,
            );
          }
          continue;
        }
        if (!countItems) continue;
        if (!itemHashes || !itemNames) {
          itemHashes = new Set(await this.repository.listChildItemHashes(parentId));
          itemNames = new Set(
            siblings
              .filter((sibling) => sibling.nodeKind === 'item')
              .map((sibling) => sibling.displayName),
          );
        }
        if (itemHashes.has(child.payload.canonicalContentHash)) exactDuplicateCount += 1;
        else if (itemNames.has(child.displayName)) aliasConflictCount += 1;
      }
    };
    await walk(root.id, plan.root.children, [plan.root.name], [], true);
    return {
      exactDuplicateCount,
      aliasConflictCount,
      ambiguousFolderCount: folderConflicts.length,
      folderConflicts,
      folderResolutionKeys,
    };
  }

  private async buildExportPlan(libraryType: LibraryType): Promise<LegacyLibraryDocumentPlan> {
    const descriptor = LEGACY_LIBRARY_FORMATS[libraryType];
    const rootNode = await this.repository.getRoot(libraryType);
    let folderCount = 0;
    let itemCount = 0;
    let unsupportedCount = 0;
    const buildChildren = async (parentId: string): Promise<LegacyLibraryTreeNode[]> => {
      const result: LegacyLibraryTreeNode[] = [];
      for (const node of await this.repository.listChildren(parentId)) {
        if (node.nodeKind === 'folder') {
          folderCount += 1;
          result.push({
            kind: 'folder',
            name: node.displayName,
            isRoot: false,
            sourceIndex: node.sortIndex,
            children: await buildChildren(node.id),
          });
        } else if (node.nodeKind === 'item') {
          const payload = await this.repository.getItemPayload(node.id);
          itemCount += 1;
          if (payload.supportStatus === 'unsupported') unsupportedCount += 1;
          result.push({
            kind: 'item',
            displayName: node.displayName,
            sourceIndex: node.sortIndex,
            payload: {
              embeddedName: payload.embeddedName,
              objectType: payload.objectType,
              supportStatus: payload.supportStatus,
              supportReasonCode: payload.supportReasonCode,
              supportMessage: payload.supportMessage,
              rawXml: payload.payloadXml,
              rawHash: payload.rawHash,
              canonicalContentHash: payload.canonicalContentHash,
              preview: payload.preview as never,
              dependencies: {
                itemOwned: Array.isArray(payload.dependencies.itemOwned)
                  ? payload.dependencies.itemOwned.map(String)
                  : [],
                unresolvedExternal: Array.isArray(payload.dependencies.unresolvedExternal)
                  ? payload.dependencies.unresolvedExternal.map(String)
                  : [],
              },
            },
          });
        }
      }
      // Browsing groups folders first. Restore mixed XML order at each level,
      // keeping browse order for ties in previously stored indices.
      if (descriptor.ordering === 'mixed') result.sort((a, b) => a.sourceIndex - b.sourceIndex);
      return result;
    };
    const root: LegacyLibraryFolderPlan = {
      kind: 'folder',
      name: rootNode.displayName,
      isRoot: true,
      sourceIndex: 0,
      children: await buildChildren(rootNode.id),
    };
    return {
      libraryType,
      descriptor,
      root,
      folderCount,
      itemCount,
      unsupportedCount,
      diagnostics: [],
      sourceRawHash: '',
    };
  }

  discardManualPreview(token: string): void {
    this.takeManualPreview(token);
  }

  private takeManualPreview(token: string): PendingManualPreview | undefined {
    const preview = this.manualPreviews.get(token);
    if (preview) clearTimeout(preview.expiration);
    this.manualPreviews.delete(token);
    return preview;
  }
}
