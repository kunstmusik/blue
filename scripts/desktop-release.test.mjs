// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { identify, notes, preflight, publish, verifyCandidate } from './desktop-release.mjs';

const version = '3.0.0-beta.8';
const head = 'a'.repeat(40);
const tag = 'v' + version;
const push = {
  GITHUB_EVENT_NAME: 'push',
  GITHUB_REF: 'refs/tags/' + tag,
  GITHUB_REPOSITORY: 'kunstmusik/blue',
  GITHUB_SHA: head,
};
const manual = {
  ...push,
  GITHUB_EVENT_NAME: 'workflow_dispatch',
  GITHUB_REF: 'refs/heads/develop',
};
const created = { created: true, forced: false, deleted: false };
const tagObject = 'c'.repeat(40);
const release = { ...identify(version, head, push, created), tagObject };

test('only a matching beta tag or a develop rehearsal from the exact source is allowed', () => {
  for (const invalid of [
    '3.0.0',
    '3.0.0-rc.1',
    '3.0.0-beta.08',
    '3.0.0-beta.0',
    '3.0.0-beta.256',
    '4.0.0-beta.1',
    '03.0.0-beta.8',
    '3.0.0-beta.8+dev',
  ]) {
    assert.throws(
      () => identify(invalid, head, { ...push, GITHUB_REF: 'refs/tags/v' + invalid }),
      /beta/,
    );
  }
  assert.throws(() => identify('3.0.0-beta.7', head, push, created), /Cargo/);
  for (const input of [
    { GITHUB_REPOSITORY: 'fork/blue' },
    { GITHUB_SHA: 'b'.repeat(40) },
    { GITHUB_EVENT_NAME: 'pull_request' },
    { GITHUB_EVENT_NAME: 'workflow_dispatch' },
    { ...manual, GITHUB_REF: 'refs/heads/main' },
  ]) {
    assert.throws(() => identify(version, head, { ...push, ...input }, created));
  }
  for (const mutation of [{ created: false }, { forced: true }, { deleted: true }]) {
    assert.throws(() => identify(version, head, push, { ...created, ...mutation }), /Cargo/);
  }
  assert.equal(release.rehearsal, false);
  assert.match(notes(release), /v3\.0\.0-beta\.8\/docs\/beta-installation.md/);
  assert.ok(notes(release).includes(head));
});

test('rehearsal checks duplicates without requiring a tag and cannot publish', async () => {
  const dry = identify(version, head, manual);
  await preflight(dry, async (path, method) => {
    assert.match(path, /^releases\?/);
    assert.equal(method, undefined);
    return [];
  });
  await assert.rejects(publish('unused', dry), /cannot publish/);
});

test('rejects duplicate drafts and releases beyond page one and propagates API errors', async () => {
  for (const draft of [true, false]) {
    await assert.rejects(
      preflight(release, async (path) => {
        if (path.startsWith('git/ref/')) return { object: { type: 'tag', sha: tagObject } };
        if (path.startsWith('git/tags/'))
          return { tag, sha: tagObject, object: { type: 'commit', sha: head } };
        return path.endsWith('page=1') ? Array(100).fill({}) : [{ tag_name: tag, draft }];
      }),
      /already exists/,
    );
  }
  await assert.rejects(
    preflight(release, async () => {
      throw new Error('HTTP 403');
    }),
    /403/,
  );
});

test('rejects lightweight, replaced or differently named tags', async () => {
  for (const object of [
    { type: 'commit', sha: head },
    { type: 'tag', sha: 'd'.repeat(40) },
  ]) {
    await assert.rejects(
      preflight(release, async () => ({ object })),
      /annotated/,
    );
  }
  await assert.rejects(
    preflight(release, async (path) =>
      path.startsWith('git/ref/')
        ? { object: { type: 'tag', sha: tagObject } }
        : { tag: 'v3.0.0-beta.7', sha: tagObject, object: { type: 'commit', sha: head } },
    ),
    /Remote tag/,
  );
});

const packages = [
  'macos-arm64-' + version + '.dmg',
  'windows-x64-' + version + '.exe',
  'linux-x64-' + version + '.AppImage',
  'linux-x64-' + version + '.deb',
].map((s) => 'blue-' + s);

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'blue-beta-release-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  for (const name of packages) writeFileSync(join(dir, name), name);
  return dir;
}

