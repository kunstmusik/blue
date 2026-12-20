import { isAbsolute, resolve } from 'node:path';
import { stdin, stdout } from 'node:process';
import { TextDecoder } from 'node:util';
import {
  classifyLibraryPayload,
  stableTextHash,
} from '../../packages/blue-data/src/libraries/library-payload-adapters';
import { parseRawXmlDocument } from '../../packages/blue-data/src/libraries/raw-xml-document';
import { UnconfirmedLibraryExchangeError } from '../../packages/blue-app/src/main/unified-library/import-export-service';
import { LibraryMigrationStateStore } from '../../packages/blue-app/src/main/unified-library/migration-state-store';
import type { LibraryType } from '../../packages/blue-app/src/shared/unified-library';
import type { RepositoryItemPayloadInput } from '../../packages/blue-app/src/main/unified-library/repository';
import { UnifiedLibraryRepositoryClient } from '../../packages/blue-app/src/main/unified-library/repository-client';
import { openUnifiedLibraryRepository } from '../../packages/blue-app/src/main/unified-library/startup';
import { absolutePath, Exchange } from './exchange';
import { recoverLibrary } from './recovery';
import { Share } from './share';

const version = 1;
const maxLineBytes = 16 * 1024 * 1024;
const maxNameBytes = 64 * 1024;
const decoder = new TextDecoder('utf-8', { fatal: true });
const mutations = new Set([
  'createFolder',
  'createItem',
  'renameNode',
  'updateItem',
  'moveNode',
  'reorderNode',
  'duplicateNode',
  'deleteNode',
  'applyImport',
  'applyExport',
  'recoverFresh',
  'recoverBackup',
]);

function readPaths(args: readonly string[]) {
  const options = new Map<string, string>();
  for (let index = 0; index < args.length; index += 2) {
    const flag = args[index]!;
    const value = args[index + 1];
    if (
      !['--database', '--legacy', '--state'].includes(flag) ||
      options.has(flag) ||
      !value ||
      !isAbsolute(value)
    ) {
      throw new Error('Expected --database ABS --legacy ABS --state ABS.');
    }
    options.set(flag, resolve(value));
  }
  if (options.size !== 3) throw new Error('Expected --database ABS --legacy ABS --state ABS.');
  const databasePath = options.get('--database')!;
  const legacyConfigurationDirectory = options.get('--legacy')!;
  const migrationStatePath = options.get('--state')!;
  const databases = [
    databasePath,
    `${databasePath}.lease.sqlite`,
    `${databasePath}.startup.sqlite`,
  ];
  const paths = [
    legacyConfigurationDirectory,
    migrationStatePath,
    `${migrationStatePath}.tmp`,
    ...databases.flatMap((path) => [path, `${path}-journal`, `${path}-wal`, `${path}-shm`]),
  ];
  const comparablePaths =
    process.platform === 'win32' ? paths.map((path) => path.toLowerCase()) : paths;
  if (new Set(comparablePaths).size !== paths.length) {
    throw new Error('Library profile paths must not overlap their companion files.');
  }
  return { databasePath, legacyConfigurationDirectory, migrationStatePath };
}

async function* readRequests() {
  let fragments: Buffer[] = [];
  let length = 0;
  for await (const chunk of stdin as AsyncIterable<Buffer>) {
    let start = 0;
    while (start < chunk.length) {
      const newline = chunk.indexOf(10, start);
      const end = newline === -1 ? chunk.length : newline;
      length += end - start;
      if (length > maxLineBytes) throw new Error('Request exceeds the 16 MiB limit.');
      fragments.push(chunk.subarray(start, end));
      if (newline === -1) break;
      const line = decoder.decode(Buffer.concat(fragments, length));
      length = 0;
      fragments = [];
      start = newline + 1;
      yield JSON.parse(line) as unknown;
    }
  }
  if (length > 0) throw new Error('Incomplete library request.');
}

function record(value: unknown): Record<string, unknown> {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    throw new Error('Expected an object.');
  }
  return value as Record<string, unknown>;
}

function fields(value: Record<string, unknown>, allowed: readonly string[]) {
  if (Object.keys(value).some((field) => !allowed.includes(field))) {
    throw new Error('Unexpected request field.');
  }
}

function integer(value: unknown, minimum: number): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < minimum) {
    throw new Error('Expected a valid integer argument.');
  }
  return value;
}

function optionalInteger(value: unknown, minimum: number): number | undefined {
  return value === null || value === undefined ? undefined : integer(value, minimum);
}

function string(value: unknown): string {
  if (typeof value !== 'string' || value.includes('\0')) {
    throw new Error('Expected a valid string argument.');
  }
  return value;
}

