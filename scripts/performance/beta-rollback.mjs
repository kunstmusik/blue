// SPDX-License-Identifier: GPL-3.0-or-later
// Opt in from the repository root with node scripts/performance/beta-rollback.mjs.
// Compare the actual tagged beta.7 serializers and SQLite repository with the
// current native clients. No installed GUI, real profile, scripts or audio.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync, backup } from 'node:sqlite';
import { fileURLToPath } from 'node:url';
import { silentWav } from '../../rust/parity/audio-host.mjs';
import { toolchain } from '../../rust/toolchain.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const previous = '664ff6f091b22c7e3eb8ad0b9a4c3abefcca52a8';
const { buildSync } = createRequire(join(root, 'packages/blue-cli/package.json'))('esbuild');
const fixture = (name) => readFileSync(join(root, 'rust/fixtures', name + '.blue'), 'utf8');
const library = 'blue_libraries.sqlite';
const score = 'study.blue';
const recovery = score + '~';
const study = 'nested.blue';
const wave = 'source.wav';
const documents = [score, recovery, study, wave];
const files = [library, ...documents];
const hash = (path) => createHash('sha256').update(readFileSync(path)).digest('hex');
const hashes = (dir) => files.map((name) => hash(join(dir, name)));

function taggedPeer(dir) {
  const tag = execFileSync('git', ['rev-parse', 'v3.0.0-beta.7^{commit}'], {
    cwd: root,
    encoding: 'utf8',
  }).trim();
  assert.equal(tag, previous, 'Fetch the original v3.0.0-beta.7 tag before running this check');
  const repository = 'packages/blue-app/src/main/unified-library';
  const source = execFileSync(
    'git',
    ['archive', '--format=tar', previous, 'packages/blue-data/src', repository],
    { cwd: root, maxBuffer: 32 * 1024 * 1024 },
  );
  execFileSync('tar', ['-xf', '-'], { cwd: dir, input: source });
  const entry = join(dir, 'beta.cjs');
  buildSync({
    absWorkingDir: dir,
    platform: 'node',
    bundle: true,
    format: 'cjs',
    keepNames: true,
    alias: { '@blue/data': join(dir, 'packages/blue-data/src/index.ts') },
    nodePaths: [join(root, 'packages/blue-data/node_modules')],
    stdin: {
      loader: 'ts',
      resolveDir: dir,
      contents: `
      export {readProjectXml,readResourceXml,classifyLibraryPayload,parseRawXmlDocument} from '@blue/data';
      export {UnifiedLibraryRepository} from './${repository}/repository';
    `,
    },
    outfile: entry,
  });
  return createRequire(import.meta.url)(entry);
}

function executable(command, name, ...args) {
  const output = execFileSync(
    'cargo',
    [
      command,
      '--offline',
      '--locked',
      '--manifest-path',
      'rust/Cargo.toml',
      '--message-format=json-render-diagnostics',
      ...args,
    ],
    {
      cwd: root,
      encoding: 'utf8',
      env: toolchain('portable', { job: 'beta rollback' }).env,
      stdio: ['ignore', 'pipe', 'inherit'],
    },
  );
  const matches = output
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
    .filter((x) => x.target?.name === name && x.executable);
  assert.equal(matches.length, 1, name);
  return matches[0].executable;
}

function load(peer, xml) {
  const loaded = peer.readProjectXml(xml, { kind: 'project', label: score });
  assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
  return loaded.value;
}

function withLibrary(peer, dir, operation) {
  const db = peer.UnifiedLibraryRepository.open(join(dir, library));
  try {
    return operation(db);
  } finally {
    db.close();
  }
}

function seed(peer, dir) {
  const project = load(peer, fixture('sine'));
  project.getProjectProperties().title = 'From beta.7';
  writeFileSync(join(dir, score), project.saveToString());
  project.getProjectProperties().title = 'Recovery copy';
  writeFileSync(join(dir, recovery), project.saveToString());
  // A negative control with a post-beta.7 feature. Build a distinct legacy
  // fixture in memory, never rewrite a project to bypass a reader diagnostic.
  const current = fixture('exchange-study');
  const rejected = peer.readProjectXml(current, { kind: 'project', label: study });
  assert.equal(rejected.ok, false);
  assert.ok(
    rejected.diagnostics.some(
      (d) => d.severity === 'error' && d.code === 'member' && d.member === 'audioTiming',
    ),
  );
  const historical = load(
    peer,
    current.replace('<audioTiming version="1" mode="original" endSeconds="0.625"/>', ''),
  );
  historical.getProjectProperties().author = 'Beta.7 composer';
  writeFileSync(join(dir, study), historical.saveToString());
  silentWav(dir, wave, 2, 8000);
  const definitions = load(peer, fixture('resource-piano-roll')).getSoundObjectLibrary();
  return withLibrary(peer, dir, (db) =>
    ['one', 'two'].map((key) => {
      const phrase = definitions.getObjectById(key);
      const payloadXml = phrase.saveAsXML().toXml();
      const classified = peer.classifyLibraryPayload(
        'soundObject',
        peer.parseRawXmlDocument(payloadXml).root,
      );
      assert.equal(classified.supportStatus, 'supported');
      const item = db.createItem({
        libraryType: 'soundObject',
        parentId: db.getRoot('soundObject').id,
        displayName: 'Phrase',
        payload: { ...classified, payloadXml, serializerRevision: '1', metadataRevision: 1 },
      });
      return { id: item.id, phrase };
    }),
  );
}

