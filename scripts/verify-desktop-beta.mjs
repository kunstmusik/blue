// SPDX-License-Identifier: GPL-3.0-or-later
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import {
  betaSource,
  checkRelease,
  desktopVersion,
  repository,
  verifyCandidate,
  verifyTag,
} from './desktop-release.mjs';

const usage = `Usage: node scripts/verify-desktop-beta.mjs <local|public> <directory> <full-commit-sha>
Run at the repository root with all six files in one directory.
local checks Cargo, revision, manifest and checksums offline.
public also checks the annotated tag and public GitHub prerelease metadata.`;

// Deliberately unauthenticated so a private draft cannot satisfy this check.
async function readPublic(path) {
  const response = await fetch('https://api.github.com/repos/' + repository + '/' + path, {
    method: 'GET',
    headers: { Accept: 'application/vnd.github+json' },
    redirect: 'error',
    signal: AbortSignal.timeout(30000),
  });
  if (!response.ok)
    throw new Error('Public metadata ' + path + ' failed with HTTP ' + response.status);
  return response.json();
}

export async function verifyBeta(args, { version, request = readPublic } = {}) {
  const [mode, dir, head] = args;
  if (args.length !== 3 || !['local', 'public'].includes(mode) || !dir) throw new Error(usage);
  const release = betaSource(version ?? desktopVersion(), head);
  const assets = verifyCandidate(resolve(dir), release, false);
  if (mode === 'public') {
    const remote = await request('releases/tags/' + release.tag);
    const url = 'https://github.com/' + repository + '/releases/tag/' + release.tag;
    if (
      !Number.isSafeInteger(remote.id) ||
      remote.id <= 0 ||
      remote.html_url !== url ||
      !remote.published_at
    )
      throw new Error('Expected a published GitHub release for ' + release.tag);
    checkRelease(remote, release, remote.id, assets, false);
    const tagObject = await verifyTag(release, request);
    return { ...release, mode, assets, tagObject, url };
  }
  return { ...release, mode, assets };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2);
  if (args.length === 1 && args[0] === '--help') console.log(usage);
  else {
    try {
      console.log(JSON.stringify(await verifyBeta(args), null, 2));
    } catch (error) {
      console.error(error.message);
      process.exitCode = 1;
    }
  }
}