function displayName(value: unknown): string {
  const name = string(value);
  // The repository returns both the display name and a normalized search name.
  if (
    Buffer.byteLength(name, 'utf8') > maxNameBytes ||
    Buffer.byteLength(name.trim().normalize('NFKC').toLocaleLowerCase(), 'utf8') > maxNameBytes
  ) {
    throw new Error('The library display name or normalized search name exceeds the 64 KiB limit.');
  }
  return name;
}

// This is the display-name rule of Electron's LibraryTree and New Folder.
function treeName(value: unknown): string {
  const name = displayName(value).normalize('NFKC').trim();
  if (!name) throw new Error('A name is required.');
  if (name.length > 255) throw new Error('Names must be 255 characters or fewer.');
  const invalid = Array.from(name).some((character) => {
    const code = character.charCodeAt(0);
    return code < 32 || code === 127 || character === '/' || character === '\\';
  });
  if (invalid) throw new Error('Names cannot contain slashes or control characters.');
  return name;
}

function libraryType(value: unknown): LibraryType {
  switch (value) {
    case 'instrument':
    case 'udo':
    case 'soundObject':
    case 'effect':
      return value;
    default:
      throw new Error('Expected a valid library type.');
  }
}

function count(args: readonly unknown[], expected: number) {
  if (args.length !== expected) throw new Error('Incorrect argument count.');
}

function createInput(value: unknown, item: boolean) {
  const input = record(value);
  const allowed = [
    'libraryType',
    'parentId',
    'displayName',
    'sortIndex',
    'expectedContentRevision',
  ];
  if (item) allowed.push('payloadXml');
  fields(input, allowed);
  return {
    libraryType: libraryType(input.libraryType),
    parentId: string(input.parentId),
    displayName: item ? displayName(input.displayName) : treeName(input.displayName),
    ...(input.sortIndex === undefined ? {} : { sortIndex: integer(input.sortIndex, 0) }),
    ...(input.expectedContentRevision === undefined
      ? {}
      : { expectedContentRevision: integer(input.expectedContentRevision, 0) }),
  };
}

function checkReplySize(value: unknown, reason: string) {
  const encoded = encodeReply(Number.MAX_SAFE_INTEGER, { ok: true, value });
  if (Buffer.byteLength(encoded, 'utf8') > maxLineBytes) throw new Error(reason);
}

function classifyItem(
  type: LibraryType,
  label: string,
  xml: string,
  preserveSource: boolean,
): RepositoryItemPayloadInput {
  // A saved draft must remain valid when Electron embeds it in a legacy
  // library document. Preserve other source bytes, including comments and space.
  if (preserveSource && (xml.startsWith('\uFEFF') || /^<\?xml[\t\n\r ]/.test(xml))) {
    throw new Error('A library item cannot include an XML declaration or leading byte order mark.');
  }
  const source = { kind: 'library', label } as const;
  const item = classifyLibraryPayload(type, parseRawXmlDocument(xml).root, source);
  if (item.supportStatus !== 'supported') {
    throw new Error(item.supportMessage || 'The library item XML is unsupported.');
  }
  const payloadXml = preserveSource ? xml : item.rawXml;
  return {
    embeddedName: item.embeddedName,
    objectType: item.objectType,
    supportStatus: item.supportStatus,
    supportReasonCode: item.supportReasonCode,
    supportMessage: item.supportMessage,
    payloadXml,
    rawHash: preserveSource ? stableTextHash(payloadXml) : item.rawHash,
    canonicalContentHash: item.canonicalContentHash,
    serializerRevision: '1',
    preview: item.preview,
    dependencies: item.dependencies,
    metadataRevision: 1,
  };
}

function checkPayloadReply(nodeId: string, payload: RepositoryItemPayloadInput) {
  checkReplySize(
    { nodeId, ...payload },
    'The library item payload exceeds the 16 MiB reply limit.',
  );
}

async function updateItem(client: UnifiedLibraryRepositoryClient, args: readonly unknown[]) {
  count(args, 4);
  const nodeId = string(args[0]);
  const revision = integer(args[1], 1);
  const requestedName = displayName(args[2]);
  const xml = string(args[3]);
  const node = await client.getNode(nodeId);
  if (node.nodeKind !== 'item') throw new Error('Only items have editable payloads');
  if (node.revision !== revision) throw new Error('Stale revision');
  const name = requestedName === node.displayName ? requestedName : treeName(requestedName);
  const previous = await client.getItemPayload(nodeId);
  if (previous.supportStatus !== 'supported') {
    throw new Error('Unsupported library items are read-only.');
  }
  const original = classifyItem(node.libraryType, node.displayName, previous.payloadXml, false);
  const classified = classifyItem(node.libraryType, name, xml, true);
  if (classified.objectType.split('.').at(-1) !== original.objectType.split('.').at(-1)) {
    throw new Error('The library item type cannot change when saving.');
  }
  // Dependency records belong to the existing item. Refresh the descriptive
  // classification from the draft without reinterpreting its dependencies.
  const payload = {
    ...classified,
    dependencies: previous.dependencies,
    metadataRevision: previous.metadataRevision,
    serializerRevision: previous.serializerRevision,
  };
  checkPayloadReply(nodeId, payload);
  return client.updateItem(nodeId, revision, name, payload);
}

