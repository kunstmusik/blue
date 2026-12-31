import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';

const unavailable = [
  'blue.soundObject.PythonObject requires an external score runtime.',
  'blue.clojure.soundObject.ClojureObject requires an external score runtime.',
  'blue.soundObject.External requires an external score runtime.',
  'Machine requires the PYTHON runtime.',
  'PythonProcessor requires a Python host.',
];

export function csdDigest(csd) {
  assert.ok(csd.includes('<CsScore>'), 'Missing Csound score');
  return createHash('sha256').update(csd, 'utf8').digest('hex');
}

export function requiresUnavailableRuntime(message) {
  return unavailable.some((reason) => message?.endsWith(': ' + reason));
}

export function generationResult(doc) {
  let realtime;
  try {
    realtime = doc.toCSD();
  } catch (error) {
    if (!requiresUnavailableRuntime(error.message)) throw error;
    return { diagnostic: error.message };
  }
  // Once realtime succeeds, a disk failure is never an expected host limitation.
  return { realtime: csdDigest(realtime), disk: csdDigest(doc.toDiskCSD()) };
}

// visitExamples returns the same result for every alias of a source digest.
export function makeManifest(rows) {
  const byDigest = new Map();
  for (const { path, sha256, ...outcome } of rows) {
    if (!byDigest.has(sha256)) byDigest.set(sha256, { paths: [], sha256, ...outcome });
    byDigest.get(sha256).paths.push(path);
  }
  return [...byDigest.values()];
}

function byPath(manifest) {
  const entries = new Map();
  for (const { paths, ...entry } of manifest) {
    assert.ok(Array.isArray(paths) && paths.length, 'Manifest entry has empty paths');
    for (const path of paths) {
      assert.ok(!entries.has(path), 'Manifest has duplicate path ' + path);
      entries.set(path, entry);
    }
  }
  return entries;
}

export function checkManifest(expected, actual) {
  const before = byPath(expected);
  const after = byPath(actual);
  const errors = [];
  for (const path of new Set([...before.keys(), ...after.keys()])) {
    const a = before.get(path);
    const b = after.get(path);
    if (!a || !b) {
      errors.push(path + (a ? ': missing example' : ': unexpected example'));
      continue;
    }
    for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) {
      if (a[key] !== b[key]) {
        errors.push(
          `${path}: ${key} expected ${a[key] ?? '(absent)'}, got ${b[key] ?? '(absent)'}`,
        );
      }
    }
  }
  if (errors.length) throw new Error('CSD generation changed:\n' + errors.join('\n'));
}
