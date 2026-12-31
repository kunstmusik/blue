// Component rehearsal only. No installed app, native home discovery, account,
// engine, project execution or network access. All paths come from the harness.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { silentWav } from './audio-host.mjs';
import { runCorpus } from './corpus-process.mjs';

const store = 'blue_libraries.sqlite';
const files = [
  'blue-libraries-state.json',
  '.blue/userInstrumentLibrary.xml',
  '.blue/soundObjectLibrary.xml',
  'settings.json',
  'nested.blue',
  'study.blue',
  'study.blue~',
  'source.wav',
];
const companions = ['-wal', '-shm', '-journal', '.startup.sqlite', '.lease.sqlite'].map(
  (suffix) => store + suffix,
);
const bytes = (paths, name) => readFileSync(join(paths.home, name));
const hash = (paths, name) => createHash('sha256').update(bytes(paths, name)).digest('hex');
const save = (paths, name, data) => writeFileSync(join(paths.home, name), data, { flag: 'wx' });

function manifest(paths) {
  return Object.fromEntries(
    [...files, store, ...companions].map((name) => [
      name,
      existsSync(join(paths.home, name)) ? hash(paths, name) : null,
    ]),
  );
}

// Cover the two explicit paths used by the embedded clients and any worker
// they start. The library_interop binary also receives BLUE_INTEROP_TEMP.
async function isolated(paths, action) {
  const env = {
    BLUE_VERIFY_USER_DATA_PATH: paths.home,
    BLUE_LIBRARY_LEGACY: paths.legacyConfigurationDirectory,
  };
  assert.notEqual(env.BLUE_LIBRARY_LEGACY, env.BLUE_VERIFY_USER_DATA_PATH);
  const previous = Object.entries(env).map(([key]) => [key, process.env[key]]);
  Object.assign(process.env, env);
  try {
    return await action();
  } finally {
    for (const [key, value] of previous) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
  }
}

async function projects({ electron, corpus, instruments }, paths) {
  const result = {};
  for (const file of ['nested.blue', 'study.blue', 'study.blue~']) {
    const xml = bytes(paths, file).toString('utf8');
    const native = await runCorpus(corpus, [], xml);
    assert.ok(native.report.ok, JSON.stringify(native.report));
    const read = (text) => {
      const loaded = electron.readProjectXml(text, { kind: 'project', label: file });
      assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
      return loaded.value;
    };
    const document = read(native.saved);
    if (file === 'nested.blue') {
      // Distinct authored bindings under duplicate display names.
      for (const instrument of instruments) assert.ok(document.saveToString().includes(instrument));
    } else {
      const [[, keys], [track]] = document.getScore();
      assert.equal(keys[0][0][0].getNotes().length, 2);
      const clip = track[0];
      assert.equal(clip.getAudioFile(), 'source.wav');
      assert.equal(clip.getFileStartTime(), 0.125);
      assert.equal(clip.getExcerpt().endSeconds, 0.625);
    }
    const peer = await runCorpus(corpus, [], read(xml).saveToString());
    assert.ok(peer.report.ok, JSON.stringify(peer.report));
    assert.equal(document.saveToString(), read(peer.saved).saveToString());
    result[file] = native.saved;
  }
  return result;
}

async function inspect(harness, paths) {
  const { run, open, archive, checkItem } = harness;
  return isolated(paths, async () => {
    run(paths, 'read_import');
    run(paths, 'export_sound_objects');
    assert.equal(bytes(paths, 'export.xml').toString(), archive);
    const client = await open(paths);
    try {
      const [item] = await client.listChildren((await client.getRoot('instrument')).id);
      await checkItem(client, item.id);
      const history = await client.listImportHistory();
      assert.equal(history.length, 1); // One migration batch for both legacy files.
      return { item, history, revision: (await client.getSnapshot()).contentRevision };
    } finally {
      await client.close();
    }
  });
}

// A readable SQLite image with a revision can still be missing part of the
// library schema. Keep the failed destination and the selected backup apart.
async function rejectIncompleteBackup({ run, open, database, electron }, paths) {
  const selected = join(paths.home, 'backup.sqlite');
  const stagedPath = join(paths.home, 'staged.sqlite');
  save(paths, 'backup.sqlite', bytes(paths, store));
  database({ databasePath: selected }, (db) => {
    db.exec('PRAGMA journal_mode=DELETE; DROP TABLE import_changes');
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check, 'ok');
  });
  const selectedHash = hash(paths, 'backup.sqlite');
  // Closed, damaged destination. Distinct sentinels make swapped files visible.
  writeFileSync(paths.databasePath, 'failed destination');
  const sidecars = ['-wal', '-shm', '-journal'].map((suffix) => store + suffix);
  for (const name of sidecars) save(paths, name, 'original ' + name);
  const retained = [...files, store, ...sidecars];
  const hashes = () => Object.fromEntries(retained.map((name) => [name, hash(paths, name)]));
  const before = hashes();
  function unchanged(peer) {
    assert.deepEqual(hashes(), before, peer);
    assert.equal(hash(paths, 'backup.sqlite'), selectedHash, peer);
    assert.deepEqual(
      readdirSync(paths.home).filter((name) => /\.(failed|restore)-|^staged\.sqlite/.test(name)),
      [],
      peer,
    );
  }
  await isolated(paths, async () => {
    // Rust rejects the staged schema before replacing the destination.
    run(paths, 'reject_incomplete_backup');
    unchanged('Rust recovery');
    // Electron validates the image, then discovers the schema error after
    // swapping in the staged database. Startup must restore every companion.
    await electron.createVerifiedRepositoryBackup(selected, stagedPath);
    await assert.rejects(
      open(paths, { stagedPath }).then((client) => client.close()),
      /Unrecognized or incomplete Unified Library schema/,
    );
    unchanged('Electron recovery');
  });
}

