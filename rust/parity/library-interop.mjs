// Live comparison only. No repository worker or test executable ships with the desktop.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { DatabaseSync, backup } from 'node:sqlite';
import { fileURLToPath } from 'node:url';
import { toolchain } from '../toolchain.mjs';
import { rehearseRollback } from './rollback.mjs';

const root = fileURLToPath(new URL('../..', import.meta.url));
const { build } = createRequire(join(root, 'packages/blue-cli/package.json'))('esbuild');
const library = 'packages/blue-app/src/main/unified-library';
const project = readFileSync(join(root, 'rust/fixtures/structured-bsb-two-copy-rust.blue'), 'utf8');
const instruments = project.match(
  /<instrument type="blue\.orchestra\.BlueSynthBuilder"[^]*?<\/instrument>/g,
);
assert.equal(instruments.length, 2);
assert.notEqual(instruments[0], instruments[1]);

const unsupportedSound =
  '<soundObject type="future.Sound"><name>Archive</name><!--keep-->' +
  '<data><![CDATA[a < b]]></data></soundObject>';

const focused = process.argv[2] === '--rollback';
assert.equal(process.argv.length, focused ? 3 : 2, 'Expected no arguments or --rollback');
const cargoEnv = focused
  ? { ...toolchain('portable', { job: 'rollback' }).env, CARGO_NET_OFFLINE: 'true' }
  : process.env;

// Ask Cargo for this build's binary, never pick a stale hash from target/.
function artifact(command, name, ...args) {
  const artifacts = execFileSync(
    'cargo',
    [
      command,
      '--locked',
      '--manifest-path',
      'rust/Cargo.toml',
      ...args,
      '--message-format=json-render-diagnostics',
    ],
    { cwd: root, env: cargoEnv, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] },
  );
  return artifacts
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
    .find((record) => record.target?.name === name && record.executable).executable;
}

const executable = artifact(
  'test',
  'library_interop',
  '-p',
  'blue-host',
  '--features',
  'unified-library',
  '--test',
  'library_interop',
  '--no-run',
);
const corpus = artifact('build', 'corpus', '-p', 'blue-data', '--example', 'corpus');

const directory = mkdtempSync(join(tmpdir(), 'blue-library-interop-'));
try {
  const options = {
    absWorkingDir: root,
    bundle: true,
    platform: 'node',
    format: 'cjs',
    keepNames: true,
    alias: { '@blue/data': join(root, 'packages/blue-data/src/index.ts') },
  };
  await build({
    ...options,
    entryPoints: [library + '/repository-worker.ts'],
    outfile: join(directory, 'repository-worker.js'),
  });
  const entry = join(directory, 'repository.cjs');
  await build({
    ...options,
    stdin: {
      contents: `
    export { UnifiedLibraryRepositoryClient } from './${library}/repository-client';
    export { createVerifiedRepositoryBackup } from './${library}/recovery';
    export { openUnifiedLibraryRepository } from './${library}/startup';
    export { UnifiedLibraryImportExportService } from './${library}/import-export-service';
    export { parseLegacyLibraryDocument, exportLegacyLibraryDocument } from '@blue/data';
    export { stableTextHash } from './packages/blue-data/src/libraries/library-payload-adapters';
    export { classifyLibraryPayload, parseRawXmlDocument, readProjectXml, readResourceXml } from '@blue/data';
  `,
      resolveDir: root,
      loader: 'ts',
    },
    outfile: entry,
  });
  const electron = createRequire(import.meta.url)(entry);
  const loaded = electron.readProjectXml(project, { kind: 'project', label: 'nested.blue' });
  assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
  const saved = loaded.value.saveToString();
  for (const xml of instruments) assert.ok(saved.includes(xml), 'changed nested instrument XML');
  if (!focused) {
    await electronFirst(electron);
    await rustFirst(electron);
    await legacy(electron);
    await nestedSoundObjects(electron);
    await historicalResources(electron);
    await libraryPianoRoll(electron);
    await libraryVoice(electron);
    await libraryVoice(electron, 'edit_library_knob');
    await libraryVoice(electron, 'edit_library_knob_and_opcode');
    await migration(electron);
    await unknown(electron);
    console.log('Live Electron ↔ Rust SQLite comparison passed');
  }
  await rehearseRollback({
    electron,
    corpus,
    project,
    instruments,
    profile: () => instrumentProfile(electron),
    open: (paths, replacement) => open(electron, paths, replacement),
    run,
    snapshot,
    database,
    checkItem: (client, id) => checkPayload(electron, client, id, 0, 'Nested Synth'),
    archive: soundObjectTree(['category', 'category', 'category']),
  });
} finally {
  rmSync(directory, { recursive: true, force: true });
}

