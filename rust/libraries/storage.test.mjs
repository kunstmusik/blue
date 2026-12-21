import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { link, mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { DatabaseSync } from 'node:sqlite';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { buildLibraryHelper, bundleLibrarySource } from './build.mjs';

const root = fileURLToPath(new URL('../..', import.meta.url));
const electronLibrary = 'packages/blue-app/src/main/unified-library';
const instrumentXml =
  '<instrument type="blue.orchestra.GenericInstrument"><name>Pad 𝄞</name><instrumentText>out 0</instrumentText></instrument>';
const unknownXml =
  '<soundObject type="missing.Placeholder"><name>Archive</name><future>  preserve me  </future></soundObject>';

let directory;
let helperPath;
let electron;

before(async () => {
  directory = await mkdtemp(join(tmpdir(), 'blue-libraries-'));
  const outside = join(directory, 'distribution');
  const owner = join(directory, 'electron');
  await mkdir(owner);
  helperPath = await buildLibraryHelper(outside);
  const fixtures = [
    {
      entry: {
        stdin: {
          contents: `
            export { UnifiedLibraryRepositoryClient } from './${electronLibrary}/repository-client';
            export { openUnifiedLibraryRepository } from './${electronLibrary}/startup';
            export { UnifiedLibraryImportExportService } from './${electronLibrary}/import-export-service';
            export { classifyLibraryPayload, parseRawXmlDocument } from '@blue/data';
          `,
          resolveDir: root,
          sourcefile: 'electron-fixture.ts',
          loader: 'ts',
        },
      },
      destination: join(owner, 'repository.cjs'),
    },
    {
      entry: { entryPoints: [join(root, electronLibrary, 'repository-worker.ts')] },
      destination: join(owner, 'repository-worker.js'),
    },
  ];
  for (const { entry, destination } of fixtures) {
    const { outputFiles } = await bundleLibrarySource(entry, destination);
    await writeFile(destination, outputFiles[0].contents);
  }
  electron = createRequire(import.meta.url)(join(owner, 'repository.cjs'));
});

after(async () => {
  if (directory) await rm(directory, { recursive: true, force: true });
});

async function profile() {
  const home = await mkdtemp(join(directory, 'profile-'));
  const legacyConfigurationDirectory = join(home, '.blue');
  await mkdir(legacyConfigurationDirectory);
  return {
    databasePath: join(home, 'blue_libraries.sqlite'),
    migrationStatePath: join(home, 'blue-libraries-state.json'),
    legacyConfigurationDirectory,
  };
}

function helper(t, paths, recovery = false) {
  const child = spawn(
    process.execPath,
    [
      helperPath,
      ...(recovery ? ['--recover'] : []),
      '--database',
      paths.databasePath,
      '--legacy',
      paths.legacyConfigurationDirectory,
      '--state',
      paths.migrationStatePath,
    ],
    { cwd: directory, env: { ...process.env, NODE_PATH: '', NODE_OPTIONS: '' } },
  );
  let stderr = '';
  child.stderr.setEncoding('utf8');
  child.stderr.on('data', (chunk) => {
    stderr = (stderr + chunk).slice(-4096);
  });
  const exited = once(child, 'close');
  t.after(async () => {
    child.kill();
    await exited;
  });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let id = 0;
  async function rawRequest(request) {
    if (!child.stdin.write(JSON.stringify(request) + '\n')) await once(child.stdin, 'drain');
    const line = await lines.next();
    assert.equal(line.done, false, stderr);
    const reply = JSON.parse(line.value);
    assert.equal(reply.version, 1);
    assert.equal(reply.id, request.id);
    return reply;
  }
  async function request(operation, ...args) {
    const reply = await rawRequest({ version: 1, id: ++id, operation, args });
    if (!reply.ok) throw new Error(reply.error);
    return reply.value;
  }
  return { child, stderr: () => stderr, exited, rawRequest, request };
}

async function electronClient(t, paths) {
  const { client } = await electron.openUnifiedLibraryRepository(
    paths.databasePath,
    paths,
    electron.UnifiedLibraryRepositoryClient.open,
  );
  t.after(() => client.close());
  return client;
}

function query(databasePath, read) {
  const database = new DatabaseSync(databasePath);
  try {
    return read(database);
  } finally {
    database.close();
  }
}

test('both clients publish the same user nodes, revisions, and resource metadata', async (t) => {
  const paths = await profile();
  const fromElectron = await electronClient(t, paths);
  const instrumentRoot = await fromElectron.getRoot('instrument');
  const folder = await fromElectron.createFolder({
    libraryType: 'instrument',
    displayName: 'Pads',
    parentId: instrumentRoot.id,
  });
  const fromHelper = helper(t, paths);
  const request = fromHelper.request;
  assert.equal((await request('getSnapshot')).contentRevision, 1);
  assert.equal((await request('getRoot', 'instrument')).id, instrumentRoot.id);
  assert.deepEqual(await request('listChildren', instrumentRoot.id), [folder]);

  const item = await request('createItem', {
    libraryType: 'instrument',
    parentId: folder.id,
    displayName: 'Báss 𝄞',
    payloadXml: instrumentXml,
  });
  const classification = electron.classifyLibraryPayload(
    'instrument',
    electron.parseRawXmlDocument(instrumentXml).root,
  );
  const payload = await fromElectron.getItemPayload(item.id);
  assert.equal(payload.rawHash, classification.rawHash);
  assert.equal(payload.canonicalContentHash, classification.canonicalContentHash);
  assert.equal(payload.payloadXml, instrumentXml);
  assert.deepEqual(await request('getItemPayload', item.id), payload);

  const edited = await fromElectron.renameNode(item.id, item.revision, 'Revised 𝄞');
  await assert.rejects(
    request('renameNode', item.id, item.revision, 'Stale Rename'),
    /stale revision/i,
  );
  assert.deepEqual(await request('getNode', item.id), edited);
  assert.equal((await request('searchItems', 'REVISED', 'all', 0, 1)).items[0].node.id, item.id);
  const final = await request('renameNode', item.id, edited.revision, 'Shared 𝄞');
  assert.deepEqual(await fromElectron.getNode(item.id), final);
  assert.equal((await fromElectron.getSnapshot()).contentRevision, 4);
  assert.equal(await request('close'), null);
  assert.deepEqual(await fromHelper.exited, [0, null]);
  const reopened = helper(t, paths);
  assert.equal((await reopened.request('getSnapshot')).itemCounts.instrument, 1);
  assert.deepEqual(await reopened.request('getNode', item.id), final);
  assert.equal(
    query(paths.databasePath, (db) => db.prepare('PRAGMA journal_mode').get().journal_mode),
    'wal',
  );
});

test('the two clients serialize a first legacy import and retain originals and archived XML', async (t) => {
  const paths = await profile();
  const sources = {
    'userInstrumentLibrary.xml': `<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true">${instrumentXml}</instrumentCategory></instrumentLibrary>`,
    'soundObjectLibrary.xml': `<soundObjectLibrary><category categoryName="SoundObject Library">${unknownXml}</category></soundObjectLibrary>`,
    'udoLibrary.xml': '<broken',
    'udoLibrary.xml~':
      '<udoLibrary><udoCategory categoryName="UDO Library" isRoot="true"/></udoLibrary>',
  };
  for (const [name, xml] of Object.entries(sources)) {
    await writeFile(join(paths.legacyConfigurationDirectory, name), xml);
  }
  const { request } = helper(t, paths);
  const [client, snapshot] = await Promise.all([electronClient(t, paths), request('getSnapshot')]);
  assert.equal(snapshot.itemCounts.instrument, 1);
  assert.equal(snapshot.itemCounts.soundObject, 1);
  assert.match(snapshot.migrationWarning, /incomplete.*1 source failed/i);
  assert.equal((await client.listImportHistory()).length, 1);
  const archiveRoot = await request('getRoot', 'soundObject');
  const [archive] = await request('listChildren', archiveRoot.id);
  const payload = await client.getItemPayload(archive.id);
  assert.equal(payload.supportStatus, 'unsupported');
  assert.equal(payload.payloadXml, unknownXml);
  const state = JSON.parse(await readFile(paths.migrationStatePath, 'utf8'));
  assert.equal(state.legacyMigrationState, 'completed');
  assert.equal(state.lastResultKind, 'partial');
  assert.equal(
    query(
      paths.databasePath,
      (db) =>
        db.prepare("SELECT status FROM import_sources WHERE library_type = 'udo'").get().status,
    ),
    'backupOffered',
  );

  for (const [name, xml] of Object.entries(sources)) {
    assert.equal(await readFile(join(paths.legacyConfigurationDirectory, name), 'utf8'), xml);
  }
  const second = helper(t, paths);
  assert.deepEqual(await second.request('getSnapshot'), snapshot);
  assert.equal((await client.listImportHistory()).length, 1);
});

test('all failed legacy sources leave a usable library and a persistent warning', async (t) => {
  const paths = await profile();
  const path = join(paths.legacyConfigurationDirectory, 'udoLibrary.xml');
  await writeFile(path, '<broken');
  const first = helper(t, paths);
  const snapshot = await first.request('getSnapshot');
  assert.match(snapshot.migrationWarning, /import failed.*1 source failed/i);
  assert.equal(snapshot.itemCounts.udo, 0);
  assert.equal((await first.request('getRoot', 'udo')).libraryType, 'udo');
  await first.request('close');
  await first.exited;
  const second = helper(t, paths);
  assert.deepEqual(await second.request('getSnapshot'), snapshot);
  assert.equal(await readFile(path, 'utf8'), '<broken');
});

test('an unreadable or interrupted migration state preserves existing user content', async (t) => {
  const paths = await profile();
  const client = await electronClient(t, paths);
  const root = await client.getRoot('instrument');
  const folder = await client.createFolder({
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Existing',
  });
  await client.close();
  const state = JSON.parse(await readFile(paths.migrationStatePath, 'utf8'));
  for (const { sidecar, warning } of [
    { sidecar: '{broken JSON', warning: /migration state is unreadable/i },
    {
      sidecar: JSON.stringify({
        ...state,
        legacyMigrationState: 'never',
        attemptStatus: 'inProgress',
      }),
      warning: /import was interrupted/i,
    },
  ]) {
    await writeFile(paths.migrationStatePath, sidecar);
    const next = helper(t, paths);
    const snapshot = await next.request('getSnapshot');
    assert.match(snapshot.migrationWarning, warning);
    assert.equal(snapshot.contentRevision, 1);
    assert.deepEqual(await next.request('getNode', folder.id), folder);
    await next.request('close');
    await next.exited;
    assert.equal(await readFile(paths.migrationStatePath, 'utf8'), sidecar);
  }
});

test('Machine schema migration rolls back a failed update and then upgrades through the helper', async (t) => {
  const paths = await profile();
  const client = await electronClient(t, paths);
  const { id: parentId } = await client.getRoot('soundObject');
  const payloadXml =
    '<soundObject type="blue.soundObject.Sound"><name>Old Sound</name><instrumentText>out 0.1</instrumentText></soundObject>';
  const { id, revision } = await client.createItem({
    libraryType: 'soundObject',
    parentId,
    displayName: 'Old Sound',
    payload: {
      embeddedName: 'Old Sound',
      objectType: 'blue.soundObject.Sound',
      supportStatus: 'supported',
      supportReasonCode: null,
      supportMessage: null,
      payloadXml,
      rawHash: 'legacy-raw',
      canonicalContentHash: 'legacy-canonical',
      serializerRevision: '1',
      preview: {},
      dependencies: {},
      metadataRevision: 1,
    },
  });
  await client.close();
  query(paths.databasePath, (db) => {
    db.exec(`
      PRAGMA user_version = 1;
      CREATE TRIGGER deny_revision BEFORE UPDATE ON library_store_state
      BEGIN
        SELECT RAISE(ABORT, 'injected migration failure');
      END;
    `);
  });
  const failed = helper(t, paths);
  await assert.rejects(failed.request('getSnapshot'), /injected migration failure/);
  await failed.exited;
  query(paths.databasePath, (db) => {
    assert.equal(db.prepare('PRAGMA user_version').get().user_version, 1);
    assert.equal(
      db.prepare('SELECT object_type FROM library_item_payloads WHERE node_id = ?').get(id)
        .object_type,
      'blue.soundObject.Sound',
    );
    db.exec('DROP TRIGGER deny_revision');
  });

  const stable = helper(t, paths);
  assert.equal((await stable.request('getSnapshot')).contentRevision, 2);
  const upgraded = await stable.request('getItemPayload', id);
  assert.equal(upgraded.objectType, 'blue.soundObject.Machine');
  assert.equal(upgraded.metadataRevision, 2);
  assert.equal(upgraded.payloadXml, payloadXml);
  assert.equal(upgraded.rawHash, 'legacy-raw');
  assert.notEqual(upgraded.canonicalContentHash, 'legacy-canonical');
  assert.equal((await stable.request('getNode', id)).revision, revision);
  assert.equal(
    query(paths.databasePath, (db) => db.prepare('PRAGMA user_version').get().user_version),
    2,
  );
});

test('an unsupported future schema returns a correlated startup error without replacing the DB', async (t) => {
  const paths = await profile();
  query(paths.databasePath, (db) => {
    db.exec(
      "PRAGMA user_version = 999; CREATE TABLE future (value TEXT); INSERT INTO future VALUES ('preserved')",
    );
  });
  const original = await readFile(paths.databasePath);
  const { request, exited } = helper(t, paths);
  await assert.rejects(request('getSnapshot'), /unsupported newer.*999/i);
  await exited;
  assert.deepEqual(await readFile(paths.databasePath), original);
  query(paths.databasePath, (db) => {
    assert.equal(db.prepare('PRAGMA user_version').get().user_version, 999);
    assert.equal(db.prepare('PRAGMA journal_mode').get().journal_mode, 'delete');
    assert.equal(db.prepare('SELECT value FROM future').get().value, 'preserved');
  });
  await assert.rejects(readFile(paths.migrationStatePath), { code: 'ENOENT' });
});

test('unrelated populated databases at supported version numbers are refused unchanged', async (t) => {
  for (const version of [0, 1, 2]) {
    const paths = await profile();
    query(paths.databasePath, (db) => {
      db.exec(`
        PRAGMA user_version = ${version};
        CREATE TABLE unrelated (value TEXT);
        INSERT INTO unrelated VALUES ('preserved');
      `);
    });
    const original = await readFile(paths.databasePath);
    const { request, exited } = helper(t, paths);
    await assert.rejects(request('getSnapshot'), /schema|database/i);
    await exited;
    assert.deepEqual(await readFile(paths.databasePath), original);
    await assert.rejects(readFile(paths.migrationStatePath), { code: 'ENOENT' });
  }
});

test('an existing library without its store singleton is refused unchanged', async (t) => {
  const paths = await profile();
  const client = await electronClient(t, paths);
  const root = await client.getRoot('instrument');
  await client.createFolder({
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Existing',
  });
  await client.close();
  query(paths.databasePath, (db) => db.exec('DELETE FROM library_store_state'));
  const original = await readFile(paths.databasePath);
  const state = await readFile(paths.migrationStatePath);
  const { request, exited } = helper(t, paths);
  await assert.rejects(request('getSnapshot'), /schema|state|singleton/i);
  await exited;
  assert.deepEqual(await readFile(paths.databasePath), original);
  assert.deepEqual(await readFile(paths.migrationStatePath), state);
});

test('overlapping profile paths are refused before changing companion files', async (t) => {
  const paths = await profile();
  const temporaryState = `${paths.migrationStatePath}.tmp`;
  await writeFile(temporaryState, 'existing temporary state');
  const attempts = [
    {
      ...paths,
      databasePath: temporaryState,
      migrationStatePath: `${paths.legacyConfigurationDirectory}/../blue-libraries-state.json`,
    },
    ...['', '-wal', '-shm', '.lease.sqlite', '.startup.sqlite'].map((suffix) => ({
      ...paths,
      migrationStatePath: paths.databasePath + suffix,
    })),
  ];
  for (const attempt of attempts) {
    const rejected = helper(t, attempt);
    assert.deepEqual(await rejected.exited, [1, null]);
    assert.match(rejected.stderr(), /profile paths must not overlap/i);
  }
  assert.equal(await readFile(temporaryState, 'utf8'), 'existing temporary state');
  await assert.rejects(readFile(paths.databasePath), { code: 'ENOENT' });
});

test('unknown operations and invalid arguments cannot write', async (t) => {
  const paths = await profile();
  const { request, rawRequest } = helper(t, paths);
  const initial = await request('getSnapshot');
  const root = await request('getRoot', 'instrument');
  await assert.rejects(request('toString'), /unknown library operation/i);
  await assert.rejects(
    request('createFolder', {
      libraryType: 'instrument',
      parentId: root.id,
      displayName: 'Denied',
      createdByImportBatchId: 'invalid',
    }),
    /unexpected request field/i,
  );
  await assert.rejects(request('listChildrenPage', root.id, -1, 10), /valid integer argument/i);
  await assert.rejects(
    request('createItem', {
      libraryType: 'instrument',
      parentId: root.id,
      displayName: 'Invalid XML',
      payloadXml: unknownXml,
    }),
    /archived unsupported instrument/i,
  );
  const reply = await rawRequest({ version: 2, id: 100, operation: 'getSnapshot', args: [] });
  assert.match(reply.error, /unsupported library protocol version/i);
  assert.deepEqual(await request('getSnapshot'), initial);
});

test('oversized display or search names are rejected before any mutation', async (t) => {
  const paths = await profile();
  const { request } = helper(t, paths);
  await request('getSnapshot');
  const root = await request('getRoot', 'instrument');
  const folder = await request('createFolder', {
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Before',
  });
  const snapshot = await request('getSnapshot');
  const nameTooLarge = 'a'.repeat(9 * 1024 * 1024);
  const normalizationTooLarge = 'ﷺ'.repeat(4096);
  assert.ok(Buffer.byteLength(normalizationTooLarge) < 64 * 1024);
  assert.ok(Buffer.byteLength(normalizationTooLarge.normalize('NFKC')) > 64 * 1024);
  for (const displayName of [nameTooLarge, normalizationTooLarge]) {
    const args = { libraryType: 'instrument', parentId: root.id, displayName };
    await assert.rejects(request('createFolder', args), /64 KiB limit/);
    await assert.rejects(
      request('createItem', { ...args, payloadXml: instrumentXml }),
      /64 KiB limit/,
    );
    await assert.rejects(
      request('renameNode', folder.id, folder.revision, displayName),
      /64 KiB limit/,
    );
  }
  assert.deepEqual(await request('getSnapshot'), snapshot);
  assert.deepEqual(await request('listChildren', root.id), [folder]);
});

test('folder creation and explicit renames apply the Electron tree name rule', async (t) => {
  const paths = await profile();
  const { request } = helper(t, paths);
  const root = await request('getRoot', 'instrument');
  const folder = { libraryType: 'instrument', parentId: root.id };
  const created = await request('createFolder', { ...folder, displayName: '  Ｐａｄｓ  ' });
  assert.equal(created.displayName, 'Pads');
  const before = await request('getSnapshot');
  for (const name of ['Ｆｏｏ／Ｘ', 'x' + String.fromCharCode(127), '𝄞'.repeat(128)]) {
    await assert.rejects(request('createFolder', { ...folder, displayName: name }), /names/i);
    await assert.rejects(request('renameNode', created.id, created.revision, name), /names/i);
  }
  assert.deepEqual(await request('getSnapshot'), before);
  assert.deepEqual(await request('listChildren', root.id), [created]);
});

test('an item is rejected before mutation if its payload would exceed the reply limit', async (t) => {
  const paths = await profile();
  const { request } = helper(t, paths);
  const snapshot = await request('getSnapshot');
  const root = await request('getRoot', 'instrument');
  const payloadXml = instrumentXml.replace('Pad 𝄞', 'a'.repeat(6 * 1024 * 1024));
  await assert.rejects(
    request('createItem', {
      libraryType: 'instrument',
      parentId: root.id,
      displayName: 'Small display name',
      payloadXml,
    }),
    /payload exceeds the 16 MiB reply limit/i,
  );
  assert.deepEqual(await request('getSnapshot'), snapshot);
  assert.deepEqual(await request('listChildren', root.id), []);

  const item = await request('createItem', {
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Small display name',
    payloadXml: instrumentXml,
  });
  const payload = await request('getItemPayload', item.id);
  const beforeSave = await request('getSnapshot');
  await assert.rejects(
    request('updateItem', item.id, item.revision, 'Small display name', payloadXml),
    /payload exceeds the 16 MiB reply limit/i,
  );
  assert.deepEqual(await request('getSnapshot'), beforeSave);
  assert.deepEqual(await request('getItemPayload', item.id), payload);
  assert.deepEqual(await request('getNode', item.id), item);
});

test('an oversized post-commit reply ends the connection without claiming the write failed', async (t) => {
  const paths = await profile();
  const client = await electronClient(t, paths);
  const root = await client.getRoot('instrument');
  const folder = await client.createFolder({
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Before',
  });
  query(paths.databasePath, (db) => {
    db.prepare('UPDATE library_nodes SET created_at = ? WHERE id = ?').run(
      '"'.repeat(8 * 1024 * 1024),
      folder.id,
    );
  });
  const next = helper(t, paths);
  await next.request('getSnapshot');
  await assert.rejects(next.request('renameNode', folder.id, folder.revision, 'After'), {
    code: 'ERR_ASSERTION',
  });
  assert.deepEqual(await next.exited, [1, null]);
  assert.match(next.stderr(), /write completed but its reply exceeds/i);
  assert.equal(
    query(
      paths.databasePath,
      (db) =>
        db.prepare('SELECT display_name FROM library_nodes WHERE id = ?').get(folder.id)
          .display_name,
    ),
    'After',
  );
});

test('storage retains JavaScript source without asking an interpreter to run it', async (t) => {
  const paths = await profile();
  const { request } = helper(t, paths);
  await request('getSnapshot');
  const root = await request('getRoot', 'instrument');
  const payloadXml =
    '<instrument type="blue.orchestra.JavaScriptInstrument"><name>Script</name><instrumentText>throw new Error("script ran");</instrumentText></instrument>';
  const { id } = await request('createItem', {
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Script',
    payloadXml,
  });
  assert.equal((await request('getItemPayload', id)).payloadXml, payloadXml);
});

test('oversized input is rejected before JSON parsing', async (t) => {
  const paths = await profile();
  const child = helper(t, paths);
  await child.request('getSnapshot');
  child.child.stdin.on('error', () => {});
  child.child.stdin.end(Buffer.alloc(16 * 1024 * 1024 + 1, 120));
  assert.deepEqual(await child.exited, [1, null]);
  assert.match(child.stderr(), /request exceeds the 16 MiB limit/i);
});

test('the helper distribution names its exact third-party bundles and supplies their licenses', async () => {
  const licenseDir = join(directory, 'distribution', 'licenses');
  const inventory = JSON.parse(
    await readFile(join(licenseDir, 'bundled-dependencies.json'), 'utf8'),
  );
  assert.deepEqual(
    inventory.filter(({ version }) => version).map(({ name }) => name),
    ['@rgrove/parse-xml', 'saxes', 'xmlchars'],
  );
  for (const { notices, notice } of inventory) {
    for (const path of notices ?? [notice]) {
      assert.ok((await readFile(join(licenseDir, path), 'utf8')).length > 0);
    }
  }
});

test('library saves replace typed metadata and retain independent names and draft bytes', async (t) => {
  const paths = await profile();
  const fromElectron = await electronClient(t, paths);
  const { request } = helper(t, paths);
  await request('getSnapshot');
  const resources = [
    ['instrument', instrumentXml, instrumentXml.replace('Pad 𝄞', 'Embedded')],
    [
      'effect',
      '<effect><name>Initial</name><code>aout1 = ain1</code></effect>',
      '<effect><name>Embedded</name><numOuts>1</numOuts><code>aout1 = ain1 * 0.5</code></effect>',
    ],
    [
      'udo',
      '<udo><opcodeName>Initial</opcodeName><outTypes>0</outTypes></udo>',
      '<udo><opcodeName>Embedded</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes></udo>',
    ],
    [
      'soundObject',
      '<soundObject type="GenericScore"><name>Initial</name><score>i1 0 1</score></soundObject>',
      '<soundObject type="GenericScore"><name>Embedded</name><score>i1 0 2</score></soundObject>',
    ],
  ];
  for (const [libraryType, original, changed] of resources) {
    const root = await request('getRoot', libraryType);
    const item = await request('createItem', {
      libraryType,
      parentId: root.id,
      displayName: 'Tree Name',
      payloadXml: original,
    });
    const oldPayload = await fromElectron.getItemPayload(item.id);
    const baseline =
      libraryType === 'udo'
        ? await fromElectron.updateItemPayload(item.id, item.revision, {
            ...oldPayload,
            objectType: 'blue.udo.UserDefinedOpcode',
          })
        : item;
    const draft = '\n<!-- leading comment -->\n' + changed + '\n';
    const saved = await request('updateItem', item.id, baseline.revision, '  Tree Name  ', draft);
    assert.equal(saved.id, item.id);
    assert.equal(saved.revision, baseline.revision + 1);
    assert.equal(saved.displayName, 'Tree Name');
    assert.deepEqual(await fromElectron.getNode(item.id), saved);
    const payload = await fromElectron.getItemPayload(item.id);
    assert.equal(payload.payloadXml, draft);
    assert.equal(payload.embeddedName, 'Embedded');
    assert.deepEqual(payload.preview.name, { state: 'available', value: 'Embedded' });
    assert.notEqual(payload.rawHash, oldPayload.rawHash);
    assert.notEqual(payload.canonicalContentHash, oldPayload.canonicalContentHash);
    const classified = electron.classifyLibraryPayload(
      libraryType,
      electron.parseRawXmlDocument(changed).root,
    );
    assert.equal(payload.canonicalContentHash, classified.canonicalContentHash);
    assert.equal(payload.objectType, classified.objectType);
    const fromEditor = await fromElectron.renameNode(saved.id, saved.revision, 'Electron name');
    const beforeReject = await fromElectron.getSnapshot();
    for (const [rev, xml, error] of [
      [saved.revision, draft, /stale revision/i],
      [fromEditor.revision, '<nothing/>', /unsupported/i],
      [fromEditor.revision, '<?xml version="1.0"?>\n' + changed, /XML declaration/i],
      [fromEditor.revision, '\uFEFF' + changed, /byte order mark/i],
    ]) {
      await assert.rejects(request('updateItem', item.id, rev, 'Other tree name', xml), error);
    }
    assert.deepEqual(await fromElectron.getNode(item.id), fromEditor);
    assert.deepEqual(await fromElectron.getItemPayload(item.id), payload);
    assert.deepEqual(await fromElectron.getSnapshot(), beforeReject);
    const exportPath = join(paths.legacyConfigurationDirectory, libraryType + '-saved.xml');
    const service = new electron.UnifiedLibraryImportExportService(fromElectron);
    try {
      assert.equal(await service.exportCurrent(libraryType, exportPath), true);
      const exported = await readFile(exportPath, 'utf8');
      assert.ok(exported.includes(draft));
      electron.parseRawXmlDocument(exported);
    } finally {
      service.dispose();
    }
  }

  const root = await fromElectron.getRoot('soundObject');
  const archived = await fromElectron.createItem({
    libraryType: 'soundObject',
    parentId: root.id,
    displayName: 'Archived',
    payload: {
      embeddedName: 'Archive',
      objectType: 'missing.Placeholder',
      supportStatus: 'unsupported',
      supportReasonCode: 'unknown-type',
      supportMessage: 'Original is retained',
      payloadXml: unknownXml,
      rawHash: 'raw',
      canonicalContentHash: 'raw',
      serializerRevision: null,
      preview: {},
      dependencies: {},
      metadataRevision: 1,
    },
  });
  await assert.rejects(
    request('updateItem', archived.id, archived.revision, 'Replace', resources[3][2]),
    /read-only/i,
  );
  assert.equal((await fromElectron.getItemPayload(archived.id)).payloadXml, unknownXml);
  const [supported] = (await fromElectron.listChildren(root.id)).filter(
    ({ id }) => id !== archived.id,
  );
  await assert.rejects(
    request(
      'updateItem',
      supported.id,
      supported.revision,
      supported.displayName,
      '<soundObject type="Comment"><commentText>New kind</commentText></soundObject>',
    ),
    /type cannot change/i,
  );
});

test('organizing shared libraries checks selected revisions and keeps duplicate contents independent', async (t) => {
  const paths = await profile();
  const fromElectron = await electronClient(t, paths);
  const { request } = helper(t, paths);
  const before = await request('getSnapshot');
  const root = await request('getRoot', 'instrument');
  const types = { libraryType: 'instrument', parentId: root.id };
  const source = await request('createFolder', {
    ...types,
    displayName: 'Source',
    expectedContentRevision: before.contentRevision,
  });
  const revision = async () => (await request('getSnapshot')).contentRevision;
  await assert.rejects(
    request('createFolder', {
      ...types,
      displayName: 'Stale folder',
      expectedContentRevision: before.contentRevision,
    }),
    /stale library content revision/i,
  );
  const child = await request('createFolder', {
    ...types,
    parentId: source.id,
    displayName: 'Nested',
    expectedContentRevision: await revision(),
  });
  const target = await fromElectron.createFolder({ ...types, displayName: 'Target' });
  const item = await request('createItem', {
    ...types,
    parentId: child.id,
    displayName: 'Item',
    payloadXml: instrumentXml,
    expectedContentRevision: await revision(),
  });
  const unchanged = await revision();
  await assert.rejects(
    request('moveNode', source.id, source.revision, source.id, 0, null, unchanged),
    /itself or its descendant/i,
  );
  await assert.rejects(
    fromElectron.moveNode(source.id, source.revision, child.id, 0),
    /itself or its descendant/i,
  );
  await assert.rejects(
    request('duplicateNode', source.id, source.revision, child.id, null, null, unchanged),
    /itself or its descendant/i,
  );
  await assert.rejects(
    fromElectron.duplicateNode(source.id, source.revision, source.id),
    /itself or its descendant/i,
  );
  assert.equal(await revision(), unchanged);

  const duplicate = await request(
    'duplicateNode',
    source.id,
    source.revision,
    root.id,
    0,
    root.revision,
    unchanged,
  );
  assert.notEqual(duplicate.id, source.id);
  assert.equal(duplicate.sortIndex, 0);
  assert.deepEqual(await fromElectron.getNode(duplicate.id), duplicate);
  const [copiedFolder] = await fromElectron.listChildren(duplicate.id);
  const [copy] = await fromElectron.listChildren(copiedFolder.id);
  assert.notEqual(copy.id, item.id);
  assert.equal((await fromElectron.getItemPayload(copy.id)).payloadXml, instrumentXml);
  const saved = await request(
    'updateItem',
    copy.id,
    copy.revision,
    'Copy',
    instrumentXml.replace('out 0', 'out 1'),
  );
  assert.equal((await fromElectron.getItemPayload(item.id)).payloadXml, instrumentXml);
  assert.match((await fromElectron.getItemPayload(copy.id)).payloadXml, /out 1/);

  await assert.rejects(
    request('moveNode', item.id, item.revision, target.id, 0, target.revision, unchanged),
    /stale library content revision/i,
  );
  const renamedTarget = await fromElectron.renameNode(target.id, target.revision, 'Destination');
  await assert.rejects(
    request('moveNode', item.id, item.revision, target.id, 0, target.revision, await revision()),
    /stale destination revision/i,
  );
  const moved = await request(
    'moveNode',
    item.id,
    item.revision,
    target.id,
    0xffffffff,
    renamedTarget.revision,
    await revision(),
  );
  assert.equal(moved.parentId, target.id);
  assert.deepEqual(await fromElectron.listChildren(target.id), [moved]);
  assert.deepEqual(await fromElectron.listChildren(child.id), []);
  const reordered = await request(
    'reorderNode',
    target.id,
    renamedTarget.revision,
    0,
    await revision(),
  );
  assert.equal((await fromElectron.listChildren(root.id))[0].id, reordered.id);

  const preview = await request('listDescendantNodeIds', duplicate.id);
  assert.deepEqual(preview, [copy.id, copiedFolder.id, duplicate.id]);
  const confirmedRevision = await revision();
  await fromElectron.renameNode(saved.id, saved.revision, 'Changed after reviewing');
  await assert.rejects(
    request('deleteNode', duplicate.id, duplicate.revision, preview, confirmedRevision),
    /stale library content revision/i,
  );
  const extra = await fromElectron.createFolder({
    ...types,
    parentId: copiedFolder.id,
    displayName: 'Changed subtree',
  });
  await assert.rejects(
    request('deleteNode', duplicate.id, duplicate.revision, preview, await revision()),
    /stale folder contents/i,
  );
  const ids = await request('listDescendantNodeIds', duplicate.id);
  assert.ok(ids.includes(extra.id));
  await assert.rejects(
    request('deleteNode', duplicate.id, duplicate.revision, ids, null),
    /valid integer/i,
  );
  assert.deepEqual(await request('listDescendantNodeIds', duplicate.id), ids);
  assert.deepEqual(
    await request('deleteNode', duplicate.id, duplicate.revision, ids, await revision()),
    ids,
  );
  for (const id of ids) await assert.rejects(fromElectron.getNode(id), /not found/i);
  assert.deepEqual(await fromElectron.getNode(moved.id), moved);
  assert.deepEqual(await request('listDescendantNodeIds', source.id), [child.id, source.id]);
});

const legacyInstruments = (item = instrumentXml) =>
  '<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true">' +
  '<instrumentCategory categoryName="Pads" isRoot="false">' +
  item +
  '</instrumentCategory></instrumentCategory></instrumentLibrary>';

test('reviewed manual import requires the reviewed files, store revision, and conflict choices', async (t) => {
  const paths = await profile();
  const fromElectron = await electronClient(t, paths);
  const { request } = helper(t, paths);
  const source = join(dirname(paths.databasePath), 'selected-instruments.xml');
  const malformed = join(dirname(paths.databasePath), 'malformed.xml');
  const root = await fromElectron.getRoot('instrument');
  await writeFile(source, legacyInstruments());
  await writeFile(malformed, '<bad');
  const first = await request('previewImport', [source]);
  assert.equal(first.sources[0].itemCount, 1);
  assert.equal((await fromElectron.getSnapshot()).itemCounts.instrument, 0);
  await writeFile(source, legacyInstruments(instrumentXml.replace('out 0', 'out 1')));
  await assert.rejects(request('applyImport', first.previewToken, {}), /source changed/i);

  const second = await request('previewImport', [source]);
  const selected = await fromElectron.createFolder({
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Pads',
  });
  await fromElectron.createFolder({
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Pads',
  });
  await assert.rejects(
    request('applyImport', second.previewToken, {}),
    /stale library content revision/i,
  );
  const third = await request('previewImport', [source, malformed]);
  assert.equal(third.sources[1].libraryType, null);
  assert.ok(third.sources[1].error);
  const [conflict] = third.sources[0].folderConflicts;
  assert.ok(conflict.candidates.some(({ nodeId }) => nodeId === selected.id));
  const result = await request('applyImport', third.previewToken, {
    [conflict.conflictId]: selected.id,
  });
  assert.equal(result.status, 'partial');
  assert.equal(result.createdNodeCount, 1);
  await assert.rejects(request('applyImport', third.previewToken, {}), /expired/i);
  const [item] = await fromElectron.listChildren(selected.id);
  assert.match((await fromElectron.getItemPayload(item.id)).payloadXml, /out 1/);

  const report = query(paths.databasePath, (db) =>
    db.prepare("SELECT COUNT(*) AS count FROM import_batches WHERE mode = 'manualXmlFiles'").get(),
  );
  assert.equal(report.count, 1);
});

test('manual import keeps nested choices within each parent and gives identical inputs distinct reviews', async (t) => {
  const paths = await profile();
  const owner = await electronClient(t, paths);
  const { request } = helper(t, paths);
  const root = await owner.getRoot('instrument');
  const folder = (parentId, displayName) =>
    owner.createFolder({ libraryType: 'instrument', parentId, displayName });
  const a = await folder(root.id, 'Pads');
  const b = await folder(root.id, 'Pads');
  const childA = await folder(a.id, 'Child');
  const childB = await folder(b.id, 'Child');
  const content = legacyInstruments(
    '<instrumentCategory categoryName="Child" isRoot="false">' +
      instrumentXml +
      '</instrumentCategory>',
  );
  const files = ['a.xml', 'b.xml'].map((name) => join(dirname(paths.databasePath), name));
  await Promise.all(files.map((file) => writeFile(file, content)));
  let review = await request('previewImport', files);
  assert.equal(review.sources[0].sourceHash, review.sources[1].sourceHash);
  assert.deepEqual(
    review.sources.map((source) => source.ambiguousFolderCount),
    [1, 1],
  );
  const [first, second] = review.sources.map((source) => source.folderConflicts[0]);
  assert.notEqual(first.conflictId, second.conflictId);
  await assert.rejects(
    request('applyImport', review.previewToken, {
      [first.conflictId]: a.id,
      [second.conflictId]: b.id,
      fabricatedChildChoice: childB.id,
    }),
    /unknown import folder choice/i,
  );
  assert.equal((await owner.getSnapshot()).itemCounts.instrument, 0);

  const alternateA = await folder(a.id, 'Child');
  const alternateB = await folder(b.id, 'Child');
  review = await request('previewImport', files);
  const choices = (preview) => {
    const [left, right] = preview.sources;
    const [leftPads, leftChildA, leftChildB] = left.folderConflicts;
    const [rightPads, rightChildA, rightChildB] = right.folderConflicts;
    return {
      [leftPads.conflictId]: a.id,
      [leftChildA.conflictId]: childA.id,
      [leftChildB.conflictId]: childB.id,
      [rightPads.conflictId]: b.id,
      [rightChildA.conflictId]: childA.id,
      [rightChildB.conflictId]: alternateB.id,
    };
  };
  const [, leftChildA] = review.sources[0].folderConflicts;
  await assert.rejects(
    request('applyImport', review.previewToken, {
      ...choices(review),
      [leftChildA.conflictId]: childB.id,
    }),
    /selected destination.+no longer valid/i,
  );
  assert.equal(
    query(
      paths.databasePath,
      (db) =>
        db
          .prepare("SELECT COUNT(*) AS count FROM import_batches WHERE mode = 'manualXmlFiles'")
          .get().count,
    ),
    0,
  );
  review = await request('previewImport', files);
  const applied = await request('applyImport', review.previewToken, choices(review));
  assert.equal(applied.status, 'completed');
  assert.equal(applied.createdNodeCount, 2);
  assert.equal((await owner.listChildren(childA.id)).length, 1);
  assert.equal((await owner.listChildren(alternateB.id)).length, 1);
  assert.equal((await owner.listChildren(alternateA.id)).length, 0);
  assert.equal((await owner.listChildren(childB.id)).length, 0);
});

test('manual import accepts a UTF-8 BOM and split Unicode but rejects malformed UTF-8', async (t) => {
  const paths = await profile();
  const { request } = helper(t, paths);
  const directory = dirname(paths.databasePath);
  const good = join(directory, 'bom.xml');
  const bad = join(directory, 'invalid-utf8.xml');
  const xml = legacyInstruments();
  const prefix = '\uFEFF<?xml version="1.0" encoding="UTF-8"?><!--';
  const noteOffset = Buffer.byteLength(prefix + '-->' + xml.split('𝄞')[0]);
  const padding = ' '.repeat(65535 - noteOffset);
  await writeFile(good, prefix + padding + '-->' + xml);
  await writeFile(
    bad,
    Buffer.concat([
      Buffer.from(xml.split('𝄞')[0]),
      Buffer.from([0xf0, 0x28, 0x8c, 0x28]),
      Buffer.from(xml.split('𝄞')[1]),
    ]),
  );
  const preview = await request('previewImport', [good, bad]);
  assert.equal(preview.sources[0].error, undefined);
  assert.match(preview.sources[1].error, /valid UTF-8/);
  const imported = await request('applyImport', preview.previewToken, {});
  assert.equal(imported.status, 'partial');
  const root = await request('getRoot', 'instrument');
  const [pads] = await request('listChildren', root.id);
  const [item] = await request('listChildren', pads.id);
  assert.equal((await request('getItemPayload', item.id)).payloadXml, instrumentXml);
});

test('export review binds the approved files and protects managed paths', async (t) => {
  const paths = await profile();
  const fromElectron = await electronClient(t, paths);
  const { request } = helper(t, paths);
  const root = await fromElectron.getRoot('instrument');
  await request('createItem', {
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Pad',
    payloadXml: instrumentXml,
  });
  const exportDirectory = join(dirname(paths.databasePath), 'chosen folder');
  await mkdir(exportDirectory);
  const target = join(exportDirectory, 'current.xml');
  await writeFile(target, 'original file');
  const reviewed = await request('previewExport', 'instrument', target);
  assert.equal(reviewed.outputs[0].overwritesExisting, true);
  assert.equal(await readFile(target, 'utf8'), 'original file');
  await writeFile(target, 'competing replacement');
  await assert.rejects(request('applyExport', reviewed.previewToken), /destination changed/i);
  assert.equal(await readFile(target, 'utf8'), 'competing replacement');
  const stale = await request('previewExport', 'instrument', target);
  await fromElectron.createFolder({
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Extra',
  });
  await assert.rejects(
    request('applyExport', stale.previewToken),
    /stale library content revision/i,
  );
  assert.equal(await readFile(target, 'utf8'), 'competing replacement');

  const fresh = await request('previewExport', 'instrument', target);
  assert.equal(await request('applyExport', fresh.previewToken), null);
  assert.match(await readFile(target, 'utf8'), /instrumentLibrary/);
  await assert.rejects(request('applyExport', fresh.previewToken), /expired/i);
  for (const blocked of [
    paths.databasePath,
    paths.migrationStatePath,
    paths.databasePath + '-wal',
    ...[
      'blue_code_repository.sqlite',
      'blue_code_repository.sqlite-wal',
      'blue_code_repository.sqlite-shm',
      'blue_code_repository.sqlite-journal',
      'blue-code-repository-state.json',
      'program-settings.json',
    ].map((name) => join(dirname(paths.databasePath), name)),
    join(paths.legacyConfigurationDirectory, 'udoLibrary.xml'),
  ]) {
    await assert.rejects(request('previewExport', 'instrument', blocked), /managed profile files/i);
  }
  const hardLink = join(exportDirectory, 'database link.xml');
  await link(paths.databasePath, hardLink);
  await assert.rejects(request('previewExport', 'instrument', hardLink), /multiply linked path/i);
  await rm(hardLink);
  const arbitraryDatabase = join(exportDirectory, 'unrelated.xml');
  query(arbitraryDatabase, (db) => db.exec('CREATE TABLE keep_me (value INTEGER)'));
  const arbitraryBytes = await readFile(arbitraryDatabase);
  await assert.rejects(
    request('previewExport', 'instrument', arbitraryDatabase),
    /cannot replace a SQLite database/i,
  );
  assert.deepEqual(await readFile(arbitraryDatabase), arbitraryBytes);

  const all = await request('previewExport', 'all', exportDirectory);
  assert.equal(all.outputs.length, 4);
  assert.ok(all.outputs.every((output) => !output.overwritesExisting));
  assert.equal(await request('applyExport', all.previewToken), null);
  for (const { targetPath } of all.outputs) {
    assert.ok(electron.parseRawXmlDocument(await readFile(targetPath, 'utf8')));
  }
});

test('shared exports preserve each resource across both importers and a concurrent recovery attempt', async (t) => {
  const paths = await profile();
  const editor = await electronClient(t, paths);
  const peer = helper(t, paths);
  const intoDesktop = helper(t, await profile());
  const intoElectron = await electronClient(t, await profile());
  const exporter = new electron.UnifiedLibraryImportExportService(editor);
  const importer = new electron.UnifiedLibraryImportExportService(intoElectron);
  t.after(() => {
    exporter.dispose();
    importer.dispose();
  });
  const examples = [
    ['instrument', instrumentXml],
    [
      'soundObject',
      '<soundObject type="blue.soundObject.PythonObject" onLoadProcessable="false"><name>Motif</name><pythonCode>score = "i1 0 1"\n</pythonCode></soundObject>',
    ],
    ['effect', '<effect><name>Trim</name><code>aout1 = ain1 * 0.5</code></effect>'],
    ['udo', '<udo><opcodeName>Trim</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes></udo>'],
  ];
  for (const [libraryType, payloadXml] of examples) {
    const parentId = (await editor.getRoot(libraryType)).id;
    const item = await peer.request('createItem', {
      libraryType,
      parentId,
      displayName: 'Source',
      payloadXml,
    });
    const selected = await editor.getItemPayload(item.id);
    const desktopFile = join(dirname(paths.databasePath), libraryType + '-desktop.xml');
    const electronFile = join(dirname(paths.databasePath), libraryType + '-electron.xml');
    const prepared = await peer.request('previewExport', libraryType, desktopFile);
    await peer.request('applyExport', prepared.previewToken);
    assert.equal(await exporter.exportCurrent(libraryType, electronFile), true);
    assert.equal(await readFile(desktopFile, 'utf8'), await readFile(electronFile, 'utf8'));
    const review = await importer.previewManualImport([desktopFile]);
    await importer.executeManualImport(review.previewToken);
    const accepted = await intoDesktop.request('previewImport', [electronFile]);
    await intoDesktop.request('applyImport', accepted.previewToken, {});
    const imported = await intoElectron.listChildren((await intoElectron.getRoot(libraryType)).id);
    const copied = await intoDesktop.request(
      'listChildren',
      (await intoDesktop.request('getRoot', libraryType)).id,
    );
    assert.equal(imported.length, 1);
    assert.equal(copied.length, 1);
    for (const payload of [
      await intoElectron.getItemPayload(imported[0].id),
      await intoDesktop.request('getItemPayload', copied[0].id),
    ]) {
      assert.equal(payload.payloadXml, selected.payloadXml);
      assert.equal(payload.canonicalContentHash, selected.canonicalContentHash);
    }
  }
  const root = await editor.getRoot('soundObject');
  const [row] = await editor.listChildren(root.id);
  const [saved] = await Promise.all([
    editor.renameNode(row.id, row.revision, 'Committed by Electron'),
    assert.rejects(helper(t, paths, true).request('recoverFresh'), /locked/i),
  ]);
  await assert.rejects(
    peer.request('updateItem', row.id, row.revision, 'Stale name', examples[1][1]),
    /stale revision/i,
  );
  await peer.request('close');
  await peer.exited;
  await editor.close();
  const reopened = helper(t, paths);
  assert.deepEqual(await reopened.request('getNode', row.id), saved);
  assert.equal((await reopened.request('getItemPayload', row.id)).payloadXml, examples[1][1]);
});

test('recovery refuses active leases, healthy stores, and newer or unrelated databases', async (t) => {
  const paths = await profile();
  const reader = await electronClient(t, paths);
  const original = await reader.getSnapshot();
  await assert.rejects(helper(t, paths, true).request('recoverFresh'), /locked/i);
  assert.deepEqual(await reader.getSnapshot(), original);
  await reader.close();
  const active = helper(t, paths);
  assert.deepEqual(await active.request('getSnapshot'), original);
  await assert.rejects(helper(t, paths, true).request('recoverFresh'), /locked/i);
  assert.deepEqual(await active.request('getSnapshot'), original);
  await active.request('close');
  await active.exited;
  await assert.rejects(helper(t, paths, true).request('recoverFresh'), /can be opened/i);
  query(paths.databasePath, (db) => db.exec('PRAGMA user_version = 999'));
  const newer = await readFile(paths.databasePath);
  await assert.rejects(helper(t, paths, true).request('recoverFresh'), /newer/i);
  assert.deepEqual(await readFile(paths.databasePath), newer);

  const foreign = await profile();
  query(foreign.databasePath, (db) => db.exec('CREATE TABLE unrelated (value INTEGER)'));
  const originalForeign = await readFile(foreign.databasePath);
  await assert.rejects(helper(t, foreign, true).request('recoverFresh'), /unversioned/i);
  assert.deepEqual(await readFile(foreign.databasePath), originalForeign);
});

async function assertPreserved(paths, original) {
  const directory = dirname(paths.databasePath);
  const files = await readdir(directory);
  const matches = files.filter((name) =>
    /^blue_libraries\.sqlite\.failed-\d+-[0-9a-f-]{36}$/i.test(name),
  );
  assert.equal(matches.length, 1);
  assert.deepEqual(await readFile(join(directory, matches[0])), Buffer.from(original));
}

test('explicit recovery preserves damaged files, restores a verified backup, and skips fresh migration', async (t) => {
  const original = 'Not a SQLite library database';
  const paths = await profile();
  await writeFile(paths.databasePath, original);
  await assert.rejects(helper(t, paths).request('getSnapshot'), /not a database/i);
  await writeFile(
    join(paths.legacyConfigurationDirectory, 'userInstrumentLibrary.xml'),
    legacyInstruments(),
  );
  const replacement = helper(t, paths, true);
  const snapshot = await replacement.request('recoverFresh');
  assert.equal(snapshot.itemCounts.instrument, 0);
  await assertPreserved(paths, original);
  assert.deepEqual(await replacement.request('getSnapshot'), snapshot);

  const saved = await profile();
  const backupOwner = await electronClient(t, saved);
  const backupClient = helper(t, saved);
  const root = await backupClient.request('getRoot', 'instrument');
  const item = await backupClient.request('createItem', {
    libraryType: 'instrument',
    parentId: root.id,
    displayName: 'Restored',
    payloadXml: instrumentXml,
  });
  const damaged = await profile();
  await writeFile(damaged.databasePath, original);
  const restored = helper(t, damaged, true);
  const recovered = await restored.request('recoverBackup', saved.databasePath);
  assert.equal(recovered.itemCounts.instrument, 1);
  assert.equal((await restored.request('getItemPayload', item.id)).payloadXml, instrumentXml);
  await assertPreserved(damaged, original);
  assert.equal((await backupOwner.getItemPayload(item.id)).payloadXml, instrumentXml);
});

test('recoverable missing store state accepts an empty backup and suppresses Java migration after reopen', async (t) => {
  const damaged = await profile();
  const active = await electronClient(t, damaged);
  await active.close();
  query(damaged.databasePath, (db) => db.exec('DELETE FROM library_store_state'));
  const original = await readFile(damaged.databasePath);
  await assert.rejects(helper(t, damaged).request('getSnapshot'), /missing store state/i);
  await rm(damaged.migrationStatePath, { force: true });
  await writeFile(
    join(damaged.legacyConfigurationDirectory, 'userInstrumentLibrary.xml'),
    legacyInstruments(),
  );
  const backup = await profile();
  const empty = await electronClient(t, backup);
  assert.equal((await empty.getSnapshot()).itemCounts.instrument, 0);
  await empty.close();

  const foreign = await profile();
  await writeFile(foreign.databasePath, original);
  query(foreign.databasePath, (db) => db.exec('DELETE FROM library_nodes'));
  const foreignBytes = await readFile(foreign.databasePath);
  await assert.rejects(helper(t, foreign, true).request('recoverFresh'), /unrecognized/i);
  assert.deepEqual(await readFile(foreign.databasePath), foreignBytes);

  const recovery = helper(t, damaged, true);
  const snapshot = await recovery.request('recoverBackup', backup.databasePath);
  assert.equal(snapshot.itemCounts.instrument, 0);
  await assertPreserved(damaged, original);
  await recovery.request('close');
  await recovery.exited;
  const reopened = await electronClient(t, damaged);
  assert.equal((await reopened.getSnapshot()).itemCounts.instrument, 0);
});