async function snapshot(from, to) {
  mkdirSync(to);
  const source = new DatabaseSync(join(from, library), { readOnly: true });
  try {
    await backup(source, join(to, library));
  } finally {
    source.close();
  }
  const db = new DatabaseSync(join(to, library), { readOnly: true });
  try {
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check, 'ok');
    assert.equal(db.prepare('PRAGMA user_version').get().user_version, 2);
    assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(), []);
  } finally {
    db.close();
  }
  for (const name of documents) copyFileSync(join(from, name), join(to, name));
}

function upgrade(dir, items) {
  const project = executable('build', 'project_xml', '-p', 'blue-data', '--example', 'project_xml');
  const libraryClient = executable(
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
  const xml = readFileSync(join(dir, score), 'utf8');
  const input = JSON.stringify([
    { name: score, prefix: 'beta', xml, edit: { title: 'Rust edit', scoreText: 'i1 0 2 660 0.2' } },
    {
      name: study,
      prefix: 'media',
      xml: readFileSync(join(dir, study), 'utf8'),
      edit: { title: 'Nested Rust edit' },
    },
  ]);
  const [result, nested] = JSON.parse(
    execFileSync(project, [], { cwd: dir, input, timeout: 30000 }),
  );
  assert.ok(result.report.ok, JSON.stringify(result.report));
  assert.ok(nested.report.ok, JSON.stringify(nested.report));
  writeFileSync(join(dir, study), nested.edited);
  writeFileSync(join(dir, score), result.edited);
  writeFileSync(join(dir, 'phrase-id'), items[1].id);
  mkdirSync(join(dir, '.blue'));
  const output = execFileSync(libraryClient, ['--ignored', '--exact', 'edit_electron_piano_roll'], {
    cwd: dir,
    encoding: 'utf8',
    timeout: 30000,
    env: {
      ...process.env,
      BLUE_INTEROP_TEMP: dir,
      BLUE_VERIFY_USER_DATA_PATH: dir,
      BLUE_LIBRARY_LEGACY: join(dir, '.blue'),
    },
  });
  assert.match(output, /test edit_electron_piano_roll \.\.\. ok/);
}

function verify(peer, dir, items, edited, original) {
  const project = load(peer, readFileSync(join(dir, score), 'utf8'));
  assert.equal(project.getProjectProperties().title, edited ? 'Rust edit' : 'From beta.7');
  assert.equal(
    project.getScore()[0][0][0].getScoreText(),
    edited ? 'i1 0 2 660 0.2' : 'i1 0 2 440 0.2',
  );
  assert.equal(
    load(peer, readFileSync(join(dir, recovery), 'utf8')).getProjectProperties().title,
    'Recovery copy',
  );
  const expectedScore = load(peer, readFileSync(join(original, score), 'utf8'));
  if (edited) {
    expectedScore.getProjectProperties().title = 'Rust edit';
    expectedScore.getScore()[0][0][0].setScoreText('i1 0 2 660 0.2');
  }
  assert.equal(project.saveToString(), expectedScore.saveToString());
  const media = load(peer, readFileSync(join(dir, study), 'utf8'));
  const expectedStudy = load(peer, readFileSync(join(original, study), 'utf8'));
  if (edited) expectedStudy.getProjectProperties().title = 'Nested Rust edit';
  assert.equal(media.saveToString(), expectedStudy.saveToString());
  assert.equal(media.getScore()[1][0][0].getAudioFile(), wave);
  for (const file of [recovery, wave])
    assert.equal(hash(join(dir, file)), hash(join(original, file)));
  withLibrary(peer, dir, (db) => {
    assert.equal(db.getContentRevision(), edited ? 3 : 2);
    for (const [i, { id, phrase }] of items.entries()) {
      const changed = edited && i === 1;
      const node = db.getNode(id);
      assert.equal(node.displayName, 'Phrase');
      assert.equal(node.revision, changed ? 2 : 1);
      const expected = phrase.deepCopy();
      if (changed) {
        expected.setName('Variation');
        const [note] = expected.getNotes();
        note.setStart(1.5);
        note.setScaleDegree(2);
      }
      const xml = db.getItemPayload(id).payloadXml;
      const loaded = peer.readResourceXml('soundObject', xml, { kind: 'library', label: 'Phrase' });
      assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
      assert.equal(loaded.value.saveAsXML().toXml(), expected.saveAsXML().toXml());
    }
  });
}

assert.equal(process.argv.length, 2, 'No user paths or projects are accepted');
const temp = mkdtempSync(join(tmpdir(), 'blue-beta-rollback-'));
try {
  const peer = taggedPeer(temp);
  const original = join(temp, 'original');
  const saved = join(temp, 'backup');
  const trial = join(temp, 'upgrade');
  const restored = join(temp, 'restore');
  mkdirSync(original);
  const items = seed(peer, original);
  const initial = hashes(original);
  await snapshot(original, saved);
  const preserved = hashes(saved);
  await snapshot(saved, trial);
  upgrade(trial, items);
  verify(peer, trial, items, true, original);
  const upgraded = hashes(trial);
  await snapshot(saved, restored);
  verify(peer, restored, items, false, original);
  assert.deepEqual(hashes(original), initial);
  assert.deepEqual(hashes(saved), preserved);
  assert.deepEqual(hashes(trial), upgraded);
  console.log(
    'Passed beta.7 → Rust → beta.7 score, nested media, SQLite edits, recovery copy, independent restore and expected audioTiming refusal at ' +
      previous,
  );
} finally {
  rmSync(temp, { recursive: true, force: true });
}