function profile() {
  const home = mkdtempSync(join(directory, 'profile-'));
  const legacyConfigurationDirectory = join(home, '.blue');
  mkdirSync(legacyConfigurationDirectory);

  return {
    home,
    legacyConfigurationDirectory,
    databasePath: join(home, 'blue_libraries.sqlite'),
    migrationStatePath: join(home, 'blue-libraries-state.json'),
  };
}

async function open(electron, paths, replacement) {
  const { client } = await electron.openUnifiedLibraryRepository(
    paths.databasePath,
    { ...paths, replacement },
    electron.UnifiedLibraryRepositoryClient.open,
  );
  return client;
}

function run(paths, test, error = '') {
  const result = execFileSync(executable, ['--ignored', '--exact', test], {
    env: { ...process.env, BLUE_INTEROP_TEMP: paths.home, BLUE_INTEROP_ERROR: error },
    encoding: 'utf8',
    timeout: 30000,
  });
  assert.match(result, /1 passed/);
}

function payload(electron, kind, payloadXml) {
  const classified = electron.classifyLibraryPayload(
    kind,
    electron.parseRawXmlDocument(payloadXml).root,
  );
  assert.equal(classified.supportStatus, 'supported');
  return { ...classified, payloadXml, serializerRevision: '1', metadataRevision: 1 };
}

function instrumentProfile(electron) {
  const paths = profile();
  instruments.forEach((xml, i) => {
    const expected = payload(electron, 'instrument', xml);
    writeFileSync(join(paths.home, `instrument-${i}.json`), JSON.stringify(expected));
  });
  return paths;
}

async function checkPayload(electron, client, id, index, displayName) {
  const expected = payload(electron, 'instrument', instruments[index]);
  const node = await client.getNode(id);
  assert.equal(node.displayName, displayName);
  assert.equal(node.searchName, displayName.normalize('NFKC').toLocaleLowerCase());
  assert.equal(node.revision, index + 1);
  const stored = await client.getItemPayload(id);
  assert.equal(stored.nodeId, id);
  checkClassification(stored, expected);
}

function checkClassification(stored, expected) {
  for (const key of [
    'payloadXml',
    'embeddedName',
    'serializerRevision',
    'metadataRevision',
    'objectType',
    'rawHash',
    'canonicalContentHash',
    'supportStatus',
    'supportMessage',
    'supportReasonCode',
    'preview',
    'dependencies',
  ]) {
    assert.deepEqual(stored[key], expected[key], key);
  }
}

async function electronFirst(electron) {
  const paths = instrumentProfile(electron);
  const client = await open(electron, paths);
  try {
    const root = await client.getRoot('instrument');
    const item = await client.createItem({
      libraryType: 'instrument',
      parentId: root.id,
      displayName: 'Ｅlectron PaD 𝄞',
      payload: payload(electron, 'instrument', instruments[0]),
    });
    run(paths, 'edit_electron_item');
    await assert.rejects(
      client.updateItem(
        item.id,
        item.revision,
        'stale',
        payload(electron, 'instrument', instruments[0]),
      ),
      /stale revision/i,
    );
    assert.equal((await client.getSnapshot()).contentRevision, 2);
    await checkPayload(electron, client, item.id, 1, 'Rust EdiT 𝄞');
  } finally {
    await client.close();
  }
  await snapshot(paths, join(paths.home, 'backup.sqlite'));
  writeFileSync(paths.databasePath, 'damaged');
  run(paths, 'restore_backup');
  const recovered = await open(electron, paths);
  try {
    const [item] = await recovered.listChildren((await recovered.getRoot('instrument')).id);
    await checkPayload(electron, recovered, item.id, 1, 'Rust EdiT 𝄞');
  } finally {
    await recovered.close();
  }
}

