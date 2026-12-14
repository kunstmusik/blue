import { EventEmitter } from 'node:events';
import { randomUUID } from 'node:crypto';
import type {
  BrowseLibraryRequest,
  BrowseLibraryResult,
  CapturePublishSourceRequest,
  LibraryPublishSourceSnapshot,
  LibraryChangedEvent,
  LibraryBrowseNode,
  LibraryItemKey,
  LibraryItemPreview,
  LibraryContextRequest,
  LibraryContextSnapshot,
  BeginLibraryDragRequest,
  LibraryDragDescriptor,
  LibraryExactTransferTarget,
  InsertionTargetSnapshot,
  LibraryTransferPreview,
  LibraryTransferPreviewRequest,
  LibraryTransferSourceReference,
  LibraryInsertionPreview,
  LibraryInsertionRequest,
  ConfirmedLibraryInsertionRequest,
  ProjectMutationReceipt,
  UserLibraryMutation,
  LibraryMutationReceipt,
  LibraryMutationPreview,
  PrepareLibraryMutationRequest,
  LibraryEditorPatchRequest,
  LibraryEditorConflictRequest,
  LibraryEditorSessionSnapshot,
  LibraryEditorSaveResult,
  LibraryDraftShutdownPreview,
  ProjectLibraryUsage,
  ProjectLibraryDeletePreview,
  ManualLibraryImportPreview,
  ManualLibraryImportResult,
  LibraryResult,
  LibrarySearchResult,
  LibraryServiceOperationSnapshot,
  LibraryServiceSnapshot,
  LibraryType,
  SearchLibrariesRequest,
  SearchLibrariesResult,
  CutLibraryToClipboardRequest,
  CutLibraryToClipboardResult,
  LibraryInteractionClipboard,
  SharedLibraryClipboard,
  ScoreTimelineSoundObjectRequest,
  TrackInstrumentClipboardRequest,
  BlueLiveSoundObjectClipboardRequest,
  BsbCanvasClipboard,
} from '../../shared/unified-library';
import {
  createLibraryCursor,
  createLibraryServiceError,
  parseLibraryCursor,
} from '../../shared/unified-library';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { UnifiedLibraryProjectAdapter } from './project-adapter';
import type {
  RepositoryClipboardNode,
  RepositoryNode,
  RepositoryPublishSource,
} from './repository';
import {
  classifyLibraryPayload,
  parseLegacyLibraryDocument,
  parseRawXmlDocument,
  readResourceXml,
  XmlLoadError,
} from '@blue/data';
import { UnifiedLibraryEditorSessionService } from './editor-session-service';
import { UnifiedLibraryImportExportService } from './import-export-service';
import { LibraryMigrationStateStore } from './migration-state-store';
import * as fs from 'node:fs';
import * as path from 'node:path';
import { classifyRepositoryFailure, createVerifiedRepositoryBackup } from './recovery';
import { preserveDatabaseFiles, restoreDatabaseFiles } from '../sqlite-recovery-files';
import { LibraryDragSessionService } from './drag-session-service';

type RepositoryClientFactory = (databasePath: string) => UnifiedLibraryRepositoryClient;

function cloneBsbClipboard(clipboard: BsbCanvasClipboard): BsbCanvasClipboard {
  return JSON.parse(JSON.stringify(clipboard)) as BsbCanvasClipboard;
}

export interface UnifiedLibraryServiceOptions {
  readonly legacyConfigurationDirectory?: string;
  readonly migrationStatePath?: string;
  readonly settleProjectEdits?: () => Promise<boolean>;
}

const EMPTY_COUNTS = {
  instrument: 0,
  udo: 0,
  soundObject: 0,
  effect: 0,
} as const;

