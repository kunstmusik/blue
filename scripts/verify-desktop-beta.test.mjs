// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { notes, verifyCandidate } from './desktop-release.mjs';
import { verifyBeta } from './verify-desktop-beta.mjs';

const version = '3.0.0-beta.8';
const tag = 'v' + version;
const head = '1'.repeat(40);
const tagObject = '2'.repeat(40);
const url = 'https://github.com/kunstmusik/blue/releases/tag/' + tag;
function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'blue public beta '));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  for (const [target, ext] of [
    ['macos-arm64', 'dmg'],
    ['windows-x64', 'exe'],
    ['linux-x64', 'AppImage'],
    ['linux-x64', 'deb'],
  ]) {
    writeFileSync(join(dir, 'blue-' + target + '-' + version + '.' + ext), ext);
  }
  const assets = verifyCandidate(dir, { version, head }, true);
  const remote = {
    id: 543,
    tag_name: tag,
    name: 'Blue ' + tag,
    body: notes({ tag, head }),
    html_url: url,
    draft: false,
    prerelease: true,
    published_at: '2026-12-30T00:00:00Z',
    assets: assets.map((asset) => ({ ...asset, state: 'uploaded' })).reverse(),
  };
  return { dir, assets, remote };
}

test('offline rehearsal verifies six files without requests or changes', async (t) => {
  const { dir, assets } = fixture(t);
  const options = { version, request: () => assert.fail('unexpected network access') };
  const contents = () => readdirSync(dir).map((name) => [name, readFileSync(join(dir, name))]);
  const before = contents();
  const result = await verifyBeta(['local', dir, head], options);
  assert.deepEqual(result, { mode: 'local', version, tag, head, assets });
  assert.equal(assets.length, 6);
  await assert.rejects(verifyBeta(['local', dir, tagObject], options), /sourceRevision/);
  await assert.rejects(
    verifyBeta(['local', dir, head], { ...options, version: '3.0.0-beta.7' }),
    /exactly/,
  );
  assert.deepEqual(contents(), before);
  writeFileSync(join(dir, assets[0].name), 'bad');
  await assert.rejects(verifyBeta(['public', dir, head], options), /sha256/);
});

test('rejects ambiguous modes, extra arguments, short revisions and non-beta versions', async () => {
  for (const args of [[], ['publish', '.', head], ['local', '.', head, '--force']]) {
    await assert.rejects(verifyBeta(args, { version }), /Usage/);
  }
  await assert.rejects(verifyBeta(['local', '.', '1234567'], { version }), /40-character/);
  await assert.rejects(verifyBeta(['public', '.', head], { version: '3.0.0' }), /beta/);
});

test('public check matches all six uploaded digests and the annotated tag to the supplied revision', async (t) => {
  const { dir, assets, remote } = fixture(t);
  const responses = {
    ['releases/tags/' + tag]: remote,
    ['git/ref/tags/' + tag]: { object: { type: 'tag', sha: tagObject } },
    ['git/tags/' + tagObject]: { sha: tagObject, tag, object: { type: 'commit', sha: head } },
  };
  const paths = [];
  const request = async (...args) => {
    assert.equal(args.length, 1);
    paths.push(args[0]);
    return responses[args[0]];
  };
  const run = () => verifyBeta(['public', dir, head], { version, request });
  assert.deepEqual(await run(), { mode: 'public', version, tag, head, assets, tagObject, url });
  assert.deepEqual(paths, Object.keys(responses));
  responses['git/tags/' + tagObject].object.sha = 'a'.repeat(40);
  await assert.rejects(run(), /Remote tag/);
  responses['git/ref/tags/' + tag].object.type = 'commit';
  await assert.rejects(run(), /annotated/);
});

test('rejects unpublished or changed public metadata and propagates lookup failures', async (t) => {
  const { dir, remote } = fixture(t);
  const run = (request) => verifyBeta(['public', dir, head], { version, request });
  for (const patch of [
    { draft: true },
    { prerelease: false },
    { published_at: null },
    { html_url: 'other' },
    { body: '' },
    { assets: remote.assets.slice(1) },
    ...remote.assets.map((bad) => ({
      assets: remote.assets.map((a) => (a === bad ? { ...a, digest: 'sha256:bad' } : a)),
    })),
  ]) {
    await assert.rejects(
      run(async () => ({ ...remote, ...patch })),
      /published GitHub|Remote release/,
    );
  }
  await assert.rejects(
    run(async () => {
      throw new Error('HTTP 404');
    }),
    /404/,
  );
});