async function rustFirst(electron) {
  const paths = instrumentProfile(electron);
  const child = spawn(executable, ['--ignored', '--exact', 'create_and_observe', '--nocapture'], {
    env: { ...process.env, BLUE_INTEROP_TEMP: paths.home },
    stdio: ['pipe', 'pipe', 'inherit'],
    timeout: 30000,
  });
  const done = once(child, 'close');
  try {
    const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
    let line;
    do {
      line = await lines.next();
      assert.equal(line.done, false);
    } while (!line.value.includes('peer-ready'));
    await assert.rejects(
      open(electron, paths, {}).then((client) => client.close()),
      /recovery is locked/,
    );
    const client = await open(electron, paths);
    try {
      const [item] = await client.listChildren((await client.getRoot('instrument')).id);
      await checkPayload(electron, client, item.id, 0, 'Rust PaD 𝄞');
      await client.updateItem(
        item.id,
        item.revision,
        'Ｅlectron EdiT 𝄞',
        payload(electron, 'instrument', instruments[1]),
      );
    } finally {
      await client.close();
    }
    child.stdin.end('edited\n');
    assert.deepEqual(await done, [0, null]);
  } finally {
    child.kill();
    await done;
  }
}

async function snapshot(paths, target) {
  const db = new DatabaseSync(paths.databasePath);
  try {
    await backup(db, target);
  } finally {
    db.close();
  }
}

function database(paths, action) {
  const db = new DatabaseSync(paths.databasePath);
  try {
    action(db);
  } finally {
    db.close();
  }
}

async function legacy(electron) {
  for (const rustStarts of [true, false]) {
    const paths = instrumentProfile(electron);
    const file = join(paths.legacyConfigurationDirectory, 'userInstrumentLibrary.xml');
    const xml =
      '<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true">' +
      instruments[0] +
      '</instrumentCategory></instrumentLibrary>';
    writeFileSync(file, xml);
    if (rustStarts) run(paths, 'read_import');
    const client = await open(electron, paths);
    try {
      if (!rustStarts) run(paths, 'read_import');
      const items = await client.listChildren((await client.getRoot('instrument')).id);
      assert.equal(items.length, 1);
      assert.equal((await client.listImportHistory()).length, 1);
      await checkPayload(electron, client, items[0].id, 0, 'Nested Synth');
    } finally {
      await client.close();
    }
    assert.equal(readFileSync(file, 'utf8'), xml);
    assert.equal(
      JSON.parse(readFileSync(paths.migrationStatePath, 'utf8')).legacyMigrationState,
      'completed',
    );
  }
}

// Compare the mixed XML order separately from the desktop's folder-first browser.
function soundObjectTree(tags) {
  const score = (name) =>
    `<soundObject type="blue.soundObject.GenericScore"><name>${name}</name>` +
    '<subjectiveDuration>2</subjectiveDuration><score>i1 0 2</score></soundObject>';
  const folder = (tag, name, body) => `<${tag} categoryName="${name}">${body}</${tag}>`;

  const inner = folder(tags[2], 'Inner', unsupportedSound);
  const branch = folder(tags[0], 'A &amp; B', folder(tags[1], 'Inside', inner));
  const body = score('Intro') + branch + score('Outro') + folder('category', 'After', '');
  return (
    '<soundObjectLibrary>' +
    folder('category', 'SoundObject Library', body) +
    '</soundObjectLibrary>'
  );
}

