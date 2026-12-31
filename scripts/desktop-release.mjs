// SPDX-License-Identifier: GPL-3.0-or-later
// Run from the repository root. Rehearsals never reach a mutating API request.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { appendFileSync, openAsBlob, readFileSync, readdirSync, lstatSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export const repository = 'kunstmusik/blue';
const manifest = 'release-manifest.json';
const checksums = 'checksums-sha256.txt';
// Match identity.sh and Apple's supported beta build range.
const beta = /^3\.0\.0-beta\.([1-9]\d{0,2})$/;

export function betaSource(version, head) {
  const match = beta.exec(version);
  if (!match || Number(match[1]) > 255)
    throw new Error('Expected 3.0.0-beta.1 through 3.0.0-beta.255');
  if (!/^[a-f0-9]{40}$/.test(head)) throw new Error('Expected a full 40-character source revision');
  return { version, head, tag: 'v' + version };
}

export function identify(version, head, env, event) {
  const { tag } = betaSource(version, head);
  if (env.GITHUB_REPOSITORY !== repository || head !== env.GITHUB_SHA) {
    throw new Error('Unexpected repository or source revision');
  }
  const rehearsal = env.GITHUB_EVENT_NAME === 'workflow_dispatch';
  if (
    rehearsal
      ? env.GITHUB_REF !== 'refs/heads/develop'
      : env.GITHUB_EVENT_NAME !== 'push' ||
        env.GITHUB_REF !== 'refs/tags/' + tag ||
        event?.created !== true ||
        event.forced !== false ||
        event.deleted !== false
  ) {
    throw new Error('Expected develop rehearsal or push of Cargo tag ' + tag);
  }
  return { version, head, tag, rehearsal };
}

export function desktopVersion() {
  const metadata = execFileSync('cargo', [
    'metadata',
    '--manifest-path',
    'apps/blue/Cargo.toml',
    '--locked',
    '--offline',
    '--no-deps',
    '--format-version',
    '1',
  ]);
  const desktop = JSON.parse(metadata).packages.find((pkg) => pkg.name === 'blue-gpui');
  return desktop.version;
}

function currentRelease() {
  const head = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
  return identify(
    desktopVersion(),
    head,
    process.env,
    JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH)),
  );
}

export function notes({ tag, head }) {
  const docs = 'https://github.com/' + repository + '/blob/' + tag;
  return `Blue ${tag} is a Rust/GPUI desktop prerelease for testing. See the [release notes](${docs}/CHANGELOG.md) and [installation, known limitations and rollback instructions](${docs}/docs/beta-installation.md).

**Before launching**, close other Blue versions and back up your shared library and projects. Test on copies. The bundled manual still describes the Electron desktop in places.

- macOS on Apple silicon uses an ad hoc signature without notarization. The DMG contains Blue Beta.app.
- Windows x64 uses an unsigned installer.
- Linux x64 offers a Debian package and an AppImage.

Blue Engine is bundled. Install Csound 7 for audio and Java 17 or newer for Java-backed features.

Check your download against \`checksums-sha256.txt\` and \`release-manifest.json\`. Source revision \`${head}\`.
`;
}

function installers(version) {
  return [
    'blue-macos-arm64-' + version + '.dmg',
    'blue-windows-x64-' + version + '.exe',
    'blue-linux-x64-' + version + '.AppImage',
    'blue-linux-x64-' + version + '.deb',
  ];
}

function exactFiles(dir, expected) {
  const actual = readdirSync(dir);
  if (
    actual.length !== expected.length ||
    !expected.every((name) => {
      if (!actual.includes(name)) return false;
      const stat = lstatSync(join(dir, name));
      return stat.isFile() && stat.size > 0;
    })
  )
    throw new Error('Expected exactly these nonempty release assets: ' + expected.join(', '));
}

export function verifyCandidate(dir, { version, head }, generate) {
  const paths = installers(version);
  const file = join(dir, manifest);
  const hashes = join(dir, checksums);
  const common = ['--asset-mode', 'packages', '--app-version', version, '--source-revision', head];
  const run = (...args) =>
    execFileSync(process.execPath, ['scripts/release-artifact-manifest.mjs', ...args, ...common], {
      stdio: 'pipe',
    });
  if (generate) {
    exactFiles(dir, paths);
    run(
      'generate',
      '--out',
      file,
      '--release-dir',
      dir,
      '--checksums-out',
      hashes,
      '--verification-status',
      'verified',
    );
  }
  exactFiles(dir, [...paths, manifest, checksums]);
  run(
    'validate',
    '--manifest',
    file,
    '--require-verified',
    '--expected-targets',
    'macos-arm64,windows-x64,linux-x64',
  );
  const { targets, version: schema } = JSON.parse(readFileSync(file));
  if (
    schema !== 1 ||
    targets.length !== paths.length ||
    !paths.every(
      (name, i) =>
        targets[i].path === name &&
        name.startsWith('blue-' + targets[i].targetId + '-') &&
        targets[i].format === ['DMG', 'NSIS', 'AppImage', 'Deb'][i],
    ) ||
    readFileSync(hashes, 'utf8') !== targets.map((t) => t.sha256 + '  ' + t.path + '\n').join('')
  ) {
    throw new Error('Package paths or checksums do not match the manifest');
  }
  const assets = targets.map((t) => ({ name: t.path, size: t.size, digest: 'sha256:' + t.sha256 }));
  for (const name of [manifest, checksums]) {
    const bytes = readFileSync(join(dir, name));
    assets.push({
      name,
      size: bytes.length,
      digest: 'sha256:' + createHash('sha256').update(bytes).digest('hex'),
    });
  }
  return assets;
}