export async function rehearseRollback(harness) {
  const { profile, project, instruments, archive, snapshot, database, open, run } = harness;
  const original = profile();
  save(
    original,
    '.blue/userInstrumentLibrary.xml',
    '<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true">' +
      instruments[0] +
      '</instrumentCategory></instrumentLibrary>',
  );
  save(original, '.blue/soundObjectLibrary.xml', archive);
  save(original, 'settings.json', JSON.stringify({ zoom: 125 }));
  save(original, 'nested.blue', project);
  // The source fixture omits unassigned Mixer IDs. Save it once with
  // Electron so both readers start from the same persisted identities.
  const source = readFileSync(new URL('../fixtures/exchange-study.blue', import.meta.url), 'utf8');
  const loaded = harness.electron.readProjectXml(source, { kind: 'project', label: 'study.blue' });
  assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
  const xml = loaded.value.saveToString();
  save(original, 'study.blue', xml);
  save(original, 'study.blue~', xml.replace('Exchange study', 'Unsaved recovery'));
  silentWav(original.home, 'source.wav', 2, 8000);
  const library = await inspect(harness, original);
  const saved = await projects(harness, original);
  assert.equal(
    JSON.parse(bytes(original, 'blue-libraries-state.json')).legacyMigrationState,
    'completed',
  );
  assert.notEqual(saved['study.blue'], saved['study.blue~']);

  // Both clients have closed. Keep any live-store companions with their
  // original owner. A SQLite online backup is a single consistent image.
  const initial = manifest(original);
  const backup = profile();
  await snapshot(original, backup.databasePath);
  for (const name of files) save(backup, name, bytes(original, name));
  database(backup, (db) => {
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check, 'ok');
    assert.equal(db.prepare('PRAGMA user_version').get().user_version, 2);
    assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(), []);
  });
  const verified = manifest(backup);
  for (const name of files) assert.equal(verified[name], initial[name], name);
  function restore() {
    assert.deepEqual(manifest(backup), verified);
    const destination = profile();
    for (const name of [store, ...files]) {
      save(destination, name, bytes(backup, name));
      assert.equal(hash(destination, name), verified[name], name);
    }
    for (const name of companions) assert.ok(!existsSync(join(destination.home, name)));
    return destination;
  }

  await rejectIncompleteBackup(harness, restore());
  const trial = restore();
  await isolated(trial, async () => {
    const client = await open(trial);
    try {
      const { item } = library;
      await client.updateItem(
        item.id,
        item.revision,
        'Trial only',
        JSON.parse(bytes(trial, 'instrument-1.json')),
      );
      assert.equal((await client.getNode(item.id)).displayName, 'Trial only');
    } finally {
      await client.close();
    }
    writeFileSync(join(trial.home, 'study.blue'), saved['study.blue~']);
    writeFileSync(join(trial.home, 'settings.json'), '{}');
    // Simulate a newer trial schema. Neither peer may claim the failed store.
    database(trial, (db) => db.exec('PRAGMA user_version=999'));
    const newer = hash(trial, store);
    const migration = hash(trial, 'blue-libraries-state.json');
    function unchanged(peer) {
      // This fixture starts checkpointed. Inspect the WAL before a fresh
      // SQLite connection could apply pending writes and remove the log.
      const wal = store + '-wal';
      if (existsSync(join(trial.home, wal))) assert.equal(bytes(trial, wal).length, 0, peer);
      assert.equal(hash(trial, store), newer, peer);
      assert.equal(hash(trial, 'blue-libraries-state.json'), migration, peer);
      database(trial, (db) => {
        assert.equal(db.prepare('PRAGMA user_version').get().user_version, 999, peer);
      });
    }
    unchanged('before refusal');
    run(trial, 'reject_open', 'Unsupported newer');
    unchanged('Rust refusal');
    await assert.rejects(
      open(trial).then((client) => client.close()),
      /Unsupported newer/,
    );
    unchanged('Electron refusal');
  });
  // Closed trial only. Leave deliberately stale sidecars beside the failed
  // image as sentinels. Never open that image or copy its WAL over the backup.
  for (const suffix of ['-wal', '-shm']) save(trial, store + suffix, 'stale trial');
  const failed = manifest(trial);
  assert.notEqual(failed[store], verified[store]);
  assert.notEqual(failed['study.blue'], initial['study.blue']);

  const restored = restore();
  assert.deepEqual(await inspect(harness, restored), library);
  assert.deepEqual(await projects(harness, restored), saved);
  for (const name of files) assert.equal(hash(restored, name), initial[name], name);
  assert.deepEqual(manifest(original), initial);
  assert.deepEqual(manifest(backup), verified);
  assert.deepEqual(manifest(trial), failed);
  console.log(
    'Disposable rollback passed: verified SQLite, nested payloads, unresolved XML, migration state, recovery copy, media, incomplete backup refusal, preserved sidecars and retained trial',
  );
}