async function nestedSoundObjects(electron) {
  const original = soundObjectTree(['instrumentCategory', 'effectCategory', 'udoCategory']);
  const canonical = soundObjectTree(['category', 'category', 'category']);
  assert.throws(() => electron.parseLegacyLibraryDocument(original));

  function rustTransfer(xml, paths = profile()) {
    const source = join(paths.legacyConfigurationDirectory, 'soundObjectLibrary.xml');
    writeFileSync(source, xml);
    run(paths, 'export_sound_objects');
    assert.equal(readFileSync(source, 'utf8'), xml);
    return readFileSync(join(paths.home, 'export.xml'), 'utf8');
  }

  const shared = profile();
  const exported = rustTransfer(original, shared);
  assert.equal(exported, canonical);
  // Reopen the same migrated database in both clients without another import.
  const peer = await open(electron, shared);
  try {
    const root = await peer.getRoot('soundObject');
    const treeRows = async (id) => {
      const rows = [];
      for (const child of await peer.listChildren(id)) {
        rows.push(child);
        if (child.nodeKind === 'folder') rows.push(...(await treeRows(child.id)));
      }
      return rows;
    };
    const before = await treeRows(root.id);
    assert.equal(before.length, 7);
    assert.equal(new Set(before.map((row) => row.id)).size, 7);
    const archived = before.find((row) => row.displayName === 'Archive');
    assert.equal((await peer.getItemPayload(archived.id)).payloadXml, unsupportedSound);
    const revision = (await peer.getSnapshot()).contentRevision;
    run(shared, 'export_sound_objects');
    assert.deepEqual(await treeRows(root.id), before);
    assert.equal((await peer.getSnapshot()).contentRevision, revision);
    assert.equal((await peer.listImportHistory()).length, 1);
    assert.equal(readFileSync(join(shared.home, 'export.xml'), 'utf8'), canonical);
  } finally {
    await peer.close();
  }
  const plan = electron.parseLegacyLibraryDocument(exported);
  assert.equal(plan.libraryType, 'soundObject');
  assert.equal(plan.folderCount, 4);
  assert.equal(plan.itemCount, 3);
  assert.equal(plan.unsupportedCount, 1);
  const serialized = electron.exportLegacyLibraryDocument(plan);
  assert.equal(serialized, canonical);
  assert.equal(rustTransfer(serialized), canonical);

  // Test Electron's actual SQLite migration and export separately from the codec.
  const paths = profile();
  const source = join(paths.legacyConfigurationDirectory, 'soundObjectLibrary.xml');
  writeFileSync(source, exported);
  const client = await open(electron, paths);
  const service = new electron.UnifiedLibraryImportExportService(client);
  const output = join(paths.home, 'electron.xml');
  try {
    const root = await client.getRoot('soundObject');
    const rows = await client.listChildren(root.id);
    assert.deepEqual(
      rows.map((row) => [row.displayName, row.sortIndex]),
      [
        ['A & B', 1],
        ['After', 3],
        ['Intro', 0],
        ['Outro', 2],
      ],
    );
    assert.equal((await client.listImportHistory()).length, 1);
    assert.equal(await service.exportCurrent('soundObject', output), true);
  } finally {
    service.dispose();
    await client.close();
  }
  assert.equal(readFileSync(source, 'utf8'), canonical);
  const transferred = readFileSync(output, 'utf8');
  assert.equal(transferred, canonical);
  assert.equal(rustTransfer(transferred), canonical);
}

// Rust stores original class-local forms. Electron checks the persisted
// classification and saves each resource through its current typed writer.
async function historicalResources(electron) {
  const paths = profile();
  run(paths, 'store_historical_items');
  const client = await open(electron, paths);
  try {
    const kinds = ['instrument', 'effect', 'soundObject', 'udo'];
    assert.equal((await client.getSnapshot()).contentRevision, kinds.length);
    for (const kind of kinds) {
      const items = await client.listChildren((await client.getRoot(kind)).id);
      assert.equal(items.length, 1);
      const [node] = items;
      assert.equal(node.revision, 1);
      const stored = await client.getItemPayload(node.id);
      checkClassification(stored, payload(electron, kind, stored.payloadXml));
      const loaded = electron.readResourceXml(kind, stored.payloadXml, {
        kind: 'library',
        label: node.displayName,
      });
      assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
      const canonical = loaded.value.saveAsXML().toXml();
      assert.notEqual(canonical, stored.payloadXml);
      // Classification hashes the raw root without the writer's trailing newline.
      // Compare canonical forms, then mirror editor-session-service.ts's user
      // library save, which hashes the entire draft with SHA-256 for both fields.
      const classified = payload(electron, kind, canonical);
      assert.equal(classified.canonicalContentHash, stored.canonicalContentHash);
      const hash = createHash('sha256').update(canonical, 'utf8').digest('hex');
      await client.updateItem(node.id, node.revision, node.displayName, {
        ...stored,
        payloadXml: canonical,
        rawHash: hash,
        canonicalContentHash: hash,
      });
    }
  } finally {
    await client.close();
  }
  run(paths, 'reopen_historical_items');
}