test('rejects wrong, unexpected, empty and changed package files, source drift and bad checksums', (t) => {
  const dir = fixture(t);
  const extra = join(dir, 'blue-old.deb');
  writeFileSync(extra, 'x');
  assert.throws(() => verifyCandidate(dir, release, true), /exactly/);
  rmSync(extra);
  const first = join(dir, packages[0]);
  rmSync(first);
  assert.throws(() => verifyCandidate(dir, release, true), /exactly/);
  writeFileSync(first, '');
  assert.throws(() => verifyCandidate(dir, release, true), /exactly/);
  writeFileSync(first, 'test');
  verifyCandidate(dir, release, true);
  assert.throws(
    () => verifyCandidate(dir, { ...release, head: 'b'.repeat(40) }, false),
    /sourceRevision/,
  );
  writeFileSync(first, 'evil');
  assert.throws(() => verifyCandidate(dir, release, false), /sha256/);
  writeFileSync(first, 'test');
  writeFileSync(join(dir, 'checksums-sha256.txt'), 'different\n');
  assert.throws(() => verifyCandidate(dir, release, false), /checksums/);
});

test('rejects unsupported manifest schemas and swapped AppImage and Debian formats', (t) => {
  const dir = fixture(t);
  verifyCandidate(dir, release, true);
  const file = join(dir, 'release-manifest.json');
  const original = JSON.parse(readFileSync(file));
  for (const version of [undefined, 2]) {
    writeFileSync(file, JSON.stringify({ ...original, version }));
    assert.throws(() => verifyCandidate(dir, release, false), /manifest/);
  }
  original.targets[2].format = 'Deb';
  original.targets[3].format = 'AppImage';
  writeFileSync(file, JSON.stringify(original));
  assert.throws(() => verifyCandidate(dir, release, false), /manifest/);
});

test('publication rechecks the annotated tag and all six draft assets before promoting by ID', async (t) => {
  const dir = fixture(t);
  verifyCandidate(dir, release, true);
  for (const failure of [
    'missing',
    'extra',
    'digest',
    'tag',
    'replaced',
    'notes',
    'upload',
    'none',
  ]) {
    const draft = {
      id: 41,
      name: 'Blue ' + tag,
      body: notes(release),
      tag_name: tag,
      draft: true,
      prerelease: true,
      assets: [],
    };
    let promoted = false;
    let tagChecks = 0;
    const request = async (path, method = 'GET', body) => {
      if (path === 'git/ref/tags/' + tag)
        return {
          object: {
            type: 'tag',
            sha: failure === 'replaced' && tagChecks > 0 ? 'd'.repeat(40) : tagObject,
          },
        };
      if (path === 'git/tags/' + 'c'.repeat(40)) {
        tagChecks++;
        return {
          tag,
          sha: tagObject,
          object: { type: 'commit', sha: failure === 'tag' && tagChecks > 1 ? 'moved' : head },
        };
      }
      if (path.startsWith('releases?')) return [];
      if (path === 'releases') {
        assert.equal(method, 'POST');
        assert.ok(
          body.draft && body.prerelease && body.target_commitish === head && body.tag_name === tag,
        );
        return draft;
      }
      if (path.startsWith('releases/41/assets?name=')) {
        assert.equal(method, 'POST');
        if (failure === 'upload') throw new Error('upload failed');
        const name = path.split('=')[1];
        draft.assets.push({
          name,
          size: body.size,
          state: 'uploaded',
          digest:
            'sha256:' +
            createHash('sha256')
              .update(Buffer.from(await body.arrayBuffer()))
              .digest('hex'),
        });
        return {};
      }
      assert.equal(path, 'releases/41');
      assert.deepEqual(
        draft.assets.map((a) => a.name),
        [...packages, 'release-manifest.json', 'checksums-sha256.txt'],
      );
      if (method === 'GET') {
        if (failure === 'notes') draft.body = '';
        if (failure === 'missing') draft.assets.pop();
        if (failure === 'extra') draft.assets.push({});
        if (failure === 'digest') draft.assets[1].digest = 'bad';
        return draft;
      }
      assert.equal(method, 'PATCH');
      assert.deepEqual(body, { draft: false, prerelease: true, make_latest: 'false' });
      promoted = true;
      return { ...draft, ...body, html_url: 'mock prerelease' };
    };
    if (failure === 'none') {
      await publish(dir, release, request);
      assert.equal(tagChecks, 2);
    } else await assert.rejects(publish(dir, release, request), /Remote|upload failed/);
    assert.equal(promoted, failure === 'none');
  }
});