// GitHub REST release and asset contracts, including SHA-256 digest and asset state.
// https://docs.github.com/en/rest/releases/assets
// https://docs.github.com/en/rest/releases/releases
async function api(path, method = 'GET', data) {
  const token = process.env.GH_TOKEN;
  if (!token) throw new Error('Missing release API token');
  const upload = data instanceof Blob;
  const host = upload ? 'uploads.github.com' : 'api.github.com';
  const response = await fetch('https://' + host + '/repos/' + repository + '/' + path, {
    method,
    headers: {
      Authorization: 'Bearer ' + token,
      'Content-Type': upload ? 'application/octet-stream' : 'application/json',
      Accept: 'application/vnd.github+json',
    },
    body: upload ? data : JSON.stringify(data),
    redirect: 'error',
    signal: AbortSignal.timeout(upload ? 600_000 : 30_000),
  });
  if (!response.ok) throw new Error(method + ' ' + path + ' failed with HTTP ' + response.status);
  return response.json();
}

export async function verifyTag({ tag, head, tagObject }, request) {
  const { object } = await request('git/ref/tags/' + tag);
  if (
    object.type !== 'tag' ||
    !/^[a-f0-9]{40}$/.test(object.sha) ||
    (tagObject !== undefined && object.sha !== tagObject)
  ) {
    throw new Error('Remote annotated tag missing or replaced');
  }
  const annotation = await request('git/tags/' + object.sha);
  if (
    annotation.tag !== tag ||
    annotation.sha !== object.sha ||
    annotation.object.type !== 'commit' ||
    annotation.object.sha !== head
  ) {
    throw new Error('Remote tag does not match the release revision');
  }
  return object.sha;
}

export async function preflight(release, request = api) {
  const sha = release.rehearsal ? '' : await verifyTag(release, request);
  for (let page = 1; ; page++) {
    const releases = await request('releases?per_page=100&page=' + page);
    if (releases.some((r) => r.tag_name === release.tag))
      throw new Error('Release or draft already exists for ' + release.tag);
    if (releases.length < 100) return sha;
  }
}

export function checkRelease(remote, release, id, assets, draft) {
  if (
    remote.id !== id ||
    remote.tag_name !== release.tag ||
    remote.name !== 'Blue ' + release.tag ||
    remote.body?.replaceAll('\r\n', '\n').trim() !== notes(release).trim() ||
    remote.draft !== draft ||
    remote.prerelease !== true ||
    remote.assets.length !== assets.length ||
    !assets.every((local) =>
      remote.assets.some(
        (a) =>
          a.name === local.name &&
          a.digest === local.digest &&
          a.size === local.size &&
          a.state === 'uploaded',
      ),
    )
  ) {
    throw new Error('Remote release or uploaded assets do not match the verified beta');
  }
}

export async function publish(dir, release, request = api) {
  if (release.rehearsal) throw new Error('Rehearsals cannot publish');
  if (!release.tagObject) throw new Error('Missing validated tag object');
  const assets = verifyCandidate(dir, release, false);
  await preflight(release, request);
  const { tag, head } = release;
  const draft = await request('releases', 'POST', {
    tag_name: tag,
    target_commitish: head,
    name: 'Blue ' + tag,
    body: notes(release),
    draft: true,
    prerelease: true,
  });
  if (!Number.isSafeInteger(draft.id)) throw new Error('Missing draft ID');
  checkRelease(draft, release, draft.id, [], true);
  const path = 'releases/' + draft.id;
  for (const { name } of assets) {
    await request(
      path + '/assets?name=' + encodeURIComponent(name),
      'POST',
      await openAsBlob(join(dir, name)),
    );
  }
  await verifyTag(release, request);
  checkRelease(await request(path), release, draft.id, assets, true);
  const result = await request(path, 'PATCH', {
    draft: false,
    prerelease: true,
    make_latest: 'false',
  });
  checkRelease(result, release, draft.id, assets, false);
  console.log(result.html_url);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const release = currentRelease();
  switch (process.argv[2]) {
    case 'validate': {
      const sha = await preflight(release);
      appendFileSync(process.env.GITHUB_OUTPUT, 'tag-object=' + sha + '\n');
      appendFileSync(process.env.GITHUB_OUTPUT, 'app-version=' + release.version + '\n');
      break;
    }
    case 'prepare':
      verifyCandidate('consolidated', release, true);
      appendFileSync(process.env.GITHUB_STEP_SUMMARY, notes(release));
      break;
    case 'publish':
      await publish('consolidated', { ...release, tagObject: process.env.TAG_OBJECT });
      break;
    default:
      throw new Error('Expected validate, prepare or publish');
  }
}