async function libraryPianoRoll(electron) {
  const paths = profile();
  const xml = readFileSync(join(root, 'rust/fixtures/resource-piano-roll.blue'), 'utf8');
  const project = electron.readProjectXml(xml, { kind: 'project', label: 'Phrases' });
  assert.ok(project.ok, JSON.stringify(project.diagnostics));
  const definitions = project.value.getSoundObjectLibrary();
  const client = await open(electron, paths);
  const items = [];
  try {
    const parent = await client.getRoot('soundObject');
    for (const id of ['one', 'two']) {
      const phrase = definitions.getObjectById(id);
      const item = await client.createItem({
        libraryType: 'soundObject',
        parentId: parent.id,
        displayName: 'Phrase',
        payload: payload(electron, 'soundObject', phrase.saveAsXML().toXml()),
      });
      items.push(item);
    }
    writeFileSync(join(paths.home, 'phrase-id'), items[1].id);
    run(paths, 'edit_electron_piano_roll');
  } finally {
    await client.close();
  }

  const reopened = await open(electron, paths);
  try {
    assert.equal((await reopened.getSnapshot()).contentRevision, 3);
    for (const [index, item] of items.entries()) {
      const node = await reopened.getNode(item.id);
      assert.equal(node.revision, item.revision + index);
      assert.equal(node.displayName, 'Phrase');
      const stored = await reopened.getItemPayload(item.id);
      const classified = payload(electron, 'soundObject', stored.payloadXml);
      // The native editor hashes the full canonical writer output (including
      // its final newline). Electron's classifier hashes only the raw root.
      checkClassification(stored, {
        ...classified,
        rawHash: index === 1 ? classified.canonicalContentHash : classified.rawHash,
      });
      const loaded = electron.readResourceXml('soundObject', stored.payloadXml, {
        kind: 'library',
        label: node.displayName,
      });
      assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
      const roll = loaded.value;
      const expected = definitions.getObject(index);
      if (index === 1) {
        expected.setName('Variation');
        const [note] = expected.getNotes();
        note.setStart(1.5);
        note.setScaleDegree(2);
      }
      // Compare the entire authored phrase, including tuning, fields and template overrides.
      const expectedXml = expected.saveAsXML().toXml();
      assert.equal(stored.payloadXml, expectedXml);
      assert.equal(roll.saveAsXML().toXml(), expectedXml);
    }
  } finally {
    await reopened.close();
  }
}

async function migration(electron) {
  const paths = profile();
  const xml =
    '<soundObject type="blue.soundObject.Sound"><name>Old Sound</name><instrumentText>out 0.1</instrumentText></soundObject>';
  const expected = payload(electron, 'soundObject', xml);
  const client = await open(electron, paths);
  let item;
  try {
    item = await client.createItem({
      libraryType: 'soundObject',
      parentId: (await client.getRoot('soundObject')).id,
      displayName: 'Old Sound',
      payload: {
        ...expected,
        objectType: 'blue.soundObject.Sound',
        canonicalContentHash: 'legacy',
        preview: {},
      },
    });
  } finally {
    await client.close();
  }
  database(paths, (db) =>
    db.exec(`PRAGMA user_version=1;
    CREATE TRIGGER deny_revision BEFORE UPDATE ON library_store_state BEGIN SELECT RAISE(ABORT,'injected failure'); END;`),
  );
  run(paths, 'reject_open', 'injected failure');
  database(paths, (db) => {
    assert.equal(db.prepare('PRAGMA user_version').get().user_version, 1);
    assert.equal(
      db
        .prepare('SELECT canonical_content_hash AS hash FROM library_item_payloads WHERE node_id=?')
        .get(item.id).hash,
      'legacy',
    );
    db.exec('DROP TRIGGER deny_revision');
  });
  // Upgrade copies of the same v1 store independently. Neither client can
  // silently repair the other's metadata before the v2 assertion.
  const reference = profile();
  await snapshot(paths, reference.databasePath);
  const upgraded = await open(electron, reference);
  let expectedRow;
  try {
    expectedRow = await upgraded.getItemPayload(item.id);
    assert.equal(expectedRow.metadataRevision, 2);
    assert.deepEqual(expectedRow.preview.duration, { state: 'available', value: 4 });
    assert.equal((await upgraded.getSnapshot()).contentRevision, 2);
  } finally {
    await upgraded.close();
  }
  run(paths, 'upgrade_machine');
  database(paths, (db) => assert.equal(db.prepare('PRAGMA user_version').get().user_version, 2));
  const reopened = await open(electron, paths);
  try {
    assert.deepEqual(await reopened.getNode(item.id), item);
    assert.deepEqual(await reopened.getItemPayload(item.id), expectedRow);
  } finally {
    await reopened.close();
  }
}