async function dispatch(
  client: UnifiedLibraryRepositoryClient,
  operation: string,
  args: readonly unknown[],
  migrationWarning: string | undefined,
  exchange: Exchange,
): Promise<unknown> {
  switch (operation) {
    case 'getSnapshot': {
      count(args, 0);
      const snapshot = await client.getSnapshot();
      return migrationWarning ? { ...snapshot, migrationWarning } : snapshot;
    }
    case 'getRoot':
      count(args, 1);
      return client.getRoot(libraryType(args[0]));
    case 'getNode':
      count(args, 1);
      return client.getNode(string(args[0]));
    case 'listChildren':
      count(args, 1);
      return client.listChildren(string(args[0]));
    case 'listChildrenPage':
      count(args, 3);
      return client.listChildrenPage(string(args[0]), integer(args[1], 0), integer(args[2], 1));
    case 'searchItems':
      count(args, 4);
      return client.searchItems(
        string(args[0]),
        args[1] === 'all' ? 'all' : libraryType(args[1]),
        integer(args[2], 0),
        integer(args[3], 1),
      );
    case 'getItemSummary':
      count(args, 1);
      return client.getItemSummary(string(args[0]));
    case 'getItemPayload':
      count(args, 1);
      return client.getItemPayload(string(args[0]));
    case 'createFolder':
      count(args, 1);
      return client.createFolder(createInput(args[0], false));
    case 'createItem': {
      count(args, 1);
      const input = createInput(args[0], true);
      const xml = string(record(args[0]).payloadXml);
      const payload = classifyItem(input.libraryType, input.displayName, xml, false);
      // Check a later getItemPayload reply with a full-size node UUID.
      checkPayloadReply('00000000-0000-0000-0000-000000000000', payload);
      return client.createItem({ ...input, payload });
    }
    case 'renameNode':
      count(args, 3);
      return client.renameNode(string(args[0]), integer(args[1], 1), treeName(args[2]));
    case 'updateItem':
      return updateItem(client, args);
    case 'moveNode':
      count(args, 6);
      return client.moveNode(
        string(args[0]),
        integer(args[1], 1),
        string(args[2]),
        integer(args[3], 0),
        optionalInteger(args[4], 1),
        optionalInteger(args[5], 0),
      );
    case 'reorderNode':
      count(args, 4);
      return client.reorderNode(
        string(args[0]),
        integer(args[1], 1),
        integer(args[2], 0),
        optionalInteger(args[3], 0),
      );
    case 'duplicateNode':
      count(args, 6);
      return client.duplicateNode(
        string(args[0]),
        integer(args[1], 1),
        args[2] === null ? undefined : string(args[2]),
        optionalInteger(args[3], 0),
        optionalInteger(args[4], 1),
        optionalInteger(args[5], 0),
      );
    case 'listDescendantNodeIds':
      count(args, 1);
      return client.listDescendantNodeIds(string(args[0]));
    case 'deleteNode': {
      count(args, 4);
      const nodeId = string(args[0]);
      const revision = integer(args[1], 1);
      if (!Array.isArray(args[2])) throw new Error('Expected the confirmed descendant IDs.');
      const ids = args[2].map(string);
      const content = integer(args[3], 0);
      checkReplySize(ids, 'The library deletion receipt exceeds the 16 MiB reply limit.');
      return client.deleteNode(nodeId, revision, ids, content);
    }
    case 'previewImport':
      count(args, 1);
      if (!Array.isArray(args[0])) throw new Error('Expected a list of library sources.');
      return exchange.previewImport(args[0].map(absolutePath));
    case 'applyImport': {
      count(args, 2);
      const selections = Object.fromEntries(
        Object.entries(record(args[1])).map(([key, value]) => [key, string(value)]),
      );
      return exchange.applyImport(string(args[0]), selections);
    }
    case 'previewExport':
      count(args, 2);
      return exchange.previewExport({
        scope: args[0] === 'all' ? 'all' : libraryType(args[0]),
        path: absolutePath(args[1]),
      });
    case 'applyExport':
      count(args, 1);
      return exchange.applyExport(string(args[0]));
    case 'close':
      count(args, 0);
      await client.close();
      return null;
    default:
      throw new Error('Unknown library operation.');
  }
}

