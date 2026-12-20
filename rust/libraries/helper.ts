import { isAbsolute, resolve } from 'node:path';
import { stdin, stdout } from 'node:process';
import { TextDecoder } from 'node:util';
import { classifyLibraryPayload } from '../../packages/blue-data/src/libraries/library-payload-adapters';
import { parseRawXmlDocument } from '../../packages/blue-data/src/libraries/raw-xml-document';
import { LibraryMigrationStateStore } from '../../packages/blue-app/src/main/unified-library/migration-state-store';
import type { LibraryType } from '../../packages/blue-app/src/shared/unified-library';
import { UnifiedLibraryRepositoryClient } from '../../packages/blue-app/src/main/unified-library/repository-client';
import { openUnifiedLibraryRepository } from '../../packages/blue-app/src/main/unified-library/startup';

const version = 1;
const maxLineBytes = 16 * 1024 * 1024;
const maxNameBytes = 64 * 1024;
const decoder = new TextDecoder('utf-8', { fatal: true });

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
  const allowed = ['libraryType', 'parentId', 'displayName', 'sortIndex'];
  if (item) allowed.push('payloadXml');
  fields(input, allowed);
  return {
    libraryType: libraryType(input.libraryType),
    parentId: string(input.parentId),
    displayName: displayName(input.displayName),
    ...(input.sortIndex === undefined ? {} : { sortIndex: integer(input.sortIndex, 0) }),
  };
}

async function dispatch(
  client: UnifiedLibraryRepositoryClient,
  operation: string,
  args: readonly unknown[],
  migrationWarning: string | undefined,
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
      const source = { kind: 'library', label: input.displayName } as const;
      const item = classifyLibraryPayload(input.libraryType, parseRawXmlDocument(xml).root, source);
      if (item.supportStatus !== 'supported') {
        throw new Error(item.supportMessage || 'The library item XML is unsupported.');
      }
      const payload = {
        embeddedName: item.embeddedName,
        objectType: item.objectType,
        supportStatus: item.supportStatus,
        supportReasonCode: item.supportReasonCode,
        supportMessage: item.supportMessage,
        payloadXml: item.rawXml,
        rawHash: item.rawHash,
        canonicalContentHash: item.canonicalContentHash,
        serializerRevision: '1',
        preview: item.preview,
        dependencies: item.dependencies,
        metadataRevision: 1,
      };
      // Check a later getItemPayload reply with a full-size request ID and node UUID.
      const payloadReply = encodeReply(Number.MAX_SAFE_INTEGER, {
        ok: true,
        value: { nodeId: '00000000-0000-0000-0000-000000000000', ...payload },
      });
      if (Buffer.byteLength(payloadReply, 'utf8') > maxLineBytes) {
        throw new Error('The library item payload exceeds the 16 MiB reply limit.');
      }
      return client.createItem({ ...input, payload });
    }
    case 'renameNode':
      count(args, 3);
      return client.renameNode(string(args[0]), integer(args[1], 1), displayName(args[2]));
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
  const { databasePath, ...options } = readPaths(process.argv.slice(2));
  // Keep the failure until the initial getSnapshot request can receive a correlated reply.
  const startup = await openUnifiedLibraryRepository(
    databasePath,
    options,
    UnifiedLibraryRepositoryClient.openInline,
  ).then(
    ({ client }) => ({ client, error: null }),
    (error: unknown) => ({ client: null, error }),
  );
  try {
    const migrationWarning = startup.client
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
        if (!startup.client) throw startup.error;
        writeMayHaveCommitted =
          operation === 'createFolder' || operation === 'createItem' || operation === 'renameNode';
        result = {
          ok: true,
          value: await dispatch(startup.client, operation, request.args, migrationWarning),
        };
        close = operation === 'close';
      } catch (error) {
        result = { ok: false, error: message(error) };
      }
      await reply(id, result, writeMayHaveCommitted);
      if (!startup.client || close) return;
    }
  } finally {
    await startup.client?.close();
  }
}

start().catch((error: unknown) => {
  console.error(message(error));
  process.exitCode = 1;
});
