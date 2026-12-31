// Developer-only measurements with the existing native Java host. Keep approvals
// explicit and review every executable field before adding or changing an entry.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { csdDigest } from './generation-policy.mjs';
import { sha256 } from './compatibility-policy.mjs';

const repoRoot = fileURLToPath(new URL('../../', import.meta.url));
const native = join(
  repoRoot,
  'rust/target/debug',
  process.platform === 'win32' ? 'blue-host.exe' : 'blue-host',
);

const approvals = new Map([
  // Reviewed corpus authorization is for generation only. The Python processor
  // uses randomness, so its observed output digest is not a regression baseline.
  [
    'automation1',
    {
      path: 'examples/features/automation1.blue',
      sha256: '738f7087a24b3f8e0af960851c93ed7ab6dc2768748facd7ca22b62d6f138ff6',
    },
  ],
  [
    'python-processor',
    {
      path: 'examples/noteProcessors/pythonProcessor.blue',
      sha256: 'f3f715ce6db4ba0f54832a9257c5459779014c37ca23b84cf5e1711a41c076ff',
    },
  ],
  [
    'clojure-sound-object',
    {
      path: 'examples/soundObjects/clojureSoundObject.blue',
      sha256: 'b308075c09bad8d40bd08130f83631aaeb9bd67d90bf1485317a15e5551e3b98',
    },
  ],
  [
    'python-score',
    {
      path: 'rust/parity/fixtures/python-score.blue',
      sha256: 'f2790df18279e9f9258bdafb3c6c5a35b19b9eda531a7e260556097fe45d8001',
    },
  ],
  [
    'clojure-score',
    {
      path: 'rust/parity/fixtures/clojure-score.blue',
      sha256: '2bbb05f464767dce8917e56199900f7a95336aa82924ab273df6f1a950a12ba4',
    },
  ],
  [
    'python-invalid-score',
    {
      path: 'rust/parity/fixtures/python-invalid-score.blue',
      sha256: '604c4b74d61ddb232e6e2788c9e4e8474779e3810691d20147ad32139cb53c9c',
    },
  ],
]);

// Validate the whole selection before allowing any child to run. Only these
// checked bytes are passed to the host, via a copy in its own project directory.
export function approvedJavaInputs(ids, root = repoRoot) {
  assert.equal(new Set(ids).size, ids.length, 'Duplicate Java case');
  return ids.map((id) => {
    const approved = approvals.get(id);
    assert.ok(approved, 'Java case has no reviewed approval: ' + id);
    const bytes = readFileSync(join(root, approved.path));
    assert.equal(
      sha256(bytes),
      approved.sha256,
      approved.path + ': Java approval SHA-256 mismatch',
    );
    return { id, ...approved, bytes };
  });
}

const unavailable = (diagnostic) => ({ status: 'unavailable', diagnostic });

function profile(project, jar, disk) {
  const result = spawnSync(native, ['--java-jar', jar, ...(disk ? ['--disk'] : []), project], {
    encoding: 'utf8',
    timeout: 120000,
    maxBuffer: 64 * 1024 * 1024,
    windowsHide: true,
  });
  return javaProfileOutcome(result, project, jar);
}

export function javaProfileOutcome(result, project, jar) {
  if (result.error?.code === 'ENOENT' || result.error?.code === 'EACCES') {
    return unavailable('Could not run the native blue-host CLI (' + result.error.code + ')');
  }
  if (result.error) {
    return { status: 'failed', diagnostic: 'Native blue-host CLI: ' + result.error.code };
  }
  if (result.signal) {
    return { status: 'failed', diagnostic: 'Native blue-host terminated by ' + result.signal };
  }
  if (result.status === 0) {
    try {
      return { status: 'generated', sha256: csdDigest(result.stdout) };
    } catch {
      return { status: 'failed', diagnostic: 'Native blue-host returned no Csound score' };
    }
  }
  const diagnostic = result.stderr
    .trim()
    .split(/\r?\n/)
    .find((line) => line && !/^(warning|warn)\s/i.test(line))
    ?.replaceAll(project, basename(project))
    .replaceAll(jar, basename(jar))
    .slice(0, 1024);
  const unavailableHost =
    /Cannot (open Java helper|launch java)|Incompatible Blue Java helper|Jython unavailable/;
  return diagnostic && unavailableHost.test(diagnostic)
    ? unavailable(diagnostic)
    : { status: 'failed', diagnostic: diagnostic ?? 'Native blue-host exit: ' + result.status };
}

function artifact(path) {
  return statSync(path, { throwIfNoEntry: false })?.isFile() ? sha256(readFileSync(path)) : null;
}

export function measureJava(ids, helper) {
  const inputs = approvedJavaInputs(ids);
  const jar = resolve(helper);
  const hostSha256 = artifact(native);
  const helperJarSha256 = artifact(jar);
  const runtime = { platform: process.platform, arch: process.arch, hostSha256, helperJarSha256 };
  const missing = !hostSha256
    ? unavailable('Native blue-host CLI is unavailable')
    : !helperJarSha256
      ? unavailable('The specified Java helper JAR is unavailable')
      : null;
  const results = new Map();
  for (const { path, bytes } of inputs) {
    if (missing) {
      results.set(path, { realtime: missing, disk: missing });
      continue;
    }
    const dir = mkdtempSync(join(tmpdir(), 'blue-java-compatibility-'));
    try {
      const project = join(dir, basename(path));
      writeFileSync(project, bytes, { flag: 'wx', mode: 0o600 });
      results.set(path, {
        realtime: profile(project, jar, false),
        disk: profile(project, jar, true),
      });
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }
  return { runtime, results };
}