function describeMigrationWarning(statePath: string): string | undefined {
  const state = new LibraryMigrationStateStore(statePath).load();
  let summary: string;
  if (state.attemptStatus === 'interrupted') {
    summary = 'Automatic Java library import was interrupted.';
  } else if (state.lastResultKind === 'partial') {
    summary = 'Automatic Java library import was incomplete.';
  } else if (state.legacyMigrationState === 'failed') {
    summary = 'Automatic Java library import failed.';
  } else {
    return undefined;
  }
  return state.lastError ? summary + ' ' + state.lastError.slice(0, 1000) : summary;
}

function message(error: unknown): string {
  return error instanceof Error ? error.message.slice(0, 1000) : 'Unknown library failure.';
}

type Result = { ok: true; value: unknown } | { ok: false; error: string };

function encodeReply(id: number, result: Result): string {
  return JSON.stringify({ version, id, ...result });
}

async function reply(id: number, result: Result, writeMayHaveCommitted: boolean) {
  let json = encodeReply(id, result);
  if (Buffer.byteLength(json, 'utf8') > maxLineBytes) {
    if (result.ok && writeMayHaveCommitted) {
      throw new Error('A library write completed but its reply exceeds the 16 MiB limit.');
    }
    json = encodeReply(id, { ok: false, error: 'Reply exceeds the 16 MiB limit.' });
  }
  await new Promise<void>((resolve, reject) => {
    stdout.write(json + '\n', (error) => (error ? reject(error) : resolve()));
  });
}

async function start() {
  const args = process.argv.slice(2);
  // A replacement starts in its own mode. Ordinary opening may run migration,
  // so that path must never run before the owner requests recovery.
  const recoveryOnly = args[0] === '--recover';
  const profile = readPaths(recoveryOnly ? args.slice(1) : args);
  const { databasePath, ...options } = profile;
  // Keep the failure until the initial getSnapshot request can receive a correlated reply.
  const startup = recoveryOnly
    ? { client: null, error: null }
    : await openUnifiedLibraryRepository(
        databasePath,
        options,
        UnifiedLibraryRepositoryClient.openInline,
      ).then(
        ({ client }) => ({ client, error: null }),
        (error: unknown) => ({ client: null, error }),
      );
  let client = startup.client;
  let exchange = client ? new Exchange(client, profile) : null;
  let share: Share | undefined;
  try {
    const migrationWarning = client
      ? describeMigrationWarning(options.migrationStatePath)
      : undefined;
    for await (const value of readRequests()) {
      const request = record(value);
      const id = integer(request.id, 0);
      let result: Result;
      let close = false;
      let writeMayHaveCommitted = false;
      try {
        fields(request, ['version', 'id', 'operation', 'args']);
        if (request.version !== version) throw new Error('Unsupported library protocol version.');
        if (!Array.isArray(request.args)) throw new Error('Expected a library argument array.');
        const operation = string(request.operation);
        writeMayHaveCommitted = mutations.has(operation);
        if (operation === 'recoverFresh' || operation === 'recoverBackup') {
          if (!recoveryOnly || client)
            throw new Error('Recovery requires a separate library helper.');
          count(request.args, operation === 'recoverFresh' ? 0 : 1);
          const backup = operation === 'recoverBackup' ? absolutePath(request.args[0]) : undefined;
          const recovered = await recoverLibrary(profile, backup);
          client = recovered.client;
          exchange = new Exchange(client, profile);
          result = { ok: true, value: recovered.repository };
        } else {
          if (!client || !exchange)
            throw startup.error ?? new Error('A recovery request is required.');
          if (operation === 'share') {
            count(request.args, 1);
            const input = record(request.args[0]);
            writeMayHaveCommitted =
              input.type === 'import' || input.type === 'publish' || input.type === 'remove';
            share ??= new Share(client);
            result = { ok: true, value: await share.request(id, input) };
          } else {
            result = {
              ok: true,
              value: await dispatch(client, operation, request.args, migrationWarning, exchange),
            };
          }
          close = operation === 'close';
        }
      } catch (error) {
        if (error instanceof UnconfirmedLibraryExchangeError) throw error;
        result = { ok: false, error: message(error) };
      }
      await reply(id, result, writeMayHaveCommitted);
      if (!client || close) return;
    }
  } finally {
    share?.dispose();
    exchange?.dispose();
    await client?.close();
  }
}

start().catch((error: unknown) => {
  console.error(message(error));
  process.exitCode = 1;
});