async function unknown(electron) {
  for (const [version, reason] of [
    [2, 'Unrecognized or incomplete'],
    [999, 'Unsupported newer'],
  ]) {
    const paths = profile();
    database(paths, (db) =>
      db.exec(`PRAGMA user_version=${version}; CREATE TABLE foreign_data(value TEXT);`),
    );
    const original = readFileSync(paths.databasePath);
    run(paths, 'reject_open', reason);
    assert.deepEqual(readFileSync(paths.databasePath), original);
    await assert.rejects(
      open(electron, paths).then((client) => client.close()),
      new RegExp(reason),
    );
    assert.deepEqual(readFileSync(paths.databasePath), original);
  }
}

async function libraryVoice(electron, test = 'edit_library_voice') {
  const knob = test !== 'edit_library_voice';
  const paths = profile();
  const client = await open(electron, paths);
  const displayName = 'Nested Synth';
  const read = (xml) => {
    const loaded = electron.readResourceXml('instrument', xml, {
      kind: 'library',
      label: displayName,
    });
    assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
    return loaded.value;
  };
  const record = (index, xml, electronSave = false) => {
    const expected = payload(electron, 'instrument', xml);
    // A native write classifies the complete writer text, including its final
    // newline. Electron's editor-session-service hashes the draft for both
    // fields on resave. The original import retains the classifier's hashes.
    if (electronSave) {
      const hash = createHash('sha256').update(xml, 'utf8').digest('hex');
      expected.rawHash = hash;
      expected.canonicalContentHash = hash;
    } else if (index > 0) {
      expected.rawHash = electron.stableTextHash(xml);
    }
    writeFileSync(join(paths.home, `instrument-${index}.json`), JSON.stringify(expected));
    return expected;
  };
  try {
    const original = record(0, instruments[knob ? 1 : 0]);
    const item = await client.createItem({
      libraryType: 'instrument',
      parentId: (await client.getRoot('instrument')).id,
      displayName,
      payload: original,
    });
    const voice = read(original.payloadXml);
    const opcode = voice.getOpcodeList().getOpcode(0);
    assert.equal(opcode.getName(), 'VoiceTone');
    if (knob) {
      const before = voice.saveAsXML().toXml();
      assert.equal(voice.updateWidgetValue('freq', 660), true);
      assert.equal(
        voice.saveAsXML().toXml(),
        before
          .replace('<value>440</value>', '<value>660</value>')
          .replace('value="440.0"', 'value="660.0"'),
      );
      if (test === 'edit_library_knob_and_opcode') {
        opcode.setCode('kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 2\nxout aSig');
        opcode.setComments('Octave');
      }
    } else {
      voice.setComment('Library voice');
      opcode.setCode('kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 3\nxout aSig');
      opcode.setComments('Third harmonic');
      record(1, voice.saveAsXML().toXml());
      opcode.setCode('kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 4\nxout aSig');
      opcode.setComments('Fourth harmonic');
    }
    const index = knob ? 1 : 2;
    const expected = record(index, voice.saveAsXML().toXml());

    run(paths, test);
    await assert.rejects(
      client.updateItem(item.id, item.revision, 'stale', original),
      /stale revision/i,
    );
    assert.equal((await client.getSnapshot()).contentRevision, index + 1);
    const node = await client.getNode(item.id);
    assert.equal(node.revision, index + 1);
    const stored = await client.getItemPayload(item.id);
    checkClassification(stored, expected);
    const reopened = read(stored.payloadXml);
    assert.equal(reopened.saveAsXML().toXml(), expected.payloadXml);
    reopened.getOpcodeList().getOpcode(0).setComments('Reviewed in Electron');
    const revised = record(index + 1, reopened.saveAsXML().toXml(), true);
    await client.updateItem(item.id, node.revision, displayName, revised);
  } finally {
    await client.close();
  }
  run(paths, knob ? 'reopen_library_knob' : 'reopen_library_voice');
}