function hashText(value: string): string {
  let hash = 0x811c9dc5;
  for (const byte of new TextEncoder().encode(value)) {
    hash ^= byte;
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash.toString(16).padStart(8, '0');
}

function parseStandaloneInstrumentXml(source: string, sourcePath: string) {
  const withoutDeclaration = source.replace(/^\uFEFF?\s*<\?xml[\s\S]*?\?>\s*/u, '').trim();
  const plan = parseLegacyLibraryDocument(
    `<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true">${withoutDeclaration}</instrumentCategory></instrumentLibrary>`,
    { kind: 'instrument', label: sourcePath, nativePath: sourcePath },
  );
  const [item] = plan.root.children;
  if (plan.root.children.length !== 1 || !item || item.kind !== 'item') {
    throw new Error('The .binstr file must contain one instrument root element.');
  }
  return item;
}

export class UnifiedLibraryService {
  private readonly events = new EventEmitter();
  private client: UnifiedLibraryRepositoryClient | null = null;
  private editorSessions: UnifiedLibraryEditorSessionService | null = null;
  private importExport: UnifiedLibraryImportExportService | null = null;
  private acceptingRecovery = true;
  private recoveryPromise: Promise<LibraryResult<LibraryServiceSnapshot>> | null = null;
  private activeOperation: LibraryServiceOperationSnapshot | null = null;
  private context: LibraryContextSnapshot = { selectedType: 'instrument', target: null };
  private readonly insertionPreviews = new Map<
    string,
    {
      readonly input: LibraryInsertionRequest;
      readonly payloadXml?: string;
      readonly targetRevision: string;
      readonly expiresAt: number;
    }
  >();
  private readonly dragSessions = new LibraryDragSessionService();
  private readonly transferPreviews = new Map<
    string,
    {
      readonly source: LibraryTransferSourceReference;
      readonly key: LibraryItemKey;
      readonly sourceRevision: number | string;
      readonly payloadXml?: string;
      readonly target: LibraryExactTransferTarget;
      readonly mode: 'independent' | 'sharedInstance';
      readonly expiresAt: number;
    }
  >();
  private readonly clipboardEntries = new Map<
    string,
    {
      readonly subtree: RepositoryClipboardNode;
      readonly preview: LibraryItemPreview | null;
      readonly expiresAt: number;
    }
  >();
  private readonly mutationPreviews = new Map<
    string,
    {
      readonly request: PrepareLibraryMutationRequest;
      readonly affectedNodeIds: readonly string[];
      readonly expiresAt: number;
    }
  >();
  private snapshot: LibraryServiceSnapshot = {
    phase: 'initializing',
    contentRevision: 0,
    migrationState: 'never',
    userItemCounts: { ...EMPTY_COUNTS },
    projectSessionId: null,
    writable: false,
    clipboard: null,
    bsbClipboard: null,
  };

  constructor(
    private readonly databasePath: string,
    private readonly clientFactory: RepositoryClientFactory = UnifiedLibraryRepositoryClient.open,
    private readonly projectAdapter: UnifiedLibraryProjectAdapter = new UnifiedLibraryProjectAdapter(
      () => null,
    ),
    private readonly options: UnifiedLibraryServiceOptions = {},
  ) {}

  start(): Promise<LibraryServiceSnapshot> {
    this.acceptingRecovery = true;
    return this.openRepository(false);
  }

  private async openRepository(fresh: boolean): Promise<LibraryServiceSnapshot> {
    if (this.client || this.snapshot.phase === 'ready') return this.getSnapshot();
    this.updateSnapshot({ phase: 'initializing', writable: false, failure: undefined });
    try {
      this.client = this.clientFactory(this.databasePath);
      this.editorSessions = new UnifiedLibraryEditorSessionService(
        this.client,
        this.projectAdapter,
      );
      this.importExport = new UnifiedLibraryImportExportService(this.client);
      let repository = await this.client.getSnapshot();
      let migrationState = this.snapshot.migrationState;
      if (this.options.migrationStatePath && (fresh || this.options.legacyConfigurationDirectory)) {
        const stateStore = new LibraryMigrationStateStore(this.options.migrationStatePath);
        migrationState = stateStore.load().legacyMigrationState;
        if (fresh && migrationState === 'never') {
          migrationState = stateStore.finishAttempt({
            state: 'skipped',
            resultKind: 'noSources',
            batchId: null,
          }).legacyMigrationState;
        } else if (this.options.legacyConfigurationDirectory) {
          this.updateSnapshot({ phase: 'migrating', migrationState, writable: true });
          await this.importExport.runAutomaticMigration(
            this.options.legacyConfigurationDirectory,
            stateStore,
          );
          migrationState = stateStore.load().legacyMigrationState;
          repository = await this.client.getSnapshot();
        }
      }
      this.updateSnapshot({
        phase: 'ready',
        writable: true,
        migrationState,
        contentRevision: repository.contentRevision,
        userItemCounts: repository.itemCounts,
        projectSessionId: this.projectAdapter.getProjectSessionId(),
        failure: undefined,
      });
    } catch (error) {
      const failedClient = this.client;
      this.client = null;
      this.editorSessions = null;
      this.importExport?.dispose();
      this.importExport = null;
      await failedClient?.close().catch(() => undefined);
      this.updateSnapshot({
        phase: 'readOnlyFailure',
        writable: false,
        failure: classifyRepositoryFailure(error),
      });
    }
    return this.getSnapshot();
  }

  getSnapshot(): LibraryServiceSnapshot {
    const clipboard = this.snapshot.clipboard;
    return {
      ...this.snapshot,
      clipboard:
        clipboard && 'kind' in clipboard
          ? { ...clipboard, entry: { ...clipboard.entry } }
          : clipboard,
      userItemCounts: { ...this.snapshot.userItemCounts },
      bsbClipboard: this.snapshot.bsbClipboard
        ? cloneBsbClipboard(this.snapshot.bsbClipboard)
        : null,
      ...(this.activeOperation ? { operation: { ...this.activeOperation } } : {}),
    };
  }

  setClipboard(clipboard: SharedLibraryClipboard | null): boolean {
    if (clipboard && 'kind' in clipboard) {
      if (clipboard.projectSessionId !== this.projectAdapter.getProjectSessionId()) return false;
      clipboard = { ...clipboard, entry: { ...clipboard.entry } };
    }
    if (clipboard && 'source' in clipboard && clipboard.source.kind === 'buffer') {
      const entry = this.clipboardEntries.get(clipboard.source.clipboardId);
      if (!entry || entry.expiresAt < Date.now()) return false;
    } else {
      this.clipboardEntries.clear();
    }
    this.updateSnapshot({ clipboard });
    return true;
  }

  setBsbClipboard(clipboard: BsbCanvasClipboard | null): boolean {
    this.updateSnapshot({
      bsbClipboard: clipboard ? cloneBsbClipboard(clipboard) : null,
    });
    return true;
  }

  async browseLibraries(
    request: BrowseLibraryRequest,
  ): Promise<LibraryResult<BrowseLibraryResult>> {
    const client = this.getReadyClient();
    if (!client) return this.notReady();
    try {
      const repository = await this.refreshRepositorySnapshot(client);
      const limit = this.boundedLimit(request.limit);
      const signature = JSON.stringify({
        parent: request.parent,
        projectRevision:
          request.parent.scope === 'user' ? null : this.projectAdapter.getProjectRevision(),
      });
      const cursor = this.resolveCursor(
        request.cursor,
        'browse',
        signature,
        repository.contentRevision,
      );
      if (!cursor.ok) return cursor;
      if (
        request.expectedContentRevision !== undefined &&
        request.expectedContentRevision !== repository.contentRevision
      )
        return this.staleCursor('The library changed before browsing could continue.');
      const offset = cursor.value;

      if (request.parent.scope !== 'user') {
        if (request.parent.projectSessionId !== this.projectAdapter.getProjectSessionId()) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'stale-project-session',
              'The selected project is no longer active.',
              false,
            ),
          };
        }
        const all = this.projectAdapter.list(request.parent.libraryType);
        const entries = all.filter((entry) => entry.scope === request.parent.scope);
        const children = entries
          .slice(offset, offset + limit)
          .map((entry) => this.projectEntryToBrowseNode(entry));
        return {
          ok: true,
          value: {
            contentRevision: repository.contentRevision,
            parent: this.projectRootNode(
              request.parent.libraryType,
              request.parent.scope,
              request.parent.projectSessionId,
            ),
            children,
            nextCursor:
              offset + children.length < entries.length
                ? createLibraryCursor({
                    kind: 'browse',
                    contentRevision: repository.contentRevision,
                    offset: offset + children.length,
                    signature,
                  })
                : null,
          },
        };
      }

      const parent = request.parent.nodeId
        ? await client.getNode(request.parent.nodeId)
        : await client.getRoot(request.parent.libraryType);
      if (parent.libraryType !== request.parent.libraryType || parent.nodeKind === 'item') {
        return {
          ok: false,
          error: createLibraryServiceError(
            'invalid-request',
            'Invalid library browse parent.',
            false,
          ),
        };
      }
      const page = await client.listChildrenPage(parent.id, offset, limit);
      const children = await Promise.all(
        page.nodes.map((node) => this.userNodeToBrowseNode(client, node)),
      );
      return {
        ok: true,
        value: {
          contentRevision: repository.contentRevision,
          parent: await this.userNodeToBrowseNode(client, parent),
          children,
          nextCursor: page.hasMore
            ? createLibraryCursor({
                kind: 'browse',
                contentRevision: repository.contentRevision,
                offset: offset + children.length,
                signature,
              })
            : null,
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async searchLibraries(
    request: SearchLibrariesRequest,
  ): Promise<LibraryResult<SearchLibrariesResult>> {
    const client = this.getReadyClient();
    if (!client) return this.notReady();
    try {
      const repository = await this.refreshRepositorySnapshot(client);
      const normalizedQuery = request.query.normalize('NFKC').toLocaleLowerCase().trim();
      const limit = this.boundedLimit(request.limit);
      const signature = JSON.stringify({
        query: normalizedQuery,
        typeFilter: request.typeFilter,
        projectSessionId: request.projectSessionId,
        projectRevision:
          request.projectSessionId === null ? null : this.projectAdapter.getProjectRevision(),
      });
      const cursor = this.resolveCursor(
        request.cursor,
        'search',
        signature,
        repository.contentRevision,
      );
      if (!cursor.ok) return cursor;
      if (
        request.expectedContentRevision !== undefined &&
        request.expectedContentRevision !== repository.contentRevision
      )
        return this.staleCursor('The library changed before search could continue.');
      if (!normalizedQuery) {
        return {
          ok: true,
          value: {
            contentRevision: repository.contentRevision,
            normalizedQuery,
            results: [],
            nextCursor: null,
          },
        };
      }

      const offset = cursor.value;
      const userPage = await client.searchItems(
        normalizedQuery,
        request.typeFilter,
        Math.min(offset, Number.MAX_SAFE_INTEGER),
        limit,
      );
      let results: LibrarySearchResult[] = userPage.items.map(({ node, ...metadata }) => ({
        key: { scope: 'user', libraryType: node.libraryType, nodeId: node.id },
        parentId: node.parentId,
        libraryType: node.libraryType,
        scope: 'user',
        displayName: node.displayName,
        breadcrumb: metadata.breadcrumb,
        supportStatus: metadata.supportStatus,
        objectType: metadata.objectType,
        revision: node.revision,
      }));

      let total = userPage.total;
      if (request.projectSessionId !== null) {
        if (request.projectSessionId !== this.projectAdapter.getProjectSessionId()) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'stale-project-session',
              'The selected project is no longer active.',
              false,
            ),
          };
        }
        const projectResults = this.projectAdapter.search(normalizedQuery, request.typeFilter);
        total += projectResults.length;
        if (results.length < limit) {
          const projectOffset = Math.max(0, offset - userPage.total);
          results = results.concat(
            projectResults.slice(projectOffset, projectOffset + limit - results.length),
          );
        }
      }
      return {
        ok: true,
        value: {
          contentRevision: repository.contentRevision,
          normalizedQuery,
          results,
          nextCursor:
            offset + results.length < total
              ? createLibraryCursor({
                  kind: 'search',
                  contentRevision: repository.contentRevision,
                  offset: offset + results.length,
                  signature,
                })
              : null,
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async getLibraryItemPreview(key: LibraryItemKey): Promise<LibraryResult<LibraryItemPreview>> {
    const client = this.getReadyClient();
    if (!client) return this.notReady();
    try {
      if (key.scope !== 'user') {
        const preview = this.projectAdapter.preview(key);
        return preview
          ? { ok: true, value: preview }
          : {
              ok: false,
              error: createLibraryServiceError(
                key.projectSessionId === this.projectAdapter.getProjectSessionId()
                  ? 'not-found'
                  : 'stale-project-session',
                'The project library item is no longer available.',
                false,
              ),
            };
      }
      const node = await client.getNode(key.nodeId);
      if (node.libraryType === key.libraryType && node.nodeKind === 'folder') {
        return {
          ok: false,
          error: createLibraryServiceError(
            'unsupported',
            'Folders can only be pasted into User Libraries.',
            false,
          ),
        };
      }
      if (node.nodeKind !== 'item' || node.libraryType !== key.libraryType) {
        return {
          ok: false,
          error: createLibraryServiceError('not-found', 'Library item not found.', false),
        };
      }
      const payload = await client.getItemPayload(node.id);
      const report = readResourceXml(key.libraryType, payload.payloadXml, {
        kind: 'library',
        label: node.displayName,
        libraryItemId: node.id,
      });
      const fields = Object.fromEntries(
        Object.entries(payload.preview).filter(
          ([, value]) => typeof value === 'object' && value !== null && 'state' in value,
        ),
      ) as LibraryItemPreview['fields'];
      const owned = Array.isArray(payload.dependencies.itemOwned)
        ? payload.dependencies.itemOwned.map(String)
        : [];
      const unresolvedValue =
        payload.dependencies.unresolvedExternal ?? payload.dependencies.unresolved;
      const unresolved = Array.isArray(unresolvedValue) ? unresolvedValue.map(String) : [];
      return {
        ok: true,
        value: {
          key,
          displayName: node.displayName,
          libraryType: node.libraryType,
          scope: 'user',
          objectType: payload.objectType,
          supportStatus:
            report.ok && payload.supportStatus === 'supported' ? 'supported' : 'unsupported',
          supportMessage: report.ok
            ? payload.supportMessage
            : 'This resource is archived and cannot be inserted or edited safely.',
          diagnostics: report.diagnostics,
          fields,
          dependencies: { itemOwned: owned, unresolvedExternal: unresolved },
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  onSnapshot(listener: (snapshot: LibraryServiceSnapshot) => void): () => void {
    this.events.on('snapshot', listener);
    return () => this.events.off('snapshot', listener);
  }

  onChanged(listener: (event: LibraryChangedEvent) => void): () => void {
    this.events.on('changed', listener);
    return () => this.events.off('changed', listener);
  }

  onContext(listener: (context: LibraryContextSnapshot) => void): () => void {
    this.events.on('context', listener);
    return () => this.events.off('context', listener);
  }

  getContext(): LibraryContextSnapshot {
    return {
      selectedType: this.context.selectedType,
      target: this.context.target ? { ...this.context.target } : null,
    };
  }

  setLibraryContext(request: LibraryContextRequest): LibraryResult<LibraryContextSnapshot> {
    if (request.type === 'browseType') {
      this.context = { selectedType: request.libraryType, target: null };
    } else {
      const libraryType =
        request.type === 'instrumentTarget' || request.type === 'trackInstrumentTarget'
          ? 'instrument'
          : request.type === 'udoTarget'
            ? 'udo'
            : request.type === 'effectTarget'
              ? 'effect'
              : 'soundObject';
      const activeSession = this.projectAdapter.getProjectSessionId();
      if (activeSession === null || activeSession !== request.projectSessionId) {
        return {
          ok: false,
          error: createLibraryServiceError(
            'stale-project-session',
            'The selected project is no longer active.',
            false,
          ),
        };
      }
      const details =
        request.type === 'effectTarget'
          ? {
              channelId: request.channelId,
              chain: request.chain,
              insertIndex: request.insertIndex,
              targetRevision: request.targetRevision,
            }
          : request.type === 'trackInstrumentTarget'
            ? {
                destinationKind: 'trackInstrument' as const,
                track: { rootGroupId: request.rootGroupId, trackId: request.trackId },
              }
            : request.type === 'soundObjectTarget'
              ? { location: request.location, targetRevision: request.targetRevision }
              : {};
      const labels = {
        instrument: 'Project Orchestra',
        udo: 'Project UDOs',
        effect:
          request.type === 'effectTarget' ? `${request.channelId} / ${request.chain}` : 'Mixer',
        soundObject: 'Score',
      } as const;
      const target = this.projectAdapter.createContextTarget(
        libraryType,
        request.type === 'trackInstrumentTarget' ? 'Track Instrument' : labels[libraryType],
        details,
      );
      if (!target) return this.notReady();
      this.context = { selectedType: libraryType, target };
    }
    this.events.emit('context', this.getContext());
    return { ok: true, value: this.getContext() };
  }

  clearLibraryInsertionTarget(): LibraryContextSnapshot {
    this.context = { ...this.context, target: null };
    this.events.emit('context', this.getContext());
    return this.getContext();
  }

  async applyLibraryMutation(
    command: UserLibraryMutation,
  ): Promise<LibraryResult<LibraryMutationReceipt>> {
    const client = this.getReadyClient();
    if (!client || !this.snapshot.writable) return this.notReady();
    try {
      let affected: RepositoryNode[] = [];
      let closedEditorSessionIds: string[] = [];
      if (command.type === 'createFolder') {
        affected = [
          await client.createFolder({
            libraryType: command.libraryType,
            parentId: command.parentId,
            displayName: command.name,
            sortIndex: command.insertIndex,
          }),
        ];
      } else if (command.type === 'renameNode') {
        affected = [
          await client.renameNode(command.nodeId, command.expectedRevision, command.name),
        ];
      } else if (command.type === 'moveNode') {
        affected = [
          await client.moveNode(
            command.nodeId,
            command.expectedRevision,
            command.parentId,
            command.targetIndex,
            command.expectedParentRevision,
          ),
        ];
      } else if (command.type === 'reorderNode') {
        affected = [
          await client.reorderNode(command.nodeId, command.expectedRevision, command.targetIndex),
        ];
      } else if (command.type === 'duplicateNode') {
        affected = [
          await client.duplicateNode(
            command.nodeId,
            command.expectedRevision,
            command.parentId,
            command.targetIndex,
            command.expectedParentRevision,
          ),
        ];
      } else {
        const preview = this.mutationPreviews.get(command.confirmation);
        this.mutationPreviews.delete(command.confirmation);
        if (
          !preview ||
          preview.expiresAt < Date.now() ||
          preview.request.nodeId !== command.nodeId ||
          preview.request.expectedRevision !== command.expectedRevision
        ) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'preview-expired',
              'Delete confirmation expired. Review the affected items again.',
              false,
            ),
          };
        }
        const currentIds = await client.listDescendantNodeIds(command.nodeId);
        if (JSON.stringify(currentIds) !== JSON.stringify(preview.affectedNodeIds)) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'stale-revision',
              'The delete contents changed. Review them again.',
              false,
            ),
          };
        }
        const openSessions = this.editorSessions?.getUserSessionsForNodeIds(currentIds) ?? [];
        if (openSessions.some((session) => session.dirty)) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'validation-failed',
              'Save or discard dirty Library Item editors before deleting.',
              false,
            ),
          };
        }
        await client.deleteNode(command.nodeId, command.expectedRevision);
        closedEditorSessionIds = this.editorSessions?.closeDeletedUserNodes(currentIds) ?? [];
      }
      for (const node of affected) await this.editorSessions?.reconcileUserNode(node.id);
      const repository = await this.refreshRepositorySnapshot(client);
      const affectedNodes = await Promise.all(
        affected.map((node) => this.userNodeToBrowseNode(client, node)),
      );
      this.publishChanged({
        contentRevision: repository.contentRevision,
        cause: 'mutation',
        requiresFullRefresh: true,
      });
      return {
        ok: true,
        value: {
          contentRevision: repository.contentRevision,
          affectedNodes,
          ...(closedEditorSessionIds.length > 0 ? { closedEditorSessionIds } : {}),
        },
      };
    } catch (error) {
      const message = error instanceof Error ? error.message : 'Library mutation failed.';
      const code =
        error instanceof XmlLoadError
          ? 'validation-failed'
          : /stale/i.test(message)
            ? 'stale-revision'
            : /name/i.test(message)
              ? 'invalid-name'
              : /move|descendant|type/i.test(message)
                ? 'invalid-move'
                : 'storage-failure';
      return {
        ok: false,
        error: createLibraryServiceError(
          code,
          message,
          false,
          error instanceof XmlLoadError ? { diagnostics: error.diagnostics } : {},
        ),
      };
    }
  }

  async prepareLibraryMutation(
    request: PrepareLibraryMutationRequest,
  ): Promise<LibraryResult<LibraryMutationPreview>> {
    const client = this.getReadyClient();
    if (!client || !this.snapshot.writable) return this.notReady();
    try {
      const node = await client.getNode(request.nodeId);
      if (node.nodeKind === 'root') throw new Error('Library roots cannot be deleted');
      if (node.revision !== request.expectedRevision) throw new Error('Stale revision');
      const affectedNodeIds = await client.listDescendantNodeIds(node.id);
      const dirtyEditorSessionIds = (
        this.editorSessions?.getUserSessionsForNodeIds(affectedNodeIds) ?? []
      )
        .filter((session) => session.dirty)
        .map((session) => session.sessionId);
      const confirmationToken = randomUUID();
      const expiresAt = Date.now() + 60_000;
      this.mutationPreviews.set(confirmationToken, { request, affectedNodeIds, expiresAt });
      return {
        ok: true,
        value: {
          confirmationToken,
          nodeId: node.id,
          expectedRevision: node.revision,
          affectedNodeIds,
          affectedCount: affectedNodeIds.length,
          dirtyEditorSessionIds,
          expiresAt,
        },
      };
    } catch (error) {
      const message =
        error instanceof Error ? error.message : 'Unable to prepare Library deletion.';
      return {
        ok: false,
        error: createLibraryServiceError(
          /stale/i.test(message) ? 'stale-revision' : 'validation-failed',
          message,
          false,
        ),
      };
    }
  }

  async openLibraryItemEditor(
    key: LibraryItemKey,
    pinned = false,
  ): Promise<LibraryResult<LibraryEditorSessionSnapshot>> {
    if (!this.editorSessions) return this.notReady();
    try {
      const session = await this.editorSessions.open(key, pinned);
      this.events.emit('editor', session);
      return { ok: true, value: session };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  getLibraryEditorSession(sessionId: string): LibraryResult<LibraryEditorSessionSnapshot> {
    const session = this.editorSessions?.get(sessionId) ?? null;
    return session
      ? { ok: true, value: session }
      : {
          ok: false,
          error: createLibraryServiceError('not-found', 'Editor session not found.', false),
        };
  }

  getSoundObjectDraftForPreview(sessionId: string): { payloadXml: string; key: LibraryItemKey } {
    if (!this.editorSessions) throw new Error('The library is not ready.');
    return this.editorSessions.getSoundObjectDraft(sessionId);
  }

  patchLibraryEditorSession(
    request: LibraryEditorPatchRequest,
  ): LibraryResult<LibraryEditorSessionSnapshot> {
    try {
      if (!this.editorSessions) return this.notReady();
      const session = this.editorSessions.patch(request.sessionId, request);
      this.events.emit('editor', session);
      return { ok: true, value: session };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async saveLibraryEditorSession(
    sessionId: string,
  ): Promise<LibraryResult<LibraryEditorSaveResult>> {
    try {
      if (!this.editorSessions) return this.notReady();
      const result = await this.editorSessions.save(sessionId);
      this.events.emit('editor', result.session);
      if (result.status === 'saved' && result.session.key.scope !== 'user') {
        this.publishProjectChanged();
      } else if (result.status === 'saved' && this.client) {
        const snapshot = await this.refreshRepositorySnapshot(this.client);
        this.publishChanged({
          contentRevision: snapshot.contentRevision,
          cause: 'itemSave',
          affectedKeys: [result.session.key],
          requiresFullRefresh: false,
        });
      }
      return { ok: true, value: result };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async revertLibraryEditorSession(
    sessionId: string,
  ): Promise<LibraryResult<LibraryEditorSessionSnapshot>> {
    try {
      if (!this.editorSessions) return this.notReady();
      const session = await this.editorSessions.revert(sessionId);
      this.events.emit('editor', session);
      return { ok: true, value: session };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async resolveLibraryEditorConflict(
    request: LibraryEditorConflictRequest,
  ): Promise<LibraryResult<LibraryEditorSessionSnapshot>> {
    try {
      if (!this.editorSessions) return this.notReady();
      const session = await this.editorSessions.resolveConflict(
        request.sessionId,
        request.decision,
      );
      this.events.emit('editor', session);
      if (request.decision === 'overwrite' && session.status === 'ready' && !session.dirty) {
        if (session.key.scope !== 'user') {
          this.publishProjectChanged();
        } else if (this.client) {
          const snapshot = await this.refreshRepositorySnapshot(this.client);
          this.publishChanged({
            contentRevision: snapshot.contentRevision,
            cause: 'itemSave',
            affectedKeys: [session.key],
            requiresFullRefresh: false,
          });
        }
      }
      return { ok: true, value: session };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  closeLibraryEditorSession(
    sessionId: string,
    decision?: 'discard' | 'cancel',
  ): LibraryResult<boolean> {
    try {
      if (!this.editorSessions) return this.notReady();
      return { ok: true, value: this.editorSessions.close(sessionId, decision) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  onEditorSession(listener: (session: LibraryEditorSessionSnapshot) => void): () => void {
    this.events.on('editor', listener);
    return () => this.events.off('editor', listener);
  }

  prepareLibraryDraftShutdown(
    reason: LibraryDraftShutdownPreview['reason'],
  ): LibraryDraftShutdownPreview {
    return (
      this.editorSessions?.prepareShutdown(reason) ?? {
        reason,
        dirtySessionIds: [],
        mayContinue: true,
      }
    );
  }

  async resolveLibraryDraftShutdown(
    decision: 'save' | 'discard' | 'cancel',
  ): Promise<{ mayContinue: boolean }> {
    return this.editorSessions?.resolveShutdown(decision) ?? { mayContinue: true };
  }

  getProjectLibraryUsage(key: LibraryItemKey): LibraryResult<ProjectLibraryUsage> {
    try {
      return { ok: true, value: this.projectAdapter.getUsage(key) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  previewProjectLibraryDelete(key: LibraryItemKey): LibraryResult<ProjectLibraryDeletePreview> {
    try {
      return { ok: true, value: this.projectAdapter.previewDelete(key) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async deleteProjectLibraryItem(
    key: LibraryItemKey,
    confirmationToken: string,
  ): Promise<LibraryResult<ProjectMutationReceipt>> {
    try {
      const matchingSessions = this.editorSessions?.getSessionsForKey(key) ?? [];
      if (matchingSessions.some((session) => session.dirty)) {
        throw new Error('Save or discard dirty Library Item editors before deleting this item.');
      }
      const receipt = await this.projectAdapter.deleteProjectItem(key, confirmationToken);
      // A Library Item editor is a view of this canonical definition. Do not leave
      // it open after the definition is removed from the project library.
      const closedEditorSessionIds = this.editorSessions?.closeDeletedKey(key) ?? [];
      this.publishProjectChanged();
      return {
        ok: true,
        value: {
          ...receipt,
          ...(closedEditorSessionIds.length > 0 ? { closedEditorSessionIds } : {}),
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async cutLibraryToClipboard(
    request: CutLibraryToClipboardRequest,
  ): Promise<LibraryResult<CutLibraryToClipboardResult>> {
    const clipboardId = randomUUID();
    try {
      let subtree: RepositoryClipboardNode;
      let preview: LibraryItemPreview | null;
      let closedEditorSessionIds: readonly string[] = [];
      if (request.source.kind === 'userNode') {
        const client = this.getReadyClient();
        if (!client) return this.notReady();
        const node = await client.getNode(request.source.nodeId);
        if (node.revision !== request.source.revision) throw new Error('Stale revision');
        if (node.nodeKind === 'item') {
          const itemPreview = await this.getLibraryItemPreview({
            scope: 'user',
            libraryType: node.libraryType,
            nodeId: node.id,
          });
          if (!itemPreview.ok) return itemPreview;
          preview = itemPreview.value;
        } else {
          preview = null;
        }
        const mutationPreview = this.mutationPreviews.get(request.confirmationToken);
        this.mutationPreviews.delete(request.confirmationToken);
        if (
          !mutationPreview ||
          mutationPreview.expiresAt < Date.now() ||
          mutationPreview.request.nodeId !== node.id ||
          mutationPreview.request.expectedRevision !== node.revision
        ) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'preview-expired',
              'Cut confirmation expired. Review the affected items again.',
              false,
            ),
          };
        }
        const currentIds = await client.listDescendantNodeIds(node.id);
        if (JSON.stringify(currentIds) !== JSON.stringify(mutationPreview.affectedNodeIds)) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'stale-revision',
              'The folder contents changed. Cut it again to include every child.',
              false,
            ),
          };
        }
        const openSessions = this.editorSessions?.getUserSessionsForNodeIds(currentIds) ?? [];
        if (openSessions.some((session) => session.dirty)) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'validation-failed',
              'Save or discard dirty Library Item editors before cutting this selection.',
              false,
            ),
          };
        }
        const cut = await client.cutClipboardSubtree(
          node.id,
          node.revision,
          mutationPreview.affectedNodeIds,
        );
        subtree = cut.subtree;
        closedEditorSessionIds =
          this.editorSessions?.closeDeletedUserNodes(cut.removedNodeIds) ?? [];
        const repository = await this.refreshRepositorySnapshot(client);
        this.publishChanged({
          contentRevision: repository.contentRevision,
          cause: 'mutation',
          requiresFullRefresh: true,
        });
      } else {
        if (request.source.key.scope === 'user') {
          throw new Error('User Library cuts require a user node source');
        }
        const source = this.projectAdapter.getEditorSource(request.source.key);
        const itemPreview = this.projectAdapter.preview(request.source.key);
        if (!source || !itemPreview) throw new Error('Library source not found');
        if (String(source.revision) !== String(request.source.revision)) {
          throw new Error('Library source changed before Cut');
        }
        const openSessions = this.editorSessions?.getSessionsForKey(request.source.key) ?? [];
        if (openSessions.some((session) => session.dirty)) {
          return {
            ok: false,
            error: createLibraryServiceError(
              'validation-failed',
              'Save or discard dirty Library Item editors before cutting this selection.',
              false,
            ),
          };
        }
        const payloadXml = source.payloadXml;
        subtree = {
          libraryType: request.source.key.libraryType,
          nodeKind: 'item',
          displayName: source.displayName,
          payload: {
            embeddedName: source.displayName,
            objectType: source.objectType,
            supportStatus: itemPreview.supportStatus,
            supportReasonCode: null,
            supportMessage: itemPreview.supportMessage,
            payloadXml,
            rawHash: String(source.revision),
            canonicalContentHash: String(source.revision),
            serializerRevision: '1',
            preview: {},
            dependencies: itemPreview.dependencies,
            metadataRevision: 1,
          },
          children: [],
        };
        preview = itemPreview;
        await this.projectAdapter.deleteProjectItem(
          request.source.key,
          request.confirmationToken,
          'cut',
        );
        closedEditorSessionIds = this.editorSessions?.closeDeletedKey(request.source.key) ?? [];
        this.publishProjectChanged();
      }
      this.clipboardEntries.clear();
      this.clipboardEntries.set(clipboardId, {
        subtree,
        preview,
        expiresAt: Date.now() + 24 * 60 * 60_000,
      });
      const clipboard: LibraryInteractionClipboard = {
        operation: 'cut',
        source: {
          kind: 'buffer',
          clipboardId,
          libraryType: subtree.libraryType,
        },
        capturedAt: Date.now(),
        objectType: subtree.payload?.objectType,
      };
      this.setClipboard(clipboard);
      return {
        ok: true,
        value: {
          clipboard,
          closedEditorSessionIds,
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async captureScoreSoundObjectClipboard(
    request: ScoreTimelineSoundObjectRequest,
  ): Promise<LibraryResult<LibraryInteractionClipboard>> {
    if (!this.getReadyClient()) return this.notReady();
    try {
      const source = this.projectAdapter.getTimelineSoundObjectSource(request);
      return { ok: true, value: this.capturePortableItem('soundObject', source) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async captureTrackInstrumentClipboard(
    request: TrackInstrumentClipboardRequest,
  ): Promise<LibraryResult<LibraryInteractionClipboard>> {
    if (!this.getReadyClient()) return this.notReady();
    try {
      const source = this.projectAdapter.getTrackInstrumentSource(request);
      return { ok: true, value: this.capturePortableItem('instrument', source) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async captureBlueLiveSoundObjectClipboard(
    request: BlueLiveSoundObjectClipboardRequest,
  ): Promise<LibraryResult<LibraryInteractionClipboard>> {
    if (!this.getReadyClient()) return this.notReady();
    try {
      const source = this.projectAdapter.getBlueLiveSoundObjectSource(request);
      return { ok: true, value: this.capturePortableItem('soundObject', source) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  private capturePortableItem(
    libraryType: LibraryType,
    source: {
      readonly displayName: string;
      readonly objectType: string;
      readonly payloadXml: string;
    },
  ): LibraryInteractionClipboard {
    const clipboardId = randomUUID();
    const contentHash = hashText(source.payloadXml);
    const key: LibraryItemKey = {
      scope: 'user',
      libraryType,
      nodeId: `clipboard:${clipboardId}`,
    };
    const preview: LibraryItemPreview = {
      key,
      displayName: source.displayName,
      libraryType,
      scope: 'user',
      objectType: source.objectType,
      supportStatus: 'supported',
      supportMessage: null,
      fields: {
        objectType: { state: 'available', value: source.objectType },
      },
      dependencies: { itemOwned: [], unresolvedExternal: [] },
    };
    this.clipboardEntries.clear();
    this.clipboardEntries.set(clipboardId, {
      subtree: {
        libraryType,
        nodeKind: 'item',
        displayName: source.displayName,
        payload: {
          embeddedName: source.displayName,
          objectType: source.objectType,
          supportStatus: 'supported',
          supportReasonCode: null,
          supportMessage: null,
          payloadXml: source.payloadXml,
          rawHash: contentHash,
          canonicalContentHash: contentHash,
          serializerRevision: '1',
          preview: {},
          dependencies: { itemOwned: [], unresolvedExternal: [] },
          metadataRevision: 1,
        },
        children: [],
      },
      preview,
      expiresAt: Date.now() + 24 * 60 * 60_000,
    });
    const clipboard: LibraryInteractionClipboard = {
      operation: 'copy',
      source: { kind: 'buffer', clipboardId, libraryType },
      capturedAt: Date.now(),
      objectType: source.objectType,
    };
    this.setClipboard(clipboard);
    return clipboard;
  }

  async addScoreSoundObjectToProjectLibrary(
    request: ScoreTimelineSoundObjectRequest,
  ): Promise<LibraryResult<ProjectMutationReceipt>> {
    if (!this.getReadyClient()) return this.notReady();
    try {
      const receipt = await this.projectAdapter.addTimelineSoundObjectToProjectLibrary(request);
      this.publishProjectChanged();
      return { ok: true, value: receipt };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async copyLibraryTransferToUser(
    sourceReference: LibraryTransferSourceReference,
    parentId: string,
  ): Promise<LibraryResult<LibraryMutationReceipt>> {
    const client = this.getReadyClient();
    if (!client) return this.notReady();
    try {
      if (sourceReference.kind === 'clipboard' && sourceReference.source.kind === 'buffer') {
        const entry = this.getClipboardEntry(sourceReference.source.clipboardId);
        if (entry.subtree.libraryType !== sourceReference.source.libraryType) {
          throw new Error('Clipboard type changed');
        }
        const node = await client.createClipboardSubtree(parentId, entry.subtree);
        const repository = await this.refreshRepositorySnapshot(client);
        const browseNode = await this.userNodeToBrowseNode(client, node);
        this.publishChanged({
          contentRevision: repository.contentRevision,
          cause: 'mutation',
          requiresFullRefresh: true,
        });
        return {
          ok: true,
          value: { contentRevision: repository.contentRevision, affectedNodes: [browseNode] },
        };
      }
      const source = await this.resolveTransferSource(sourceReference, false);
      if (source.key.scope === 'user') {
        return {
          ok: false,
          error: createLibraryServiceError(
            'invalid-move',
            'User Library items must be organized with the Library tree.',
            false,
          ),
        };
      }
      const parent = await client.getNode(parentId);
      if (parent.libraryType !== source.key.libraryType || parent.nodeKind === 'item') {
        return {
          ok: false,
          error: createLibraryServiceError(
            'invalid-move',
            'The destination must be a folder in the matching user library.',
            false,
          ),
        };
      }
      const node = await this.projectAdapter.copyProjectItemToUser(source.key, client, parentId);
      if (sourceReference.kind === 'drag') this.dragSessions.discard(sourceReference.dragSessionId);
      const repository = await this.refreshRepositorySnapshot(client);
      const browseNode = await this.userNodeToBrowseNode(client, node);
      this.publishChanged({
        contentRevision: repository.contentRevision,
        cause: 'mutation',
        requiresFullRefresh: true,
      });
      return {
        ok: true,
        value: { contentRevision: repository.contentRevision, affectedNodes: [browseNode] },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async importInstrumentFile(
    parentId: string,
    sourcePath: string,
  ): Promise<LibraryResult<LibraryMutationReceipt>> {
    const client = this.getReadyClient();
    if (!client || !this.snapshot.writable) return this.notReady();
    try {
      const parent = await client.getNode(parentId);
      if (parent.libraryType !== 'instrument' || parent.nodeKind === 'item') {
        throw new Error('The destination must be a folder in the Instrument Library.');
      }
      const item = parseStandaloneInstrumentXml(
        await fs.promises.readFile(sourcePath, 'utf8'),
        sourcePath,
      );
      const node = await client.createItem({
        libraryType: 'instrument',
        parentId,
        displayName: item.displayName,
        payload: {
          embeddedName: item.payload.embeddedName,
          objectType: item.payload.objectType,
          supportStatus: item.payload.supportStatus,
          supportReasonCode: item.payload.supportReasonCode,
          supportMessage: item.payload.supportMessage,
          payloadXml: item.payload.rawXml,
          rawHash: item.payload.rawHash,
          canonicalContentHash: item.payload.canonicalContentHash,
          serializerRevision: '1',
          preview: item.payload.preview,
          dependencies: item.payload.dependencies,
          metadataRevision: 1,
        },
      });
      const repository = await this.refreshRepositorySnapshot(client);
      const browseNode = await this.userNodeToBrowseNode(client, node);
      this.publishChanged({
        contentRevision: repository.contentRevision,
        cause: 'import',
        requiresFullRefresh: true,
      });
      return {
        ok: true,
        value: {
          contentRevision: repository.contentRevision,
          affectedNodes: [browseNode],
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async importStandaloneResource(
    kind: LibraryType,
    xml: string,
    remoteId: number,
    remoteName: string,
  ): Promise<LibraryResult<LibraryMutationReceipt>> {
    const client = this.getReadyClient();
    if (!client || !this.snapshot.writable) return this.notReady();

    try {
      if (kind !== 'instrument' && kind !== 'effect' && kind !== 'soundObject') {
        return {
          ok: false,
          error: createLibraryServiceError(
            'validation-failed',
            `Unsupported library resource kind: ${kind}`,
            false,
          ),
        };
      }

      const source = {
        kind,
        label: `${kind}/${remoteId}/${remoteName}`,
      };

      const report = readResourceXml(kind, xml, source);
      if (!report.ok) {
        return {
          ok: false,
          error: createLibraryServiceError(
            'validation-failed',
            report.diagnostics
              .map((d) => `${d.source.label}: ${d.path}: ${d.message} ${d.recovery}`)
              .join('\n'),
            false,
            { diagnostics: report.diagnostics },
          ),
        };
      }

      const parsed = parseRawXmlDocument(xml);
      const classified = classifyLibraryPayload(kind, parsed.root, source);

      if (classified.supportStatus !== 'supported') {
        return {
          ok: false,
          error: createLibraryServiceError(
            'validation-failed',
            classified.supportMessage ?? `Unsupported ${kind} payload.`,
            false,
            { diagnostics: classified.diagnostics },
          ),
        };
      }

      const displayName =
        classified.embeddedName && classified.embeddedName.trim().length > 0
          ? classified.embeddedName.trim()
          : remoteName.trim();

      const payload = {
        embeddedName: classified.embeddedName,
        objectType: classified.objectType,
        supportStatus: classified.supportStatus,
        supportReasonCode: classified.supportReasonCode,
        supportMessage: classified.supportMessage,
        payloadXml: xml,
        rawHash: classified.rawHash,
        canonicalContentHash: classified.canonicalContentHash,
        serializerRevision: '1',
        preview: classified.preview,
        dependencies: classified.dependencies,
        metadataRevision: 1,
      };

      const importResult = await client.importResource({
        libraryType: kind,
        displayName,
        payload,
      });

      let contentRevision: number;
      let browseNode: LibraryBrowseNode;

      try {
        const repoSnapshot = await this.refreshRepositorySnapshot(client);
        contentRevision = repoSnapshot.contentRevision;
        browseNode = await this.userNodeToBrowseNode(client, importResult.item);
      } catch {
        contentRevision = this.snapshot.contentRevision + 1;
        browseNode = {
          key: { scope: 'user', libraryType: kind, nodeId: importResult.item.id },
          nodeId: importResult.item.id,
          parentId: importResult.folder.id,
          libraryType: kind,
          scope: 'user',
          nodeKind: 'item',
          displayName: importResult.item.displayName,
          breadcrumb: [
            'User Library',
            importResult.folder.displayName,
            importResult.item.displayName,
          ],
          hasChildren: false,
          revision: importResult.item.revision,
          supportStatus: classified.supportStatus,
          objectType: classified.objectType,
        };
      }

      this.publishChanged({
        contentRevision,
        cause: 'import',
        requiresFullRefresh: true,
      });

      return {
        ok: true,
        value: {
          contentRevision,
          affectedNodes: [browseNode],
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async capturePublishSource(
    request: CapturePublishSourceRequest,
  ): Promise<LibraryResult<LibraryPublishSourceSnapshot>> {
    const client = this.client;
    if (!client || this.snapshot.phase !== 'ready') return this.notReady();

    if (request.key.scope !== 'user') {
      return {
        ok: false,
        error: createLibraryServiceError(
          'invalid-request',
          'Only user library items can be published to BlueShare',
          false,
        ),
      };
    }

    const { libraryType, nodeId } = request.key;
    if (libraryType !== 'instrument' && libraryType !== 'soundObject' && libraryType !== 'effect') {
      return {
        ok: false,
        error: createLibraryServiceError(
          'invalid-request',
          `Library type ${libraryType} cannot be published to BlueShare`,
          false,
        ),
      };
    }

    if (!Number.isInteger(request.expectedRevision) || request.expectedRevision < 1) {
      return {
        ok: false,
        error: createLibraryServiceError('invalid-request', 'Invalid expected revision', false),
      };
    }

    let source: RepositoryPublishSource;
    try {
      source = await client.capturePublishSource(nodeId, request.expectedRevision);
    } catch (error) {
      return this.failureResult(error);
    }

    if (source.node.libraryType !== libraryType) {
      return {
        ok: false,
        error: createLibraryServiceError(
          'invalid-request',
          `Library item kind mismatch: expected ${libraryType}, got ${source.node.libraryType}`,
          false,
        ),
      };
    }

    if (source.payload.supportStatus !== 'supported') {
      return {
        ok: false,
        error: createLibraryServiceError(
          'invalid-request',
          `Cannot publish unsupported library item: ${source.payload.supportMessage ?? 'unsupported'}`,
          false,
        ),
      };
    }

    const xml = source.payload.payloadXml;
    const xmlByteLength = new TextEncoder().encode(xml).length;
    if (xmlByteLength > 2 * 1024 * 1024) {
      return {
        ok: false,
        error: createLibraryServiceError(
          'invalid-request',
          'Resource XML exceeds maximum size of 2 MiB',
          false,
        ),
      };
    }

    // Validate using shared semantic loader
    let loadedResult;
    try {
      loadedResult = readResourceXml(libraryType, xml, {
        kind: libraryType,
        label: source.node.displayName,
      });
    } catch (err) {
      return {
        ok: false,
        error: createLibraryServiceError(
          'invalid-request',
          err instanceof Error ? err.message : 'Invalid resource XML',
          false,
        ),
      };
    }

    if (!loadedResult.ok) {
      const firstErr = loadedResult.diagnostics.find((d) => d.severity === 'error');
      return {
        ok: false,
        error: createLibraryServiceError(
          'invalid-request',
          firstErr?.message ?? 'Invalid resource XML',
          false,
          { diagnostics: loadedResult.diagnostics },
        ),
      };
    }

    const loadedResource = loadedResult.value;

    let description = '';
    if (
      loadedResource &&
      'getComment' in loadedResource &&
      typeof (loadedResource as any).getComment === 'function'
    ) {
      description = (loadedResource as any).getComment() ?? '';
    } else if (
      loadedResource &&
      'getComments' in loadedResource &&
      typeof (loadedResource as any).getComments === 'function'
    ) {
      description = (loadedResource as any).getComments() ?? '';
    } else if (
      loadedResource &&
      'getCommentText' in loadedResource &&
      typeof (loadedResource as any).getCommentText === 'function'
    ) {
      description = (loadedResource as any).getCommentText() ?? '';
    }

    let blueType: string | null = null;
    if (libraryType === 'effect') {
      blueType = null;
    } else {
      const parsed = parseRawXmlDocument(xml);
      const rootType = parsed.root.attributes['type'] ?? source.payload.objectType;
      if (!rootType || rootType.trim().length === 0) {
        return {
          ok: false,
          error: createLibraryServiceError(
            'invalid-request',
            `Missing required type attribute for ${libraryType}`,
            false,
          ),
        };
      }
      blueType = rootType.trim();
    }

    return {
      ok: true,
      value: {
        key: request.key,
        revision: source.node.revision,
        displayName: source.node.displayName,
        blueType,
        description,
        xml,
      },
    };
  }

  async exportInstrumentFile(
    key: LibraryItemKey,
    targetPath: string,
  ): Promise<LibraryResult<true>> {
    const client = this.getReadyClient();
    if (!client || !this.snapshot.writable) return this.notReady();
    try {
      if (key.scope !== 'user' || key.libraryType !== 'instrument') {
        throw new Error('Only user Instrument Library items can be exported as .binstr files.');
      }
      const node = await client.getNode(key.nodeId);
      if (node.libraryType !== 'instrument' || node.nodeKind !== 'item') {
        throw new Error('Only an Instrument Library item can be exported as a .binstr file.');
      }
      const payload = await client.getItemPayload(node.id);
      await fs.promises.writeFile(targetPath, payload.payloadXml, 'utf8');
      return { ok: true, value: true };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async previewManualImport(
    paths: readonly string[],
  ): Promise<LibraryResult<ManualLibraryImportPreview>> {
    if (!this.importExport) return this.notReady();
    try {
      return { ok: true, value: await this.importExport.previewManualImport(paths) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async executeManualImport(
    previewToken: string,
    folderSelections: Readonly<Record<string, string>> = {},
  ): Promise<LibraryResult<ManualLibraryImportResult>> {
    if (!this.importExport) return this.notReady();
    try {
      const value = await this.importExport.executeManualImport(previewToken, folderSelections);
      if (this.client) {
        const snapshot = await this.refreshRepositorySnapshot(this.client);
        this.publishChanged({
          contentRevision: snapshot.contentRevision,
          cause: 'import',
          requiresFullRefresh: true,
        });
      }
      return { ok: true, value };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async exportCurrentLibrary(
    libraryType: LibraryType,
    targetPath: string,
    approve?: Parameters<UnifiedLibraryImportExportService['exportCurrent']>[2],
  ): Promise<LibraryResult<boolean>> {
    if (!this.importExport) return this.notReady();
    try {
      return {
        ok: true,
        value: await this.importExport.exportCurrent(libraryType, targetPath, approve),
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async exportAllLibraries(
    destinationDirectory: string,
    approve?: Parameters<UnifiedLibraryImportExportService['exportAll']>[1],
  ): Promise<LibraryResult<boolean>> {
    if (!this.importExport) return this.notReady();
    try {
      return { ok: true, value: await this.importExport.exportAll(destinationDirectory, approve) };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  retryRecovery(): Promise<LibraryResult<LibraryServiceSnapshot>> {
    return this.runRecovery(async () => {
      await this.closeRepositoryForRecovery();
      return this.openRepository(false);
    });
  }

  restoreRecoveryBackup(backupPath: string): Promise<LibraryResult<LibraryServiceSnapshot>> {
    return this.runRecovery(async () => {
      const stagingDirectory = fs.mkdtempSync(this.databasePath + '.restore-');
      try {
        const stagedPath = path.join(stagingDirectory, 'library.sqlite');
        // SQLite's backup API includes committed pages still in the selected backup's WAL.
        await createVerifiedRepositoryBackup(backupPath, stagedPath);
        return await this.replaceRecoveryDatabase(stagedPath);
      } finally {
        fs.rmSync(stagingDirectory, { recursive: true, force: true });
      }
    });
  }

  createFreshRecoveryDatabase(): Promise<LibraryResult<LibraryServiceSnapshot>> {
    return this.runRecovery(() => this.replaceRecoveryDatabase());
  }

  private async replaceRecoveryDatabase(stagedPath?: string): Promise<LibraryServiceSnapshot> {
    await this.closeRepositoryForRecovery();
    const preserved = preserveDatabaseFiles(this.databasePath);
    try {
      if (stagedPath) fs.renameSync(stagedPath, this.databasePath);
      const snapshot = await this.openRepository(!stagedPath);
      if (snapshot.phase !== 'ready')
        throw new Error(snapshot.failure?.message ?? 'Recovered library failed to open');
      return snapshot;
    } catch (error) {
      restoreDatabaseFiles(this.databasePath, preserved);
      throw error;
    }
  }

  async previewLibraryInsertion(
    request: LibraryInsertionRequest,
  ): Promise<LibraryResult<LibraryInsertionPreview>> {
    const target = this.context.target;
    if (!target || target.libraryType !== request.key.libraryType) {
      return {
        ok: false,
        error: createLibraryServiceError(
          'stale-target',
          'Choose a current project destination first.',
          false,
        ),
      };
    }
    const preview = await this.getLibraryItemPreview(request.key);
    if (!preview.ok) return preview;
    let payloadXml: string | undefined;
    if (request.key.scope === 'user') {
      const client = this.getReadyClient();
      if (!client) return this.notReady();
      payloadXml = (await client.getItemPayload(request.key.nodeId)).payloadXml;
    }
    const allowedModes =
      request.key.scope === 'projectShared' && request.key.libraryType === 'soundObject'
        ? (['independent', 'sharedInstance'] as const)
        : (['independent'] as const);
    const requestedMode = request.mode ?? 'independent';
    const blockingReasons: string[] = [];
    if (!allowedModes.includes(requestedMode as never)) {
      blockingReasons.push('The requested copy mode is not available for this item.');
    }
    if (preview.value.supportStatus === 'unsupported') {
      blockingReasons.push(
        preview.value.supportMessage ?? 'This payload cannot be inserted safely.',
      );
    }
    if (preview.value.dependencies.unresolvedExternal.length > 0) {
      blockingReasons.push('Resolve external dependencies before insertion.');
    }
    if (!target.valid) blockingReasons.push(target.invalidReason ?? 'The destination is stale.');
    const previewToken = randomUUID();
    this.insertionPreviews.set(previewToken, {
      input: { ...request, mode: requestedMode },
      payloadXml,
      targetRevision: target.targetRevision,
      expiresAt: Date.now() + 5 * 60_000,
    });
    return {
      ok: true,
      value: {
        previewToken,
        item: preview.value,
        target,
        requestedMode,
        allowedModes,
        canApply: blockingReasons.length === 0,
        blockingReasons,
      },
    };
  }

  async beginLibraryDrag(
    request: BeginLibraryDragRequest,
  ): Promise<LibraryResult<LibraryDragDescriptor>> {
    const descriptor = this.dragSessions.begin(
      request.key,
      request.revision,
      request.dragSessionId,
    );
    try {
      const currentRevision = await this.getCurrentSourceRevision(request.key);
      if (String(currentRevision) !== String(request.revision)) {
        this.dragSessions.discard(request.dragSessionId);
        return {
          ok: false,
          error: createLibraryServiceError(
            'source-changed',
            'The library item changed before dragging began.',
            true,
          ),
        };
      }
      return { ok: true, value: descriptor };
    } catch (error) {
      this.dragSessions.discard(request.dragSessionId);
      return this.failureResult(error);
    }
  }

  cancelLibraryDrag(dragSessionId: string): void {
    this.dragSessions.cancel(dragSessionId);
  }

  async previewLibraryTransfer(
    request: LibraryTransferPreviewRequest,
  ): Promise<LibraryResult<LibraryTransferPreview>> {
    try {
      const source = await this.resolveTransferSource(request.source, false);
      if (source.key.libraryType !== this.targetLibraryType(request.target)) {
        return {
          ok: false,
          error: createLibraryServiceError(
            'unsupported',
            'This item type cannot be placed at that destination.',
            false,
          ),
        };
      }
      const targetError = this.projectAdapter.validateTransferTarget(
        request.target,
        source.key.libraryType,
      );
      if (source.nodeKind === 'folder') {
        return {
          ok: false,
          error: createLibraryServiceError(
            'unsupported',
            'Folders can only be pasted into User Libraries.',
            false,
          ),
        };
      }
      const preview = source.preview
        ? { ok: true as const, value: source.preview }
        : await this.getLibraryItemPreview(source.key);
      if (!preview.ok) return preview;
      const fromProjectDefinition =
        source.key.scope === 'projectShared' && source.key.libraryType === 'soundObject';
      const forClips = request.target.kind === 'clipsBin';
      const requestedMode =
        request.mode ?? (forClips && fromProjectDefinition ? 'sharedInstance' : 'independent');
      const allowedModes: LibraryTransferPreview['allowedModes'] = fromProjectDefinition
        ? ['independent', 'sharedInstance']
        : ['independent'];
      const blockingReasons: string[] = [];
      if (targetError) blockingReasons.push(targetError);
      if (!allowedModes.includes(requestedMode))
        blockingReasons.push(
          forClips
            ? 'A linked clip requires a current Project SoundObjects definition.'
            : 'The requested copy mode is not available for this item.',
        );
      if (forClips && source.preview?.scope === 'projectShared')
        blockingReasons.push(
          'The cut definition is no longer in Project SoundObjects. Copy a current definition to place it in Clips.',
        );
      if (preview.value.supportStatus === 'unsupported')
        blockingReasons.push(
          preview.value.supportMessage ?? 'This payload cannot be transferred safely.',
        );
      if (preview.value.dependencies.unresolvedExternal.length > 0)
        blockingReasons.push('Resolve external dependencies before transfer.');
      if (
        request.target.kind === 'scoreBsbSound' &&
        preview.value.objectType.split('.').pop() !== 'BlueSynthBuilder'
      ) {
        blockingReasons.push('Paste BSB As Machine requires a BlueSynthBuilder instrument.');
      }
      const readyClient =
        source.key.scope === 'user' && !source.payloadXml ? this.getReadyClient() : null;
      if (source.key.scope === 'user' && !source.payloadXml && !readyClient) return this.notReady();
      const payloadXml =
        source.payloadXml ??
        (source.key.scope === 'user'
          ? (await readyClient!.getItemPayload(source.key.nodeId)).payloadXml
          : undefined);
      if (forClips && blockingReasons.length === 0) {
        try {
          this.projectAdapter.validateClipsBinSource({
            key: source.key,
            payloadXml,
            target: this.toInsertionTarget(request.target, source.key.libraryType),
            mode: requestedMode,
          });
        } catch (error) {
          blockingReasons.push(
            error instanceof Error ? error.message : 'This SoundObject cannot be placed in Clips.',
          );
        }
      }
      const previewToken = randomUUID();
      if (blockingReasons.length === 0) {
        const now = Date.now();
        for (const [token, preview] of this.transferPreviews) {
          if (preview.expiresAt <= now) this.transferPreviews.delete(token);
        }
        this.transferPreviews.set(previewToken, {
          source: request.source,
          key: source.key,
          sourceRevision: source.revision,
          payloadXml,
          target: request.target,
          mode: requestedMode,
          expiresAt: now + 5 * 60_000,
        });
      }
      return {
        ok: true,
        value: {
          previewToken,
          item: preview.value,
          target: request.target,
          requestedMode,
          allowedModes,
          canApply: blockingReasons.length === 0,
          blockingReasons,
        },
      };
    } catch (error) {
      return this.failureResult(error);
    }
  }

  async applyLibraryTransfer(previewToken: string): Promise<LibraryResult<ProjectMutationReceipt>> {
    const pending = this.transferPreviews.get(previewToken);
    this.transferPreviews.delete(previewToken);
    if (!pending || pending.expiresAt <= Date.now()) {
      return {
        ok: false,
        error: createLibraryServiceError('preview-expired', 'Transfer preview expired.', true),
      };
    }
    try {
      if (pending.target.kind === 'clipsBin') await this.options.settleProjectEdits?.();
      const current = await this.resolveTransferSource(
        pending.source,
        pending.source.kind === 'drag',
      );
      if (
        String(current.revision) !== String(pending.sourceRevision) ||
        JSON.stringify(current.key) !== JSON.stringify(pending.key)
      )
        throw new Error('Library source changed before transfer');
      const targetError = this.projectAdapter.validateTransferTarget(
        pending.target,
        pending.key.libraryType,
      );
      if (targetError) throw new Error(targetError);
      const target = this.toInsertionTarget(pending.target, pending.key.libraryType);
      const receipt = await this.projectAdapter.applyInsertion({
        key: pending.key,
        payloadXml: pending.payloadXml,
        target,
        mode: pending.mode,
        fromClipboard: pending.source.kind === 'clipboard',
      });
      this.publishProjectChanged();
      return { ok: true, value: receipt };
    } catch (error) {
      const message = error instanceof Error ? error.message : 'Transfer failed.';
      const code =
        error instanceof XmlLoadError
          ? 'validation-failed'
          : /session|destination project/i.test(message)
            ? 'stale-project-session'
            : /target|destination|layer|revision/i.test(message)
              ? 'stale-target'
              : /source|changed/i.test(message)
                ? 'source-changed'
                : /dependenc|unresolved tuning scale/i.test(message)
                  ? 'dependency-conflict'
                  : 'validation-failed';
      return {
        ok: false,
        error: createLibraryServiceError(
          code,
          message,
          false,
          error instanceof XmlLoadError ? { diagnostics: error.diagnostics } : {},
        ),
      };
    }
  }

  async applyLibraryInsertion(
    request: ConfirmedLibraryInsertionRequest,
  ): Promise<LibraryResult<ProjectMutationReceipt>> {
    const pending = this.insertionPreviews.get(request.previewToken);
    this.insertionPreviews.delete(request.previewToken);
    const target = this.context.target;
    if (!pending || pending.expiresAt < Date.now()) {
      return {
        ok: false,
        error: createLibraryServiceError('preview-expired', 'Insertion preview expired.', true),
      };
    }
    if (!target || target.targetRevision !== pending.targetRevision) {
      return {
        ok: false,
        error: createLibraryServiceError(
          'stale-target',
          'The insertion destination changed.',
          false,
        ),
      };
    }
    try {
      const receipt = await this.projectAdapter.applyInsertion({
        key: pending.input.key,
        payloadXml: pending.payloadXml,
        target,
        mode: pending.input.mode ?? 'independent',
      });
      this.publishProjectChanged();
      return { ok: true, value: receipt };
    } catch (error) {
      const message = error instanceof Error ? error.message : 'Insertion failed.';
      const code =
        error instanceof XmlLoadError
          ? 'validation-failed'
          : /session/i.test(message)
            ? 'stale-project-session'
            : /target|destination|layer/i.test(message)
              ? 'stale-target'
              : /dependency/i.test(message)
                ? 'dependency-conflict'
                : 'validation-failed';
      return {
        ok: false,
        error: createLibraryServiceError(
          code,
          message,
          false,
          error instanceof XmlLoadError ? { diagnostics: error.diagnostics } : {},
        ),
      };
    }
  }

  acquireOperation(kind: LibraryServiceOperationSnapshot['kind'], phase: string): () => void {
    if (this.activeOperation) {
      throw new Error(
        `Unified Library operation already in progress: ${this.activeOperation.kind}`,
      );
    }
    this.activeOperation = { kind, phase, startedAt: new Date().toISOString() };
    this.emitSnapshot();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.activeOperation = null;
      this.emitSnapshot();
    };
  }

  private async getCurrentSourceRevision(key: LibraryItemKey): Promise<number | string> {
    if (key.scope === 'user') {
      const client = this.getReadyClient();
      if (!client) throw new Error('Library service is not ready');
      return (await client.getNode(key.nodeId)).revision;
    }
    if (this.projectAdapter.getProjectSessionId() !== key.projectSessionId)
      throw new Error('Stale project session');
    const entry = this.projectAdapter
      .list(key.libraryType)
      .find((candidate) => JSON.stringify(candidate.key) === JSON.stringify(key));
    if (!entry) throw new Error('Library source not found');
    return entry.revision;
  }

  private async resolveTransferSource(
    reference: LibraryTransferSourceReference,
    consume: boolean,
  ): Promise<{
    key: LibraryItemKey;
    revision: number | string;
    payloadXml?: string;
    preview?: LibraryItemPreview;
    nodeKind?: 'folder' | 'item';
  }> {
    if (reference.kind === 'clipboard') {
      const source = reference.source;
      if (source.kind === 'buffer') {
        const entry = this.getClipboardEntry(source.clipboardId);
        if (entry.subtree.libraryType !== source.libraryType)
          throw new Error('Clipboard type changed');
        return {
          key: {
            scope: 'user',
            libraryType: source.libraryType,
            nodeId: `clipboard:${source.clipboardId}`,
          },
          revision: source.clipboardId,
          ...(entry.subtree.payload ? { payloadXml: entry.subtree.payload.payloadXml } : {}),
          ...(entry.preview ? { preview: entry.preview } : {}),
          nodeKind: entry.subtree.nodeKind,
        };
      }
      const key: LibraryItemKey =
        source.kind === 'library'
          ? source.key
          : { scope: 'user', libraryType: source.libraryType, nodeId: source.nodeId };
      const revision = await this.getCurrentSourceRevision(key);
      if (String(revision) !== String(source.revision))
        throw new Error('Library source changed before transfer');
      return { key, revision };
    }
    const session = consume
      ? this.dragSessions.peek(reference.dragSessionId)
      : this.dragSessions.claim(reference.dragSessionId);
    if (!session) throw new Error('Drag session expired');
    const currentRevision = await this.getCurrentSourceRevision(session.key);
    return consume
      ? this.dragSessions.consume(reference.dragSessionId, currentRevision)
      : this.dragSessions.resolve(reference.dragSessionId, currentRevision);
  }

  private getClipboardEntry(clipboardId: string) {
    const entry = this.clipboardEntries.get(clipboardId);
    if (!entry || entry.expiresAt < Date.now()) {
      this.clipboardEntries.delete(clipboardId);
      throw new Error('Clipboard contents are no longer available');
    }
    return entry;
  }

  private targetLibraryType(target: LibraryExactTransferTarget): LibraryType {
    if (target.kind === 'orchestra' || target.kind === 'trackInstrument') return 'instrument';
    if (target.kind === 'scoreBsbSound') return 'instrument';
    if (target.kind === 'projectUdo') return 'udo';
    if (target.kind === 'effectChain') return 'effect';
    return 'soundObject';
  }

  private toInsertionTarget(
    target: LibraryExactTransferTarget,
    libraryType: LibraryType,
  ): InsertionTargetSnapshot {
    const base = {
      libraryType,
      projectSessionId: target.projectSessionId,
      valid: true,
      targetRevision: String(target.projectRevision),
    } as const;
    if (target.kind === 'effectChain')
      return {
        ...base,
        label: `${target.chain === 'pre' ? 'Pre' : 'Post'} Effects`,
        channelId: target.channelId,
        chain: target.chain,
        insertIndex: target.insertIndex,
      };
    if (target.kind === 'trackInstrument') {
      return {
        ...base,
        label: 'Track Instrument',
        destinationKind: 'trackInstrument' as const,
        track: target.track,
      };
    }
    if (target.kind === 'blueLive') {
      return {
        ...base,
        label: 'Blue Live',
        destinationKind: 'blueLive' as const,
        liveCell: target.liveCell,
      };
    }
    if (target.kind === 'clipsBin') {
      return {
        ...base,
        label: 'Clips',
        destinationKind: 'clipsBin',
        clipsBin: { sceneId: target.sceneId, track: target.track, expected: target.expected },
      };
    }
    if (target.kind === 'score')
      return {
        ...base,
        label: 'Score',
        destinationKind: 'score' as const,
        location: target.location,
      };
    if (target.kind === 'scoreBsbSound')
      return {
        ...base,
        label: 'Score',
        destinationKind: 'scoreBsbSound' as const,
        location: target.location,
      };
    if (target.kind === 'projectSoundObjectLibrary') {
      return {
        ...base,
        label: 'Project SoundObjects',
        destinationKind: 'projectSoundObjectLibrary' as const,
      };
    }
    return {
      ...base,
      label:
        target.kind === 'orchestra'
          ? 'Orchestra'
          : target.track
            ? 'Track UDOs'
            : target.instrumentAssignmentId
              ? 'Instrument UDOs'
              : 'Project UDOs',
      insertIndex: target.insertIndex,
      ...(target.kind === 'projectUdo' && target.instrumentAssignmentId
        ? { instrumentAssignmentId: target.instrumentAssignmentId }
        : {}),
      ...(target.kind === 'projectUdo' && target.track ? { track: target.track } : {}),
    };
  }

  publishChanged(event: LibraryChangedEvent): void {
    if (event.contentRevision >= this.snapshot.contentRevision) {
      this.snapshot = { ...this.snapshot, contentRevision: event.contentRevision };
    }
    this.events.emit('changed', event);
    this.emitSnapshot();
  }

  publishProjectChanged(): void {
    for (const session of this.editorSessions?.reconcileProjectItems() ?? []) {
      this.events.emit('editor', session);
    }
    const projectSessionId = this.projectAdapter.getProjectSessionId();
    const clipboard = this.snapshot.clipboard;
    this.snapshot = {
      ...this.snapshot,
      projectSessionId,
      clipboard:
        clipboard && 'kind' in clipboard && clipboard.projectSessionId !== projectSessionId
          ? null
          : clipboard,
    };
    this.publishChanged({
      contentRevision: this.snapshot.contentRevision,
      cause: 'projectChanged',
      requiresFullRefresh: true,
    });
  }

  async stop(): Promise<void> {
    // The active recovery owns its staging files and may still open a replacement client.
    this.acceptingRecovery = false;
    if (this.recoveryPromise) await this.recoveryPromise;
    const client = this.client;
    this.client = null;
    this.editorSessions = null;
    this.importExport?.dispose();
    this.importExport = null;
    if (client) await client.close();
    this.activeOperation = null;
    this.insertionPreviews.clear();
    this.transferPreviews.clear();
    this.clipboardEntries.clear();
    this.mutationPreviews.clear();
    this.updateSnapshot({
      phase: 'stopped',
      writable: false,
      clipboard: null,
      bsbClipboard: null,
    });
    this.events.removeAllListeners();
  }

  private runRecovery(
    operation: () => Promise<LibraryServiceSnapshot>,
  ): Promise<LibraryResult<LibraryServiceSnapshot>> {
    if (!this.acceptingRecovery) return Promise.resolve(this.notReady());
    if (this.recoveryPromise) return this.recoveryPromise;
    this.recoveryPromise = Promise.resolve()
      .then(operation)
      .then((value) => ({ ok: true as const, value }))
      .catch((error) => {
        this.updateSnapshot({
          phase: 'readOnlyFailure',
          writable: false,
          failure: classifyRepositoryFailure(error),
        });
        return {
          ok: false as const,
          error: createLibraryServiceError(
            'recovery-required',
            error instanceof Error ? error.message : 'Recovery failed.',
            true,
          ),
        };
      })
      .finally(() => {
        this.recoveryPromise = null;
      });
    this.updateSnapshot({ phase: 'recovering', writable: false });
    return this.recoveryPromise;
  }

  private async closeRepositoryForRecovery(): Promise<void> {
    const client = this.client;
    this.client = null;
    this.editorSessions = null;
    this.importExport?.dispose();
    this.importExport = null;
    await client?.close();
  }

  private updateSnapshot(update: Partial<LibraryServiceSnapshot>): void {
    this.snapshot = {
      ...this.snapshot,
      ...update,
      userItemCounts: update.userItemCounts
        ? { ...update.userItemCounts }
        : this.snapshot.userItemCounts,
    };
    this.emitSnapshot();
  }

  private getReadyClient(): UnifiedLibraryRepositoryClient | null {
    return this.snapshot.phase === 'ready' ? this.client : null;
  }

  private boundedLimit(limit: number | undefined): number {
    return Math.max(1, Math.min(limit ?? 100, 500));
  }

  private resolveCursor(
    cursorValue: string | undefined,
    kind: 'browse' | 'search',
    signature: string,
    contentRevision: number,
  ): LibraryResult<number> {
    if (!cursorValue) return { ok: true, value: 0 };
    const cursor = parseLibraryCursor(cursorValue);
    if (
      !cursor ||
      cursor.kind !== kind ||
      cursor.signature !== signature ||
      cursor.contentRevision !== contentRevision
    )
      return this.staleCursor(
        'The library changed or this page token no longer matches the request.',
      );
    return { ok: true, value: cursor.offset };
  }

  private staleCursor<T>(message: string): LibraryResult<T> {
    return { ok: false, error: createLibraryServiceError('stale-cursor', message, true) };
  }

  private notReady<T>(): LibraryResult<T> {
    return {
      ok: false,
      error: createLibraryServiceError('service-not-ready', 'Libraries are not ready.', true),
    };
  }

  private failureResult<T>(error: unknown): LibraryResult<T> {
    if (
      error instanceof XmlLoadError ||
      (error instanceof Error && (error.name === 'XmlLoadError' || 'diagnostics' in error))
    ) {
      const diagnostics = (error as unknown as { diagnostics?: unknown }).diagnostics;
      return {
        ok: false,
        error: createLibraryServiceError('validation-failed', error.message, false, {
          diagnostics: Array.isArray(diagnostics) ? diagnostics : undefined,
        }),
      };
    }
    const message = error instanceof Error ? error.message : 'Library storage failed.';
    const notFound = /not found/i.test(message);
    return {
      ok: false,
      error: createLibraryServiceError(
        notFound ? 'not-found' : 'storage-failure',
        message,
        !notFound,
      ),
    };
  }

  private async refreshRepositorySnapshot(client: UnifiedLibraryRepositoryClient) {
    const repository = await client.getSnapshot();
    if (
      repository.contentRevision !== this.snapshot.contentRevision ||
      this.snapshot.projectSessionId !== this.projectAdapter.getProjectSessionId()
    ) {
      this.snapshot = {
        ...this.snapshot,
        contentRevision: repository.contentRevision,
        userItemCounts: repository.itemCounts,
        projectSessionId: this.projectAdapter.getProjectSessionId(),
      };
    }
    return repository;
  }

  private async userNodeToBrowseNode(
    client: UnifiedLibraryRepositoryClient,
    node: RepositoryNode,
  ): Promise<LibraryBrowseNode> {
    let supportStatus: LibraryBrowseNode['supportStatus'];
    let objectType: string | undefined;
    if (node.nodeKind === 'item') {
      const summary = await client.getItemSummary(node.id);
      supportStatus = summary.supportStatus;
      objectType = summary.objectType;
    }
    return {
      key:
        node.nodeKind === 'item'
          ? { scope: 'user', libraryType: node.libraryType, nodeId: node.id }
          : null,
      nodeId: node.id,
      parentId: node.parentId,
      libraryType: node.libraryType,
      scope: 'user',
      nodeKind: node.nodeKind,
      displayName: node.displayName,
      breadcrumb: await client.getBreadcrumb(node.id),
      ...(supportStatus ? { supportStatus } : {}),
      ...(objectType ? { objectType } : {}),
      revision: node.revision,
      hasChildren: node.nodeKind !== 'item' && (await client.hasChildren(node.id)),
    };
  }

  private projectRootNode(
    libraryType: LibraryType,
    scope: 'projectOwned' | 'projectShared',
    sessionId: number,
  ): LibraryBrowseNode {
    const labels: Record<LibraryType, string> = {
      instrument: 'Project Orchestra',
      udo: 'Project UDOs',
      soundObject: 'Project Shared SoundObjects',
      effect: 'Project Mixer Effects',
    };
    return {
      key: null,
      nodeId: `${scope}:${sessionId}:${libraryType}`,
      parentId: null,
      libraryType,
      scope,
      nodeKind: 'root',
      displayName: labels[libraryType],
      breadcrumb: [labels[libraryType]],
      revision: `project:${sessionId}:${this.projectAdapter.getProjectRevision() ?? 0}`,
      hasChildren: this.projectAdapter.list(libraryType).length > 0,
    };
  }

  private projectEntryToBrowseNode(entry: LibrarySearchResult): LibraryBrowseNode {
    const projectSessionId = entry.key.scope === 'user' ? 0 : entry.key.projectSessionId;
    return {
      key: entry.key,
      nodeId: `project:${projectSessionId}:${JSON.stringify(entry.key)}`,
      parentId: `${entry.scope}:${projectSessionId}:${entry.libraryType}`,
      libraryType: entry.libraryType,
      scope: entry.scope,
      nodeKind: 'item',
      displayName: entry.displayName,
      breadcrumb: entry.breadcrumb,
      supportStatus: entry.supportStatus,
      objectType: entry.objectType,
      revision: entry.revision,
      hasChildren: false,
    };
  }

  private emitSnapshot(): void {
    this.events.emit('snapshot', this.getSnapshot());
  }
}
